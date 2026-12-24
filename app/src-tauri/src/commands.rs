use chaos_link_core::models::{AppState, EffectConfigPatch, EffectId, SettingsPatch};
use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::controller::AppController;

pub type SharedController = Arc<AppController>;

#[tauri::command]
pub fn get_app_state(ctrl: State<'_, SharedController>) -> AppState {
    ctrl.snapshot()
}

#[tauri::command]
pub fn accept_consent(ctrl: State<'_, SharedController>) -> Result<AppState, String> {
    ctrl.accept_consent()
}

#[tauri::command]
pub async fn start_room(ctrl: State<'_, SharedController>) -> Result<AppState, String> {
    ctrl.inner().start_room().await
}

#[tauri::command]
pub async fn stop_room(ctrl: State<'_, SharedController>) -> Result<AppState, String> {
    ctrl.stop_room().await
}

#[tauri::command]
pub fn set_paused(ctrl: State<'_, SharedController>, paused: bool) -> AppState {
    ctrl.set_paused(paused)
}

#[tauri::command]
pub fn emergency_stop(ctrl: State<'_, SharedController>) -> AppState {
    ctrl.handle_emergency_stop("Хозяин")
}

#[tauri::command]
pub fn regenerate_password(ctrl: State<'_, SharedController>) -> Result<AppState, String> {
    ctrl.regenerate_password()
}

#[tauri::command]
pub fn copy_invitation_link(ctrl: State<'_, SharedController>) -> Result<(), String> {
    ctrl.copy_invitation_link()
}

#[tauri::command]
pub fn copy_admin_link(ctrl: State<'_, SharedController>) -> Result<(), String> {
    ctrl.copy_admin_link()
}

#[tauri::command]
pub fn regenerate_admin_link(ctrl: State<'_, SharedController>) -> Result<AppState, String> {
    ctrl.regenerate_admin_link()
}

#[tauri::command]
pub fn block_guest(
    ctrl: State<'_, SharedController>,
    guest_id: String,
    seconds: i32,
) -> Result<AppState, String> {
    ctrl.block_guest(&guest_id, seconds)
}

#[tauri::command]
pub fn unblock_entry(ctrl: State<'_, SharedController>, block_id: String) -> AppState {
    ctrl.unblock_entry(&block_id)
}

#[tauri::command]
pub fn update_effect_config(
    ctrl: State<'_, SharedController>,
    effect_id: EffectId,
    patch: EffectConfigPatch,
) -> Result<AppState, String> {
    ctrl.update_effect_config(effect_id, patch)
}

#[tauri::command]
pub fn test_effect(ctrl: State<'_, SharedController>, effect_id: EffectId) -> AppState {
    ctrl.inner().test_effect(effect_id)
}

#[tauri::command]
pub fn cancel_test_effect(ctrl: State<'_, SharedController>) -> AppState {
    ctrl.cancel_test_effect()
}

#[tauri::command]
pub fn update_settings(
    ctrl: State<'_, SharedController>,
    patch: SettingsPatch,
) -> Result<AppState, String> {
    ctrl.update_settings(patch)
}

#[tauri::command]
pub fn open_screamer_folder(ctrl: State<'_, SharedController>, kind: String) -> Result<(), String> {
    ctrl.open_screamer_folder(&kind)
}

#[tauri::command]
pub async fn choose_screamer_folder(
    app: AppHandle,
    ctrl: State<'_, SharedController>,
    kind: String,
) -> Result<Option<AppState>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    app.dialog().file().pick_folder(move |picked| {
        let _ = tx.send(picked);
    });
    let picked = rx
        .await
        .map_err(|_| "Folder dialog cancelled".to_string())?;
    let Some(FilePath::Path(path)) = picked else {
        return Ok(None);
    };
    let dir_str = path.to_string_lossy().to_string();
    let patch = match kind.as_str() {
        "images" => SettingsPatch {
            screamer_images_dir: Some(dir_str),
            ..Default::default()
        },
        "sounds" => SettingsPatch {
            screamer_sounds_dir: Some(dir_str),
            ..Default::default()
        },
        _ => return Err("Unknown folder kind".to_string()),
    };
    let updated = ctrl.update_settings(patch)?;
    Ok(Some(updated))
}

#[tauri::command]
pub fn refresh_screamer_counts(ctrl: State<'_, SharedController>) -> AppState {
    ctrl.refresh_screamer_counts()
}

#[tauri::command]
pub async fn export_diagnostics(
    app: AppHandle,
    ctrl: State<'_, SharedController>,
) -> Result<Option<String>, String> {
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let default_name = format!("chaos-link-diagnostics-{ts}.zip");

    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    app.dialog()
        .file()
        .set_file_name(&default_name)
        .add_filter("ZIP archive", &["zip"])
        .save_file(move |picked| {
            let _ = tx.send(picked);
        });
    let picked = rx.await.map_err(|_| "Save dialog cancelled".to_string())?;
    let Some(FilePath::Path(path)) = picked else {
        return Ok(None);
    };
    let saved = ctrl.export_diagnostics_to(path)?;
    Ok(Some(saved))
}

#[tauri::command]
pub async fn delete_all_data(ctrl: State<'_, SharedController>) -> Result<(), String> {
    ctrl.delete_all_data().await
}

#[tauri::command]
pub async fn restart_as_administrator(ctrl: State<'_, SharedController>) -> Result<(), String> {
    ctrl.restart_as_administrator().await
}

#[tauri::command]
pub async fn check_for_updates(
    ctrl: State<'_, SharedController>,
    force: bool,
) -> Result<AppState, String> {
    ctrl.check_for_updates(force).await
}

#[tauri::command]
pub fn open_update_page(ctrl: State<'_, SharedController>) -> Result<(), String> {
    ctrl.open_update_page()
}

#[tauri::command]
pub async fn install_update(ctrl: State<'_, SharedController>) -> Result<AppState, String> {
    ctrl.install_update().await
}

#[tauri::command]
pub async fn run_legacy_migration(
    ctrl: State<'_, SharedController>,
    remove_old: bool,
) -> Result<AppState, String> {
    ctrl.run_legacy_migration(remove_old).await
}

#[tauri::command]
pub fn dismiss_legacy_migration(ctrl: State<'_, SharedController>) -> Result<AppState, String> {
    ctrl.dismiss_legacy_migration()
}

#[tauri::command]
pub fn dismiss_corrupt_notice(ctrl: State<'_, SharedController>) -> AppState {
    ctrl.dismiss_corrupt_notice()
}

#[tauri::command]
pub fn dismiss_tray_notice(ctrl: State<'_, SharedController>) -> AppState {
    ctrl.dismiss_tray_notice()
}

#[tauri::command]
pub async fn choose_close_behavior(
    ctrl: State<'_, SharedController>,
    to_tray: bool,
) -> Result<(), String> {
    ctrl.choose_close_behavior(to_tray).await
}

#[tauri::command]
pub fn clear_journal(ctrl: State<'_, SharedController>) -> AppState {
    ctrl.clear_journal()
}
