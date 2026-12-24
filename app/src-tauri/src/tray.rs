use chaos_link_core::models::{AppState, Language, RoomStatus};
use chaos_link_core::storage::StoragePaths;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const TRAY_ID: &str = "chaos-link-tray";

/// The app's yellow. Shown before the page loads, and used for the Windows 11 title bar.
const WINDOW_COLOR: tauri::window::Color = tauri::window::Color(0xFF, 0xC8, 0x1F, 0xFF);

pub const MENU_OPEN: &str = "tray_open";
pub const MENU_STATUS: &str = "tray_status";
pub const MENU_PAUSE: &str = "tray_pause";
pub const MENU_COPY_LINK: &str = "tray_copy_link";
pub const MENU_QUIT: &str = "tray_quit";

#[derive(Clone, PartialEq, Eq)]
struct TrayLabels {
    open: &'static str,
    status: String,
    pause: &'static str,
    copy_link: &'static str,
    quit: &'static str,
    can_pause: bool,
    can_copy: bool,
}

/// What the tray menu currently shows, so it is rebuilt only when something visible changed.
/// Replacing the menu while the user has it open would close it under the cursor.
static SHOWN_LABELS: Mutex<Option<TrayLabels>> = Mutex::new(None);

fn labels_for(state: &AppState) -> TrayLabels {
    let ru = state.settings.language == Language::Ru;
    let status = match &state.room_status {
        RoomStatus::Stopped => {
            if ru {
                "Статус: остановлена".to_string()
            } else {
                "Status: Stopped".to_string()
            }
        }
        RoomStatus::Starting { .. } => {
            if ru {
                "Статус: запуск…".to_string()
            } else {
                "Status: Starting…".to_string()
            }
        }
        RoomStatus::Online { .. } => {
            let code = state.invitation.room_code.as_deref().unwrap_or("—");
            if state.paused {
                if ru {
                    format!("Статус: на паузе ({code})")
                } else {
                    format!("Status: Paused ({code})")
                }
            } else if ru {
                format!("Статус: онлайн ({code})")
            } else {
                format!("Status: Online ({code})")
            }
        }
        RoomStatus::Reconnecting { .. } => {
            if ru {
                "Статус: переподключение…".to_string()
            } else {
                "Status: Reconnecting…".to_string()
            }
        }
        RoomStatus::Error { .. } => {
            if ru {
                "Статус: ошибка".to_string()
            } else {
                "Status: Error".to_string()
            }
        }
    };

    TrayLabels {
        open: if ru {
            "Открыть Chaos Link"
        } else {
            "Open Chaos Link"
        },
        status,
        pause: if state.paused {
            if ru {
                "Продолжить комнату"
            } else {
                "Resume room"
            }
        } else if ru {
            "Пауза комнаты"
        } else {
            "Pause room"
        },
        copy_link: if ru {
            "Скопировать ссылку"
        } else {
            "Copy invitation link"
        },
        quit: if ru { "Выход" } else { "Quit" },
        can_pause: matches!(state.room_status, RoomStatus::Online { .. }),
        can_copy: state.invitation.invitation_url.is_some(),
    }
}

fn build_tray_menu(app: &AppHandle, labels: &TrayLabels) -> tauri::Result<Menu<tauri::Wry>> {
    let open_item = MenuItem::with_id(app, MENU_OPEN, labels.open, true, None::<&str>)?;
    let status_item = MenuItem::with_id(app, MENU_STATUS, &labels.status, false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let pause_item = MenuItem::with_id(
        app,
        MENU_PAUSE,
        labels.pause,
        labels.can_pause,
        None::<&str>,
    )?;
    let copy_item = MenuItem::with_id(
        app,
        MENU_COPY_LINK,
        labels.copy_link,
        labels.can_copy,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, labels.quit, true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &open_item,
            &status_item,
            &sep1,
            &pause_item,
            &copy_item,
            &sep2,
            &quit_item,
        ],
    )
}

pub fn init_tray(
    app: &AppHandle,
    initial_state: &AppState,
    on_menu: impl Fn(&AppHandle, &str) + Send + Sync + 'static,
    on_open: impl Fn(&AppHandle) + Send + Sync + 'static,
) -> tauri::Result<TrayIcon> {
    let menu = build_tray_menu(app, &labels_for(initial_state))?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Chaos Link")
        .show_menu_on_left_click(false)
        .on_menu_event(move |app_handle, event| {
            on_menu(app_handle, event.id.as_ref());
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                on_open(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)
}

pub fn refresh_tray_menu(app: &AppHandle, state: &AppState) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let labels = labels_for(state);
        {
            let mut shown = match SHOWN_LABELS.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if shown.as_ref() == Some(&labels) {
                return;
            }
            *shown = Some(labels.clone());
        }
        if let Ok(menu) = build_tray_menu(app, &labels) {
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(format!("Chaos Link. {}", labels.status)));
    }
}

/// Opens the main window from a tray click, a menu item or another process.
///
/// Creating a WebView2 window directly inside those callbacks deadlocks on Windows, because they
/// run on the event loop that the new window waits for. A short-lived thread avoids that.
pub fn open_main_window(app: &AppHandle, paths: &StoragePaths) {
    let app = app.clone();
    let paths = paths.clone();
    std::thread::spawn(move || {
        let _ = show_or_recreate_main_window(&app, &paths);
    });
}

/// Shows the existing main WebView window or recreates it from scratch using the configured
/// WebView2 data directory (`%LOCALAPPDATA%\ChaosLink-data\webview`).
pub fn show_or_recreate_main_window(app: &AppHandle, paths: &StoragePaths) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    let webview_dir = paths.webview_dir();
    let _ = std::fs::create_dir_all(&webview_dir);

    let builder =
        WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, WebviewUrl::App("index.html".into()))
            .title("Chaos Link")
            .inner_size(1040.0, 740.0)
            .min_inner_size(760.0, 560.0)
            .background_color(WINDOW_COLOR)
            .data_directory(webview_dir);

    let window = builder.build()?;
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        crate::platform::paint_title_bar(hwnd.0 as isize, WINDOW_COLOR);
    }
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}
