use chaos_link_core::directory::{
    build_admin_url, build_invitation_url, extract_tunnel_url, is_valid_directory_secret,
    retry_delay_for_failure, validate_directory_url, DirectoryClient, DirectoryError,
    DIRECTORY_RENEW_SECONDS,
};
use chaos_link_core::guard::ConnectionGuard;
use chaos_link_core::logging::RotatingLogWriter;
use chaos_link_core::models::{InvitationInfo, RoomError, RoomStatus, RoomStep};
use chaos_link_core::room::{now_unix_ms, RoomCoordinator};
use chaos_link_core::server::{
    start_room_server, AdminHandler, RoomServerContext, StateChangedHandler, TriggerHandler,
};
use chaos_link_core::storage::{write_atomic, StoragePaths};
use serde::Serialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;
use tokio::task::JoinHandle;

#[cfg(windows)]
use crate::platform::JobObject;

const TUNNEL_BACKOFF_SECS: [u64; 5] = [2, 4, 8, 15, 30];

#[derive(Debug, Clone)]
pub struct RoomLaunchConfig {
    pub local_room: String,
    pub directory_url: String,
    pub directory_secret: String,
    pub cloudflared_path: PathBuf,
    pub paths: StoragePaths,
}

#[derive(Debug, Clone)]
pub struct LiveRoomSnapshot {
    pub status: RoomStatus,
    pub invitation: InvitationInfo,
    /// Only the finished link for the host's phone leaves the app.
    pub admin_password: String,
    pub local_port: Option<u16>,
}

/// Non-secret runtime state written to `%LOCALAPPDATA%\ChaosLink-data\status.json` for
/// diagnostics and automated E2E verification. Never contains passwords or secrets.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeStatusFile {
    pid: u32,
    state: String,
    step: Option<String>,
    room_code: Option<String>,
    local_room: String,
    tunnel_url: Option<String>,
    local_port: Option<u16>,
    error_code: Option<String>,
    updated_at: i64,
}

pub struct RoomSupervisor {
    stop_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl RoomSupervisor {
    /// True once the room gave up on its own (missing file, outdated version and so on).
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    pub async fn stop(self) {
        let _ = self.stop_tx.send(true);
        let _ = self.task.await;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_room_supervisor(
    config: RoomLaunchConfig,
    coordinator: Arc<RoomCoordinator>,
    logger: Arc<RotatingLogWriter>,
    live_state: Arc<Mutex<LiveRoomSnapshot>>,
    on_trigger: TriggerHandler,
    on_admin: AdminHandler,
    on_state_changed: StateChangedHandler,
) -> RoomSupervisor {
    let (stop_tx, stop_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        run_room_loop(
            config,
            coordinator,
            logger,
            live_state,
            on_trigger,
            on_admin,
            on_state_changed,
            stop_rx,
        )
        .await;
    });
    RoomSupervisor { stop_tx, task }
}

fn update_live<F: FnOnce(&mut LiveRoomSnapshot)>(
    live_state: &Mutex<LiveRoomSnapshot>,
    paths: &StoragePaths,
    on_state_changed: &StateChangedHandler,
    mutate: F,
) {
    let snapshot = {
        let mut guard = match live_state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        mutate(&mut guard);
        guard.clone()
    };
    write_status_file(paths, &snapshot);
    on_state_changed();
}

fn write_status_file(paths: &StoragePaths, snap: &LiveRoomSnapshot) {
    let (state, step, error_code) = match &snap.status {
        RoomStatus::Stopped => ("stopped".to_string(), None, None),
        RoomStatus::Starting { step } => (
            "starting".to_string(),
            Some(format!("{step:?}").to_lowercase()),
            None,
        ),
        RoomStatus::Online { .. } => ("online".to_string(), None, None),
        RoomStatus::Reconnecting { step, .. } => (
            "reconnecting".to_string(),
            Some(format!("{step:?}").to_lowercase()),
            None,
        ),
        RoomStatus::Error { error } => ("error".to_string(), None, Some(error.code.clone())),
    };
    let payload = RuntimeStatusFile {
        pid: std::process::id(),
        state,
        step,
        room_code: snap.invitation.room_code.clone(),
        local_room: snap.invitation.local_room.clone(),
        tunnel_url: snap.invitation.tunnel_url.clone(),
        local_port: snap.local_port,
        error_code,
        updated_at: now_unix_ms(),
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&payload) {
        let _ = write_atomic(&paths.runtime_status_path(), &bytes);
    }
}

async fn wait_or_stop(dur: Duration, stop_rx: &mut watch::Receiver<bool>) -> bool {
    if *stop_rx.borrow() {
        return true;
    }
    tokio::select! {
        _ = tokio::time::sleep(dur) => false,
        res = stop_rx.changed() => res.is_err() || *stop_rx.borrow(),
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_room_loop(
    config: RoomLaunchConfig,
    coordinator: Arc<RoomCoordinator>,
    logger: Arc<RotatingLogWriter>,
    live_state: Arc<Mutex<LiveRoomSnapshot>>,
    on_trigger: TriggerHandler,
    on_admin: AdminHandler,
    on_state_changed: StateChangedHandler,
    mut stop_rx: watch::Receiver<bool>,
) {
    // 1. Validate directory configuration & cloudflared executable.
    if !config.cloudflared_path.is_file() {
        logger.log_line(
            "ERROR",
            "tunnel",
            &format!(
                "cloudflared.exe not found at {}",
                config.cloudflared_path.display()
            ),
        );
        update_live(&live_state, &config.paths, &on_state_changed, |s| {
            s.status = RoomStatus::Error {
                error: RoomError {
                    code: "cloudflared_missing".to_string(),
                    detail: Some(config.cloudflared_path.to_string_lossy().to_string()),
                },
            };
        });
        return;
    }

    let Some(directory_url) = validate_directory_url(&config.directory_url) else {
        update_live(&live_state, &config.paths, &on_state_changed, |s| {
            s.status = RoomStatus::Error {
                error: RoomError {
                    code: "invalid_directory_url".to_string(),
                    detail: Some(config.directory_url.clone()),
                },
            };
        });
        return;
    };

    if !is_valid_directory_secret(&config.directory_secret) {
        update_live(&live_state, &config.paths, &on_state_changed, |s| {
            s.status = RoomStatus::Error {
                error: RoomError {
                    code: "invalid_directory_secret".to_string(),
                    detail: None,
                },
            };
        });
        return;
    }

    let directory_client = match DirectoryClient::new(directory_url, &config.directory_secret) {
        Ok(client) => client,
        Err(err) => {
            update_live(&live_state, &config.paths, &on_state_changed, |s| {
                s.status = RoomStatus::Error {
                    error: RoomError {
                        code: "http_client_error".to_string(),
                        detail: Some(err.to_string()),
                    },
                };
            });
            return;
        }
    };

    // 2. Start local HTTP/WebSocket room server bound ONLY to 127.0.0.1.
    update_live(&live_state, &config.paths, &on_state_changed, |s| {
        s.status = RoomStatus::Starting {
            step: RoomStep::StartingServer,
        };
        s.invitation.tunnel_url = None;
        s.invitation.invitation_url = None;
        s.invitation.admin_url = None;
        s.invitation.room_code = None;
        s.local_port = None;
    });

    let requested_port: u16 = std::env::var("CHAOS_LINK_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let bind_addr: SocketAddr = ([127, 0, 0, 1], requested_port).into();
    let guard = Arc::new(ConnectionGuard::new(Some(&config.directory_url), false));
    let ctx = Arc::new(RoomServerContext {
        coordinator: Arc::clone(&coordinator),
        guard,
        directory_secret: Some(config.directory_secret.clone()),
        on_trigger,
        on_admin,
        on_state_changed: Arc::clone(&on_state_changed),
    });

    let (server_stop_tx, server_stop_rx) = watch::channel(false);
    let (local_addr, server_handle) = match start_room_server(bind_addr, ctx, server_stop_rx).await
    {
        Ok(res) => res,
        Err(err) => {
            logger.log_line(
                "ERROR",
                "server",
                &format!("Failed to bind local server: {err}"),
            );
            update_live(&live_state, &config.paths, &on_state_changed, |s| {
                s.status = RoomStatus::Error {
                    error: RoomError {
                        code: "server_bind_failed".to_string(),
                        detail: Some(err.to_string()),
                    },
                };
            });
            return;
        }
    };

    logger.log_line(
        "INFO",
        "server",
        &format!(
            "Local room server listening on 127.0.0.1:{}",
            local_addr.port()
        ),
    );
    update_live(&live_state, &config.paths, &on_state_changed, |s| {
        s.local_port = Some(local_addr.port());
    });

    // 3. Tunnel + website registration supervision loop.
    let mut ever_online = false;
    let mut tunnel_attempts: u32 = 0;
    let mut registered_code: Option<String> = None;

    while !*stop_rx.borrow() {
        tunnel_attempts = tunnel_attempts.saturating_add(1);
        update_live(&live_state, &config.paths, &on_state_changed, |s| {
            // Never reuse a previous tunnel URL.
            s.invitation.tunnel_url = None;
            s.status = if ever_online {
                RoomStatus::Reconnecting {
                    step: RoomStep::ReconnectingTunnel,
                    attempt: tunnel_attempts,
                    reason: None,
                }
            } else {
                RoomStatus::Starting {
                    step: RoomStep::StartingTunnel,
                }
            };
        });

        let spawned = match spawn_cloudflared(&config.cloudflared_path, local_addr.port()) {
            Ok(s) => s,
            Err(err) => {
                logger.log_line(
                    "ERROR",
                    "tunnel",
                    &format!("Failed to spawn cloudflared: {err}"),
                );
                update_live(&live_state, &config.paths, &on_state_changed, |s| {
                    s.status = RoomStatus::Error {
                        error: RoomError {
                            code: "tunnel_spawn_failed".to_string(),
                            detail: Some(err),
                        },
                    };
                });
                break;
            }
        };

        let mut child = spawned.child;
        #[cfg(windows)]
        let _job_guard = spawned.job;

        // Forward stdout/stderr lines and capture the newly assigned trycloudflare.com URL.
        let (url_tx, mut url_rx) = tokio::sync::mpsc::channel::<String>(4);
        if let Some(stdout) = child.stdout.take() {
            let log = Arc::clone(&logger);
            let tx = url_tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(url) = extract_tunnel_url(&line) {
                        // Never wait here: a full channel would stall cloudflared itself.
                        let _ = tx.try_send(url);
                    }
                    if !line.trim().is_empty() {
                        log.log_line("INFO", "cloudflared", &line);
                    }
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let log = Arc::clone(&logger);
            let tx = url_tx;
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(url) = extract_tunnel_url(&line) {
                        // Never wait here: a full channel would stall cloudflared itself.
                        let _ = tx.try_send(url);
                    }
                    if !line.trim().is_empty() {
                        log.log_line("INFO", "cloudflared", &line);
                    }
                }
            });
        }

        // Wait up to 45 seconds for cloudflared to emit a fresh tunnel URL.
        let tunnel_url = tokio::select! {
            maybe_url = url_rx.recv() => maybe_url,
            _ = tokio::time::sleep(Duration::from_secs(45)) => {
                logger.log_line("WARN", "tunnel", "Timed out waiting for cloudflared URL");
                None
            }
            _ = child.wait() => {
                logger.log_line("WARN", "tunnel", "cloudflared exited before emitting URL");
                None
            }
            _ = stop_rx.changed() => None,
        };

        if *stop_rx.borrow() {
            let _ = child.kill().await;
            break;
        }

        let Some(tunnel_url) = tunnel_url else {
            let _ = child.kill().await;
            let delay = Duration::from_secs(
                TUNNEL_BACKOFF_SECS[(tunnel_attempts as usize)
                    .saturating_sub(1)
                    .min(TUNNEL_BACKOFF_SECS.len() - 1)],
            );
            update_live(&live_state, &config.paths, &on_state_changed, |s| {
                s.status = RoomStatus::Reconnecting {
                    step: RoomStep::ReconnectingTunnel,
                    attempt: tunnel_attempts,
                    reason: Some("tunnel_url_timeout".to_string()),
                };
            });
            if wait_or_stop(delay, &mut stop_rx).await {
                break;
            }
            continue;
        };

        logger.log_line(
            "INFO",
            "tunnel",
            &format!("Cloudflare tunnel ready: {tunnel_url}"),
        );

        update_live(&live_state, &config.paths, &on_state_changed, |s| {
            s.invitation.tunnel_url = Some(tunnel_url.clone());
            s.status = if ever_online {
                RoomStatus::Reconnecting {
                    step: RoomStep::ReRegisteringRoom,
                    attempt: tunnel_attempts,
                    reason: None,
                }
            } else {
                RoomStatus::Starting {
                    step: RoomStep::RegisteringRoom,
                }
            };
        });

        // Register & renew loop while this cloudflared process stays alive.
        let mut announced_for_this_tunnel = false;
        let mut reg_failures: usize = 0;
        let mut next_action = tokio::time::Instant::now();
        let mut fatal_update_required = false;

        loop {
            if *stop_rx.borrow() {
                break;
            }

            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                exit_status = child.wait() => {
                    let msg = match exit_status {
                        Ok(st) => format!("cloudflared exited unexpectedly: {st}"),
                        Err(e) => format!("cloudflared wait failed: {e}"),
                    };
                    logger.log_line("WARN", "tunnel", &msg);
                    break;
                }
                _ = tokio::time::sleep_until(next_action) => {
                    let request = async {
                        match registered_code.as_deref() {
                            Some(code) if announced_for_this_tunnel => {
                                directory_client.renew(code).await
                            }
                            _ => directory_client.register(&tunnel_url, &config.local_room).await,
                        }
                    };
                    // When the host presses Stop, give the request a short chance to finish, so
                    // a room that has just been announced can still be withdrawn.
                    let mut stop_watch = stop_rx.clone();
                    let give_up = async move {
                        while !*stop_watch.borrow() {
                            if stop_watch.changed().await.is_err() {
                                break;
                            }
                        }
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    };
                    let action_result = tokio::select! {
                        result = request => result,
                        _ = give_up => break,
                    };

                    match action_result {
                        Ok(reg) => {
                            let renew_secs = reg.renew_after_seconds.clamp(15, 90);
                            registered_code = Some(reg.code.clone());
                            announced_for_this_tunnel = true;
                            ever_online = true;
                            reg_failures = 0;
                            tunnel_attempts = 0;
                            logger.log_line("INFO", "directory", &format!("Room active on website: {}", reg.code));

                            update_live(&live_state, &config.paths, &on_state_changed, |s| {
                                let pw = s.invitation.guest_password.clone();
                                s.invitation.room_code = Some(reg.code.clone());
                                s.invitation.invitation_url = Some(build_invitation_url(&reg.join_url, &pw));
                                s.invitation.admin_url = Some(build_admin_url(&reg.join_url, &s.admin_password));
                                s.invitation.tunnel_url = Some(tunnel_url.clone());
                                if !matches!(s.status, RoomStatus::Online { .. }) {
                                    s.status = RoomStatus::Online { started_at: now_unix_ms() };
                                }
                            });
                            next_action = tokio::time::Instant::now()
                                + Duration::from_secs(renew_secs.min(DIRECTORY_RENEW_SECONDS));
                        }
                        Err(DirectoryError::LeaseExpired) => {
                            logger.log_line("WARN", "directory", "Website lease expired; registering again immediately");
                            announced_for_this_tunnel = false;
                            next_action = tokio::time::Instant::now();
                        }
                        Err(DirectoryError::Server { code, .. }) if code == "update_required" => {
                            logger.log_line("ERROR", "directory", "Website reported update_required");
                            fatal_update_required = true;
                            update_live(&live_state, &config.paths, &on_state_changed, |s| {
                                s.status = RoomStatus::Error {
                                    error: RoomError {
                                        code: "update_required".to_string(),
                                        detail: None,
                                    },
                                };
                            });
                            break;
                        }
                        Err(err) => {
                            reg_failures = reg_failures.saturating_add(1);
                            let delay = retry_delay_for_failure(reg_failures);
                            logger.log_line(
                                "WARN",
                                "directory",
                                &format!("Directory registration/renewal failed (attempt {reg_failures}): {err}; retrying in {}s", delay.as_secs()),
                            );
                            if !announced_for_this_tunnel {
                                update_live(&live_state, &config.paths, &on_state_changed, |s| {
                                    s.status = RoomStatus::Reconnecting {
                                        step: RoomStep::ReRegisteringRoom,
                                        attempt: reg_failures as u32,
                                        reason: Some(err.to_string()),
                                    };
                                });
                            }
                            next_action = tokio::time::Instant::now() + delay;
                        }
                    }
                }
            }
        }

        if *stop_rx.borrow() {
            // Say goodbye while the tunnel still works, otherwise phones only see a lost
            // connection and keep trying to come back.
            coordinator.disconnect_all("Room stopped");
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let _ = child.kill().await;
        if fatal_update_required || *stop_rx.borrow() {
            break;
        }

        // Tunnel died while room should stay online -> back off before spawning a fresh tunnel.
        let delay = Duration::from_secs(
            TUNNEL_BACKOFF_SECS[(tunnel_attempts as usize)
                .saturating_sub(1)
                .min(TUNNEL_BACKOFF_SECS.len() - 1)],
        );
        update_live(&live_state, &config.paths, &on_state_changed, |s| {
            s.invitation.tunnel_url = None;
            s.status = RoomStatus::Reconnecting {
                step: RoomStep::ReconnectingTunnel,
                attempt: tunnel_attempts,
                reason: Some("tunnel_exited".to_string()),
            };
        });
        if wait_or_stop(delay, &mut stop_rx).await {
            break;
        }
    }

    // 4. Clean teardown: disconnect guests, withdraw from website, stop local server.
    coordinator.disconnect_all("Room stopped");
    if let Some(code) = registered_code.as_deref() {
        match directory_client.withdraw(code).await {
            Ok(outcome) => {
                logger.log_line(
                    "INFO",
                    "directory",
                    &format!("Room {code} withdrawn from website: {outcome:?}"),
                );
            }
            Err(err) => {
                logger.log_line(
                    "WARN",
                    "directory",
                    &format!("Failed to withdraw room {code}: {err}"),
                );
            }
        }
    }

    let _ = server_stop_tx.send(true);
    let _ = server_handle.await;

    update_live(&live_state, &config.paths, &on_state_changed, |s| {
        if !matches!(s.status, RoomStatus::Error { .. }) || *stop_rx.borrow() {
            s.status = RoomStatus::Stopped;
        }
        s.invitation.tunnel_url = None;
        s.invitation.invitation_url = None;
        s.invitation.admin_url = None;
        s.local_port = None;
    });
    logger.log_line("INFO", "room", "Room stopped cleanly");
}

struct SpawnedTunnel {
    child: tokio::process::Child,
    #[cfg(windows)]
    job: JobObject,
}

fn spawn_cloudflared(exe_path: &PathBuf, local_port: u16) -> Result<SpawnedTunnel, String> {
    #[cfg(windows)]
    let job = JobObject::new_kill_on_close()?;

    let mut cmd = Command::new(exe_path);
    cmd.args([
        "tunnel",
        "--no-autoupdate",
        "--url",
        &format!("http://127.0.0.1:{local_port}"),
    ])
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .stdin(Stdio::null());

    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", exe_path.display()))?;

    #[cfg(windows)]
    {
        if let Some(raw_handle) = child.raw_handle() {
            job.assign_process(raw_handle)?;
        } else {
            return Err("cloudflared exited immediately before Job Object assignment".to_string());
        }
    }

    Ok(SpawnedTunnel {
        child,
        #[cfg(windows)]
        job,
    })
}
