use axum::extract::Path as AxumPath;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, patch, post};
use axum::{Json, Router};
use chaos_link_core::diagnostics::{export_diagnostics_zip, DiagnosticsSummary};
use chaos_link_core::directory::{
    build_invitation_url, directory_proof, extract_tunnel_url, is_valid_directory_secret,
    normalize_tunnel_url, retry_delay_for_failure, validate_directory_url, DirectoryClient,
    DirectoryError, WithdrawOutcome,
};
use chaos_link_core::effects::{
    all_effect_definitions, choose_purchases, choose_screamer_media, clean_message,
    count_screamer_media, mouse_jerk_delta, EffectEngine, EffectTimings, GameConfig, InputBackend,
    KeyCode, Message, MouseButton, OverlayHandle, MESSAGE_MAX_CHARS,
};
use chaos_link_core::guard::{ConnectionGuard, MessageBudget};
use chaos_link_core::hotkey::{parse_hotkey, HotkeyError, HotkeyKey};
use chaos_link_core::keys::Action;
use chaos_link_core::logging::{RotatingLogWriter, SecretRedactor};
use chaos_link_core::migration::{apply_legacy_migration, inspect_legacy_install};
use chaos_link_core::models::{
    AppSettings, BuySettings, EffectConfig, EffectId, ElevatedStatus, GrenadeTimings, HotkeyStatus,
    JournalEntry, Language, RoomStatus, ScreamerFoldersInfo, UpdateChannel,
};
use chaos_link_core::room::{
    now_unix_ms, OutboundWsMessage, RoomCoordinator, PERMANENT_BLOCK_UNTIL,
};
use chaos_link_core::server::{start_room_server, RoomServerContext};
use chaos_link_core::storage::{
    delete_user_data, generate_admin_password, generate_directory_secret, generate_guest_password,
    generate_room_code, load_or_initialize, load_secrets, save_settings, PlainSecretProtector,
    StoragePaths,
};
use chaos_link_core::updates::{
    choose_update, download_installer, fetch_installer, should_auto_check, DownloadError, Installer,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as TungMessage;
use url::Url;

// ---------------------------------------------------------------------------
// Fake InputBackend for deterministic unit testing of all effects
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum FakeAction {
    KeyDown(KeyCode),
    KeyUp(KeyCode),
    MouseMove(i32, i32),
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    KeyBlockMask(u128),
    AllBlocked(bool),
    RepeatKey(KeyCode),
    Swapped(bool),
    Show(&'static str),
    Remaining(u32),
    LmbReleaseBlocked(bool),
    WeaponLocked(bool),
    EnsureCs2,
    ShowFlash,
    CloseFlash,
    ShowScreamer(Option<PathBuf>, Option<PathBuf>),
    CloseScreamer,
    ReleaseAll,
}

#[derive(Default)]
struct FakeBackendState {
    actions: Vec<FakeAction>,
    held_keys: BTreeMap<KeyCode, i32>,
    held_mouse: BTreeMap<MouseButton, i32>,
    blocked_mask: u128,
    all_blocked: bool,
    lmb_release_blocked: bool,
    open_overlays: usize,
    swapped: bool,
    space_watched: bool,
    weapon_locked: bool,
    space_presses: u32,
    game: GameConfig,
    /// The buy menu, if a test needs one: open or not, and whether the game lets it open.
    menu: Option<bool>,
    menu_refuses: bool,
}

struct FakeInputBackend {
    state: Arc<Mutex<FakeBackendState>>,
    cs2_running: AtomicBool,
    release_all_calls: AtomicUsize,
}

impl FakeInputBackend {
    fn new(cs2_running: bool) -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeBackendState::default())),
            cs2_running: AtomicBool::new(cs2_running),
            release_all_calls: AtomicUsize::new(0),
        }
    }

    fn snapshot_clean(&self) -> (bool, u128, bool, bool, usize) {
        let s = self.state.lock().unwrap();
        let any_held_key = s.held_keys.values().any(|&v| v > 0);
        let any_held_mouse = s.held_mouse.values().any(|&v| v > 0);
        (
            !any_held_key && !any_held_mouse,
            s.blocked_mask,
            s.all_blocked,
            s.lmb_release_blocked || s.swapped || s.space_watched || s.weapon_locked,
            s.open_overlays,
        )
    }

    fn open(&self, name: &'static str) -> Box<dyn OverlayHandle> {
        let mut s = self.state.lock().unwrap();
        s.open_overlays += 1;
        s.actions.push(FakeAction::Show(name));
        Box::new(FakeOverlay {
            is_flash: false,
            state: Arc::clone(&self.state),
            closed: false,
        })
    }

    fn actions(&self) -> Vec<FakeAction> {
        self.state.lock().unwrap().actions.clone()
    }
}

struct FakeOverlay {
    is_flash: bool,
    state: Arc<Mutex<FakeBackendState>>,
    closed: bool,
}

impl FakeOverlay {
    fn do_close(&mut self) {
        if !self.closed {
            self.closed = true;
            let mut s = self.state.lock().unwrap();
            s.open_overlays = s.open_overlays.saturating_sub(1);
            s.actions.push(if self.is_flash {
                FakeAction::CloseFlash
            } else {
                FakeAction::CloseScreamer
            });
        }
    }
}

impl OverlayHandle for FakeOverlay {
    fn close(mut self: Box<Self>) {
        self.do_close();
    }

    fn set_remaining(&self, presses: u32) {
        let mut s = self.state.lock().unwrap();
        s.actions.push(FakeAction::Remaining(presses));
    }
}

impl Drop for FakeOverlay {
    fn drop(&mut self) {
        self.do_close();
    }
}

impl InputBackend for FakeInputBackend {
    fn key_down(&self, key: KeyCode) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        *s.held_keys.entry(key).or_insert(0) += 1;
        s.actions.push(FakeAction::KeyDown(key));
        if s.game.key(Action::BuyMenu) == Ok(key) {
            let refuses = s.menu_refuses;
            s.menu = s.menu.map(|open| !open && !refuses);
        }
        Ok(())
    }

    fn key_up(&self, key: KeyCode) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if let Some(v) = s.held_keys.get_mut(&key) {
            *v = (*v - 1).max(0);
        }
        s.actions.push(FakeAction::KeyUp(key));
        Ok(())
    }

    fn mouse_move_relative(&self, dx: i32, dy: i32) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.actions.push(FakeAction::MouseMove(dx, dy));
        Ok(())
    }

    fn mouse_down(&self, button: MouseButton) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        *s.held_mouse.entry(button).or_insert(0) += 1;
        s.actions.push(FakeAction::MouseDown(button));
        Ok(())
    }

    fn mouse_up(&self, button: MouseButton) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if let Some(v) = s.held_mouse.get_mut(&button) {
            *v = (*v - 1).max(0);
        }
        s.actions.push(FakeAction::MouseUp(button));
        Ok(())
    }

    fn apply_blocked_key_mask(&self, mask: u128) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.blocked_mask = mask;
        s.actions.push(FakeAction::KeyBlockMask(mask));
        Ok(())
    }

    fn set_all_input_blocked(&self, blocked: bool) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.all_blocked = blocked;
        s.actions.push(FakeAction::AllBlocked(blocked));
        Ok(())
    }

    fn set_weapon_locked(&self, locked: bool) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.weapon_locked = locked;
        s.actions.push(FakeAction::WeaponLocked(locked));
        Ok(())
    }

    fn repeat_key(&self, key: KeyCode) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.actions.push(FakeAction::RepeatKey(key));
        Ok(())
    }

    fn game_config(&self) -> GameConfig {
        self.state.lock().unwrap().game.clone()
    }

    fn menu_open(&self) -> Option<bool> {
        self.state.lock().unwrap().menu
    }

    fn set_movement_swapped(&self, keys: Option<[KeyCode; 4]>) -> Result<(), String> {
        let swapped = keys.is_some();
        let mut s = self.state.lock().unwrap();
        s.swapped = swapped;
        s.actions.push(FakeAction::Swapped(swapped));
        Ok(())
    }

    fn set_space_watched(&self, watched: bool) {
        self.state.lock().unwrap().space_watched = watched;
    }

    fn space_presses(&self) -> u32 {
        self.state.lock().unwrap().space_presses
    }

    fn show_ad_overlay(
        &self,
        _image: Option<PathBuf>,
        _sound: Option<PathBuf>,
        remaining: u32,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        let overlay = self.open("ad");
        let mut s = self.state.lock().unwrap();
        s.actions.push(FakeAction::Remaining(remaining));
        Ok(overlay)
    }

    fn show_roach_overlay(&self, _seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(self.open("roach"))
    }

    fn show_keyhole_overlay(&self) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(self.open("keyhole"))
    }

    fn show_message_overlay(&self, message: &Message) -> Result<Box<dyn OverlayHandle>, String> {
        assert!(!message.text.is_empty() && !message.author.is_empty());
        Ok(self.open("message"))
    }

    fn play_footsteps(&self, _seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(self.open("footsteps"))
    }

    fn set_lmb_release_blocked(&self, blocked: bool) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.lmb_release_blocked = blocked;
        s.actions.push(FakeAction::LmbReleaseBlocked(blocked));
        Ok(())
    }

    fn ensure_cs2_foreground(&self) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.actions.push(FakeAction::EnsureCs2);
        if self.cs2_running.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("Процесс cs2.exe не найден".to_string())
        }
    }

    fn show_flash_overlay(&self) -> Result<Box<dyn OverlayHandle>, String> {
        let mut s = self.state.lock().unwrap();
        s.open_overlays += 1;
        s.actions.push(FakeAction::ShowFlash);
        Ok(Box::new(FakeOverlay {
            is_flash: true,
            state: Arc::clone(&self.state),
            closed: false,
        }))
    }

    fn show_screamer_overlay(
        &self,
        image_path: Option<PathBuf>,
        sound_path: Option<PathBuf>,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        let mut s = self.state.lock().unwrap();
        s.open_overlays += 1;
        s.actions
            .push(FakeAction::ShowScreamer(image_path, sound_path));
        Ok(Box::new(FakeOverlay {
            is_flash: false,
            state: Arc::clone(&self.state),
            closed: false,
        }))
    }

    fn release_all(&self) {
        self.release_all_calls.fetch_add(1, Ordering::SeqCst);
        let mut s = self.state.lock().unwrap();
        s.held_keys.clear();
        s.held_mouse.clear();
        s.blocked_mask = 0;
        s.all_blocked = false;
        s.lmb_release_blocked = false;
        s.swapped = false;
        s.space_watched = false;
        s.actions.push(FakeAction::ReleaseAll);
    }
}

fn fast_timings() -> EffectTimings {
    EffectTimings {
        tap_hold_ms: 5,
        knife_hold_ms: 10,
        min_timed_ms: 30,
        grenade: GrenadeTimings {
            key_ms: 5,
            draw_ms: 15,
            look_ms: 20,
            crouch_ms: 10,
            aim_ms: 20,
            throw_ms: 10,
            stand_ms: 10,
            release_ms: 50,
        },
        key_repeat_ms: 10,
        switch_ms: 5,
        click_ms: 5,
        menu_ms: 5,
        menu_limit_ms: 40,
        ad_poll_ms: 2,
        watchdog_margin_ms: 500,
    }
}

#[test]
fn language_follows_the_locale_and_is_stored_by_its_code() {
    assert_eq!(Language::from_locale_hint("uk_UA.UTF-8"), Language::Uk);
    assert_eq!(Language::from_locale_hint("ru-RU"), Language::Ru);
    assert_eq!(Language::from_locale_hint("de-DE"), Language::En);
    assert_eq!(serde_json::to_string(&Language::Uk).unwrap(), "\"uk\"");
}

// ---------------------------------------------------------------------------
// 1. Room state, cooldowns, blocking, password change, journal, capacity
// ---------------------------------------------------------------------------

#[test]
fn room_cooldowns_pause_disabled_and_journal_limits() {
    let defaults = AppSettings::default_with(Language::Ru, "K7M2".into(), "".into(), "".into());
    let room = RoomCoordinator::new("K7M2".into(), "PASS1234".into(), defaults.effects);

    // Only controller role is accepted over network; admin and agent are rejected.
    assert!(room.can_connect("K7M2", "controller", "PASS1234"));
    assert!(room.can_connect("k7m2", "CONTROLLER", "PASS1234"));
    assert!(!room.can_connect("K7M2", "admin", "PASS1234"));
    assert!(!room.can_connect("K7M2", "agent", "PASS1234"));
    assert!(!room.can_connect("WRONG", "controller", "PASS1234"));
    assert!(!room.can_connect("K7M2", "controller", "wrong"));

    let (tx1, _rx1) = mpsc::channel(64);
    let (tx2, _rx2) = mpsc::channel(64);
    let g1 = room
        .add_guest("Егор".into(), Some("10.0.0.1".into()), tx1, 10_000)
        .unwrap();
    let g2 = room
        .add_guest("Макс".into(), Some("10.0.0.2".into()), tx2, 10_000)
        .unwrap();

    // Shared cooldown: g1 triggers reload, g2 is rejected immediately with cooldown.
    let accepted = room.trigger_by_guest(&g1, "reload", 10_000).unwrap();
    assert_eq!(accepted.effect_id, EffectId::Reload);
    let rejected = room.trigger_by_guest(&g2, "reload", 10_500).unwrap_err();
    assert_eq!(rejected.code, "cooldown");

    // After 30s cooldown expires, g2 can trigger reload.
    assert!(room.trigger_by_guest(&g2, "reload", 40_001).is_ok());

    // Pause blocks triggers.
    room.set_paused(true, "Хозяин", 41_000);
    assert_eq!(
        room.trigger_by_guest(&g1, "jump", 41_100).unwrap_err().code,
        "paused"
    );
    room.set_paused(false, "Хозяин", 42_000);
    assert!(room.trigger_by_guest(&g1, "jump", 42_100).is_ok());

    // Disabling an effect hides it from WS snapshot and rejects direct trigger.
    room.update_effect_config(
        EffectId::Screamer,
        EffectConfig {
            enabled: false,
            cooldown_seconds: 90,
            duration_seconds: 3,
        },
        43_000,
    );
    let ws = room.ws_snapshot(43_000);
    assert_eq!(ws.effects.len(), 22);
    assert!(!ws.effects.iter().any(|e| e.id == EffectId::Screamer));
    assert_eq!(
        room.trigger_by_guest(&g1, "screamer", 43_100)
            .unwrap_err()
            .code,
        "effect_disabled"
    );

    // Journal caps at 500 entries in memory and 24 in WS snapshot.
    for i in 0..550 {
        room.record_local_event(
            JournalEntry {
                event_id: format!("evt-{i}"),
                timestamp: 50_000 + i,
                actor: "Тест".into(),
                effect_id: "jump".into(),
                effect_label: "Прыжок".into(),
                status: "executed".into(),
                detail: "ok".into(),
            },
            50_000 + i,
        );
    }
    assert_eq!(room.journal_view().len(), 500);
    assert_eq!(room.ws_snapshot(60_000).events.len(), 24);
}

#[test]
fn room_blocking_follows_name_and_ipv6_slash_64_and_password_disconnects() {
    let defaults = AppSettings::default_with(Language::Ru, "K7M2".into(), "".into(), "".into());
    let room = RoomCoordinator::new("K7M2".into(), "PASS1234".into(), defaults.effects);

    let (tx1, mut rx1) = mpsc::channel(64);
    let addr1 =
        ConnectionGuard::client_address(IpAddr::V4(Ipv4Addr::LOCALHOST), Some("2001:db8:1:2::5"));
    assert_eq!(addr1.as_deref(), Some("2001:db8:1:2::/64"));

    let g1 = room.add_guest("Вредина".into(), addr1, tx1, 1_000).unwrap();
    // 30s block
    room.block_guest(&g1, 30, "Хозяин", 1_000).unwrap();
    assert_eq!(
        room.trigger_by_guest(&g1, "jump", 2_000).unwrap_err().code,
        "user_blocked"
    );
    // Expires after 30s
    assert!(room.trigger_by_guest(&g1, "jump", 32_000).is_ok());

    // Permanent block follows IPv6 /64 even when guest changes name
    room.block_guest(&g1, -1, "Хозяин", 33_000).unwrap();
    let guests = room.guests_view(33_000);
    assert!(guests[0].blocked_permanently);
    assert_eq!(guests[0].blocked_until, PERMANENT_BLOCK_UNTIL);

    room.remove_guest(&g1, 34_000);
    let addr2 =
        ConnectionGuard::client_address(IpAddr::V4(Ipv4Addr::LOCALHOST), Some("2001:db8:1:2::99"));
    let (tx2, mut rx2) = mpsc::channel(64);
    let g2 = room
        .add_guest("ДругойНик".into(), addr2, tx2, 35_000)
        .unwrap();
    assert_eq!(
        room.trigger_by_guest(&g2, "reload", 35_100)
            .unwrap_err()
            .code,
        "user_blocked"
    );

    // Unblock via block entry ID works and lifts block
    let blocks = room.active_blocks_view(35_200);
    assert_eq!(blocks.len(), 1);
    assert!(room.unblock_entry(&blocks[0].id, "Хозяин", 35_300));
    assert!(room.trigger_by_guest(&g2, "reload", 35_400).is_ok());

    // Drain earlier snapshots on rx2, then change password
    while rx2.try_recv().is_ok() {}
    while rx1.try_recv().is_ok() {}
    room.change_guest_password("NEWPASS9".into());
    assert!(!room.can_connect("K7M2", "controller", "PASS1234"));
    assert!(room.can_connect("K7M2", "controller", "NEWPASS9"));

    match rx2.try_recv().unwrap() {
        OutboundWsMessage::Close { code, reason } => {
            assert_eq!(code, 1008);
            assert_eq!(reason, "Password changed");
        }
        other => panic!("expected Close, got {other:?}"),
    }
}

#[test]
fn room_enforces_60_guest_capacity() {
    let defaults = AppSettings::default_with(Language::En, "K7M2".into(), "".into(), "".into());
    let room = RoomCoordinator::new("K7M2".into(), "PASS1234".into(), defaults.effects);
    let mut receivers = Vec::new();
    for i in 0..60 {
        let (tx, rx) = mpsc::channel(8);
        receivers.push(rx);
        assert!(room
            .add_guest(format!("Guest{i}"), None, tx, 1_000)
            .is_some());
    }
    let (tx61, _rx61) = mpsc::channel(8);
    assert!(room
        .add_guest("Guest61".into(), None, tx61, 1_000)
        .is_none());
}

// ---------------------------------------------------------------------------
// 2. ConnectionGuard & MessageBudget limits
// ---------------------------------------------------------------------------

#[test]
fn guard_origins_client_address_lockout_and_budget() {
    let guard = ConnectionGuard::new(Some("https://chaos.egore4606.eu"), false);

    // Origin checks
    assert!(guard.is_allowed_origin(None, Some("127.0.0.1:5075")));
    assert!(guard.is_allowed_origin(Some("http://127.0.0.1:5075"), Some("127.0.0.1:5075")));
    assert!(guard.is_allowed_origin(
        Some("https://chaos.egore4606.eu"),
        Some("abc.trycloudflare.com")
    ));
    assert!(!guard.is_allowed_origin(Some("https://evil.example"), Some("abc.trycloudflare.com")));
    assert!(!guard.is_allowed_origin(Some("javascript:alert(1)"), Some("127.0.0.1:5075")));

    // CF-Connecting-IP only honored from loopback
    let ext = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10));
    assert_eq!(
        ConnectionGuard::client_address(ext, Some("10.0.0.5")).as_deref(),
        Some("203.0.113.10")
    );
    let lo = IpAddr::V4(Ipv4Addr::LOCALHOST);
    assert_eq!(ConnectionGuard::client_address(lo, None), None);
    assert_eq!(
        ConnectionGuard::client_address(lo, Some("::ffff:198.51.100.7")).as_deref(),
        Some("198.51.100.7")
    );
    let lo6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
    assert_eq!(
        ConnectionGuard::client_address(lo6, Some("2001:db8:abcd:0012:dead:beef::1")).as_deref(),
        Some("2001:db8:abcd:12::/64")
    );

    // Lockout after 10 failures
    let t0 = Instant::now();
    for _ in 0..9 {
        guard.record_failure_at(Some("10.2.0.1"), t0);
        assert!(!guard.is_locked_out_at(Some("10.2.0.1"), t0));
    }
    guard.record_failure_at(Some("10.2.0.1"), t0);
    assert!(guard.is_locked_out_at(Some("10.2.0.1"), t0));
    assert!(!guard.is_locked_out_at(Some("10.2.0.2"), t0));
    assert!(!guard.is_locked_out_at(Some("10.2.0.1"), t0 + Duration::from_secs(61)));

    // Secret constant-time comparison
    assert!(ConnectionGuard::secret_equals("abc123", "abc123"));
    assert!(!ConnectionGuard::secret_equals("abc123", "abc124"));
    assert!(!ConnectionGuard::secret_equals("short", "longer-secret"));

    // Message budget: 30 burst, then throttled, refills 5/s
    let mut budget = MessageBudget::new_at(t0);
    for _ in 0..30 {
        assert!(budget.try_take_at(t0));
    }
    assert!(!budget.try_take_at(t0));
    assert!(budget.try_take_at(t0 + Duration::from_millis(250)));
}

// ---------------------------------------------------------------------------
// 3. Registration proof, tunnel parsing, and DirectoryClient lifecycle
// ---------------------------------------------------------------------------

#[tokio::test]
async fn directory_proof_tunnel_extraction_and_client_lifecycle() {
    let secret = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    assert!(is_valid_directory_secret(secret));
    assert!(!is_valid_directory_secret("short"));
    // Expected SHA-256 of "chaos-link-proof:0123...cdef" (same algorithm as Node registry.mjs)
    let proof = directory_proof(secret);
    assert_eq!(proof.len(), 64);
    assert!(proof.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));

    assert_eq!(
        extract_tunnel_url("INF |  https://brave-fox-123.trycloudflare.com  |").as_deref(),
        Some("https://brave-fox-123.trycloudflare.com")
    );
    assert_eq!(normalize_tunnel_url("https://evil.example.com"), None);
    assert_eq!(normalize_tunnel_url("http://abc.trycloudflare.com"), None);
    assert_eq!(
        build_invitation_url("https://chaos.egore4606.eu/join#room=ABCD1234", "MY+KEY"),
        "https://chaos.egore4606.eu/join#room=ABCD1234&key=MY%2BKEY"
    );
    assert!(validate_directory_url("https://chaos.egore4606.eu").is_some());
    assert!(validate_directory_url("http://127.0.0.1:4317").is_some());
    assert!(validate_directory_url("http://evil.example").is_none());
    assert_eq!(retry_delay_for_failure(1), Duration::from_secs(2));
    assert_eq!(retry_delay_for_failure(99), Duration::from_secs(60));

    // Mock directory HTTP server verifying register, renew, lease-expired, and withdraw
    let expired = Arc::new(AtomicBool::new(false));
    let expired_for_patch = Arc::clone(&expired);
    let expected_auth = format!("Bearer {secret}");
    let auth_post = expected_auth.clone();
    let auth_patch = expected_auth.clone();
    let auth_del = expected_auth;

    let app = Router::new()
        .route(
            "/api/rooms",
            post(
                move |headers: HeaderMap, Json(body): Json<serde_json::Value>| {
                    let expected = auth_post.clone();
                    async move {
                        assert_eq!(
                            headers.get("authorization").and_then(|v| v.to_str().ok()),
                            Some(expected.as_str())
                        );
                        assert!(headers.get("origin").is_none());
                        assert_eq!(body["localRoom"], "K7M2");
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "code": "ABCD2345",
                                "endpoint": "wss://brave-fox.trycloudflare.com/ws",
                                "localRoom": "K7M2",
                                "joinUrl": "https://chaos.egore4606.eu/join#room=ABCD2345",
                                "renewAfterSeconds": 45
                            })),
                        )
                    }
                },
            ),
        )
        .route(
            "/api/rooms/{code}",
            patch(
                move |headers: HeaderMap, AxumPath(code): AxumPath<String>| {
                    let expected = auth_patch.clone();
                    let exp = Arc::clone(&expired_for_patch);
                    async move {
                        assert_eq!(
                            headers.get("authorization").and_then(|v| v.to_str().ok()),
                            Some(expected.as_str())
                        );
                        if exp.load(Ordering::SeqCst) {
                            return (StatusCode::NOT_FOUND, Json(json!({ "error": "not_found" })));
                        }
                        (
                            StatusCode::OK,
                            Json(json!({
                                "code": code,
                                "endpoint": "wss://brave-fox.trycloudflare.com/ws",
                                "localRoom": "K7M2",
                                "joinUrl": "https://chaos.egore4606.eu/join#room=ABCD2345",
                                "renewAfterSeconds": 45
                            })),
                        )
                    }
                },
            ),
        )
        .route(
            "/api/rooms/{code}",
            delete(
                move |headers: HeaderMap, AxumPath(_code): AxumPath<String>| {
                    let expected = auth_del.clone();
                    async move {
                        assert_eq!(
                            headers.get("authorization").and_then(|v| v.to_str().ok()),
                            Some(expected.as_str())
                        );
                        StatusCode::NO_CONTENT
                    }
                },
            ),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client =
        DirectoryClient::new(Url::parse(&format!("http://{addr}")).unwrap(), secret).unwrap();
    let reg = client
        .register("https://brave-fox.trycloudflare.com", "K7M2")
        .await
        .unwrap();
    assert_eq!(reg.code, "ABCD2345");
    assert_eq!(reg.renew_after_seconds, 45);

    let renewed = client.renew("ABCD2345").await.unwrap();
    assert_eq!(renewed.code, "ABCD2345");

    expired.store(true, Ordering::SeqCst);
    assert!(matches!(
        client.renew("ABCD2345").await,
        Err(DirectoryError::LeaseExpired)
    ));

    assert_eq!(
        client.withdraw("ABCD2345").await.unwrap(),
        WithdrawOutcome::Withdrawn
    );
    srv.abort();
}

// ---------------------------------------------------------------------------
// 4. Storage, corrupt file quarantine, and legacy Inno migration
// ---------------------------------------------------------------------------

#[test]
fn storage_corrupt_recovery_and_delete_all() {
    let dir = TempDir::new().unwrap();
    let paths = StoragePaths::new(dir.path().join("config"), dir.path().join("data"));
    let protector = PlainSecretProtector;

    let loaded = load_or_initialize(&paths, &protector, Language::Ru).unwrap();
    assert!(loaded.corrupt_files.is_empty());
    assert_eq!(loaded.settings.language, Language::Ru);
    assert!(!loaded.settings.consent_accepted);
    assert_eq!(loaded.settings.effects.len(), 23);
    assert!(is_valid_directory_secret(&loaded.secrets.directory_secret));

    // Corrupt both files and reload -> both quarantined aside and replaced with defaults.
    fs::write(paths.settings_path(), "{ not valid json").unwrap();
    fs::write(paths.secrets_path(), "corrupt-bytes").unwrap();

    let recovered = load_or_initialize(&paths, &protector, Language::En).unwrap();
    assert_eq!(recovered.corrupt_files.len(), 2);
    for notice in &recovered.corrupt_files {
        assert!(PathBuf::from(&notice.backup_path).exists());
    }
    assert_eq!(recovered.settings.language, Language::En);
    assert_ne!(
        recovered.secrets.directory_secret,
        loaded.secrets.directory_secret
    );

    delete_user_data(&paths).unwrap();
    assert!(!paths.config_dir.exists());
    assert!(!paths.data_dir.exists());
}

#[test]
fn legacy_inno_migration_copies_verifies_and_never_deletes_sources() {
    let tmp = TempDir::new().unwrap();
    let legacy = tmp.path().join("OldChaosLink");
    fs::create_dir_all(legacy.join("app/server")).unwrap();
    fs::create_dir_all(legacy.join("runtime")).unwrap();
    fs::create_dir_all(legacy.join("screamer/images")).unwrap();
    fs::create_dir_all(legacy.join("screamer/sounds")).unwrap();

    let legacy_secret = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
    // Include UTF-8 BOM just like PowerShell 5.1 writes.
    let server_cfg = format!(
        "\u{feff}{{\"ChaosLink\":{{\"RoomCode\":\"OLD7\",\"ControllerToken\":\"OLDPASS9\",\"DirectorySecret\":\"{legacy_secret}\",\"DirectoryUrl\":\"https://chaos.egore4606.eu\",\"Cooldowns\":{{\"jump\":12,\"flash\":25}}}}}}"
    );
    fs::write(
        legacy.join("app/server/appsettings.Production.json"),
        server_cfg,
    )
    .unwrap();
    fs::write(
        legacy.join("runtime/access.json"),
        "\u{feff}{\"RoomCode\":\"OLD7\",\"ControllerToken\":\"OLDPASS9\"}",
    )
    .unwrap();
    fs::write(legacy.join(".chaos-link-install"), "managed").unwrap();
    fs::write(legacy.join("unins000.exe"), b"fake-uninstaller").unwrap();
    fs::write(legacy.join("screamer/images/README.md"), "ignore me").unwrap();
    fs::write(
        legacy.join("screamer/images/boo.png"),
        b"\x89PNGfake-image-bytes",
    )
    .unwrap();
    fs::write(legacy.join("screamer/sounds/README.md"), "ignore me").unwrap();
    fs::write(
        legacy.join("screamer/sounds/boo.ogg"),
        b"OggSfake-sound-bytes",
    )
    .unwrap();

    let inspection = inspect_legacy_install(&legacy, None).unwrap();
    assert_eq!(inspection.room_code.as_deref(), Some("OLD7"));
    assert_eq!(inspection.guest_password.as_deref(), Some("OLDPASS9"));
    assert_eq!(inspection.directory_secret.as_deref(), Some(legacy_secret));
    assert_eq!(inspection.screamer_images.len(), 1);
    assert_eq!(inspection.screamer_sounds.len(), 1);
    assert!(inspection.uninstaller_path.is_some());

    let paths = StoragePaths::new(tmp.path().join("new_cfg"), tmp.path().join("new_data"));
    let protector = PlainSecretProtector;
    let mut loaded = load_or_initialize(&paths, &protector, Language::Ru).unwrap();

    let summary = apply_legacy_migration(
        &inspection,
        &paths,
        &protector,
        &mut loaded.settings,
        &mut loaded.secrets,
    )
    .unwrap();

    assert_eq!(summary.copied_images, 1);
    assert_eq!(summary.copied_sounds, 1);
    assert!(summary.imported_secret);
    assert!(summary.imported_room_code);
    assert!(summary.imported_password);
    assert_eq!(summary.imported_cooldowns, 2);

    assert_eq!(loaded.settings.local_room, "OLD7");
    assert_eq!(loaded.secrets.directory_secret, legacy_secret);
    assert_eq!(loaded.secrets.guest_password, "OLDPASS9");
    assert_eq!(
        loaded.settings.effects[&EffectId::Jump].cooldown_seconds,
        12
    );
    assert_eq!(
        loaded.settings.effects[&EffectId::Flash].cooldown_seconds,
        25
    );
    assert!(loaded.settings.legacy_migration_done);

    // Copied screamer files exist and match byte-for-byte; README.md skipped; sources untouched!
    assert_eq!(
        fs::read(paths.default_screamer_images_dir().join("boo.png")).unwrap(),
        b"\x89PNGfake-image-bytes"
    );
    assert!(!paths
        .default_screamer_images_dir()
        .join("README.md")
        .exists());
    assert_eq!(
        fs::read(paths.default_screamer_sounds_dir().join("boo.ogg")).unwrap(),
        b"OggSfake-sound-bytes"
    );
    assert!(legacy.join("screamer/images/boo.png").exists());

    // Persisted secrets round-trip cleanly
    let persisted_secrets = load_secrets(&paths, &protector).unwrap();
    assert_eq!(persisted_secrets.directory_secret, legacy_secret);
    assert_eq!(persisted_secrets.guest_password, "OLDPASS9");
}

// ---------------------------------------------------------------------------
// 5. Effect scheduling, media picking, cancellation, refcounting, watchdog
// ---------------------------------------------------------------------------

#[tokio::test]
async fn all_effects_execute_and_release_cleanly() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = EffectEngine::with_timings(backend.clone(), fast_timings());

    let media_dir = TempDir::new().unwrap();
    let img_dir = media_dir.path().join("images");
    let snd_dir = media_dir.path().join("sounds");
    fs::create_dir_all(&img_dir).unwrap();
    fs::create_dir_all(&snd_dir).unwrap();
    fs::write(img_dir.join("spooky.webp"), b"RIFF").unwrap();
    fs::write(snd_dir.join("spooky.ogg"), b"OggS").unwrap();
    fs::write(snd_dir.join("other.mp3"), b"ID3").unwrap();

    assert_eq!(count_screamer_media(&img_dir, &snd_dir), (1, 2));
    // Stem matching picks spooky.ogg for spooky.webp
    let (picked_img, picked_snd) = choose_screamer_media(&img_dir, &snd_dir);
    assert_eq!(picked_img.unwrap().file_name().unwrap(), "spooky.webp");
    assert_eq!(picked_snd.unwrap().file_name().unwrap(), "spooky.ogg");

    assert_eq!(all_effect_definitions().len(), 23);
    let message = Message {
        text: "Привет".into(),
        author: "Егор".into(),
    };
    for effect_id in EffectId::ALL {
        let epoch = engine.current_epoch();
        let outcome = engine
            .execute_with(
                effect_id,
                40,
                12345,
                &img_dir,
                &snd_dir,
                epoch,
                Some(&message),
                &[11, 52],
            )
            .await;
        assert_eq!(
            outcome.status, "executed",
            "effect {effect_id:?} failed: {}",
            outcome.detail
        );
        assert!(outcome.detail.starts_with("Выполнено: "));
        assert_eq!(
            backend.snapshot_clean(),
            (true, 0, false, false, 0),
            "leftover hold/block/overlay after {effect_id:?}"
        );
    }

    // Verify deterministic mouse jerk matches Effects.ahk
    // 12345: 12345 % 2 = 1 (+), 12345 / 7 = 1763 (odd -> +), 12345 % 1000 = 345, 12345 % 900 = 645
    assert_eq!(mouse_jerk_delta(12345), (1745, 1745));
    // 12348: 12348 % 2 = 0 (-), 12348 / 7 = 1764 (even -> -), 12348 % 1000 = 348, 12348 % 900 = 648
    assert_eq!(mouse_jerk_delta(12348), (-1748, -1748));

    // Verify knife fails cleanly when cs2.exe is not running
    backend.cs2_running.store(false, Ordering::SeqCst);
    let epoch = engine.current_epoch();
    let knife_fail = engine
        .execute(EffectId::Knife, 0, 1, &img_dir, &snd_dir, epoch)
        .await;
    assert_eq!(knife_fail.status, "failed");
    assert!(knife_fail.detail.contains("cs2.exe"));
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
}

#[tokio::test]
async fn the_player_can_only_watch_the_grenade() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = Arc::new(EffectEngine::with_timings(
        backend.clone(),
        EffectTimings {
            grenade: GrenadeTimings {
                release_ms: 400,
                ..fast_timings().grenade
            },
            ..fast_timings()
        },
    ));
    let run = |engine: &Arc<EffectEngine>| {
        let engine = Arc::clone(engine);
        tokio::spawn(async move {
            let dir = TempDir::new().unwrap();
            let ep = engine.current_epoch();
            engine
                .execute(EffectId::GrenadeFeet, 0, 1, dir.path(), dir.path(), ep)
                .await
        })
    };
    let thrown = FakeAction::MouseUp(MouseButton::Right);
    let wait_for_throw = || async {
        while !backend.actions().contains(&thrown) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        Instant::now()
    };

    let task = run(&engine);
    let thrown_at = wait_for_throw().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (nothing_held, _, all_blocked, _, _) = backend.snapshot_clean();
    assert!(nothing_held && all_blocked);

    assert_eq!(task.await.unwrap().status, "executed");
    assert!(thrown_at.elapsed() >= Duration::from_millis(380));
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));

    // Blocked once before the first key, unblocked once after the last one.
    let actions = backend.actions();
    assert_eq!(actions.first(), Some(&FakeAction::AllBlocked(true)));
    assert_eq!(actions.last(), Some(&FakeAction::AllBlocked(false)));
    let changes = actions
        .iter()
        .filter(|a| matches!(a, FakeAction::AllBlocked(_)))
        .count();
    assert_eq!(changes, 2);

    // The emergency stop must not wait for the freeze.
    backend.state.lock().unwrap().actions.clear();
    let task = run(&engine);
    wait_for_throw().await;
    engine.cancel_all();
    assert_eq!(task.await.unwrap().status, "failed");
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
}

#[tokio::test]
async fn crouching_survives_the_players_own_ctrl() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = EffectEngine::with_timings(backend.clone(), fast_timings());
    let dir = TempDir::new().unwrap();
    let ep = engine.current_epoch();
    let outcome = engine
        .execute(EffectId::HoldCtrl, 100, 1, dir.path(), dir.path(), ep)
        .await;
    assert_eq!(outcome.status, "executed");
    let actions = backend.actions();
    let at = |wanted: FakeAction| actions.iter().position(|a| *a == wanted).unwrap();
    let block = at(FakeAction::KeyBlockMask(KeyCode::LCtrl.bit()));
    assert!(block < at(FakeAction::KeyDown(KeyCode::LCtrl)));
    let repeats = actions
        .iter()
        .filter(|a| **a == FakeAction::RepeatKey(KeyCode::LCtrl))
        .count();
    assert!(repeats >= 3, "Ctrl was repeated {repeats} times");
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
}

#[tokio::test]
async fn the_ad_goes_away_after_five_presses_of_space() {
    let backend = Arc::new(FakeInputBackend::new(true));
    // Presses from before the ad do not count.
    backend.state.lock().unwrap().space_presses = 40;
    let engine = Arc::new(EffectEngine::with_timings(backend.clone(), fast_timings()));
    let worker = Arc::clone(&engine);
    let started = Instant::now();
    let task = tokio::spawn(async move {
        let dir = TempDir::new().unwrap();
        let ep = worker.current_epoch();
        worker
            .execute(EffectId::FakeAd, 20_000, 1, dir.path(), dir.path(), ep)
            .await
    });
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(backend.snapshot_clean().4, 1);
        backend.state.lock().unwrap().space_presses += 1;
    }
    assert_eq!(task.await.unwrap().status, "executed");
    assert!(started.elapsed() < Duration::from_secs(5));
    let shown: Vec<u32> = backend
        .actions()
        .into_iter()
        .filter_map(|a| match a {
            FakeAction::Remaining(left) => Some(left),
            _ => None,
        })
        .collect();
    assert_eq!(shown, [5, 4, 3, 2, 1]);
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
}

#[tokio::test]
async fn two_mirrored_legs_effects_end_together() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = EffectEngine::with_timings(backend.clone(), fast_timings());
    let dir = TempDir::new().unwrap();
    let ep = engine.current_epoch();
    let run = |ms| engine.execute(EffectId::SwapWasd, ms, 1, dir.path(), dir.path(), ep);
    tokio::join!(run(40), run(120), async {
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert!(backend.state.lock().unwrap().swapped);
    });
    assert!(!backend.state.lock().unwrap().swapped);
}

#[test]
fn messages_are_cleaned_before_they_reach_the_screen() {
    assert_eq!(
        clean_message("  Привет,\n\t Макс! ").as_deref(),
        Some("Привет, Макс!")
    );
    assert_eq!(
        clean_message("a\u{202E}b\u{0}c\u{200B}").as_deref(),
        Some("abc")
    );
    assert_eq!(clean_message(" \n\u{200B} "), None);
    let long = "ы".repeat(500);
    assert_eq!(
        clean_message(&long).unwrap().chars().count(),
        MESSAGE_MAX_CHARS
    );
}

#[test]
fn the_host_controls_the_room_from_a_phone() {
    let defaults = AppSettings::default_with(Language::Ru, "K7M2".into(), "".into(), "".into());
    let room = RoomCoordinator::new("K7M2".into(), "PASS1234".into(), defaults.effects);
    let secret = generate_admin_password();

    // Without a password of its own the role does not exist, not even with an empty one.
    assert!(!room.can_connect("K7M2", "admin", ""));
    room.set_admin_password(secret.clone(), 1_000);
    assert!(room.can_connect("K7M2", "admin", &secret));
    assert!(!room.can_connect("K7M2", "admin", "PASS1234"));
    assert!(!room.can_connect("K7M2", "controller", &secret));

    let (tx_host, mut rx_host) = mpsc::channel(64);
    let (tx_guest, mut rx_guest) = mpsc::channel(64);
    let host = room
        .add_connection("Хозяин".into(), None, tx_host, true, 1_000)
        .unwrap();
    let guest = room
        .add_guest("Макс".into(), Some("10.0.0.2".into()), tx_guest, 1_000)
        .unwrap();
    room.set_host_info(Some("https://chaos.example/join#x".into()), None, 1_100);

    let last = |rx: &mut mpsc::Receiver<OutboundWsMessage>| {
        let mut last = None;
        while let Ok(message) = rx.try_recv() {
            if let OutboundWsMessage::Text(text) = message {
                last = Some(serde_json::from_str::<serde_json::Value>(&text).unwrap());
            }
        }
        last.unwrap()
    };
    let for_host = last(&mut rx_host);
    assert_eq!(for_host["admin"]["effects"].as_array().unwrap().len(), 23);
    assert_eq!(
        for_host["admin"]["invitationUrl"],
        "https://chaos.example/join#x"
    );
    let for_guest = last(&mut rx_guest);
    assert!(for_guest.get("admin").is_none());
    assert!(!for_guest.to_string().contains("join#x"));

    // The host cannot lock themselves out.
    assert!(room.block_guest(&host, 60, "Хозяин", 2_000).is_err());
    assert!(room.block_guest(&guest, 60, "Хозяин", 2_000).is_ok());

    // A new password for guests leaves the host's phone connected, a new link does not.
    room.change_guest_password("OTHER999".into());
    assert_eq!(room.controller_count(), 1);
    room.set_admin_password(generate_admin_password(), 3_000);
    assert_eq!(room.controller_count(), 0);
}

#[test]
fn a_message_needs_text_and_shows_up_in_the_journal() {
    let defaults = AppSettings::default_with(Language::Ru, "K7M2".into(), "".into(), "".into());
    let room = RoomCoordinator::new("K7M2".into(), "PASS1234".into(), defaults.effects);
    let (tx, _rx) = mpsc::channel(64);
    let guest = room.add_guest("Макс".into(), None, tx, 1_000).unwrap();
    for empty in [None, Some("  \n")] {
        let refused = room
            .trigger_with_text(&guest, "message", empty, 1_000)
            .unwrap_err();
        assert_eq!(refused.code, "text_required");
    }
    // The refusal must not have started the cooldown.
    let accepted = room
        .trigger_with_text(&guest, "message", Some(" Обернись \n"), 1_000)
        .unwrap();
    assert_eq!(accepted.text.as_deref(), Some("Обернись"));
    assert!(room
        .journal_view()
        .iter()
        .any(|entry| entry.effect_label == "Послание: Обернись"));
    // Text for another button is ignored.
    let jump = room
        .trigger_with_text(&guest, "jump", Some("x"), 1_000)
        .unwrap();
    assert_eq!(jump.text, None);
}

#[tokio::test]
async fn cancel_all_immediately_aborts_and_releases_holds_blocks_and_overlays() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = Arc::new(EffectEngine::with_timings(
        backend.clone(),
        EffectTimings {
            min_timed_ms: 5_000,
            watchdog_margin_ms: 5_000,
            ..fast_timings()
        },
    ));
    let empty = TempDir::new().unwrap();

    let e1 = Arc::clone(&engine);
    let p1 = empty.path().to_path_buf();
    let h_ctrl = tokio::spawn(async move {
        let ep = e1.current_epoch();
        e1.execute(EffectId::HoldCtrl, 5_000, 1, &p1, &p1, ep).await
    });

    let e2 = Arc::clone(&engine);
    let p2 = empty.path().to_path_buf();
    let h_wasd = tokio::spawn(async move {
        let ep = e2.current_epoch();
        e2.execute(EffectId::BlockWasd, 5_000, 1, &p2, &p2, ep)
            .await
    });

    let e3 = Arc::clone(&engine);
    let p3 = empty.path().to_path_buf();
    let h_flash = tokio::spawn(async move {
        let ep = e3.current_epoch();
        e3.execute(EffectId::Flash, 5_000, 1, &p3, &p3, ep).await
    });

    tokio::time::sleep(Duration::from_millis(40)).await;
    // All 3 should currently be active
    let (clean, mask, _, _, overlays) = backend.snapshot_clean();
    assert!(!clean);
    assert_ne!(mask, 0);
    assert_eq!(overlays, 1);

    let start_cancel = Instant::now();
    engine.cancel_all();

    let r1 = h_ctrl.await.unwrap();
    let r2 = h_wasd.await.unwrap();
    let r3 = h_flash.await.unwrap();
    assert!(start_cancel.elapsed() < Duration::from_millis(500));
    assert_eq!(r1.status, "failed");
    assert_eq!(r2.status, "failed");
    assert_eq!(r3.status, "failed");
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
    assert!(backend.actions().contains(&FakeAction::ReleaseAll));
}

#[tokio::test]
async fn watchdog_triggers_release_if_effect_exceeds_limit() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = EffectEngine::with_timings(
        backend.clone(),
        EffectTimings {
            min_timed_ms: 100,
            watchdog_margin_ms: 0, // force watchdog race at exact duration
            ..fast_timings()
        },
    );
    let empty = TempDir::new().unwrap();
    let ep = engine.current_epoch();
    let _ = engine
        .execute(EffectId::BlockLmb, 100, 1, empty.path(), empty.path(), ep)
        .await;
    // Regardless of whether sleep or watchdog fired first, everything must be released cleanly.
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
}

// ---------------------------------------------------------------------------
// 6. Logging redaction, rotation, diagnostics zip, updates, hotkeys
// ---------------------------------------------------------------------------

#[test]
fn logging_redacts_secrets_rotates_and_diagnostics_zip_is_clean() {
    let dir = TempDir::new().unwrap();
    let logs_dir = dir.path().join("logs");
    let redactor = Arc::new(SecretRedactor::new());
    let dir_secret = generate_directory_secret();
    let guest_pw = generate_guest_password();
    redactor.set_secrets(vec![dir_secret.clone(), guest_pw.clone()]);

    let logger = RotatingLogWriter::with_limits(logs_dir.clone(), 1024, 3, Arc::clone(&redactor));
    logger.log_line(
        "INFO",
        "test",
        &format!(
            "link https://chaos.egore4606.eu/join#room=ABCD1234&key={guest_pw} Bearer {dir_secret} {{\"token\":\"secret123\"}}"
        ),
    );
    for i in 0..40 {
        logger.log_line(
            "INFO",
            "test",
            &format!("padding log line number {i:04} — abcdefghijklmnopqrstuvwxyz"),
        );
    }

    // Rotation happened and kept <= 3 files
    let log_files: Vec<_> = fs::read_dir(&logs_dir).unwrap().flatten().collect();
    assert!(log_files.len() >= 2 && log_files.len() <= 3);

    // Export diagnostics ZIP and inspect every file inside
    let zip_path = dir.path().join("diag.zip");
    let settings =
        AppSettings::default_with(Language::Ru, generate_room_code(), "".into(), "".into());
    let summary = DiagnosticsSummary::new(
        RoomStatus::Stopped,
        false,
        0,
        ElevatedStatus::default(),
        HotkeyStatus::default(),
        ScreamerFoldersInfo::default(),
    );
    export_diagnostics_zip(&zip_path, &logs_dir, &settings, &summary, &redactor).unwrap();

    let mut archive = zip::ZipArchive::new(fs::File::open(&zip_path).unwrap()).unwrap();
    let mut found_diag = false;
    let mut found_settings = false;
    let mut found_log = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut content = String::new();
        entry.read_to_string(&mut content).unwrap();
        assert!(
            !content.contains(&dir_secret),
            "directory secret leaked in {name}"
        );
        assert!(
            !content.contains(&guest_pw),
            "guest password leaked in {name}"
        );
        assert!(!content.contains("secret123"), "token leaked in {name}");
        if name == "diagnostics.json" {
            found_diag = true;
        } else if name == "settings-sanitized.json" {
            found_settings = true;
        } else if name.starts_with("logs/") {
            found_log = true;
        }
    }
    assert!(found_diag && found_settings && found_log);
}

#[test]
fn settings_of_a_newer_test_build_survive_going_back() {
    let mut newer = serde_json::to_value(AppSettings::default()).unwrap();
    newer["effects"]["from_the_future"] =
        json!({ "enabled": true, "cooldownSeconds": 5, "durationSeconds": 5 });
    newer["effects"]["jump"]["cooldownSeconds"] = json!(77);
    newer["unknownSetting"] = json!(1);
    let read: AppSettings = serde_json::from_value(newer).unwrap();
    assert_eq!(read.effects, {
        let mut expected = AppSettings::default().effects;
        expected.get_mut(&EffectId::Jump).unwrap().cooldown_seconds = 77;
        expected
    });
    let old: AppSettings = serde_json::from_value(json!({ "schemaVersion": 1 })).unwrap();
    assert_eq!(old.update_channel, UpdateChannel::default());
}

#[test]
fn update_checker_and_hotkey_parser() {
    assert!(should_auto_check(true, UpdateChannel::Stable, None, 1_000));
    assert!(!should_auto_check(
        false,
        UpdateChannel::Stable,
        None,
        1_000
    ));
    assert!(!should_auto_check(
        true,
        UpdateChannel::Stable,
        Some(1_000),
        1_000 + 3_600_000
    ));
    assert!(should_auto_check(
        true,
        UpdateChannel::Stable,
        Some(1_000),
        1_000 + 86_400_000
    ));

    let newer = json!({
        "tag_name": "v1.2.0",
        "html_url": "https://github.com/egore4606/chaos-link/releases/tag/v1.2.0",
        "published_at": "2026-12-24T00:00:00Z",
        "draft": false,
        "prerelease": false
    });
    let info = choose_update(&newer.to_string(), "1.0.0", UpdateChannel::Stable)
        .unwrap()
        .unwrap()
        .info;
    assert_eq!(info.version, "1.2.0");
    assert!(!info.can_install);

    let same = json!({
        "tag_name": "v1.0.0",
        "html_url": "https://github.com/egore4606/chaos-link/releases/tag/v1.0.0"
    });
    assert!(
        choose_update(&same.to_string(), "1.0.0", UpdateChannel::Stable)
            .unwrap()
            .is_none()
    );

    let bad_host = json!({
        "tag_name": "v2.0.0",
        "html_url": "https://evil.example/download.exe"
    });
    assert!(choose_update(&bad_host.to_string(), "1.0.0", UpdateChannel::Stable).is_err());

    // Test builds are offered only to those who asked for them.
    assert!(should_auto_check(
        true,
        UpdateChannel::Beta,
        Some(1_000),
        1_000 + 3_600_000
    ));
    let release = |tag: &str, prerelease: bool| {
        json!({
            "tag_name": tag,
            "html_url": format!("https://github.com/egore4606/chaos-link/releases/tag/{tag}"),
            "prerelease": prerelease
        })
    };
    let list = json!([
        release("v1.1.0-beta.2", true),
        release("v1.1.0-beta.10", true),
        release("nightly", true),
        release("v1.0.2", false),
        { "tag_name": "v9.0.0", "html_url": "https://github.com/egore4606/chaos-link/x", "draft": true }
    ])
    .to_string();
    let offer = |body: &str, current: &str, channel| {
        choose_update(body, current, channel)
            .unwrap()
            .map(|offer| offer.info)
    };
    let beta = offer(&list, "1.0.2", UpdateChannel::Beta).unwrap();
    assert_eq!(beta.version, "1.1.0-beta.10");
    assert!(beta.beta && !beta.back_to_stable);
    assert!(offer(&list, "1.1.0-beta.10", UpdateChannel::Beta).is_none());
    let stable = release("v1.0.2", false).to_string();
    let back = offer(&stable, "1.1.0-beta.2", UpdateChannel::Stable).unwrap();
    assert!(back.back_to_stable && !back.beta && back.version == "1.0.2");
    let finished = release("v1.1.0", false).to_string();
    let done = offer(&finished, "1.1.0-beta.10", UpdateChannel::Stable).unwrap();
    assert!(!done.back_to_stable && done.version == "1.1.0");
    assert!(offer(
        &release("v2.0.0-beta.1", true).to_string(),
        "1.0.2",
        UpdateChannel::Stable
    )
    .is_none());

    let spec = parse_hotkey("ctrl + shift + f12").unwrap();
    assert!(spec.ctrl && spec.shift && !spec.alt && !spec.win);
    assert_eq!(spec.key, HotkeyKey::F12);
    assert_eq!(spec.canonical_string(), "Ctrl+Shift+F12");
    assert_eq!(
        parse_hotkey("F12").unwrap_err(),
        HotkeyError::MissingModifier
    );
    assert_eq!(parse_hotkey("").unwrap_err(), HotkeyError::Empty);
}

#[test]
fn grenade_timings_are_kept_within_limits_and_missing_ones_get_defaults() {
    let defaults = GrenadeTimings::default();
    assert_eq!(defaults, defaults.sanitized());
    assert_eq!(defaults.total_ms(), 6_280);

    // What the app sends to go back to the defaults, and a file from an older version.
    assert_eq!(
        serde_json::from_str::<GrenadeTimings>("{}").unwrap(),
        defaults
    );
    let mut settings: AppSettings = serde_json::from_value(
        json!({ "grenadeTimings": { "drawMs": 90_000, "keyMs": 0, "aimMs": 0 } }),
    )
    .unwrap();
    settings.sanitize();
    let timings = settings.grenade_timings;
    assert_eq!(
        (timings.draw_ms, timings.key_ms, timings.aim_ms),
        (5_000, 20, 0)
    );
    assert_eq!(timings.throw_ms, defaults.throw_ms);
    // Friends see for how long the grenade runs.
    assert_eq!(settings.effects[&EffectId::GrenadeFeet].duration_seconds, 7);
}

#[tokio::test]
async fn new_grenade_timings_count_from_the_next_grenade_on() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = EffectEngine::with_timings(backend.clone(), fast_timings());
    let dir = TempDir::new().unwrap();
    let mut took = Vec::new();
    for draw_ms in [15, 400] {
        engine.set_grenade_timings(GrenadeTimings {
            draw_ms,
            ..fast_timings().grenade
        });
        let started = Instant::now();
        let epoch = engine.current_epoch();
        let outcome = engine
            .execute(EffectId::GrenadeFeet, 0, 1, dir.path(), dir.path(), epoch)
            .await;
        assert_eq!(outcome.status, "executed");
        took.push(started.elapsed());
    }
    assert!(took[1] >= Duration::from_millis(400) && took[1] > took[0]);
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
}

#[test]
fn only_our_own_checked_installer_can_be_installed() {
    let ours = "https://github.com/egore4606/chaos-link/releases/download/v1.2.0/";
    let digest = format!("sha256:{}", "Ab".repeat(32));
    let installer = |name: &str, url: String, size: u64, digest: Option<&str>| {
        let release = json!({
            "tag_name": "v1.2.0",
            "html_url": "https://github.com/egore4606/chaos-link/releases/tag/v1.2.0",
            "assets": [
                { "name": "SHA256SUMS.txt", "browser_download_url": format!("{ours}SHA256SUMS.txt"), "size": 90 },
                { "name": name, "browser_download_url": url, "size": size, "digest": digest }
            ]
        });
        let offer = choose_update(&release.to_string(), "1.0.0", UpdateChannel::Stable)
            .unwrap()
            .unwrap();
        assert_eq!(offer.info.can_install, offer.installer.is_some());
        offer.installer
    };
    let name = "ChaosLink-Setup.exe";
    let good = installer(name, format!("{ours}{name}"), 20_000_000, Some(&digest)).unwrap();
    assert_eq!((good.size, good.sha256), (20_000_000, "ab".repeat(32)));

    let foreign = format!("https://evil.example/{name}");
    assert!(installer(name, foreign, 20_000_000, Some(&digest)).is_none());
    assert!(installer("Other.exe", format!("{ours}Other.exe"), 1, Some(&digest)).is_none());
    assert!(installer(name, format!("{ours}{name}"), 20_000_000, None).is_none());
    assert!(installer(name, format!("{ours}{name}"), 20_000_000, Some("sha256:12")).is_none());
    assert!(installer(name, format!("{ours}{name}"), 0, Some(&digest)).is_none());
    assert!(installer(name, format!("{ours}{name}"), u64::MAX, Some(&digest)).is_none());
}

#[tokio::test]
async fn installer_is_kept_only_when_size_and_checksum_are_right() {
    use sha2::{Digest, Sha256};

    let content: Vec<u8> = (0..300_000_u32).map(|i| (i % 251) as u8).collect();
    let sha256: String = Sha256::digest(&content)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let served = content.clone();
    let app = axum::Router::new().route(
        "/setup.exe",
        axum::routing::get(move || std::future::ready(served.clone())),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("updates");
    let client = reqwest::Client::new();
    let good = Installer {
        url: format!("http://{address}/setup.exe"),
        size: content.len() as u64,
        sha256,
    };
    let files = || std::fs::read_dir(&dir).unwrap().count();

    let mut percents = Vec::new();
    let path = fetch_installer(&client, &good, &dir, |p| percents.push(p))
        .await
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), content);
    assert_eq!(files(), 1);
    assert_eq!(percents.last(), Some(&100));
    assert!(percents.windows(2).all(|pair| pair[0] < pair[1]));

    let wrong = |size: u64, sha256: &str, page: &str| Installer {
        url: format!("http://{address}/{page}"),
        size,
        sha256: sha256.to_string(),
    };
    for (installer, damaged) in [
        (wrong(good.size, &"0".repeat(64), "setup.exe"), true),
        (wrong(good.size - 1, &good.sha256, "setup.exe"), true),
        (wrong(good.size + 1, &good.sha256, "setup.exe"), false),
        (wrong(good.size, &good.sha256, "missing.exe"), false),
    ] {
        let error = fetch_installer(&client, &installer, &dir, |_| {})
            .await
            .unwrap_err();
        assert_eq!(
            matches!(error, DownloadError::Damaged(_)),
            damaged,
            "{error}"
        );
        assert!(
            !path.exists(),
            "a bad download must never look like an installer"
        );
    }
    // The real entry point does not even ask a foreign address.
    assert!(matches!(
        download_installer(&good, &dir, |_| {}).await,
        Err(DownloadError::Damaged(_))
    ));
}

// ---------------------------------------------------------------------------
// 7. Live Rust HTTP + WebSocket Server End-to-End Integration Test
// ---------------------------------------------------------------------------

#[tokio::test]
async fn live_ws_server_endpoints_security_and_protocol() {
    let secret = generate_directory_secret();
    let defaults = AppSettings::default_with(Language::Ru, "K7M2".into(), "".into(), "".into());
    let coordinator = Arc::new(RoomCoordinator::with_lead_ms(
        "K7M2".into(),
        "friend-access".into(),
        defaults.effects,
        10,
    ));
    let guard = Arc::new(ConnectionGuard::new(Some("https://chaos.example"), false));
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = Arc::new(EffectEngine::with_timings(backend, fast_timings()));

    let coord_trig = Arc::clone(&coordinator);
    let eng_trig = Arc::clone(&engine);
    let ctx = Arc::new(RoomServerContext {
        coordinator: Arc::clone(&coordinator),
        guard,
        directory_secret: Some(secret.clone()),
        on_trigger: Arc::new(move |accepted| {
            let c = Arc::clone(&coord_trig);
            let e = Arc::clone(&eng_trig);
            let ep = e.current_epoch();
            tokio::spawn(async move {
                let res = e
                    .execute(
                        accepted.effect_id,
                        accepted.duration_ms.min(30),
                        accepted.seed,
                        &PathBuf::new(),
                        &PathBuf::new(),
                        ep,
                    )
                    .await;
                c.record_effect_result(
                    &accepted.event_id,
                    accepted.effect_id,
                    res.status,
                    res.detail,
                    now_unix_ms(),
                );
            });
        }),
        on_admin: Arc::new(|_| {}),
        on_state_changed: Arc::new(|| {}),
    });

    let (tx_stop, rx_stop) = watch::channel(false);
    let bind: SocketAddr = ([127, 0, 0, 1], 0).into();
    let (addr, handle) = start_room_server(bind, ctx, rx_stop).await.unwrap();

    let http = reqwest::Client::new();

    // Only /health, /.well-known/chaos-link, and /ws exist; old routes return 404.
    let health: serde_json::Value = http
        .get(format!("http://{addr}/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["room"], "K7M2");

    let wk: serde_json::Value = http
        .get(format!("http://{addr}/.well-known/chaos-link"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(wk["app"], "chaos-link");
    assert_eq!(wk["protocol"], 1);
    assert_eq!(wk["room"], "K7M2");
    assert_eq!(wk["proof"], directory_proof(&secret));

    assert_eq!(
        http.get(format!("http://{addr}/"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        http.get(format!("http://{addr}/api/health"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Evil origin rejected with HTTP 403
    let mut bad_req = format!("ws://{addr}/ws?room=K7M2&role=controller&name=Bad")
        .into_client_request()
        .unwrap();
    bad_req
        .headers_mut()
        .insert("Origin", HeaderValue::from_static("https://evil.example"));
    let bad_res = tokio_tungstenite::connect_async(bad_req).await;
    assert!(bad_res.is_err());

    // Admin role over WS rejected with 1008 Invalid credentials
    let (mut admin_ws, _) = tokio_tungstenite::connect_async(format!(
        "ws://{addr}/ws?room=K7M2&role=admin&name=Attacker"
    ))
    .await
    .unwrap();
    admin_ws
        .send(TungMessage::Text(
            json!({"type":"auth","token":"friend-access"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let close = admin_ws.next().await.unwrap().unwrap();
    match close {
        TungMessage::Close(Some(frame)) => {
            assert_eq!(u16::from(frame.code), 1008);
            assert_eq!(frame.reason, "Invalid credentials");
        }
        other => panic!("expected close 1008, got {other:?}"),
    }

    // Valid guest connects from allowed website origin, triggers jump, receives executed snapshot
    let mut ok_req = format!("ws://{addr}/ws?room=K7M2&role=controller&name=Friend")
        .into_client_request()
        .unwrap();
    ok_req
        .headers_mut()
        .insert("Origin", HeaderValue::from_static("https://chaos.example"));
    ok_req
        .headers_mut()
        .insert("CF-Connecting-IP", HeaderValue::from_static("10.9.0.1"));
    let (mut ws, _) = tokio_tungstenite::connect_async(ok_req).await.unwrap();
    ws.send(TungMessage::Text(
        json!({"type":"auth","token":"friend-access"})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    // First message is snapshot
    let snap_text = match ws.next().await.unwrap().unwrap() {
        TungMessage::Text(t) => t,
        other => panic!("expected snapshot text, got {other:?}"),
    };
    let snap: serde_json::Value = serde_json::from_str(&snap_text).unwrap();
    assert_eq!(snap["type"], "snapshot");
    assert_eq!(snap["roomCode"], "K7M2");
    assert_eq!(snap["agentConnected"], true);
    assert_eq!(snap["effects"].as_array().unwrap().len(), 23);

    // Controller sending pause receives admin_required error
    ws.send(TungMessage::Text(
        json!({"type":"pause","paused":true}).to_string().into(),
    ))
    .await
    .unwrap();
    let err_text = match ws.next().await.unwrap().unwrap() {
        TungMessage::Text(t) => t,
        other => panic!("expected error text, got {other:?}"),
    };
    let err_json: serde_json::Value = serde_json::from_str(&err_text).unwrap();
    assert_eq!(err_json["type"], "error");
    assert_eq!(err_json["code"], "admin_required");

    // Trigger jump and wait for executed status
    ws.send(TungMessage::Text(
        json!({"type":"trigger","effectId":"jump"})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    let mut executed = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if let Ok(Some(Ok(TungMessage::Text(t)))) =
            tokio::time::timeout(Duration::from_millis(500), ws.next()).await
        {
            let v: serde_json::Value = serde_json::from_str(&t).unwrap();
            if v["type"] == "snapshot"
                && v["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e["effectId"] == "jump" && e["status"] == "executed")
            {
                executed = true;
                break;
            }
        }
    }
    assert!(executed, "jump effect must complete with executed status");

    // Save settings quick smoke
    let tmp = TempDir::new().unwrap();
    let p = StoragePaths::new(tmp.path().join("c"), tmp.path().join("d"));
    let s = AppSettings::default_with(Language::Ru, "K7M2".into(), "".into(), "".into());
    save_settings(&p, &s).unwrap();
    assert!(p.settings_path().exists());

    let _ = tx_stop.send(true);
    let _ = handle.await;
}

// ---------------------------------------------------------------------------
// 8. Regressions found in review
// ---------------------------------------------------------------------------

#[tokio::test]
async fn guests_leave_the_list_at_once_even_if_the_phone_just_vanishes() {
    let defaults = AppSettings::default_with(Language::Ru, "K7M2".into(), "".into(), "".into());
    let coordinator = Arc::new(RoomCoordinator::new(
        "K7M2".into(),
        "friend-access".into(),
        defaults.effects,
    ));
    let ctx = Arc::new(RoomServerContext {
        coordinator: Arc::clone(&coordinator),
        guard: Arc::new(ConnectionGuard::new(None, false)),
        directory_secret: None,
        on_trigger: Arc::new(|_| {}),
        on_admin: Arc::new(|_| {}),
        on_state_changed: Arc::new(|| {}),
    });
    let (_stop, rx_stop) = watch::channel(false);
    let bind: SocketAddr = ([127, 0, 0, 1], 0).into();
    let (addr, _handle) = start_room_server(bind, ctx, rx_stop).await.unwrap();

    let wait_for = |expected: usize| {
        let coordinator = Arc::clone(&coordinator);
        async move {
            for _ in 0..100 {
                if coordinator.controller_count() == expected {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            panic!(
                "expected {expected} guests, still {}",
                coordinator.controller_count()
            );
        }
    };

    for polite in [true, false] {
        let url = format!("ws://{addr}/ws?room=K7M2&role=controller&name=Max");
        let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        socket
            .send(tokio_tungstenite::tungstenite::Message::Text(
                json!({"type": "auth", "token": "friend-access"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        wait_for(1).await;
        if polite {
            socket.close(None).await.unwrap();
        } else {
            drop(socket);
        }
        // Two seconds are allowed above; the old code needed up to twenty.
        wait_for(0).await;
    }
}

#[test]
fn settings_from_another_version_keep_their_values() {
    let dir = TempDir::new().unwrap();
    let paths = StoragePaths::new(dir.path().join("config"), dir.path().join("data"));
    fs::create_dir_all(&paths.config_dir).unwrap();
    fs::write(
        paths.settings_path(),
        r#"{"language":"en","consentAccepted":true,"localRoom":"ABCD","somethingNew":1,
            "effects":{"jump":{"enabled":false,"cooldownSeconds":7,"durationSeconds":0}}}"#,
    )
    .unwrap();

    let loaded = load_or_initialize(&paths, &PlainSecretProtector, Language::Ru).unwrap();
    assert!(loaded.corrupt_files.is_empty());
    assert_eq!(loaded.settings.language, Language::En);
    assert!(loaded.settings.consent_accepted);
    assert_eq!(loaded.settings.local_room, "ABCD");
    assert_eq!(loaded.settings.effects.len(), 23);
    assert!(!loaded.settings.effects[&EffectId::Jump].enabled);
    assert_eq!(loaded.settings.emergency_hotkey, "Ctrl+Shift+F12");
    assert!(!loaded.settings.screamer_images_dir.is_empty());
}

#[tokio::test]
async fn a_cancelled_effect_leaves_no_watchdog_behind() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = Arc::new(EffectEngine::with_timings(
        backend.clone(),
        EffectTimings {
            min_timed_ms: 100,
            watchdog_margin_ms: 50,
            ..fast_timings()
        },
    ));
    let running = Arc::clone(&engine);
    let task = tokio::spawn(async move {
        let nowhere = PathBuf::new();
        let epoch = running.current_epoch();
        running
            .execute(EffectId::HoldCtrl, 100, 1, &nowhere, &nowhere, epoch)
            .await
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    task.abort();
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
    // A late watchdog would release the keys of whatever effect runs by then.
    assert!(!backend.actions().contains(&FakeAction::ReleaseAll));
}

#[test]
fn a_closed_log_does_not_recreate_a_deleted_folder() {
    let dir = TempDir::new().unwrap();
    let logs = dir.path().join("logs");
    let writer = RotatingLogWriter::new(logs.clone(), Arc::new(SecretRedactor::new()));
    writer.log_line("INFO", "app", "before");
    writer.close();
    fs::remove_dir_all(&logs).unwrap();
    writer.log_line("INFO", "app", "after");
    assert!(!logs.exists());
}

/// The keys an effect presses, in order.
async fn keys_of(effect: EffectId, buy: Option<BuySettings>) -> Vec<KeyCode> {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = EffectEngine::with_timings(backend.clone(), fast_timings());
    if let Some(buy) = buy {
        engine.set_buy_settings(buy);
    }
    let nowhere = PathBuf::new();
    let outcome = engine.execute(effect, 40, 7, &nowhere, &nowhere, 0).await;
    assert_eq!(outcome.status, "executed", "{}", outcome.detail);
    backend
        .actions()
        .into_iter()
        .filter_map(|action| match action {
            FakeAction::KeyDown(key) => Some(key),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn weapon_effects_press_the_right_keys() {
    use KeyCode::{Num1, Num2, Num4, B, G, R};
    assert_eq!(keys_of(EffectId::Pistol, None).await, [Num2]);
    assert_eq!(keys_of(EffectId::DropWeapon, None).await, [Num2, Num1, G]);
    assert_eq!(keys_of(EffectId::SilentReload, None).await, [R]);
    let rifle = BuySettings {
        count: 3,
        items: vec![42],
    };
    assert_eq!(
        keys_of(EffectId::RandomBuy, Some(rifle)).await,
        [B, Num4, Num2, B]
    );
}

#[tokio::test]
async fn mouse_spam_clicks_many_times_and_lets_go() {
    let backend = Arc::new(FakeInputBackend::new(true));
    let engine = EffectEngine::with_timings(backend.clone(), fast_timings());
    let nowhere = PathBuf::new();
    engine
        .execute(EffectId::SpamRmb, 100, 1, &nowhere, &nowhere, 0)
        .await;
    let actions = backend.actions();
    let count = |wanted: FakeAction| actions.iter().filter(|a| **a == wanted).count();
    let clicks = count(FakeAction::MouseDown(MouseButton::Right));
    assert!(clicks >= 3, "only {clicks} clicks");
    assert_eq!(clicks, count(FakeAction::MouseUp(MouseButton::Right)));
}

#[test]
fn purchases_are_different_and_allowed() {
    let buy = BuySettings {
        count: 9,
        items: vec![99, 11, 15, 53, 53, 21],
    }
    .sanitized();
    assert_eq!(
        (buy.count, buy.items.as_slice()),
        (5, [11, 21, 53].as_slice())
    );
    let mut chosen = choose_purchases(&buy, 3);
    chosen.sort_unstable();
    assert_eq!(chosen, [11, 21, 53]);
    let nothing = BuySettings {
        count: 0,
        items: vec![],
    };
    assert_eq!(nothing.sanitized(), BuySettings::default());
}

#[test]
fn an_old_default_for_blocked_legs_becomes_shorter_once() {
    let load = |version: u32, seconds: u32| {
        let mut settings: AppSettings = serde_json::from_value(json!({
            "schemaVersion": version,
            "effects": {"block_wasd": {"enabled": true, "cooldownSeconds": 75, "durationSeconds": seconds}}
        }))
        .unwrap();
        settings.sanitize();
        settings.effects[&EffectId::BlockWasd].duration_seconds
    };
    assert_eq!(load(1, 10), 4);
    assert_eq!(load(1, 20), 20);
    assert_eq!(load(2, 10), 10);
}

/// Runs one effect against a game with these settings and this state of the buy menu.
async fn play(
    effect: EffectId,
    game: GameConfig,
    menu: Option<bool>,
    menu_refuses: bool,
    items: &[u8],
) -> (Result<Vec<KeyCode>, String>, Arc<FakeInputBackend>) {
    let backend = Arc::new(FakeInputBackend::new(true));
    {
        let mut state = backend.state.lock().unwrap();
        state.game = game;
        state.menu = menu;
        state.menu_refuses = menu_refuses;
    }
    let engine = EffectEngine::with_timings(backend.clone(), fast_timings());
    let nowhere = PathBuf::new();
    let outcome = engine
        .execute_with(effect, 40, 7, &nowhere, &nowhere, 0, None, items)
        .await;
    assert_eq!(backend.snapshot_clean(), (true, 0, false, false, 0));
    let pressed = backend
        .actions()
        .into_iter()
        .filter_map(|action| match action {
            FakeAction::KeyDown(key) => Some(key),
            _ => None,
        })
        .collect();
    let result = if outcome.status == "executed" {
        Ok(pressed)
    } else {
        Err(outcome.detail)
    };
    (result, backend)
}

#[tokio::test]
async fn buying_works_from_the_game_and_from_an_open_menu() {
    use KeyCode::{Num1, Num2, Num4, Num5, B};
    let wanted = [B, Num4, Num2, B, B, Num5, Num1, B];
    let special = EffectId::SpecialBuy;
    let game = GameConfig::default;
    let (closed, backend) = play(special, game(), Some(false), false, &[42, 51]).await;
    assert_eq!(closed.unwrap(), wanted);
    assert_eq!(backend.menu_open(), Some(false));

    // The menu the player already has open is closed first.
    let (open, backend) = play(special, game(), Some(true), false, &[42, 51]).await;
    assert_eq!(open.unwrap()[0], B);
    assert_eq!(backend.menu_open(), Some(false));
    assert_eq!(
        backend
            .actions()
            .iter()
            .filter(|a| **a == FakeAction::KeyDown(B))
            .count(),
        5
    );

    let (unknown, _) = play(special, game(), None, false, &[42, 51]).await;
    assert_eq!(unknown.unwrap(), wanted);
}

#[tokio::test]
async fn buying_never_changes_the_weapon_when_the_menu_stays_closed() {
    let (result, backend) = play(
        EffectId::RandomBuy,
        GameConfig::default(),
        Some(false),
        true,
        &[],
    )
    .await;
    assert!(result.unwrap_err().contains("не открылось"));
    let pressed = |key| backend.actions().contains(&FakeAction::KeyDown(key));
    assert!(pressed(KeyCode::B));
    assert!(!(1..=5).map(KeyCode::digit).any(pressed));

    let off = GameConfig::parse("", "\"cl_buywheel_nonumberpurchasing\" \"true\"");
    let (result, backend) = play(EffectId::RandomBuy, off, Some(false), false, &[]).await;
    assert!(result.unwrap_err().contains("цифрами"));
    let any_key = |action: &FakeAction| matches!(action, FakeAction::KeyDown(_));
    assert!(!backend.actions().iter().any(any_key));
}

#[tokio::test]
async fn effects_follow_the_keys_of_the_player() {
    let game = || {
        GameConfig::parse(
            "\"bindings\"\n{\n\"3\" \"<unbound>\"\n\"MOUSE4\" \"slot3\"\n\"b\" \"<unbound>\"\n\"n\" \"buymenu\"\n\"CTRL\" \"<unbound>\"\n\"c\" \"+duck\"\n\"g\" \"<unbound>\"\n}",
            "",
        )
    };
    let keys = |effect, items: &'static [u8]| async move {
        play(effect, game(), Some(false), false, items).await.0
    };
    assert_eq!(keys(EffectId::Knife, &[]).await, Ok(vec![KeyCode::Mouse4]));
    assert_eq!(keys(EffectId::HoldCtrl, &[]).await, Ok(vec![KeyCode::C]));
    assert_eq!(
        keys(EffectId::SpecialBuy, &[23]).await,
        Ok(vec![KeyCode::N, KeyCode::Num2, KeyCode::Num3, KeyCode::N])
    );
    assert!(keys(EffectId::DropWeapon, &[])
        .await
        .unwrap_err()
        .contains("выбросить"));
}

#[test]
fn a_special_purchase_needs_real_items() {
    let room = RoomCoordinator::new("ABCD".into(), "pass1234".into(), BTreeMap::new());
    let (tx, _rx) = mpsc::channel(16);
    let guest = room.add_guest("Макс".into(), None, tx, 0).unwrap();
    for items in [&[][..], &[0, 15, 99][..]] {
        let rejected = room
            .trigger(&guest, "special_buy", None, items, 1_000)
            .unwrap_err();
        assert_eq!(rejected.code, "items_required");
    }
    let accepted = room
        .trigger(&guest, "special_buy", None, &[42, 99, 11, 42], 1_000)
        .unwrap();
    assert_eq!(accepted.items, [42, 11]);
    assert_eq!(BuySettings::clean_order(&BuySettings::all_items()).len(), 8);
    let other = room.trigger(&guest, "jump", None, &[42], 1_000).unwrap();
    assert!(other.items.is_empty());
}
