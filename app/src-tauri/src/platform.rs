#[cfg(windows)]
pub use crate::win32::{
    audio::warm_up,
    dpapi::DpapiSecretProtector as PlatformSecretProtector,
    hooks::HookService,
    input::Win32InputBackend as PlatformInputBackend,
    job::JobObject,
    system::{
        detect_elevated_foreground, detect_exclusive_fullscreen,
        detect_windows_language as detect_os_language, find_legacy_inno_install,
        launch_elevated_self, launch_installer, open_path_in_shell, paint_title_bar,
        report_missing_webview, resolve_storage_paths, run_legacy_uninstaller, set_autostart,
        show_running_instance, signal_running_instance_to_quit_and_wait, wait_for_pid_exit,
        ShutdownSignalGuard,
    },
};

#[cfg(windows)]
pub fn platform_protector() -> std::sync::Arc<dyn chaos_link_core::storage::SecretProtector> {
    std::sync::Arc::new(PlatformSecretProtector)
}

#[cfg(not(windows))]
pub use crate::win32::stub::{
    detect_elevated_foreground, detect_exclusive_fullscreen, detect_os_language,
    find_legacy_inno_install, launch_elevated_self, launch_installer, open_path_in_shell,
    platform_protector, report_missing_webview, resolve_storage_paths, run_legacy_uninstaller,
    set_autostart, show_running_instance, signal_running_instance_to_quit_and_wait,
    wait_for_pid_exit, warm_up, HookService, ShutdownSignalGuard,
    StubInputBackend as PlatformInputBackend,
};
