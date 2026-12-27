use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::serve::ListenerExt;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::directory::{directory_proof, is_valid_directory_secret};
use crate::guard::{ConnectionGuard, MessageBudget};
use crate::room::{now_unix_ms, AcceptedTrigger, AdminCommand, OutboundWsMessage, RoomCoordinator};
use crate::{MAX_WS_MESSAGE_BYTES, PROTOCOL_VERSION};

/// Callback invoked whenever a guest triggers an accepted effect.
pub type TriggerHandler = Arc<dyn Fn(AcceptedTrigger) + Send + Sync>;

/// Callback for what the host does on a phone. Settings have to be saved, so the app does it.
pub type AdminHandler = Arc<dyn Fn(AdminCommand) + Send + Sync>;

/// Callback invoked whenever guest/room state changes so the desktop UI can refresh.
pub type StateChangedHandler = Arc<dyn Fn() + Send + Sync>;

pub struct RoomServerContext {
    pub coordinator: Arc<RoomCoordinator>,
    pub guard: Arc<ConnectionGuard>,
    pub directory_secret: Option<String>,
    pub on_trigger: TriggerHandler,
    pub on_admin: AdminHandler,
    pub on_state_changed: StateChangedHandler,
}

#[derive(Debug, Deserialize)]
struct WsQuery {
    #[serde(default)]
    room: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientMessage {
    #[serde(rename = "type")]
    kind: Option<String>,
    token: Option<String>,
    effect_id: Option<String>,
    client_time: Option<i64>,
    text: Option<String>,
    items: Option<Vec<u8>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    status: &'static str,
    room: String,
    agent_connected: bool,
    controllers: usize,
    server_time: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WellKnownResponse {
    app: &'static str,
    protocol: u32,
    room: String,
    proof: String,
}

/// Builds the Axum router exposing ONLY `/health`, `/.well-known/chaos-link`, and `/ws`.
pub fn build_router(ctx: Arc<RoomServerContext>) -> Router {
    Router::new()
        .route("/health", get(health_handler))
        .route("/.well-known/chaos-link", get(well_known_handler))
        .route("/ws", get(ws_upgrade_handler))
        .with_state(ctx)
}

/// Starts the local room HTTP/WebSocket server on `bind_addr` (always loopback in production).
pub async fn start_room_server(
    bind_addr: SocketAddr,
    ctx: Arc<RoomServerContext>,
    mut shutdown: watch::Receiver<bool>,
) -> std::io::Result<(SocketAddr, JoinHandle<()>)> {
    let listener = TcpListener::bind(bind_addr).await?;
    let local_addr = listener.local_addr()?;
    // Small messages leave at once instead of waiting for more to send.
    let listener = listener.tap_io(|stream| {
        let _ = stream.set_nodelay(true);
    });
    let router = build_router(ctx);
    let handle = tokio::spawn(async move {
        let server = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            while !*shutdown.borrow() {
                if shutdown.changed().await.is_err() {
                    break;
                }
            }
        });
        if let Err(err) = server.await {
            warn!("Room server stopped with error: {err}");
        }
    });
    Ok((local_addr, handle))
}

async fn health_handler(State(ctx): State<Arc<RoomServerContext>>) -> impl IntoResponse {
    Json(HealthResponse {
        status: "ok",
        room: ctx.coordinator.local_room(),
        agent_connected: true,
        controllers: ctx.coordinator.controller_count(),
        server_time: now_unix_ms(),
    })
}

async fn well_known_handler(State(ctx): State<Arc<RoomServerContext>>) -> impl IntoResponse {
    match ctx
        .directory_secret
        .as_deref()
        .filter(|s| is_valid_directory_secret(s))
    {
        Some(secret) => (
            StatusCode::OK,
            Json(WellKnownResponse {
                app: "chaos-link",
                protocol: PROTOCOL_VERSION,
                room: ctx.coordinator.local_room(),
                proof: directory_proof(secret),
            }),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn ws_upgrade_handler(
    ws: WebSocketUpgrade,
    ConnectInfo(remote_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    State(ctx): State<Arc<RoomServerContext>>,
) -> impl IntoResponse {
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    let host = headers.get("host").and_then(|v| v.to_str().ok());
    if !ctx.guard.is_allowed_origin(origin, host) {
        return StatusCode::FORBIDDEN.into_response();
    }

    let cf_ip = headers
        .get("cf-connecting-ip")
        .and_then(|v| v.to_str().ok());
    let client_address = ConnectionGuard::client_address(remote_addr.ip(), cf_ip);

    let room = query.room.trim().to_ascii_uppercase();
    let role = query.role.trim().to_ascii_lowercase();
    let mut name = query.name.trim().to_string();
    if name.is_empty() {
        name = "Друг".to_string();
    }
    let name: String = name.chars().take(24).collect();

    ws.max_message_size(MAX_WS_MESSAGE_BYTES)
        .max_frame_size(MAX_WS_MESSAGE_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, ctx, room, role, name, client_address))
        .into_response()
}

async fn refuse(socket: &mut WebSocket, reason: &'static str) {
    let frame = CloseFrame {
        code: 1008,
        reason: reason.into(),
    };
    let _ = tokio::time::timeout(
        Duration::from_secs(3),
        socket.send(Message::Close(Some(frame))),
    )
    .await;
}

async fn handle_socket(
    mut socket: WebSocket,
    ctx: Arc<RoomServerContext>,
    room: String,
    role: String,
    name: String,
    client_address: Option<String>,
) {
    // First message must arrive within 5 seconds and contain valid JSON auth.
    let auth_result = tokio::time::timeout(Duration::from_secs(5), socket.recv()).await;
    let auth_msg = match auth_result {
        Ok(Some(Ok(Message::Text(text)))) => {
            if text.len() > MAX_WS_MESSAGE_BYTES {
                refuse(&mut socket, "Authentication required").await;
                return;
            }
            match serde_json::from_str::<ClientMessage>(&text) {
                Ok(parsed) => parsed,
                Err(_) => {
                    refuse(&mut socket, "Authentication required").await;
                    return;
                }
            }
        }
        _ => {
            refuse(&mut socket, "Authentication required").await;
            return;
        }
    };

    if ctx.guard.is_locked_out(client_address.as_deref()) {
        refuse(&mut socket, "Too many attempts").await;
        return;
    }

    let token = auth_msg.token.as_deref().unwrap_or("");
    if auth_msg.kind.as_deref() != Some("auth") || !ctx.coordinator.can_connect(&room, &role, token)
    {
        ctx.guard.record_failure(client_address.as_deref());
        warn!("WebSocket auth rejected: room={room}, role={role}, name={name}");
        refuse(&mut socket, "Invalid credentials").await;
        return;
    }

    let (tx, mut rx) = mpsc::channel::<OutboundWsMessage>(64);
    let is_admin = role == "admin";
    let name = if is_admin {
        "Хозяин".to_string()
    } else {
        name
    };
    let Some(guest_id) = ctx.coordinator.add_connection(
        name.clone(),
        client_address,
        tx.clone(),
        is_admin,
        now_unix_ms(),
    ) else {
        refuse(&mut socket, "Room is full").await;
        return;
    };

    info!("Guest connected: name={name}, id={guest_id}");
    (ctx.on_state_changed)();

    let (mut ws_sink, mut ws_stream) = socket.split();

    let mut writer = tokio::spawn(async move {
        let mut keepalive = tokio::time::interval(Duration::from_secs(20));
        keepalive.tick().await;
        loop {
            tokio::select! {
                msg = rx.recv() => {
                    match msg {
                        Some(OutboundWsMessage::Text(text)) => {
                            if ws_sink.send(Message::Text(text.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Some(OutboundWsMessage::Close { code, reason }) => {
                            let frame = CloseFrame { code, reason: reason.into() };
                            let _ = tokio::time::timeout(
                                Duration::from_secs(3),
                                ws_sink.send(Message::Close(Some(frame))),
                            ).await;
                            break;
                        }
                        None => break,
                    }
                }
                _ = keepalive.tick() => {
                    if ws_sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    let mut budget = MessageBudget::new();
    let mut writer_done = false;
    loop {
        let frame = tokio::select! {
            frame = ws_stream.next() => match frame {
                Some(frame) => frame,
                None => break,
            },
            _ = &mut writer => {
                // We closed the connection (new password, room stopped) or the phone vanished.
                // Leave a moment for the closing handshake, then drop the socket.
                writer_done = true;
                let _ = tokio::time::timeout(Duration::from_secs(2), async {
                    while let Some(Ok(_)) = ws_stream.next().await {}
                })
                .await;
                break;
            }
        };
        match frame {
            Ok(Message::Text(text)) => {
                if text.len() > MAX_WS_MESSAGE_BYTES {
                    let _ = tx.try_send(OutboundWsMessage::Close {
                        code: 1009,
                        reason: "Message is too large".to_string(),
                    });
                    break;
                }
                if !budget.try_take() {
                    send_error(
                        &tx,
                        "too_fast",
                        "Слишком много сообщений, подождите немного",
                    );
                    continue;
                }
                handle_guest_message(&ctx, &guest_id, is_admin, &tx, &text);
            }
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
            Ok(Message::Close(_)) => break,
            Ok(Message::Binary(_)) => {
                let _ = tx.try_send(OutboundWsMessage::Close {
                    code: 1003,
                    reason: "Expected a text message".to_string(),
                });
                break;
            }
            Err(_) => {
                let _ = tx.try_send(OutboundWsMessage::Close {
                    code: 1009,
                    reason: "Message is too large".to_string(),
                });
                break;
            }
        }
    }

    // Remove the guest first: the coordinator holds a sender too, so waiting for the writer
    // before this would keep the guest on the list until the next keepalive.
    drop(tx);
    ctx.coordinator.remove_guest(&guest_id, now_unix_ms());
    if !writer_done
        && tokio::time::timeout(Duration::from_secs(5), &mut writer)
            .await
            .is_err()
    {
        writer.abort();
    }
    info!("Guest disconnected: name={name}, id={guest_id}");
    (ctx.on_state_changed)();
}

fn handle_guest_message(
    ctx: &RoomServerContext,
    guest_id: &str,
    is_admin: bool,
    tx: &mpsc::Sender<OutboundWsMessage>,
    raw: &str,
) {
    let Ok(msg) = serde_json::from_str::<ClientMessage>(raw) else {
        send_error(tx, "invalid_json", "Некорректное сообщение");
        return;
    };

    match msg.kind.as_deref() {
        Some("trigger") => {
            let Some(effect_id) = msg.effect_id.as_deref() else {
                send_error(tx, "unsupported_message", "Команда не поддерживается");
                return;
            };
            match ctx.coordinator.trigger(
                guest_id,
                effect_id,
                msg.text.as_deref(),
                msg.items.as_deref().unwrap_or_default(),
                now_unix_ms(),
            ) {
                Ok(accepted) => {
                    (ctx.on_trigger)(accepted);
                    (ctx.on_state_changed)();
                }
                Err(rejected) => {
                    let payload = serde_json::json!({
                        "type": "triggerRejected",
                        "effectId": rejected.effect_id,
                        "code": rejected.code,
                        "message": rejected.message,
                        "serverTime": now_unix_ms(),
                    });
                    if let Ok(text) = serde_json::to_string(&payload) {
                        let _ = tx.try_send(OutboundWsMessage::Text(Arc::from(text)));
                    }
                }
            }
        }
        Some("ping") => {
            let payload = serde_json::json!({
                "type": "pong",
                "clientTime": msg.client_time,
                "serverTime": now_unix_ms(),
            });
            if let Ok(text) = serde_json::to_string(&payload) {
                let _ = tx.try_send(OutboundWsMessage::Text(Arc::from(text)));
            }
        }
        Some("admin") if is_admin => match serde_json::from_str::<AdminCommand>(raw) {
            Ok(command) => (ctx.on_admin)(command),
            Err(_) => send_error(tx, "unsupported_message", "Команда не поддерживается"),
        },
        Some("admin") | Some("pause") | Some("hostControl") | Some("blockUser")
        | Some("setCooldown") => {
            send_error(
                tx,
                "admin_required",
                "Управлять комнатой может только хозяин",
            );
        }
        _ => {
            send_error(tx, "unsupported_message", "Команда не поддерживается");
        }
    }
}

fn send_error(tx: &mpsc::Sender<OutboundWsMessage>, code: &str, message: &str) {
    let payload = serde_json::json!({
        "type": "error",
        "code": code,
        "message": message,
    });
    if let Ok(text) = serde_json::to_string(&payload) {
        let _ = tx.try_send(OutboundWsMessage::Text(Arc::from(text)));
    }
}
