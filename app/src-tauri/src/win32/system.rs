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
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, FALSE, HANDLE,
    HWND, LPARAM, MAX_PATH, TRUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, OpenEventW, OpenMutexW, OpenProcess,
    OpenProcessToken, QueryFullProcessImageNameW, ReleaseMutex, SetEvent, WaitForSingleObject,
    CREATE_NO_WINDOW, EVENT_MODIFY_STATE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
    SetForegroundWindow, SW_SHOWNORMAL,
};

const AUTOSTART_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "ChaosLink";
const QUIT_EVENT_NAME: &str = r"Local\ChaosLinkQuitEvent_v1";
const RUNNING_MUTEX_NAME: &str = r"Local\ChaosLinkRunningMutex_v1";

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

/// Detects Russian vs English from the current Windows user's UI language.
pub fn detect_windows_language() -> Language {
    // SAFETY: `GetUserDefaultUILanguage` takes no pointers and returns a LANGID.
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    let primary_lang = lang_id & 0x03FF;
    if primary_lang == 0x19 {
        // LANG_RUSSIAN
        Language::Ru
    } else {
        Language::En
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
        let quoted = format!("\"{}\"", exe.to_string_lossy());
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
    pub fn start_listener(on_quit: Box<dyn FnOnce() + Send + 'static>) -> Option<Self> {
        let mutex_name = to_wide(RUNNING_MUTEX_NAME);
        let event_name = to_wide(QUIT_EVENT_NAME);

        // SAFETY: Creates a named mutex held for the lifetime of this running instance.
        let mutex_handle = unsafe { CreateMutexW(ptr::null(), TRUE, mutex_name.as_ptr()) };
        if mutex_handle.is_null() {
            return None;
        }
        // SAFETY: Creates a manual-reset named event initially nonsignaled.
        let event_handle = unsafe { CreateEventW(ptr::null(), TRUE, FALSE, event_name.as_ptr()) };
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
