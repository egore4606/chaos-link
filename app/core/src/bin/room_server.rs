//! Standalone protocol test server for `chaos-link-core`.
//!
//! Runs the real Rust HTTP/WebSocket room server with a no-op `InputBackend` and
//! reads control commands from stdin (JSON lines) so automated protocol test suites
//! (e.g. `app/scripts/protocol-test.mjs`) can verify guest triggers, blocking, pausing,
//! cooldowns, disabling effects, live password changes and the host's phone.

use chaos_link_core::effects::{
    definition_for, EffectEngine, EffectTimings, InputBackend, KeyCode, Message, MouseButton,
    OverlayHandle,
};
use chaos_link_core::guard::ConnectionGuard;
use chaos_link_core::models::{AppSettings, EffectConfig, EffectId, GrenadeTimings, Language};
use chaos_link_core::room::{now_unix_ms, AdminCommand, RoomCoordinator};
use chaos_link_core::server::{start_room_server, RoomServerContext};
use serde::Deserialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;

struct NoopOverlay;
impl OverlayHandle for NoopOverlay {
    fn close(self: Box<Self>) {}
}

struct NoopBackend;
impl InputBackend for NoopBackend {
    fn key_down(&self, _key: KeyCode) -> Result<(), String> {
        Ok(())
    }
    fn key_up(&self, _key: KeyCode) -> Result<(), String> {
        Ok(())
    }
    fn mouse_move_relative(&self, _dx: i32, _dy: i32) -> Result<(), String> {
        Ok(())
    }
    fn mouse_down(&self, _button: MouseButton) -> Result<(), String> {
        Ok(())
    }
    fn mouse_up(&self, _button: MouseButton) -> Result<(), String> {
        Ok(())
    }
    fn apply_blocked_key_mask(&self, _mask: u128) -> Result<(), String> {
        Ok(())
    }
    fn set_all_input_blocked(&self, _blocked: bool) -> Result<(), String> {
        Ok(())
    }
    fn set_weapon_locked(&self, _locked: bool) -> Result<(), String> {
        Ok(())
    }
    fn repeat_key(&self, _key: KeyCode) -> Result<(), String> {
        Ok(())
    }
    fn set_lmb_release_blocked(&self, _blocked: bool) -> Result<(), String> {
        Ok(())
    }
    fn set_movement_swapped(&self, _keys: Option<[KeyCode; 4]>) -> Result<(), String> {
        Ok(())
    }
    fn set_space_watched(&self, _watched: bool) {}
    fn space_presses(&self) -> u32 {
        0
    }
    fn ensure_cs2_foreground(&self) -> Result<(), String> {
        Ok(())
    }
    fn show_flash_overlay(&self) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(NoopOverlay))
    }
    fn show_screamer_overlay(
        &self,
        _image_path: Option<PathBuf>,
        _sound_path: Option<PathBuf>,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(NoopOverlay))
    }
    fn show_ad_overlay(
        &self,
        _image_path: Option<PathBuf>,
        _sound_path: Option<PathBuf>,
        _remaining: u32,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(NoopOverlay))
    }
    fn show_roach_overlay(&self, _seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(NoopOverlay))
    }
    fn show_keyhole_overlay(&self) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(NoopOverlay))
    }
    fn show_message_overlay(&self, _message: &Message) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(NoopOverlay))
    }
    fn play_footsteps(&self, _seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(NoopOverlay))
    }
    fn release_all(&self) {}
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum ControlCommand {
    Pause {
        paused: bool,
    },
    BlockGuest {
        guest_id: String,
        seconds: i32,
    },
    SetEffect {
        effect_id: EffectId,
        enabled: bool,
        cooldown_seconds: u32,
        duration_seconds: u32,
    },
    ChangePassword {
        password: String,
    },
    Shutdown,
}

/// The app also saves the settings here; for the protocol tests the room alone is enough.
fn apply_admin(room: &RoomCoordinator, command: AdminCommand) {
    let now = now_unix_ms();
    match command {
        AdminCommand::Pause { paused } => room.set_paused(paused, "Хозяин", now),
        AdminCommand::Stop => room.set_paused(true, "Хозяин", now),
        AdminCommand::Block { user_id, seconds } => {
            let _ = room.block_guest(&user_id, seconds, "Хозяин", now);
        }
        AdminCommand::Unblock { block_id } => {
            room.unblock_entry(&block_id, "Хозяин", now);
        }
        AdminCommand::Effect { effect_id, patch } => {
            let def = definition_for(effect_id);
            let config = EffectConfig {
                enabled: patch.enabled.unwrap_or(true),
                cooldown_seconds: patch
                    .cooldown_seconds
                    .unwrap_or(def.default_cooldown_seconds),
                duration_seconds: patch
                    .duration_seconds
                    .unwrap_or(def.default_duration_seconds),
            };
            room.update_effect_config(effect_id, config, now);
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = std::env::var("CHAOS_TEST_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let room = std::env::var("CHAOS_TEST_ROOM").unwrap_or_else(|_| "K7M2".to_string());
    let password =
        std::env::var("CHAOS_TEST_PASSWORD").unwrap_or_else(|_| "friend-access".to_string());
    let directory_url = std::env::var("CHAOS_TEST_DIRECTORY_URL")
        .ok()
        .filter(|s| !s.is_empty());
    let directory_secret = std::env::var("CHAOS_TEST_DIRECTORY_SECRET")
        .ok()
        .filter(|s| !s.is_empty());

    let defaults =
        AppSettings::default_with(Language::En, room.clone(), String::new(), String::new());
    let coordinator = Arc::new(RoomCoordinator::with_lead_ms(
        room,
        password,
        defaults.effects,
        20,
    ));
    let guard = Arc::new(ConnectionGuard::new(directory_url.as_deref(), false));
    let engine = Arc::new(EffectEngine::with_timings(
        Arc::new(NoopBackend),
        EffectTimings {
            switch_ms: 5,
            click_ms: 5,
            menu_ms: 5,
            menu_limit_ms: 1,
            tap_hold_ms: 5,
            knife_hold_ms: 10,
            min_timed_ms: 20,
            grenade: GrenadeTimings {
                key_ms: 5,
                draw_ms: 10,
                look_ms: 20,
                crouch_ms: 5,
                aim_ms: 10,
                throw_ms: 5,
                stand_ms: 5,
                release_ms: 5,
            },
            key_repeat_ms: 5,
            ad_poll_ms: 5,
            watchdog_margin_ms: 500,
        },
    ));

    if let Ok(admin) = std::env::var("CHAOS_TEST_ADMIN") {
        coordinator.set_admin_password(admin, now_unix_ms());
    }
    let coord_for_admin = Arc::clone(&coordinator);
    let coord_for_trigger = Arc::clone(&coordinator);
    let engine_for_trigger = Arc::clone(&engine);
    let ctx = Arc::new(RoomServerContext {
        coordinator: Arc::clone(&coordinator),
        guard,
        directory_secret,
        on_trigger: Arc::new(move |accepted| {
            let coord = Arc::clone(&coord_for_trigger);
            let eng = Arc::clone(&engine_for_trigger);
            let epoch = eng.current_epoch();
            tokio::spawn(async move {
                let message = accepted.text.clone().map(|text| Message {
                    text,
                    author: accepted.actor.clone(),
                });
                let outcome = eng
                    .execute_with(
                        accepted.effect_id,
                        accepted.duration_ms.min(50),
                        accepted.seed,
                        &PathBuf::new(),
                        &PathBuf::new(),
                        epoch,
                        message.as_ref(),
                        &accepted.items,
                    )
                    .await;
                coord.record_effect_result(
                    &accepted.event_id,
                    accepted.effect_id,
                    outcome.status,
                    outcome.detail,
                    now_unix_ms(),
                );
            });
        }),
        on_admin: Arc::new(move |command| apply_admin(&coord_for_admin, command)),
        on_state_changed: Arc::new(|| {}),
    });

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let bind: SocketAddr = ([127, 0, 0, 1], port).into();
    let (local_addr, server_handle) = start_room_server(bind, ctx, shutdown_rx).await?;
    println!("READY {}", local_addr.port());
    let _ = std::io::Write::flush(&mut std::io::stdout());

    let stdin = BufReader::new(tokio::io::stdin());
    let mut lines = stdin.lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<ControlCommand>(trimmed) {
            Ok(cmd) => match cmd {
                ControlCommand::Pause { paused } => {
                    if paused {
                        engine.cancel_all();
                    }
                    coordinator.set_paused(paused, "Хозяин", now_unix_ms());
                    println!("OK pause");
                }
                ControlCommand::BlockGuest { guest_id, seconds } => {
                    let res = coordinator.block_guest(&guest_id, seconds, "Хозяин", now_unix_ms());
                    println!("OK block {res:?}");
                }
                ControlCommand::SetEffect {
                    effect_id,
                    enabled,
                    cooldown_seconds,
                    duration_seconds,
                } => {
                    coordinator.update_effect_config(
                        effect_id,
                        EffectConfig {
                            enabled,
                            cooldown_seconds,
                            duration_seconds,
                        },
                        now_unix_ms(),
                    );
                    println!("OK setEffect");
                }
                ControlCommand::ChangePassword { password } => {
                    coordinator.change_guest_password(password);
                    println!("OK changePassword");
                }
                ControlCommand::Shutdown => {
                    coordinator.disconnect_all("Room stopped");
                    let _ = shutdown_tx.send(true);
                    println!("OK shutdown");
                    let _ = std::io::Write::flush(&mut std::io::stdout());
                    break;
                }
            },
            Err(err) => {
                eprintln!("Invalid control command: {err}");
            }
        }
        let _ = std::io::Write::flush(&mut std::io::stdout());
    }

    let _ = shutdown_tx.send(true);
    let _ = server_handle.await;
    Ok(())
}
