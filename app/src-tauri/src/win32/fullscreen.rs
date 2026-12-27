//! Exclusive full screen: Windows shows no other window above such a game. To show something
//! anyway the game is minimized for a moment and then brought back. Nothing inside it is touched.

use std::ptr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTOPRIMARY};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsIconic, IsWindow, SetForegroundWindow, ShowWindowAsync, SW_MINIMIZE, SW_RESTORE,
};

use crate::win32::system::exclusive_fullscreen_window;

/// The longest wait for the game to leave the screen.
const MINIMIZE_TIMEOUT: Duration = Duration::from_millis(1200);
/// The desktop needs a moment to get its own resolution back.
const SETTLE: Duration = Duration::from_millis(120);

struct Suspended {
    game: usize,
    monitor: usize,
    users: usize,
}

static SUSPENDED: Mutex<Option<Suspended>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Suspended>> {
    match SUSPENDED.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Keeps the game minimized. The last one to go brings the game back.
pub struct GameSuspension {
    monitor: usize,
}

impl GameSuspension {
    /// `None` when the game does not own the screen, which is the normal case.
    pub fn begin() -> Option<Self> {
        let mut slot = lock();
        if let Some(current) = slot.as_mut() {
            current.users += 1;
            return Some(Self {
                monitor: current.monitor,
            });
        }
        let game = exclusive_fullscreen_window()?;
        // SAFETY: Works on a window handle that Windows has just returned; a stale one is
        // rejected by these calls.
        let monitor = unsafe {
            let monitor = MonitorFromWindow(game, MONITOR_DEFAULTTOPRIMARY);
            ShowWindowAsync(game, SW_MINIMIZE);
            let started = Instant::now();
            while IsIconic(game) == 0 && started.elapsed() < MINIMIZE_TIMEOUT {
                std::thread::sleep(Duration::from_millis(15));
            }
            monitor as usize
        };
        std::thread::sleep(SETTLE);
        *slot = Some(Suspended {
            game: game as usize,
            monitor,
            users: 1,
        });
        Some(Self { monitor })
    }

    pub fn monitor(&self) -> *mut core::ffi::c_void {
        self.monitor as *mut core::ffi::c_void
    }
}

impl Drop for GameSuspension {
    fn drop(&mut self) {
        let mut slot = lock();
        let Some(current) = slot.as_mut() else {
            return;
        };
        current.users -= 1;
        if current.users > 0 {
            return;
        }
        let game = current.game as HWND;
        *slot = None;
        // SAFETY: Only acts if the game window still exists.
        unsafe {
            if IsWindow(game) != 0 {
                ShowWindowAsync(game, SW_RESTORE);
                take_foreground(game);
            }
        }
    }
}

/// Windows lets only the program with the latest input change the active window, so an empty
/// mouse event goes first.
pub fn take_foreground(hwnd: HWND) {
    // SAFETY: An all-zero mouse event is valid and moves nothing.
    unsafe {
        let mut input: INPUT = std::mem::zeroed();
        input.r#type = INPUT_MOUSE;
        SendInput(1, ptr::from_ref(&input), size_of::<INPUT>() as i32);
        SetForegroundWindow(hwnd);
    }
}

/// For effects that make sense only while the game stays visible.
pub fn refuse_in_exclusive_fullscreen() -> Result<(), String> {
    if lock().is_some() || exclusive_fullscreen_window().is_some() {
        return Err("Игра в полноэкранном режиме. Выберите «Полноэкранный в окне»".to_string());
    }
    Ok(())
}
