use chaos_link_core::effects::{InputBackend, KeyCode, MouseButton, OverlayHandle};
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
};

use crate::win32::hooks::{clear_all_hook_masks_immediately, HookService, CHAOS_EXTRA_INFO};
use crate::win32::overlay::{close_all_overlays, show_flash_overlay, show_screamer_overlay};
use crate::win32::system::{ensure_cs2_foreground_win32, foreground_rejects_input};

/// Windows drops our input silently when the active window runs as administrator, so report the
/// failure instead of claiming that the effect worked. Releasing keys is never refused.
fn refuse_if_foreground_is_elevated() -> Result<(), String> {
    if foreground_rejects_input() {
        return Err("Игра запущена от имени администратора".to_string());
    }
    Ok(())
}

static PANIC_RELEASE_BACKEND: OnceLock<Arc<Win32InputBackend>> = OnceLock::new();

/// Native Windows `InputBackend` using `SendInput` with hardware scan codes,
/// low-level hooks on a dedicated Win32 thread, and topmost no-activate overlays.
///
/// Never reads or writes game memory, never injects DLLs, and never touches game files.
pub struct Win32InputBackend {
    hooks: Arc<HookService>,
    pressed: Mutex<Pressed>,
}

/// What this app is holding down right now. Only that may ever be released: an extra
/// right-button "up" opens a context menu, and an extra W "up" stops a player who is walking.
#[derive(Default)]
struct Pressed {
    keys: u64,
    left: bool,
    right: bool,
}

impl Win32InputBackend {
    pub fn new(hooks: Arc<HookService>) -> Arc<Self> {
        let backend = Arc::new(Self {
            hooks,
            pressed: Mutex::default(),
        });
        let _ = PANIC_RELEASE_BACKEND.set(Arc::clone(&backend));
        backend
    }

    /// Registers a panic hook that releases all held keys, mouse buttons, hooks, and overlays
    /// before delegating to the previous panic hook.
    pub fn install_panic_release_hook() {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            clear_all_hook_masks_immediately();
            close_all_overlays();
            if let Some(backend) = PANIC_RELEASE_BACKEND.get() {
                backend.release_all();
            }
            previous(info);
        }));
    }

    fn pressed(&self) -> MutexGuard<'_, Pressed> {
        self.pressed.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn send_single_input(input: INPUT) -> Result<(), String> {
        // SAFETY: `input` is a fully initialized `INPUT` struct whose pointer is valid
        // for the synchronous `SendInput` call.
        let sent = unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
        if sent == 0 {
            return Err(
                "SendInput was blocked (check if foreground game runs elevated)".to_string(),
            );
        }
        Ok(())
    }

    fn make_key_input(key: KeyCode, up: bool) -> INPUT {
        let flags = if up {
            KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP
        } else {
            KEYEVENTF_SCANCODE
        };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: key.scan_code(),
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: CHAOS_EXTRA_INFO,
                },
            },
        }
    }

    fn make_mouse_input(dx: i32, dy: i32, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: CHAOS_EXTRA_INFO,
                },
            },
        }
    }
}

impl InputBackend for Win32InputBackend {
    fn key_down(&self, key: KeyCode) -> Result<(), String> {
        refuse_if_foreground_is_elevated()?;
        // The lock is kept while sending, so `release_all` cannot slip in between.
        let mut pressed = self.pressed();
        Self::send_single_input(Self::make_key_input(key, false))?;
        pressed.keys |= key.bit();
        Ok(())
    }

    fn key_up(&self, key: KeyCode) -> Result<(), String> {
        let mut pressed = self.pressed();
        if pressed.keys & key.bit() == 0 {
            return Ok(());
        }
        pressed.keys &= !key.bit();
        Self::send_single_input(Self::make_key_input(key, true))
    }

    fn release_player_key(&self, key: KeyCode) -> Result<(), String> {
        let mut pressed = self.pressed();
        pressed.keys &= !key.bit();
        Self::send_single_input(Self::make_key_input(key, true))
    }

    fn mouse_move_relative(&self, dx: i32, dy: i32) -> Result<(), String> {
        refuse_if_foreground_is_elevated()?;
        Self::send_single_input(Self::make_mouse_input(dx, dy, MOUSEEVENTF_MOVE))
    }

    fn mouse_down(&self, button: MouseButton) -> Result<(), String> {
        refuse_if_foreground_is_elevated()?;
        let mut pressed = self.pressed();
        let (flag, held) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, &mut pressed.left),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, &mut pressed.right),
        };
        Self::send_single_input(Self::make_mouse_input(0, 0, flag))?;
        *held = true;
        Ok(())
    }

    fn mouse_up(&self, button: MouseButton) -> Result<(), String> {
        let mut pressed = self.pressed();
        let (flag, held) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTUP, &mut pressed.left),
            MouseButton::Right => (MOUSEEVENTF_RIGHTUP, &mut pressed.right),
        };
        if !std::mem::take(held) {
            return Ok(());
        }
        Self::send_single_input(Self::make_mouse_input(0, 0, flag))
    }

    fn apply_blocked_key_mask(&self, mask: u64) -> Result<(), String> {
        self.hooks.set_blocked_key_mask(mask);
        if mask == 0 {
            return Ok(());
        }
        refuse_if_foreground_is_elevated()
    }

    fn set_mouse_move_blocked(&self, blocked: bool) -> Result<(), String> {
        self.hooks.set_mouse_move_blocked(blocked);
        Ok(())
    }

    fn set_lmb_release_blocked(&self, blocked: bool) -> Result<(), String> {
        self.hooks.set_lmb_release_blocked(blocked);
        Ok(())
    }

    fn ensure_cs2_foreground(&self) -> Result<(), String> {
        ensure_cs2_foreground_win32()
    }

    fn show_flash_overlay(&self) -> Result<Box<dyn OverlayHandle>, String> {
        show_flash_overlay()
    }

    fn show_screamer_overlay(
        &self,
        image_path: Option<PathBuf>,
        sound_path: Option<PathBuf>,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        show_screamer_overlay(image_path, sound_path)
    }

    fn release_all(&self) {
        self.hooks.release_all_hooks();
        close_all_overlays();

        let mut guard = self.pressed();
        let pressed = std::mem::take(&mut *guard);
        let mut inputs: Vec<INPUT> = KeyCode::ALL
            .into_iter()
            .filter(|key| pressed.keys & key.bit() != 0)
            .map(|key| Self::make_key_input(key, true))
            .collect();
        if pressed.left {
            inputs.push(Self::make_mouse_input(0, 0, MOUSEEVENTF_LEFTUP));
        }
        if pressed.right {
            inputs.push(Self::make_mouse_input(0, 0, MOUSEEVENTF_RIGHTUP));
        }
        if inputs.is_empty() {
            return;
        }

        // SAFETY: `inputs` is a contiguous initialized slice of `INPUT` structs.
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            );
        }
    }
}
