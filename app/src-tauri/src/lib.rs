#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod commands;
mod controller;
mod platform;
mod tray;
mod tunnel;
mod win32;

use std::sync::Arc;
use tauri::{Manager, RunEvent, WindowEvent};

use crate::controller::AppController;
use crate::platform::{
    signal_running_instance_to_quit_and_wait, wait_for_pid_exit, ShutdownSignalGuard,
};
use crate::tray::{
    init_tray, show_or_recreate_main_window, MAIN_WINDOW_LABEL, MENU_COPY_LINK, MENU_OPEN,
    MENU_PAUSE, MENU_QUIT,
};

struct ShutdownGuardHolder(#[allow(dead_code)] Option<ShutdownSignalGuard>);

pub fn run() {
    let args: Vec<String> = std::env::args().collect();

    // Uninstaller and upgrades invoke `Chaos Link.exe --quit` to withdraw the room and exit cleanly.
    if args.iter().any(|a| a == "--quit") {
        signal_running_instance_to_quit_and_wait();
        return;
    }

    // Elevated restart passes `--wait-pid <pid>` so the new instance waits for the old one to exit.
    if let Some(pos) = args.iter().position(|a| a == "--wait-pid") {
        if let Some(pid_str) = args.get(pos + 1) {
            if let Ok(pid) = pid_str.parse::<u32>() {
                wait_for_pid_exit(pid, 12_000);
            }
        }
    }

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|a| a == "--quit") {
                if let Some(ctrl) = app.try_state::<Arc<AppController>>() {
                    let ctrl = Arc::clone(ctrl.inner());
                    tauri::async_runtime::spawn(async move {
                        ctrl.graceful_shutdown().await;
                    });
                }
                return;
            }
            if let Some(ctrl) = app.try_state::<Arc<AppController>>() {
                let _ = show_or_recreate_main_window(app, ctrl.paths());
            }
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::accept_consent,
            commands::start_room,
            commands::stop_room,
            commands::set_paused,
            commands::emergency_stop,
            commands::regenerate_password,
            commands::copy_invitation_link,
            commands::block_guest,
            commands::unblock_entry,
            commands::update_effect_config,
            commands::test_effect,
            commands::cancel_test_effect,
            commands::update_settings,
            commands::open_screamer_folder,
            commands::choose_screamer_folder,
            commands::refresh_screamer_counts,
            commands::export_diagnostics,
            commands::delete_all_data,
            commands::restart_as_administrator,
            commands::check_for_updates,
            commands::open_update_page,
            commands::run_legacy_migration,
            commands::dismiss_legacy_migration,
            commands::dismiss_corrupt_notice,
            commands::dismiss_tray_notice,
            commands::clear_journal,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let controller = AppController::initialize(handle.clone())
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

            let initial_state = controller.snapshot();

            // Register Win32 named quit-event listener for clean NSIS uninstall/upgrade shutdown.
            let ctrl_for_quit = Arc::clone(&controller);
            let guard = ShutdownSignalGuard::start_listener(Box::new(move || {
                tauri::async_runtime::spawn(async move {
                    ctrl_for_quit.graceful_shutdown().await;
                });
            }));
            app.manage(ShutdownGuardHolder(guard));
            app.manage(Arc::clone(&controller));

            let ctrl_menu = Arc::clone(&controller);
            let ctrl_open = Arc::clone(&controller);
            let _tray = init_tray(
                &handle,
                &initial_state,
                move |app_handle, id| match id {
                    MENU_OPEN => {
                        let _ = show_or_recreate_main_window(app_handle, ctrl_menu.paths());
                    }
                    MENU_PAUSE => {
                        let paused = ctrl_menu.snapshot().paused;
                        ctrl_menu.set_paused(!paused);
                    }
                    MENU_COPY_LINK => {
                        let _ = ctrl_menu.copy_invitation_link();
                    }
                    MENU_QUIT => {
                        let ctrl = Arc::clone(&ctrl_menu);
                        tauri::async_runtime::spawn(async move {
                            ctrl.graceful_shutdown().await;
                        });
                    }
                    _ => {}
                },
                move |app_handle| {
                    let _ = show_or_recreate_main_window(app_handle, ctrl_open.paths());
                },
            )?;

            // Create the main window explicitly with WebView2 data directory under
            // `%LOCALAPPDATA%\ChaosLink-data\webview` (never inside the program directory).
            let start_hidden = std::env::args().any(|a| a == "--minimized");
            if !start_hidden {
                show_or_recreate_main_window(&handle, controller.paths())?;
            }

            Ok(())
        });

    let app = match builder.build(tauri::generate_context!()) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("Failed to build Tauri application: {err}");
            return;
        }
    };

    app.run(|app_handle, event| match event {
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } if label == MAIN_WINDOW_LABEL => {
            if let Some(ctrl) = app_handle.try_state::<Arc<AppController>>() {
                if ctrl.should_close_to_tray() {
                    // Allow the WebView window to close and be destroyed to free memory while
                    // the game runs; ExitRequested below keeps the tray application alive.
                    ctrl.on_minimized_to_tray();
                } else if !ctrl.is_quitting() {
                    api.prevent_close();
                    let ctrl = Arc::clone(ctrl.inner());
                    tauri::async_runtime::spawn(async move {
                        ctrl.graceful_shutdown().await;
                    });
                }
            }
        }
        RunEvent::ExitRequested { api, .. } => {
            if let Some(ctrl) = app_handle.try_state::<Arc<AppController>>() {
                if !ctrl.is_quitting() {
                    api.prevent_exit();
                }
            }
        }
        _ => {}
    });
}
