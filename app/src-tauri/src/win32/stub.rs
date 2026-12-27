//! Non-Windows stub implementations so `chaos-link-app` code stays well-typed across targets.

use chaos_link_core::effects::{InputBackend, KeyCode, Message, MouseButton, OverlayHandle};
use chaos_link_core::hotkey::HotkeySpec;
use chaos_link_core::models::{ElevatedStatus, HotkeyStatus, Language};
use chaos_link_core::storage::{PlainSecretProtector, SecretProtector, StoragePaths};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type PlatformSecretProtector = PlainSecretProtector;

pub fn platform_protector() -> Arc<dyn SecretProtector> {
    Arc::new(PlainSecretProtector)
}

pub fn detect_os_language() -> Language {
    let lang = std::env::var("LANG").unwrap_or_default();
    Language::from_locale_hint(&lang)
}

pub fn resolve_storage_paths() -> Result<StoragePaths, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME not set".to_string())?;
    Ok(StoragePaths::new(
        home.join(".config").join("ChaosLink"),
        home.join(".local").join("share").join("ChaosLink-data"),
    ))
}

pub fn detect_elevated_foreground() -> ElevatedStatus {
    ElevatedStatus::default()
}

pub fn warm_up() {}

pub fn detect_exclusive_fullscreen() -> bool {
    false
}

pub fn launch_elevated_self() -> Result<(), String> {
    Err("Elevation restart is only supported on Windows".to_string())
}

pub fn launch_installer(_path: &std::path::Path, _app_arg: Option<&str>) -> Result<(), String> {
    Err("Updates are only supported on Windows".to_string())
}

pub fn wait_for_pid_exit(_pid: u32, _timeout_ms: u32) {}
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}
pub fn find_legacy_inno_install() -> Option<(PathBuf, Option<PathBuf>)> {
    None
}
pub fn run_legacy_uninstaller(_path: &Path) -> Result<(), String> {
    Err("Legacy Inno uninstaller is only supported on Windows".to_string())
}
pub fn open_path_in_shell(_target: &str) -> Result<(), String> {
    Ok(())
}
pub fn signal_running_instance_to_quit_and_wait() {}
pub fn report_missing_webview() {}
pub fn show_running_instance() -> bool {
    false
}

pub struct ShutdownSignalGuard;
impl ShutdownSignalGuard {
    pub fn start_listener(
        _on_quit: Box<dyn FnOnce() + Send + 'static>,
        _on_show: Box<dyn Fn() + Send + 'static>,
    ) -> Option<Self> {
        Some(Self)
    }
}

pub struct HookService;
impl HookService {
    pub fn start(
        initial_hotkey: HotkeySpec,
        _on_emergency_stop: Arc<dyn Fn() + Send + Sync>,
        _on_session_lock: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(Self, HotkeyStatus), String> {
        Ok((
            Self,
            HotkeyStatus {
                shortcut: initial_hotkey.canonical_string(),
                registered: false,
                conflict: false,
                error: None,
            },
        ))
    }
    pub fn update_hotkey(&self, spec: HotkeySpec) -> HotkeyStatus {
        HotkeyStatus {
            shortcut: spec.canonical_string(),
            registered: false,
            conflict: false,
            error: None,
        }
    }
    pub fn shutdown(&self) {}
}

struct StubOverlay;
impl OverlayHandle for StubOverlay {
    fn close(self: Box<Self>) {}
}

pub struct StubInputBackend;
impl StubInputBackend {
    pub fn new(_hooks: Arc<HookService>) -> Arc<Self> {
        Arc::new(Self)
    }
    pub fn install_panic_release_hook() {}
}

impl InputBackend for StubInputBackend {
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
        Ok(Box::new(StubOverlay))
    }
    fn show_screamer_overlay(
        &self,
        _image_path: Option<PathBuf>,
        _sound_path: Option<PathBuf>,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(StubOverlay))
    }
    fn show_ad_overlay(
        &self,
        _image_path: Option<PathBuf>,
        _sound_path: Option<PathBuf>,
        _remaining: u32,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(StubOverlay))
    }
    fn show_roach_overlay(&self, _seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(StubOverlay))
    }
    fn show_keyhole_overlay(&self) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(StubOverlay))
    }
    fn show_message_overlay(&self, _message: &Message) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(StubOverlay))
    }
    fn play_footsteps(&self, _seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        Ok(Box::new(StubOverlay))
    }
    fn release_all(&self) {}
}
