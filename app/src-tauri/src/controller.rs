use chaos_link_core::diagnostics::{export_diagnostics_zip, DiagnosticsSummary};
use chaos_link_core::directory::{build_admin_url, build_invitation_url};
use chaos_link_core::effects::{count_screamer_media, definition_for, EffectEngine, Message};
use chaos_link_core::hotkey::parse_hotkey;
use chaos_link_core::logging::{RotatingLogWriter, SecretRedactor};
use chaos_link_core::migration::{
    apply_legacy_migration, inspect_legacy_install, LegacyInstallInspection,
};
use chaos_link_core::models::{
    AppSecrets, AppSettings, AppState, CorruptFileNotice, EffectConfigPatch, EffectId,
    ElevatedStatus, HotkeyStatus, InvitationInfo, JournalEntry, LegacyMigrationInfo,
    MigrationStatus, PendingTestInfo, RoomStatus, ScreamerFoldersInfo, SettingsPatch,
    UpdateFailure, UpdateProgress,
};
use chaos_link_core::room::{now_unix_ms, AdminCommand, HostWarning, RoomCoordinator};
use chaos_link_core::storage::{
    delete_user_data, generate_admin_password, generate_guest_password, load_or_initialize,
    save_secrets, save_settings, SecretProtector, StoragePaths,
};
use chaos_link_core::updates::{
    check_latest_release, clear_downloads, download_installer, should_auto_check, DownloadError,
    UpdateOffer, ALLOWED_RELEASE_PREFIX,
};
use chaos_link_core::{APP_VERSION, CONSENT_VERSION, TEST_COUNTDOWN_MS};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

/// What the host gets when trying `special_buy` alone: armor and a flash.
const TEST_PURCHASE: [u8; 2] = [11, 51];

use crate::platform::{
    detect_elevated_foreground, detect_exclusive_fullscreen, detect_os_language,
    find_legacy_inno_install, launch_elevated_self, launch_installer, open_path_in_shell,
    platform_protector, resolve_storage_paths, run_legacy_uninstaller, set_autostart, warm_up,
    HookService, PlatformInputBackend,
};
use crate::screamers::install_starter_screamers;
use crate::tray::{refresh_tray_menu, MAIN_WINDOW_LABEL};
use crate::tunnel::{spawn_room_supervisor, LiveRoomSnapshot, RoomLaunchConfig, RoomSupervisor};

/// Given to the new version when a room was open at the moment of the update.
pub const RESUME_ROOM_ARG: &str = "--resume-room";
pub const EVENT_APP_STATE_CHANGED: &str = "app-state-changed";

/// Everything that must never appear in a log.
fn all_secrets(secrets: &AppSecrets) -> Vec<String> {
    vec![
        secrets.directory_secret.clone(),
        secrets.guest_password.clone(),
        secrets.admin_password.clone(),
    ]
}

struct MutableAppData {
    settings: AppSettings,
    secrets: AppSecrets,
    corrupt_files: Vec<CorruptFileNotice>,
    elevated: ElevatedStatus,
    exclusive_fullscreen: bool,
    hotkey: HotkeyStatus,
    update_available: Option<UpdateOffer>,
    update_progress: Option<UpdateProgress>,
    legacy_inspection: Option<LegacyInstallInspection>,
    legacy_migration: Option<LegacyMigrationInfo>,
    pending_test: Option<PendingTestInfo>,
    show_tray_notice: bool,
    screamer_folders: ScreamerFoldersInfo,
}

pub struct AppController {
    app_handle: AppHandle,
    paths: StoragePaths,
    protector: Arc<dyn SecretProtector>,
    redactor: Arc<SecretRedactor>,
    logger: Arc<RotatingLogWriter>,
    coordinator: Arc<RoomCoordinator>,
    engine: Arc<EffectEngine>,
    hooks: Arc<HookService>,
    data: Mutex<MutableAppData>,
    live_room: Arc<Mutex<LiveRoomSnapshot>>,
    supervisor: AsyncMutex<Option<RoomSupervisor>>,
    pending_test_task: Mutex<Option<JoinHandle<()>>>,
    quitting: AtomicBool,
}

impl AppController {
    pub fn initialize(app_handle: AppHandle) -> Result<Arc<Self>, String> {
        let paths = resolve_storage_paths()?;
        let protector = platform_protector();
        let default_lang = detect_os_language();
        let mut loaded = load_or_initialize(&paths, protector.as_ref(), default_lang)
            .map_err(|e| format!("Failed to initialize storage: {e}"))?;

        let redactor = Arc::new(SecretRedactor::new());
        redactor.set_secrets(all_secrets(&loaded.secrets));
        let logger = Arc::new(RotatingLogWriter::new(
            paths.logs_dir(),
            Arc::clone(&redactor),
        ));
        logger.log_line("INFO", "app", &format!("Chaos Link {APP_VERSION} starting"));

        match install_starter_screamers(&paths, &mut loaded.settings) {
            Ok(false) => {}
            Ok(true) => {
                if let Err(err) = save_settings(&paths, &loaded.settings) {
                    logger.log_line("WARN", "app", &format!("Settings not saved: {err}"));
                }
            }
            Err(err) => {
                logger.log_line("WARN", "app", &format!("Starter screamers: {err}"));
            }
        }

        // Reconcile autostart registry key with saved setting on startup.
        if let Err(err) = set_autostart(loaded.settings.start_with_windows) {
            logger.log_line(
                "WARN",
                "app",
                &format!("Failed to sync autostart setting: {err}"),
            );
        }

        let coordinator = Arc::new(RoomCoordinator::new(
            loaded.settings.local_room.clone(),
            loaded.secrets.guest_password.clone(),
            loaded.settings.effects.clone(),
        ));
        coordinator.set_admin_password(loaded.secrets.admin_password.clone(), now_unix_ms());

        let initial_hotkey = parse_hotkey(&loaded.settings.emergency_hotkey)
            .or_else(|_| parse_hotkey("Ctrl+Shift+F12"))
            .map_err(|e| e.to_string())?;

        // Late-bound controller weak pointer for Win32 hotkey and session-lock callbacks.
        let weak_slot: Arc<Mutex<Option<std::sync::Weak<AppController>>>> =
            Arc::new(Mutex::new(None));
        let weak_emergency = Arc::clone(&weak_slot);
        let weak_lock = Arc::clone(&weak_slot);

        let (hooks_service, hotkey_status) = HookService::start(
            initial_hotkey,
            Arc::new(move || {
                if let Some(ctrl) = weak_emergency
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().and_then(std::sync::Weak::upgrade))
                {
                    ctrl.handle_emergency_stop("Горячая клавиша");
                }
            }),
            Arc::new(move || {
                if let Some(ctrl) = weak_lock
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().and_then(std::sync::Weak::upgrade))
                {
                    ctrl.handle_session_lock();
                }
            }),
        )?;

        let hooks = Arc::new(hooks_service);
        let backend = PlatformInputBackend::new(Arc::clone(&hooks));
        PlatformInputBackend::install_panic_release_hook();
        let engine = Arc::new(EffectEngine::new(backend).with_ads_dir(paths.ads_dir()));
        engine.set_grenade_timings(loaded.settings.grenade_timings);
        engine.set_buy_settings(loaded.settings.buy.clone());

        // Inspect legacy Inno Setup installation if migration has not already completed.
        let (legacy_inspection, legacy_migration) = if !loaded.settings.legacy_migration_done {
            if let Some((dir, reg_uninstaller)) = find_legacy_inno_install() {
                if let Some(inspection) = inspect_legacy_install(&dir, reg_uninstaller) {
                    let info = inspection.to_info(MigrationStatus::Available, None);
                    (Some(inspection), Some(info))
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        let (img_cnt, snd_cnt) = count_screamer_media(
            &PathBuf::from(&loaded.settings.screamer_images_dir),
            &PathBuf::from(&loaded.settings.screamer_sounds_dir),
        );
        let screamer_folders = ScreamerFoldersInfo {
            images_dir: loaded.settings.screamer_images_dir.clone(),
            sounds_dir: loaded.settings.screamer_sounds_dir.clone(),
            image_count: img_cnt,
            sound_count: snd_cnt,
        };

        let live_room = Arc::new(Mutex::new(LiveRoomSnapshot {
            status: RoomStatus::Stopped,
            invitation: InvitationInfo {
                invitation_url: None,
                room_code: None,
                local_room: loaded.settings.local_room.clone(),
                guest_password: loaded.secrets.guest_password.clone(),
                tunnel_url: None,
                admin_url: None,
            },
            admin_password: loaded.secrets.admin_password.clone(),
            local_port: None,
        }));

        let elevated = detect_elevated_foreground();

        let controller = Arc::new(Self {
            app_handle,
            paths,
            protector,
            redactor,
            logger,
            coordinator,
            engine,
            hooks,
            data: Mutex::new(MutableAppData {
                settings: loaded.settings,
                secrets: loaded.secrets,
                corrupt_files: loaded.corrupt_files,
                elevated,
                exclusive_fullscreen: false,
                hotkey: hotkey_status,
                update_available: None,
                update_progress: None,
                legacy_inspection,
                legacy_migration,
                pending_test: None,
                show_tray_notice: false,
                screamer_folders,
            }),
            live_room,
            supervisor: AsyncMutex::new(None),
            pending_test_task: Mutex::new(None),
            quitting: AtomicBool::new(false),
        });

        if let Ok(mut slot) = weak_slot.lock() {
            *slot = Some(Arc::downgrade(&controller));
        }

        controller.start_background_monitors();
        Ok(controller)
    }

    pub fn paths(&self) -> &StoragePaths {
        &self.paths
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn should_close_to_tray(&self) -> bool {
        if self.is_quitting() {
            return false;
        }
        // Before the consent screen is accepted there is nothing to keep running.
        let d = self.lock_data();
        d.settings.close_to_tray && d.settings.consent_accepted
    }

    /// The very first time the window is closed, the UI asks what closing should mean.
    /// Returns `true` when the question has just been shown and the window must stay open.
    /// A second click on the close button skips the question, so a broken page can never
    /// trap the user.
    pub fn ask_about_closing(&self) -> bool {
        {
            let mut d = self.lock_data();
            if d.settings.tray_explained || !d.settings.consent_accepted {
                return false;
            }
            d.show_tray_notice = !d.show_tray_notice;
            if !d.show_tray_notice {
                return false;
            }
        }
        self.emit_state();
        true
    }

    /// Stores the answer to [`Self::ask_about_closing`] and carries it out.
    pub async fn choose_close_behavior(&self, to_tray: bool) -> Result<(), String> {
        let settings = {
            let mut d = self.lock_data();
            d.settings.tray_explained = true;
            d.settings.close_to_tray = to_tray;
            d.show_tray_notice = false;
            d.settings.clone()
        };
        save_settings(&self.paths, &settings).map_err(|e| e.to_string())?;
        if !to_tray {
            self.graceful_shutdown().await;
        } else if let Some(window) = self.app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
            window.destroy().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn lock_data(&self) -> std::sync::MutexGuard<'_, MutableAppData> {
        match self.data.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    fn lock_live(&self) -> std::sync::MutexGuard<'_, LiveRoomSnapshot> {
        match self.live_room.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    pub fn snapshot(&self) -> AppState {
        let now = now_unix_ms();
        let d = self.lock_data();
        let live = self.lock_live();
        AppState {
            app_version: APP_VERSION.to_string(),
            server_time: now,
            room_status: live.status.clone(),
            paused: self.coordinator.is_paused(),
            invitation: live.invitation.clone(),
            guests: self.coordinator.guests_view(now),
            active_blocks: self.coordinator.active_blocks_view(now),
            effects: self.coordinator.effects_view(now),
            pending_test: d.pending_test.clone(),
            journal: self.coordinator.journal_view(),
            settings: d.settings.clone(),
            screamer_folders: d.screamer_folders.clone(),
            elevated: d.elevated.clone(),
            exclusive_fullscreen: d.exclusive_fullscreen,
            hotkey: d.hotkey.clone(),
            update_available: d.update_available.as_ref().map(|offer| offer.info.clone()),
            update_progress: d.update_progress.clone(),
            legacy_migration: d.legacy_migration.clone(),
            corrupt_files: d.corrupt_files.clone(),
            show_tray_notice: d.show_tray_notice,
        }
    }

    pub fn emit_state(&self) {
        let state = self.snapshot();
        refresh_tray_menu(&self.app_handle, &state);
        let warning = if state.elevated.foreground_is_elevated {
            Some(HostWarning::GameIsElevated)
        } else if state.exclusive_fullscreen {
            Some(HostWarning::ExclusiveFullscreen)
        } else {
            None
        };
        self.coordinator.set_host_info(
            state.invitation.invitation_url.clone(),
            warning,
            state.server_time,
        );
        let _ = self.app_handle.emit(EVENT_APP_STATE_CHANGED, &state);
    }

    fn start_background_monitors(self: &Arc<Self>) {
        // 1. Periodic foreground elevated window detection (every 2 seconds).
        let ctrl_elev = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                interval.tick().await;
                let Some(ctrl) = ctrl_elev.upgrade() else {
                    break;
                };
                if ctrl.is_quitting() {
                    break;
                }
                if ctrl.coordinator.controller_count() > 0 {
                    warm_up();
                }
                let next = detect_elevated_foreground();
                let fullscreen = detect_exclusive_fullscreen();
                let changed = {
                    let mut d = ctrl.lock_data();
                    if d.elevated != next || d.exclusive_fullscreen != fullscreen {
                        d.elevated = next;
                        d.exclusive_fullscreen = fullscreen;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    ctrl.emit_state();
                }
            }
        });

        // 2. Auto-start room if configured and consent is already accepted.
        let should_autostart = {
            let d = self.lock_data();
            d.settings.consent_accepted
                && (d.settings.auto_start_room || std::env::args().any(|a| a == RESUME_ROOM_ARG))
        };
        if should_autostart {
            let ctrl_start = Arc::clone(self);
            tauri::async_runtime::spawn(async move {
                let _ = ctrl_start.start_room().await;
            });
        }

        // 3. Daily GitHub update check (at most once every 24h, can be disabled).
        let ctrl_upd = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            // The installer that has just updated the app is finished by now.
            if ctrl_upd.lock_data().update_progress.is_none() {
                clear_downloads(&ctrl_upd.paths.updates_dir());
            }
            let _ = ctrl_upd.check_for_updates(false).await;
        });
    }

    pub fn accept_consent(&self) -> Result<AppState, String> {
        let settings = {
            let mut d = self.lock_data();
            d.settings.consent_accepted = true;
            d.settings.consent_version = CONSENT_VERSION;
            d.settings.clone()
        };
        save_settings(&self.paths, &settings).map_err(|e| e.to_string())?;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn start_room(self: &Arc<Self>) -> Result<AppState, String> {
        {
            let d = self.lock_data();
            if !d.settings.consent_accepted {
                return Err("Consent must be accepted before starting a room".to_string());
            }
        }

        let mut sup_slot = self.supervisor.lock().await;
        if self.is_quitting() || sup_slot.as_ref().is_some_and(|sup| !sup.is_finished()) {
            return Ok(self.snapshot());
        }

        // Opening the room is an explicit "go", even after an emergency stop.
        if self.coordinator.is_paused() {
            self.coordinator.set_paused(false, "Хозяин", now_unix_ms());
        }

        let (local_room, directory_url, directory_secret) = {
            let d = self.lock_data();
            (
                d.settings.local_room.clone(),
                d.settings.directory_url.clone(),
                d.secrets.directory_secret.clone(),
            )
        };

        let cloudflared_path = self.resolve_cloudflared_path();
        let config = RoomLaunchConfig {
            local_room,
            directory_url,
            directory_secret,
            cloudflared_path,
            paths: self.paths.clone(),
        };

        let ctrl_for_trigger = Arc::downgrade(self);
        let on_trigger = Arc::new(move |accepted: chaos_link_core::room::AcceptedTrigger| {
            let Some(ctrl) = ctrl_for_trigger.upgrade() else {
                return;
            };
            ctrl.spawn_guest_effect(accepted);
        });

        let ctrl_for_admin = Arc::downgrade(self);
        let on_admin = Arc::new(move |command: AdminCommand| {
            if let Some(ctrl) = ctrl_for_admin.upgrade() {
                ctrl.run_admin_command(command);
            }
        });

        let ctrl_for_state = Arc::downgrade(self);
        let on_state_changed = Arc::new(move || {
            if let Some(ctrl) = ctrl_for_state.upgrade() {
                ctrl.emit_state();
            }
        });

        let supervisor = spawn_room_supervisor(
            config,
            Arc::clone(&self.coordinator),
            Arc::clone(&self.logger),
            Arc::clone(&self.live_room),
            on_trigger,
            on_admin,
            on_state_changed,
        );
        *sup_slot = Some(supervisor);
        drop(sup_slot);

        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn stop_room(&self) -> Result<AppState, String> {
        self.engine.cancel_all();
        self.cancel_pending_test_inner();

        {
            // Keep the slot locked until the old room is gone: a quick Stop, Start must not run
            // two rooms at once.
            let mut sup_slot = self.supervisor.lock().await;
            if let Some(sup) = sup_slot.take() {
                sup.stop().await;
            }
        }
        // A guest may have pressed a button while the room was closing.
        self.engine.cancel_all();
        self.emit_state();
        Ok(self.snapshot())
    }

    fn spawn_guest_effect(self: &Arc<Self>, accepted: chaos_link_core::room::AcceptedTrigger) {
        let ctrl = Arc::clone(self);
        let epoch = self.engine.current_epoch();
        tauri::async_runtime::spawn(async move {
            let delay = accepted.execute_at.saturating_sub(now_unix_ms());
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay as u64)).await;
            }
            // The pause check covers a command accepted just before the host stopped everything
            // whose task started just after.
            if ctrl.engine.current_epoch() != epoch || ctrl.coordinator.is_paused() {
                ctrl.coordinator.record_effect_result(
                    &accepted.event_id,
                    accepted.effect_id,
                    "failed",
                    "Отменено".to_string(),
                    now_unix_ms(),
                );
                ctrl.emit_state();
                return;
            }
            let (images_dir, sounds_dir) = {
                let d = ctrl.lock_data();
                (
                    PathBuf::from(&d.settings.screamer_images_dir),
                    PathBuf::from(&d.settings.screamer_sounds_dir),
                )
            };
            let message = accepted.text.clone().map(|text| Message {
                text,
                author: accepted.actor.clone(),
            });
            let outcome = ctrl
                .engine
                .execute_with(
                    accepted.effect_id,
                    accepted.duration_ms,
                    accepted.seed,
                    &images_dir,
                    &sounds_dir,
                    epoch,
                    message.as_ref(),
                    &accepted.items,
                )
                .await;
            ctrl.logger.log_line(
                "INFO",
                "effect",
                &format!(
                    "Guest effect {} by {}: {} ({})",
                    accepted.effect_id.as_str(),
                    accepted.actor,
                    outcome.status,
                    outcome.detail
                ),
            );
            ctrl.coordinator.record_effect_result(
                &accepted.event_id,
                accepted.effect_id,
                outcome.status,
                outcome.detail,
                now_unix_ms(),
            );
            ctrl.emit_state();
        });
    }

    /// What the host does on a phone goes the same way as a click in the window.
    fn run_admin_command(&self, command: AdminCommand) {
        let result = match command {
            AdminCommand::Pause { paused } => {
                self.set_paused(paused);
                Ok(())
            }
            AdminCommand::Stop => {
                self.handle_emergency_stop("Хозяин");
                Ok(())
            }
            AdminCommand::Block { user_id, seconds } => {
                self.block_guest(&user_id, seconds).map(|_| ())
            }
            AdminCommand::Unblock { block_id } => {
                self.unblock_entry(&block_id);
                Ok(())
            }
            AdminCommand::Effect { effect_id, patch } => {
                self.update_effect_config(effect_id, patch).map(|_| ())
            }
        };
        if let Err(err) = result {
            self.logger
                .log_line("WARN", "room", &format!("Command from the phone: {err}"));
        }
    }

    pub fn set_paused(&self, paused: bool) -> AppState {
        // Refuse new commands first, then cancel what is already running.
        self.coordinator.set_paused(paused, "Хозяин", now_unix_ms());
        if paused {
            self.engine.cancel_all();
            self.cancel_pending_test_inner();
        }
        self.logger.log_line(
            "INFO",
            "room",
            if paused {
                "Room paused"
            } else {
                "Room resumed"
            },
        );
        self.emit_state();
        self.snapshot()
    }

    pub fn handle_emergency_stop(&self, actor: &str) -> AppState {
        // Release the keys before anything else, then again once new commands are refused.
        self.engine.cancel_all();
        self.coordinator.set_paused(true, actor, now_unix_ms());
        self.engine.cancel_all();
        self.cancel_pending_test_inner();
        self.logger.log_line(
            "WARN",
            "emergency",
            &format!("Emergency stop triggered by {actor}"),
        );
        self.emit_state();
        self.snapshot()
    }

    fn handle_session_lock(&self) {
        self.engine.cancel_all();
        self.cancel_pending_test_inner();
        self.logger.log_line(
            "INFO",
            "session",
            "Windows session locked; released all inputs and hooks",
        );
        self.emit_state();
    }

    pub fn regenerate_password(&self) -> Result<AppState, String> {
        let new_password = generate_guest_password();
        let secrets = {
            let mut d = self.lock_data();
            d.secrets.guest_password = new_password.clone();
            d.secrets.clone()
        };
        save_secrets(&self.paths, &secrets, self.protector.as_ref()).map_err(|e| e.to_string())?;
        self.redactor.set_secrets(all_secrets(&secrets));

        self.coordinator.change_guest_password(new_password.clone());
        // Lock order everywhere is `data`, then `live`. Taking them the other way round here
        // could freeze the app when a guest leaves at the same moment.
        let base_url = self.lock_data().settings.directory_url.clone();
        {
            let mut live = self.lock_live();
            live.invitation.guest_password = new_password.clone();
            let has_link = live.invitation.invitation_url.is_some();
            if let Some(code) = live.invitation.room_code.as_ref().filter(|_| has_link) {
                let join_url = format!("{}/join#room={code}", base_url.trim_end_matches('/'));
                live.invitation.invitation_url =
                    Some(build_invitation_url(&join_url, &new_password));
            }
        }
        self.logger.log_line(
            "INFO",
            "room",
            "Guest password rotated; previous guests disconnected",
        );
        self.emit_state();
        Ok(self.snapshot())
    }

    /// Makes a new link for the host's phone. Phones that used the old one are disconnected.
    pub fn regenerate_admin_link(&self) -> Result<AppState, String> {
        let new_password = generate_admin_password();
        let (secrets, base_url) = {
            let mut d = self.lock_data();
            d.secrets.admin_password = new_password.clone();
            (d.secrets.clone(), d.settings.directory_url.clone())
        };
        save_secrets(&self.paths, &secrets, self.protector.as_ref()).map_err(|e| e.to_string())?;
        self.redactor.set_secrets(all_secrets(&secrets));
        self.coordinator
            .set_admin_password(new_password.clone(), now_unix_ms());
        {
            let mut live = self.lock_live();
            live.admin_password = new_password.clone();
            let has_link = live.invitation.admin_url.is_some();
            if let Some(code) = live.invitation.room_code.as_ref().filter(|_| has_link) {
                let join_url = format!("{}/join#room={code}", base_url.trim_end_matches('/'));
                live.invitation.admin_url = Some(build_admin_url(&join_url, &new_password));
            }
        }
        self.logger
            .log_line("INFO", "room", "Link for the host's phone replaced");
        self.emit_state();
        Ok(self.snapshot())
    }

    pub fn copy_admin_link(&self) -> Result<(), String> {
        let url = self
            .lock_live()
            .invitation
            .admin_url
            .clone()
            .ok_or_else(|| "The link is not available yet".to_string())?;
        self.app_handle
            .clipboard()
            .write_text(url)
            .map_err(|e| e.to_string())
    }

    pub fn copy_invitation_link(&self) -> Result<(), String> {
        let url = self
            .lock_live()
            .invitation
            .invitation_url
            .clone()
            .ok_or_else(|| "Invitation link is not available yet".to_string())?;
        self.app_handle
            .clipboard()
            .write_text(url)
            .map_err(|e| e.to_string())
    }

    pub fn block_guest(&self, guest_id: &str, seconds: i32) -> Result<AppState, String> {
        self.coordinator
            .block_guest(guest_id, seconds, "Хозяин", now_unix_ms())
            .map_err(ToString::to_string)?;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub fn unblock_entry(&self, block_id: &str) -> AppState {
        self.coordinator
            .unblock_entry(block_id, "Хозяин", now_unix_ms());
        self.emit_state();
        self.snapshot()
    }

    pub fn update_effect_config(
        &self,
        effect_id: EffectId,
        patch: EffectConfigPatch,
    ) -> Result<AppState, String> {
        let def = definition_for(effect_id);
        let (updated_cfg, full_settings) = {
            let mut d = self.lock_data();
            let entry = d.settings.effects.entry(effect_id).or_insert_with(|| {
                chaos_link_core::models::EffectConfig {
                    enabled: true,
                    cooldown_seconds: def.default_cooldown_seconds,
                    duration_seconds: def.default_duration_seconds,
                }
            });
            if let Some(en) = patch.enabled {
                entry.enabled = en;
            }
            if let Some(cd) = patch.cooldown_seconds {
                entry.cooldown_seconds = cd.min(3600);
            }
            if let Some(dur) = patch.duration_seconds {
                if def.supports_duration {
                    entry.duration_seconds =
                        dur.clamp(def.min_duration_seconds, def.max_duration_seconds);
                }
            }
            (entry.clone(), d.settings.clone())
        };

        save_settings(&self.paths, &full_settings).map_err(|e| e.to_string())?;
        self.coordinator
            .update_effect_config(effect_id, updated_cfg, now_unix_ms());
        self.emit_state();
        Ok(self.snapshot())
    }

    pub fn test_effect(self: &Arc<Self>, effect_id: EffectId) -> AppState {
        self.cancel_pending_test_inner();
        let execute_at = now_unix_ms() + TEST_COUNTDOWN_MS as i64;
        {
            let mut d = self.lock_data();
            d.pending_test = Some(PendingTestInfo {
                effect_id,
                execute_at,
            });
        }
        self.emit_state();

        let ctrl = Arc::clone(self);
        let epoch = self.engine.current_epoch();
        let handle = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(TEST_COUNTDOWN_MS)).await;
            {
                let mut d = ctrl.lock_data();
                d.pending_test = None;
            }
            if ctrl.engine.current_epoch() != epoch {
                ctrl.emit_state();
                return;
            }
            ctrl.emit_state();

            let (duration_ms, images_dir, sounds_dir) = {
                let d = ctrl.lock_data();
                let dur_secs = d
                    .settings
                    .effects
                    .get(&effect_id)
                    .map(|c| c.duration_seconds)
                    .unwrap_or_else(|| definition_for(effect_id).default_duration_seconds);
                (
                    u64::from(dur_secs) * 1000,
                    PathBuf::from(&d.settings.screamer_images_dir),
                    PathBuf::from(&d.settings.screamer_sounds_dir),
                )
            };

            let seed = (now_unix_ms() & 0x7FFF_FFFF) as i32;
            let message = Message {
                text: "Привет от друзей!".to_string(),
                author: "Тест".to_string(),
            };
            let outcome = ctrl
                .engine
                .execute_with(
                    effect_id,
                    duration_ms,
                    seed,
                    &images_dir,
                    &sounds_dir,
                    epoch,
                    Some(&message),
                    &TEST_PURCHASE,
                )
                .await;
            let def = definition_for(effect_id);
            ctrl.coordinator.record_local_event(
                JournalEntry {
                    event_id: Uuid::new_v4().simple().to_string(),
                    timestamp: now_unix_ms(),
                    actor: "Тест".to_string(),
                    effect_id: effect_id.as_str().to_string(),
                    effect_label: def.default_label,
                    status: outcome.status.to_string(),
                    detail: outcome.detail,
                },
                now_unix_ms(),
            );
            ctrl.emit_state();
        });

        if let Ok(mut slot) = self.pending_test_task.lock() {
            *slot = Some(handle);
        }
        self.snapshot()
    }

    pub fn cancel_test_effect(&self) -> AppState {
        self.cancel_pending_test_inner();
        self.emit_state();
        self.snapshot()
    }

    fn cancel_pending_test_inner(&self) {
        if let Ok(mut slot) = self.pending_test_task.lock() {
            if let Some(handle) = slot.take() {
                handle.abort();
            }
        }
        self.lock_data().pending_test = None;
    }

    pub fn update_settings(&self, patch: SettingsPatch) -> Result<AppState, String> {
        let mut new_hotkey_spec = None;
        if let Some(ref raw_hotkey) = patch.emergency_hotkey {
            let parsed = parse_hotkey(raw_hotkey).map_err(|e| e.to_string())?;
            new_hotkey_spec = Some(parsed);
        }

        let mut autostart_change = None;
        let full_settings = {
            let mut d = self.lock_data();
            if let Some(lang) = patch.language {
                d.settings.language = lang;
            }
            if let Some(v) = patch.start_with_windows {
                d.settings.start_with_windows = v;
                autostart_change = Some(v);
            }
            if let Some(v) = patch.auto_start_room {
                d.settings.auto_start_room = v;
            }
            if let Some(v) = patch.close_to_tray {
                d.settings.close_to_tray = v;
            }
            if let Some(ref spec) = new_hotkey_spec {
                d.settings.emergency_hotkey = spec.canonical_string();
            }
            if let Some(v) = patch.check_updates {
                d.settings.check_updates = v;
                if !v {
                    d.update_available = None;
                }
            }
            if let Some(channel) = patch.update_channel {
                if d.settings.update_channel != channel {
                    d.settings.update_channel = channel;
                    d.settings.last_update_check_at = None;
                    d.update_available = None;
                }
            }
            if let Some(dir) = patch.screamer_images_dir {
                let trimmed = dir.trim();
                if !trimmed.is_empty() {
                    let _ = std::fs::create_dir_all(trimmed);
                    d.settings.screamer_images_dir = trimmed.to_string();
                }
            }
            if let Some(dir) = patch.screamer_sounds_dir {
                let trimmed = dir.trim();
                if !trimmed.is_empty() {
                    let _ = std::fs::create_dir_all(trimmed);
                    d.settings.screamer_sounds_dir = trimmed.to_string();
                }
            }
            if let Some(timings) = patch.grenade_timings {
                d.settings.grenade_timings = timings;
            }
            if let Some(buy) = patch.buy {
                d.settings.buy = buy;
            }
            d.settings.sanitize();
            let (img_cnt, snd_cnt) = count_screamer_media(
                &PathBuf::from(&d.settings.screamer_images_dir),
                &PathBuf::from(&d.settings.screamer_sounds_dir),
            );
            d.screamer_folders = ScreamerFoldersInfo {
                images_dir: d.settings.screamer_images_dir.clone(),
                sounds_dir: d.settings.screamer_sounds_dir.clone(),
                image_count: img_cnt,
                sound_count: snd_cnt,
            };
            d.settings.clone()
        };

        if let Some(enabled) = autostart_change {
            set_autostart(enabled)?;
        }

        if let Some(spec) = new_hotkey_spec {
            let hk_status = self.hooks.update_hotkey(spec);
            self.lock_data().hotkey = hk_status;
        }

        if patch.grenade_timings.is_some() {
            self.engine
                .set_grenade_timings(full_settings.grenade_timings);
            if let Some(config) = full_settings.effects.get(&EffectId::GrenadeFeet) {
                self.coordinator.update_effect_config(
                    EffectId::GrenadeFeet,
                    config.clone(),
                    now_unix_ms(),
                );
            }
        }

        self.engine.set_buy_settings(full_settings.buy.clone());

        save_settings(&self.paths, &full_settings).map_err(|e| e.to_string())?;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub fn refresh_screamer_counts(&self) -> AppState {
        {
            let mut d = self.lock_data();
            let (img_cnt, snd_cnt) = count_screamer_media(
                &PathBuf::from(&d.settings.screamer_images_dir),
                &PathBuf::from(&d.settings.screamer_sounds_dir),
            );
            d.screamer_folders = ScreamerFoldersInfo {
                images_dir: d.settings.screamer_images_dir.clone(),
                sounds_dir: d.settings.screamer_sounds_dir.clone(),
                image_count: img_cnt,
                sound_count: snd_cnt,
            };
        }
        self.emit_state();
        self.snapshot()
    }

    pub fn open_screamer_folder(&self, kind: &str) -> Result<(), String> {
        let dir = {
            let d = self.lock_data();
            match kind {
                "images" => d.settings.screamer_images_dir.clone(),
                "sounds" => d.settings.screamer_sounds_dir.clone(),
                "ads" => self.paths.ads_dir().to_string_lossy().into_owned(),
                _ => return Err("Unknown folder kind".to_string()),
            }
        };
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        open_path_in_shell(&dir)
    }

    pub fn export_diagnostics_to(&self, output_path: PathBuf) -> Result<String, String> {
        let (settings, summary) = {
            let d = self.lock_data();
            let live = self.lock_live();
            let summary = DiagnosticsSummary::new(
                live.status.clone(),
                self.coordinator.is_paused(),
                self.coordinator.controller_count(),
                d.elevated.clone(),
                d.hotkey.clone(),
                d.screamer_folders.clone(),
            );
            (d.settings.clone(), summary)
        };
        export_diagnostics_zip(
            &output_path,
            &self.paths.logs_dir(),
            &settings,
            &summary,
            &self.redactor,
        )
        .map_err(|e| e.to_string())?;
        self.logger.log_line(
            "INFO",
            "diagnostics",
            &format!("Diagnostics exported to {}", output_path.display()),
        );
        Ok(output_path.to_string_lossy().to_string())
    }

    pub async fn delete_all_data(&self) -> Result<(), String> {
        self.quitting.store(true, Ordering::SeqCst);
        let _ = self.stop_room().await;
        self.hooks.shutdown();
        let _ = set_autostart(false);
        self.logger.close();

        // Destroy the WebView window first so WebView2 releases locks in `ChaosLink-data\webview`.
        if let Some(window) = self.app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
            let _ = window.destroy();
            // Give WebView2 helper processes a brief moment to release cache file handles
            // before exiting (especially important during clean uninstall).
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;

        // WebView2 helper processes may hold cache files for a moment longer.
        for _ in 0..20 {
            if delete_user_data(&self.paths).is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        self.app_handle.exit(0);
        Ok(())
    }

    pub async fn restart_as_administrator(&self) -> Result<(), String> {
        // Launch elevated instance FIRST (if user cancels UAC, stay running cleanly).
        launch_elevated_self()?;
        // UAC accepted: stop room, withdraw from website, release hooks, and exit so
        // the elevated instance waiting on `--wait-pid` takes over cleanly.
        self.graceful_shutdown().await;
        Ok(())
    }

    pub async fn check_for_updates(&self, force: bool) -> Result<AppState, String> {
        let now = now_unix_ms();
        let (should_run, channel) = {
            let d = self.lock_data();
            let settings = &d.settings;
            let due = should_auto_check(
                settings.check_updates,
                settings.update_channel,
                settings.last_update_check_at,
                now,
            );
            (force || due, settings.update_channel)
        };
        if !should_run {
            return Ok(self.snapshot());
        }

        let fetched = check_latest_release(APP_VERSION, channel).await;
        let failed = fetched.as_ref().err().map(ToString::to_string);
        let settings_to_save = {
            let mut d = self.lock_data();
            // The answer is worthless if the channel was changed while it was on its way.
            if d.settings.update_channel == channel {
                if let Ok(offer) = fetched {
                    d.settings.last_update_check_at = Some(now);
                    d.update_available = offer;
                    if matches!(d.update_progress, Some(UpdateProgress::Failed { .. })) {
                        d.update_progress = None;
                    }
                }
            }
            d.settings.clone()
        };
        let _ = save_settings(&self.paths, &settings_to_save);
        self.emit_state();
        // "You have the latest version" would be a lie when nobody answered.
        match failed {
            Some(error) if force => Err(error),
            _ => Ok(self.snapshot()),
        }
    }

    pub fn open_update_page(&self) -> Result<(), String> {
        let url = self
            .lock_data()
            .update_available
            .as_ref()
            .map(|offer| offer.info.release_url.clone())
            .ok_or_else(|| "No update notice is currently available".to_string())?;
        if !url.starts_with(ALLOWED_RELEASE_PREFIX) {
            return Err("Blocked unexpected release URL".to_string());
        }
        open_path_in_shell(&url)
    }

    /// Downloads the offered version, checks it, and hands over to its installer, which starts
    /// the app again. What goes wrong is shown through [`UpdateProgress::Failed`].
    pub async fn install_update(&self) -> Result<AppState, String> {
        let offer = {
            let mut d = self.lock_data();
            if matches!(
                d.update_progress,
                Some(UpdateProgress::Downloading { .. } | UpdateProgress::Installing)
            ) {
                drop(d);
                return Ok(self.snapshot());
            }
            let Some(offer) = d.update_available.clone() else {
                drop(d);
                return Err("No update is currently available".to_string());
            };
            d.update_progress = Some(UpdateProgress::Downloading { percent: 0 });
            offer
        };
        let Some(installer) = offer.installer.as_ref() else {
            self.set_update_progress(None);
            self.open_update_page()?;
            return Ok(self.snapshot());
        };
        self.emit_state();
        self.log_update("INFO", &format!("Downloading {}", offer.info.version));

        let downloaded = download_installer(installer, &self.paths.updates_dir(), |percent| {
            self.set_update_progress(Some(UpdateProgress::Downloading { percent }));
        })
        .await;
        let path = match downloaded {
            Ok(path) => path,
            Err(error) => {
                let reason = match error {
                    DownloadError::Network(_) => UpdateFailure::Network,
                    DownloadError::Damaged(_) => UpdateFailure::Damaged,
                    DownloadError::Disk(_) => UpdateFailure::Disk,
                };
                return Ok(self.fail_update(reason, &error.to_string()));
            }
        };
        // The other channel may have been chosen meanwhile, or the program is being closed.
        if self.is_quitting() || self.lock_data().update_available.as_ref() != Some(&offer) {
            self.set_update_progress(None);
            return Ok(self.snapshot());
        }

        self.set_update_progress(Some(UpdateProgress::Installing));
        // A room in trouble counts too: the website may have refused it for being too old.
        let room_is_open = !matches!(self.lock_live().status, RoomStatus::Stopped);
        if let Err(error) = launch_installer(&path, room_is_open.then_some(RESUME_ROOM_ARG)) {
            return Ok(self.fail_update(UpdateFailure::Blocked, &error));
        }
        self.log_update("INFO", "Installer started, closing");
        self.graceful_shutdown().await;
        Ok(self.snapshot())
    }

    fn set_update_progress(&self, progress: Option<UpdateProgress>) {
        self.lock_data().update_progress = progress;
        self.emit_state();
    }

    fn fail_update(&self, reason: UpdateFailure, details: &str) -> AppState {
        self.log_update("ERROR", details);
        self.set_update_progress(Some(UpdateProgress::Failed { reason }));
        self.snapshot()
    }

    fn log_update(&self, level: &str, text: &str) {
        self.logger.log_line(level, "update", text);
    }

    pub async fn run_legacy_migration(&self, remove_old: bool) -> Result<AppState, String> {
        let inspection = {
            let mut d = self.lock_data();
            let Some(insp) = d.legacy_inspection.clone() else {
                return Err("No legacy installation available for migration".to_string());
            };
            d.legacy_migration = Some(insp.to_info(MigrationStatus::InProgress, None));
            insp
        };
        self.emit_state();

        // Stop active room before swapping secrets/room code.
        let _ = self.stop_room().await;

        let copy_res = {
            let mut d = self.lock_data();
            let mut settings = d.settings.clone();
            let mut secrets = d.secrets.clone();
            let res = apply_legacy_migration(
                &inspection,
                &self.paths,
                self.protector.as_ref(),
                &mut settings,
                &mut secrets,
            );
            if res.is_ok() {
                d.settings = settings.clone();
                d.secrets = secrets.clone();
                let (img_cnt, snd_cnt) = count_screamer_media(
                    &PathBuf::from(&d.settings.screamer_images_dir),
                    &PathBuf::from(&d.settings.screamer_sounds_dir),
                );
                d.screamer_folders = ScreamerFoldersInfo {
                    images_dir: d.settings.screamer_images_dir.clone(),
                    sounds_dir: d.settings.screamer_sounds_dir.clone(),
                    image_count: img_cnt,
                    sound_count: snd_cnt,
                };
            }
            res.map(|summary| (summary, settings, secrets))
        };

        let (_summary, new_settings, new_secrets) = match copy_res {
            Ok(ok) => ok,
            Err(err) => {
                self.logger.log_line(
                    "ERROR",
                    "migration",
                    &format!("Migration copy/verify failed: {err}"),
                );
                let mut d = self.lock_data();
                d.legacy_migration =
                    Some(inspection.to_info(MigrationStatus::Failed, Some(err.to_string())));
                drop(d);
                self.emit_state();
                return Err(err.to_string());
            }
        };

        // Sync coordinator, redactor, and live invitation with migrated credentials.
        self.redactor.set_secrets(all_secrets(&new_secrets));
        self.coordinator
            .update_local_room(new_settings.local_room.clone());
        self.coordinator
            .change_guest_password(new_secrets.guest_password.clone());
        self.coordinator
            .sync_all_effects(new_settings.effects.clone(), now_unix_ms());
        {
            let mut live = self.lock_live();
            live.invitation.local_room = new_settings.local_room.clone();
            live.invitation.guest_password = new_secrets.guest_password.clone();
        }

        // Only AFTER every file and secret is copied & verified do we invoke the old uninstaller.
        if remove_old {
            if let Some(uninstaller) = inspection.uninstaller_path.clone() {
                let uninstall_res =
                    tokio::task::spawn_blocking(move || run_legacy_uninstaller(&uninstaller))
                        .await
                        .map_err(|e| e.to_string())?;
                if let Err(err) = uninstall_res {
                    self.logger.log_line(
                        "WARN",
                        "migration",
                        &format!("Files migrated, but legacy uninstaller reported: {err}"),
                    );
                    let mut d = self.lock_data();
                    d.legacy_migration =
                        Some(inspection.to_info(MigrationStatus::Failed, Some(err.clone())));
                    drop(d);
                    self.emit_state();
                    return Err(err);
                }
            }
        }

        {
            let mut d = self.lock_data();
            d.legacy_inspection = None;
            d.legacy_migration = Some(inspection.to_info(MigrationStatus::Completed, None));
        }
        self.logger.log_line(
            "INFO",
            "migration",
            "Legacy Inno migration completed successfully",
        );
        self.emit_state();
        Ok(self.snapshot())
    }

    pub fn dismiss_legacy_migration(&self) -> Result<AppState, String> {
        let settings = {
            let mut d = self.lock_data();
            d.settings.legacy_migration_done = true;
            d.legacy_inspection = None;
            d.legacy_migration = None;
            d.settings.clone()
        };
        save_settings(&self.paths, &settings).map_err(|e| e.to_string())?;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub fn dismiss_corrupt_notice(&self) -> AppState {
        self.lock_data().corrupt_files.clear();
        self.emit_state();
        self.snapshot()
    }

    pub fn dismiss_tray_notice(&self) -> AppState {
        self.lock_data().show_tray_notice = false;
        self.emit_state();
        self.snapshot()
    }

    pub fn clear_journal(&self) -> AppState {
        self.coordinator.clear_journal();
        self.emit_state();
        self.snapshot()
    }

    /// Cleanly withdraws the room from the website, terminates `cloudflared.exe`, releases
    /// every held key/hook/overlay, and exits the application.
    pub async fn graceful_shutdown(&self) {
        if self.quitting.swap(true, Ordering::SeqCst) {
            return;
        }
        self.logger
            .log_line("INFO", "app", "Graceful shutdown requested");
        let _ = self.stop_room().await;
        self.hooks.shutdown();
        if let Some(window) = self.app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
            let _ = window.destroy();
            // Give WebView2 helper processes a brief moment to release cache file handles
            // before exiting (especially important during clean uninstall).
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
        self.app_handle.exit(0);
    }

    fn resolve_cloudflared_path(&self) -> PathBuf {
        if let Ok(override_path) = std::env::var("CHAOS_LINK_CLOUDFLARED_PATH") {
            let p = PathBuf::from(override_path);
            if p.is_file() {
                return p;
            }
        }
        if let Ok(res_dir) = self.app_handle.path().resource_dir() {
            let nested = res_dir.join("resources").join("cloudflared.exe");
            if nested.is_file() {
                return nested;
            }
            let direct = res_dir.join("cloudflared.exe");
            if direct.is_file() {
                return direct;
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let nested = dir.join("resources").join("cloudflared.exe");
                if nested.is_file() {
                    return nested;
                }
                let direct = dir.join("cloudflared.exe");
                if direct.is_file() {
                    return direct;
                }
            }
        }
        PathBuf::from("resources/cloudflared.exe")
    }
}
