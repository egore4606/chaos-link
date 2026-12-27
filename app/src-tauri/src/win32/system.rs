use chaos_link_core::keys::{read_game_config, GameConfig};
use chaos_link_core::migration::LEGACY_UNINSTALL_SUBKEY;
use chaos_link_core::models::{ElevatedStatus, Language};
use chaos_link_core::storage::StoragePaths;
use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, BOOL, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, FALSE,
    HANDLE, HWND, LPARAM, MAX_PATH, RECT, TRUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, OpenEventW, OpenMutexW, OpenProcess,
    OpenProcessToken, QueryFullProcessImageNameW, ReleaseMutex, SetEvent, WaitForSingleObject,
    CREATE_NO_WINDOW, EVENT_MODIFY_STATE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, GetCursorInfo, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, MessageBoxW, SetForegroundWindow,
    CURSORINFO, CURSOR_SHOWING, GWL_EXSTYLE, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO,
    SW_SHOWNORMAL, WS_EX_TOPMOST,
};

const AUTOSTART_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "ChaosLink";
const QUIT_EVENT_NAME: &str = r"Local\ChaosLinkQuitEvent_v1";
const SHOW_EVENT_NAME: &str = r"Local\ChaosLinkShowEvent_v1";
const RUNNING_MUTEX_NAME: &str = r"Local\ChaosLinkRunningMutex_v1";

/// Process id of an elevated CS2 seen earlier. The warning has to stay while the user switches
/// from the game to our window to read it.
static ELEVATED_GAME_PID: AtomicU32 = AtomicU32::new(0);
/// Process id of a CS2 that owned the whole screen when it was last in front.
static FULLSCREEN_GAME_PID: AtomicU32 = AtomicU32::new(0);

/// Whether Windows would ignore key presses right now, because the active window has more rights.
pub fn foreground_rejects_input() -> bool {
    inspect_foreground().foreground_is_elevated
}

/// Finds out whether a window belongs to the game in exclusive full screen. Windows then shows
/// nothing above it. DirectX makes such a window topmost, a borderless one is not.
pub fn exclusive_fullscreen_window() -> Option<HWND> {
    // SAFETY: Only reads the state of the foreground window into local variables.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let mut state = 0;
        if SHQueryUserNotificationState(&mut state) == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN {
            return Some(hwnd);
        }
        let topmost = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
        if !topmost || !process_name_by_id(pid).as_deref().is_some_and(is_cs2) {
            return None;
        }
        let mut window: RECT = std::mem::zeroed();
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let known =
            GetWindowRect(hwnd, &mut window) != 0 && GetMonitorInfoW(monitor, &mut info) != 0;
        let covers = window.left <= info.rcMonitor.left
            && window.top <= info.rcMonitor.top
            && window.right >= info.rcMonitor.right
            && window.bottom >= info.rcMonitor.bottom;
        (known && covers).then_some(hwnd)
    }
}

/// For the notice in our own window: remembers the answer while the player reads it.
pub fn detect_exclusive_fullscreen() -> bool {
    // SAFETY: Reads the foreground window and its process id.
    let pid = unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        pid
    };
    let is_game = process_name_by_id(pid).as_deref().is_some_and(is_cs2);
    if is_game {
        let full = exclusive_fullscreen_window().is_some();
        FULLSCREEN_GAME_PID.store(if full { pid } else { 0 }, Ordering::Relaxed);
        return full;
    }
    let known = FULLSCREEN_GAME_PID.load(Ordering::Relaxed);
    known != 0 && process_name_by_id(known).as_deref().is_some_and(is_cs2)
}

pub fn to_wide(s: &str) -> Vec<u16> {
    OsString::from(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn path_to_wide(p: &Path) -> Vec<u16> {
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Picks Russian, Ukrainian or English from the current Windows user's UI language.
pub fn detect_windows_language() -> Language {
    // SAFETY: `GetUserDefaultUILanguage` takes no pointers and returns a LANGID.
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    match lang_id & 0x03FF {
        0x19 => Language::Ru, // LANG_RUSSIAN
        0x22 => Language::Uk, // LANG_UKRAINIAN
        _ => Language::En,
    }
}

/// Resolves `%APPDATA%\ChaosLink` (settings/secrets/screamers) and `%LOCALAPPDATA%\ChaosLink-data`
/// (logs and WebView2 data). Neither collides with the old Inno install at `%LOCALAPPDATA%\ChaosLink`.
pub fn resolve_storage_paths() -> Result<StoragePaths, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "APPDATA environment variable is not set".to_string())?;
    let local_appdata = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "LOCALAPPDATA environment variable is not set".to_string())?;
    Ok(StoragePaths::new(
        appdata.join("ChaosLink"),
        local_appdata.join("ChaosLink-data"),
    ))
}

/// Checks whether Chaos Link itself is running elevated (administrator token).
pub fn is_current_process_elevated() -> bool {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle; `token` receives an owned handle
    // that we close below before returning.
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if ok == 0 || token.is_null() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut returned = 0u32;
    // SAFETY: `token` is a valid token handle, `elevation` is a properly aligned output struct.
    let query_ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    // SAFETY: `token` was opened by `OpenProcessToken` and is closed once here.
    unsafe {
        CloseHandle(token);
    }
    query_ok != 0 && elevation.TokenIsElevated != 0
}

fn process_image_basename(process_handle: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; MAX_PATH as usize * 4];
    let mut len = buf.len() as u32;
    // SAFETY: `process_handle` is a valid handle with `PROCESS_QUERY_LIMITED_INFORMATION`,
    // and `buf` has capacity `len` u16 elements.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            process_handle,
            PROCESS_NAME_WIN32,
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if ok == 0 || len == 0 {
        return None;
    }
    let full = OsString::from_wide(&buf[..len as usize]);
    Path::new(&full)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
}

fn is_ignored_system_process(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "explorer.exe"
            | "searchhost.exe"
            | "searchapp.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "lockapp.exe"
            | "applicationframehost.exe"
            | "systemsettings.exe"
            | "dwm.exe"
            | "taskmgr.exe"
            | "consent.exe"
            | "csrss.exe"
            | "textinputhost.exe"
    )
}

/// Detects whether the current foreground application is running elevated while Chaos Link
/// is running at standard (medium) integrity, which would cause Windows UIPI to ignore `SendInput`.
pub fn detect_elevated_foreground() -> ElevatedStatus {
    let now = inspect_foreground();
    if now.app_is_elevated || now.foreground_is_elevated {
        return now;
    }
    let pid = ELEVATED_GAME_PID.load(Ordering::Relaxed);
    if pid != 0 && process_name_by_id(pid).as_deref().is_some_and(is_cs2) {
        return ElevatedStatus {
            app_is_elevated: false,
            foreground_is_elevated: true,
            foreground_process: Some("cs2.exe".to_string()),
        };
    }
    ELEVATED_GAME_PID.store(0, Ordering::Relaxed);
    now
}

fn is_cs2(name: &str) -> bool {
    name.eq_ignore_ascii_case("cs2.exe")
}

fn process_name_by_id(pid: u32) -> Option<String> {
    // SAFETY: Opens the process only for a limited metadata query and closes it once.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if handle.is_null() {
            return None;
        }
        let name = process_image_basename(handle);
        CloseHandle(handle);
        name
    }
}

fn inspect_foreground() -> ElevatedStatus {
    let app_is_elevated = is_current_process_elevated();
    if app_is_elevated {
        return ElevatedStatus {
            app_is_elevated: true,
            foreground_is_elevated: false,
            foreground_process: None,
        };
    }

    // SAFETY: `GetForegroundWindow` returns a window handle or null; no memory safety invariants.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() {
        return ElevatedStatus::default();
    }

    let mut pid = 0u32;
    // SAFETY: `pid` is a valid stack output pointer.
    unsafe {
        GetWindowThreadProcessId(fg, &mut pid);
    }
    if pid == 0 || pid == std::process::id() {
        return ElevatedStatus::default();
    }

    // SAFETY: Opens target process only for limited metadata query (no memory read/write).
    let proc_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid) };
    if proc_handle.is_null() {
        // SAFETY: `GetLastError` reads the calling thread's error slot.
        let err = unsafe { GetLastError() };
        if err == ERROR_ACCESS_DENIED {
            return ElevatedStatus {
                app_is_elevated: false,
                foreground_is_elevated: true,
                foreground_process: None,
            };
        }
        return ElevatedStatus::default();
    }

    let process_name = process_image_basename(proc_handle);
    if process_name
        .as_deref()
        .is_some_and(is_ignored_system_process)
    {
        // SAFETY: `proc_handle` is closed once on every return path.
        unsafe {
            CloseHandle(proc_handle);
        }
        return ElevatedStatus::default();
    }

    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: Querying token metadata only; no game memory or files are touched.
    let tok_ok = unsafe { OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token) };
    let elevated = if tok_ok == 0 || token.is_null() {
        // SAFETY: `GetLastError` reads the calling thread's error slot.
        let err = unsafe { GetLastError() };
        err == ERROR_ACCESS_DENIED
    } else {
        let mut info = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned = 0u32;
        // SAFETY: `token` is valid and `info` is a stack struct of exact size.
        let q_ok = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                (&mut info as *mut TOKEN_ELEVATION).cast(),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            )
        };
        // SAFETY: `token` is closed once here.
        unsafe {
            CloseHandle(token);
        }
        q_ok != 0 && info.TokenIsElevated != 0
    };

    // SAFETY: `proc_handle` is closed once here.
    unsafe {
        CloseHandle(proc_handle);
    }

    if process_name.as_deref().is_some_and(is_cs2) {
        ELEVATED_GAME_PID.store(if elevated { pid } else { 0 }, Ordering::Relaxed);
    }

    ElevatedStatus {
        app_is_elevated: false,
        foreground_is_elevated: elevated,
        foreground_process: if elevated { process_name } else { None },
    }
}

/// Launches a new elevated instance via UAC (`ShellExecuteW` with `"runas"`) passing
/// `--wait-pid <current_pid>` so the new instance waits for this process to exit cleanly.
pub fn launch_elevated_self() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    let verb = to_wide("runas");
    let file = path_to_wide(&exe);
    let params = to_wide(&format!(
        "--elevated-restart --wait-pid {}",
        std::process::id()
    ));

    // SAFETY: All wide string pointers are valid NUL-terminated UTF-16 buffers for the call.
    let res = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as isize) <= 32 {
        return Err(format!(
            "ShellExecuteW(runas) failed or cancelled (code {})",
            res as isize
        ));
    }
    Ok(())
}

/// Starts the downloaded installer: it shows only its progress (`/P`), replaces the files
/// (`/UPDATE`) and starts the app again (`/R`), which then gets `app_arg`. The end-to-end test
/// in `scripts/e2e-windows.ps1` uses the same switches.
pub fn launch_installer(path: &Path, app_arg: Option<&str>) -> Result<(), String> {
    let mut command = Command::new(path);
    command.args(["/P", "/UPDATE", "/R"]);
    if let Some(arg) = app_arg {
        command.args(["/ARGS", arg]);
    }
    // Our own folder must not be the working directory of the program that replaces it.
    if let Some(dir) = path.parent() {
        command.current_dir(dir);
    }
    command
        .spawn()
        .map(drop)
        .map_err(|e| format!("Cannot start the installer: {e}"))
}

/// Waits up to `timeout_ms` for a previous instance PID to exit (used by `--wait-pid`).
pub fn wait_for_pid_exit(pid: u32, timeout_ms: u32) {
    // SAFETY: Opens the target PID strictly for `PROCESS_SYNCHRONIZE` wait.
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, FALSE, pid) };
    if handle.is_null() {
        return;
    }
    // SAFETY: `handle` is valid and closed immediately after `WaitForSingleObject`.
    unsafe {
        WaitForSingleObject(handle, timeout_ms);
        CloseHandle(handle);
    }
}

/// Enables or disables per-user autostart via `HKCU\...\Run` (no admin needed).
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let subkey = to_wide(AUTOSTART_SUBKEY);
    let value_name = to_wide(AUTOSTART_VALUE_NAME);
    let mut hkey: HKEY = ptr::null_mut();

    // SAFETY: Opens/creates `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` for write.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            ptr::null(),
            &mut hkey,
            ptr::null_mut(),
        )
    };
    if status != 0 {
        return Err(format!("RegCreateKeyExW failed with error {status}"));
    }

    let result = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // Started by Windows itself: stay in the tray instead of opening a window at every login.
        let quoted = format!("\"{}\" --minimized", exe.to_string_lossy());
        let data = to_wide(&quoted);
        // SAFETY: `hkey` is a live open registry key; `data` is valid NUL-terminated UTF-16.
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * size_of::<u16>()) as u32,
            )
        };
        if set_status == 0 {
            Ok(())
        } else {
            Err(format!("RegSetValueExW failed with error {set_status}"))
        }
    } else {
        // SAFETY: `hkey` is live; `ERROR_FILE_NOT_FOUND` means value is already absent.
        let del_status = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
        if del_status == 0 || del_status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("RegDeleteValueW failed with error {del_status}"))
        }
    };

    // SAFETY: `hkey` is closed once here.
    unsafe {
        RegCloseKey(hkey);
    }
    result
}

fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let subkey_w = to_wide(subkey);
    let value_w = to_wide(value_name);
    let mut hkey: HKEY = ptr::null_mut();
    let mut reg_type = 0u32;
    let mut value = 0u32;
    let mut byte_len = size_of::<u32>() as u32;
    // SAFETY: The key is opened read-only and closed again, and `byte_len` says how much room
    // `value` has.
    let status = unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let status = RegQueryValueExW(
            hkey,
            value_w.as_ptr(),
            ptr::null(),
            &mut reg_type,
            ptr::from_mut(&mut value).cast(),
            &mut byte_len,
        );
        RegCloseKey(hkey);
        status
    };
    (status == 0 && reg_type == REG_DWORD).then_some(value)
}

fn read_hkcu_string(subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = to_wide(subkey);
    let value_w = to_wide(value_name);
    let mut hkey: HKEY = ptr::null_mut();

    // SAFETY: Opens HKCU subkey read-only.
    let open =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if open != 0 || hkey.is_null() {
        return None;
    }

    let mut reg_type = 0u32;
    let mut byte_len = 0u32;
    // SAFETY: First call queries required buffer size only.
    let size_res = unsafe {
        RegQueryValueExW(
            hkey,
            value_w.as_ptr(),
            ptr::null(),
            &mut reg_type,
            ptr::null_mut(),
            &mut byte_len,
        )
    };
    if size_res != 0 || byte_len == 0 || reg_type != REG_SZ {
        // SAFETY: Close open key on early return.
        unsafe {
            RegCloseKey(hkey);
        }
        return None;
    }

    let u16_len = (byte_len as usize).div_ceil(2);
    let mut buf = vec![0u16; u16_len];
    let mut actual_bytes = (buf.len() * 2) as u32;
    // SAFETY: `buf` is large enough for `actual_bytes` bytes.
    let read_res = unsafe {
        RegQueryValueExW(
            hkey,
            value_w.as_ptr(),
            ptr::null(),
            &mut reg_type,
            buf.as_mut_ptr().cast(),
            &mut actual_bytes,
        )
    };
    // SAFETY: Close open registry key.
    unsafe {
        RegCloseKey(hkey);
    }
    if read_res != 0 {
        return None;
    }
    let chars = (actual_bytes as usize) / 2;
    let slice = &buf[..chars.min(buf.len())];
    let trimmed = slice
        .iter()
        .position(|&c| c == 0)
        .map(|pos| &slice[..pos])
        .unwrap_or(slice);
    Some(OsString::from_wide(trimmed).to_string_lossy().to_string())
}

fn parse_exe_from_uninstall_string(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        Some(PathBuf::from(&rest[..end]))
    } else {
        let first = trimmed.split_whitespace().next()?;
        Some(PathBuf::from(first))
    }
}

/// Searches HKCU Uninstall registry key `{3B8EE932-A6B7-4B20-96F0-11CB4DA6A62A}_is1` and
/// `%LOCALAPPDATA%\ChaosLink` for the legacy Inno Setup installation.
pub fn find_legacy_inno_install() -> Option<(PathBuf, Option<PathBuf>)> {
    let reg_dir = read_hkcu_string(LEGACY_UNINSTALL_SUBKEY, "InstallLocation")
        .or_else(|| read_hkcu_string(LEGACY_UNINSTALL_SUBKEY, "Inno Setup: App Path"))
        .map(|s| PathBuf::from(s.trim().trim_end_matches('\\')));

    let reg_uninstaller = read_hkcu_string(LEGACY_UNINSTALL_SUBKEY, "UninstallString")
        .or_else(|| read_hkcu_string(LEGACY_UNINSTALL_SUBKEY, "QuietUninstallString"))
        .and_then(|s| parse_exe_from_uninstall_string(&s));

    if let Some(dir) = reg_dir {
        if dir.is_dir() {
            return Some((dir, reg_uninstaller));
        }
    }

    let fallback = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("ChaosLink"))?;
    if fallback.is_dir() {
        Some((fallback, reg_uninstaller))
    } else {
        None
    }
}

/// Runs the legacy Inno Setup uninstaller silently and waits for it to finish.
pub fn run_legacy_uninstaller(uninstaller_path: &Path) -> Result<(), String> {
    let mut child = Command::new(uninstaller_path)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to start legacy uninstaller: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                return Err(format!(
                    "Legacy uninstaller exited with code {:?}",
                    status.code()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(format!("Failed waiting for legacy uninstaller: {e}")),
        }
    }
    Err("Legacy uninstaller did not finish within 60 seconds".to_string())
}

pub fn open_path_in_shell(target: &str) -> Result<(), String> {
    let verb = to_wide("open");
    let file = to_wide(target);
    // SAFETY: `verb` and `file` are valid NUL-terminated UTF-16 buffers.
    let res = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as isize) <= 32 {
        return Err(format!("ShellExecuteW failed with code {}", res as isize));
    }
    Ok(())
}

/// Explains why no window can appear when Microsoft Edge WebView2 is missing or broken (typical
/// for Windows with Edge cut out) and offers Microsoft's own installer.
pub fn report_missing_webview() {
    let text = to_wide(match detect_windows_language() {
        Language::Ru => "Chaos Link не может показать окно: на этом компьютере нет Microsoft Edge WebView2 или он повреждён.\n\nСкачать установщик WebView2 с сайта Microsoft? Запусти скачанный файл, а потом снова открой Chaos Link.\n\nЕсли установщик откажется работать, напиши нам: github.com/egore4606/chaos-link/issues",
        Language::Uk => "Chaos Link не може показати вікно: на цьому комп’ютері немає Microsoft Edge WebView2 або його пошкоджено.\n\nЗавантажити інсталятор WebView2 із сайту Microsoft? Запусти завантажений файл, а потім знову відкрий Chaos Link.\n\nЯкщо інсталятор відмовиться працювати, напиши нам: github.com/egore4606/chaos-link/issues",
        Language::En => "Chaos Link cannot show its window: Microsoft Edge WebView2 is missing or damaged on this computer.\n\nDownload the WebView2 installer from Microsoft? Run the downloaded file, then open Chaos Link again.\n\nIf the installer refuses, tell us: github.com/egore4606/chaos-link/issues",
    });
    let title = to_wide("Chaos Link");
    // SAFETY: `text` and `title` are valid NUL-terminated UTF-16 buffers for the call.
    let answer = unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    };
    if answer == IDYES {
        let _ = open_path_in_shell("https://go.microsoft.com/fwlink/p/?LinkId=2124703");
    }
}

/// CS2 hides the cursor while the player looks around and shows it over the buy menu and every
/// other menu.
pub fn cursor_is_visible() -> bool {
    // SAFETY: `CURSORINFO` is plain data, filled in by the call after `cbSize` says how big it is.
    unsafe {
        let mut info: CURSORINFO = std::mem::zeroed();
        info.cbSize = size_of::<CURSORINFO>() as u32;
        GetCursorInfo(&mut info) != 0 && info.flags & CURSOR_SHOWING != 0 && !info.hCursor.is_null()
    }
}

/// The player's own keys in CS2, or the usual ones if the files are not there. Reads the settings
/// only, never the game itself, and changes nothing.
pub fn player_game_config() -> GameConfig {
    let player = read_hkcu_dword(r"Software\Valve\Steam\ActiveProcess", "ActiveUser");
    read_hkcu_string(r"Software\Valve\Steam", "SteamPath")
        .and_then(|steam| read_game_config(Path::new(&steam), player))
        .unwrap_or_default()
}

/// Finds a visible top-level window belonging to `cs2.exe` using `EnumWindows` and
/// `QueryFullProcessImageNameW` (never opens game memory or touches game files).
pub fn ensure_cs2_foreground_win32() -> Result<(), String> {
    struct SearchState {
        found: HWND,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to `SearchState` on the caller's stack for the
        // synchronous duration of `EnumWindows`.
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return TRUE;
        }
        let mut pid = 0u32;
        // SAFETY: `pid` is a valid stack pointer.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid == 0 {
            return TRUE;
        }
        // SAFETY: Opens process with `PROCESS_QUERY_LIMITED_INFORMATION` only to read exe name.
        let proc_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid) };
        if proc_handle.is_null() {
            return TRUE;
        }
        let is_cs2 = process_image_basename(proc_handle)
            .is_some_and(|name| name.eq_ignore_ascii_case("cs2.exe"));
        // SAFETY: Handle closed immediately.
        unsafe {
            CloseHandle(proc_handle);
        }
        if is_cs2 {
            // SAFETY: `lparam` is a valid mutable pointer to `SearchState`.
            let state = unsafe { &mut *(lparam as *mut SearchState) };
            state.found = hwnd;
            return FALSE; // stop enumerating
        }
        TRUE
    }

    let mut state = SearchState {
        found: ptr::null_mut(),
    };
    // SAFETY: `enum_proc` runs synchronously inside `EnumWindows` while `state` is alive.
    unsafe {
        EnumWindows(Some(enum_proc), (&mut state as *mut SearchState) as LPARAM);
    }

    if state.found.is_null() {
        return Err("Процесс cs2.exe не найден".to_string());
    }

    // SAFETY: `GetForegroundWindow` returns the current foreground HWND.
    if unsafe { GetForegroundWindow() } != state.found {
        // SAFETY: `state.found` is a top-level window discovered above.
        unsafe {
            SetForegroundWindow(state.found);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            // SAFETY: Polling foreground HWND.
            if unsafe { GetForegroundWindow() } == state.found {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        return Err("Не удалось активировать окно CS2".to_string());
    }

    Ok(())
}

/// Colours the Windows 11 title bar like the app. Older Windows ignores the request.
pub fn paint_title_bar(hwnd: isize, color: tauri::window::Color) {
    // COLORREF is 0x00BBGGRR.
    let value = u32::from(color.0) | (u32::from(color.1) << 8) | (u32::from(color.2) << 16);
    for attribute in [DWMWA_CAPTION_COLOR, DWMWA_BORDER_COLOR] {
        // SAFETY: `hwnd` is our own live window and `value` outlives the synchronous call.
        unsafe {
            DwmSetWindowAttribute(
                hwnd as HWND,
                attribute as u32,
                (&value as *const u32).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
}

/// Security for our named mutex and events: programs of the signed-in user may open them even
/// when this copy runs as administrator. Otherwise the uninstaller could not ask it to quit.
struct SharedObjectSecurity {
    descriptor: PSECURITY_DESCRIPTOR,
}

impl SharedObjectSecurity {
    fn new() -> Self {
        let sddl = to_wide("D:(A;;GA;;;IU)(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NW;;;ME)");
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated; on success the descriptor is ours to free.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            );
        }
        Self { descriptor }
    }

    /// A null descriptor simply means the Windows default.
    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor,
            bInheritHandle: FALSE,
        }
    }
}

impl Drop for SharedObjectSecurity {
    fn drop(&mut self) {
        if !self.descriptor.is_null() {
            // SAFETY: Allocated by the conversion above and freed once.
            unsafe {
                LocalFree(self.descriptor);
            }
        }
    }
}

/// Holds the running-instance mutex and quit event so `"Chaos Link.exe" --quit` (used by
/// the NSIS uninstaller and upgrades) can request a clean shutdown and wait until the room
/// is withdrawn and the process fully exits.
pub struct ShutdownSignalGuard {
    mutex_handle: HANDLE,
    event_handle: HANDLE,
    stopping: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

// SAFETY: Win32 kernel mutex/event handles are thread-safe kernel objects owned uniquely here.
unsafe impl Send for ShutdownSignalGuard {}
// SAFETY: Win32 kernel handles can be shared across threads.
unsafe impl Sync for ShutdownSignalGuard {}

impl ShutdownSignalGuard {
    pub fn start_listener(
        on_quit: Box<dyn FnOnce() + Send + 'static>,
        on_show: Box<dyn Fn() + Send + 'static>,
    ) -> Option<Self> {
        let security = SharedObjectSecurity::new();
        let attributes = security.attributes();
        let mutex_name = to_wide(RUNNING_MUTEX_NAME);
        let event_name = to_wide(QUIT_EVENT_NAME);

        // SAFETY: Creates a named mutex held for the lifetime of this running instance.
        let mutex_handle = unsafe { CreateMutexW(&attributes, TRUE, mutex_name.as_ptr()) };
        if mutex_handle.is_null() {
            return None;
        }
        // SAFETY: Creates a manual-reset named event initially nonsignaled.
        let event_handle = unsafe { CreateEventW(&attributes, TRUE, FALSE, event_name.as_ptr()) };
        if event_handle.is_null() {
            // SAFETY: Close mutex on failure.
            unsafe {
                ReleaseMutex(mutex_handle);
                CloseHandle(mutex_handle);
            }
            return None;
        }

        let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopping_thread = std::sync::Arc::clone(&stopping);
        let wait_event = event_handle as usize;
        let _ = std::thread::Builder::new()
            .name("chaos-quit-signal".to_string())
            .spawn(move || {
                // SAFETY: `wait_event` is the live event handle created above. We wait until
                // `--quit` signals it (or `ShutdownSignalGuard::drop` signals it on normal exit).
                let waited = unsafe { WaitForSingleObject(wait_event as HANDLE, u32::MAX) };
                if waited == WAIT_OBJECT_0
                    && !stopping_thread.load(std::sync::atomic::Ordering::SeqCst)
                {
                    on_quit();
                }
            });

        let show_name = to_wide(SHOW_EVENT_NAME);
        // SAFETY: Creates an auto-reset event that another launch signals to open our window.
        let show_event = unsafe { CreateEventW(&attributes, FALSE, FALSE, show_name.as_ptr()) };
        if !show_event.is_null() {
            let show_event = show_event as usize;
            let _ = std::thread::Builder::new()
                .name("chaos-show-signal".to_string())
                .spawn(move || loop {
                    // SAFETY: The handle is owned by this thread and lives until the process ends.
                    let waited = unsafe { WaitForSingleObject(show_event as HANDLE, u32::MAX) };
                    if waited != WAIT_OBJECT_0 {
                        break;
                    }
                    on_show();
                });
        }

        Some(Self {
            mutex_handle,
            event_handle,
            stopping,
        })
    }
}

impl Drop for ShutdownSignalGuard {
    fn drop(&mut self) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::SeqCst);
        // SAFETY: Release mutex so any `--quit` waiter wakes immediately, then close handles.
        unsafe {
            if !self.mutex_handle.is_null() {
                ReleaseMutex(self.mutex_handle);
                CloseHandle(self.mutex_handle);
                self.mutex_handle = ptr::null_mut();
            }
            if !self.event_handle.is_null() {
                SetEvent(self.event_handle);
                CloseHandle(self.event_handle);
                self.event_handle = ptr::null_mut();
            }
        }
    }
}

/// Asks a copy that is already running to open its window. Returns `false` if there is none.
pub fn show_running_instance() -> bool {
    let mutex_name = to_wide(RUNNING_MUTEX_NAME);
    let show_name = to_wide(SHOW_EVENT_NAME);
    // SAFETY: Opens named objects of a running copy, signals it and closes every handle once.
    unsafe {
        let mutex = OpenMutexW(PROCESS_SYNCHRONIZE, FALSE, mutex_name.as_ptr());
        if mutex.is_null() {
            return false;
        }
        CloseHandle(mutex);
        let event = OpenEventW(EVENT_MODIFY_STATE, FALSE, show_name.as_ptr());
        if event.is_null() {
            return false;
        }
        AllowSetForegroundWindow(u32::MAX); // ASFW_ANY
        SetEvent(event);
        CloseHandle(event);
    }
    true
}

/// Invoked when the executable starts with `--quit`: signals any running Chaos Link instance
/// to perform a clean shutdown (withdrawing the room from the website) and waits up to 15s
/// for it to release its running mutex and exit.
pub fn signal_running_instance_to_quit_and_wait() {
    let event_name = to_wide(QUIT_EVENT_NAME);
    // SAFETY: Opens existing quit event if an instance is running.
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, FALSE, event_name.as_ptr()) };
    if event.is_null() {
        return;
    }
    // SAFETY: Signals the running instance to shut down cleanly and closes our handle.
    unsafe {
        SetEvent(event);
        CloseHandle(event);
    }

    let mutex_name = to_wide(RUNNING_MUTEX_NAME);
    // SAFETY: Waits for the running instance to release the mutex (or terminate cleanly).
    let mutex = unsafe { OpenMutexW(PROCESS_SYNCHRONIZE, FALSE, mutex_name.as_ptr()) };
    if !mutex.is_null() {
        // SAFETY: Wait up to 15 seconds for clean website withdrawal + exit.
        unsafe {
            let res = WaitForSingleObject(mutex, 15_000);
            if res == WAIT_OBJECT_0 {
                ReleaseMutex(mutex);
            }
            CloseHandle(mutex);
        }
    }
    // Small grace window so the OS finishes closing executable file handles before NSIS deletes it.
    std::thread::sleep(Duration::from_millis(300));
}
