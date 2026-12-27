use chaos_link_core::effects::{InputBackend, KeyCode, Message, MouseButton, OverlayHandle};
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, VK_CONTROL, VK_LBUTTON, VK_MBUTTON,
    VK_MENU, VK_RBUTTON, VK_SHIFT,
};

use crate::win32::hooks::{clear_all_hook_masks_immediately, HookService, CHAOS_EXTRA_INFO};
use crate::win32::overlay::{
    close_all_overlays, play_footsteps, show_ad_overlay, show_flash_overlay, show_keyhole_overlay,
    show_message_overlay, show_screamer_overlay,
};
use crate::win32::roach::show_roach_overlay;
use crate::win32::system::{ensure_cs2_foreground_win32, foreground_rejects_input};

/// Windows drops our input silently when the active window runs as administrator, so report the
/// failure instead of claiming that the effect worked. Releasing keys is never refused.
fn refuse_if_foreground_is_elevated() -> Result<(), String> {
    if foreground_rejects_input() {
        return Err("Игра запущена от имени администратора".to_string());
    }
    Ok(())
}

/// A key press or release that carries our tag, so our own hook lets it through.
pub(super) fn make_key_input(key: KeyCode, up: bool) -> INPUT {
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

/// A mouse movement that carries our tag.
pub(super) fn make_mouse_move(dx: i32, dy: i32) -> INPUT {
    Win32InputBackend::make_mouse_input(dx, dy, MOUSEEVENTF_MOVE)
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

    /// Lets go of the mouse buttons that the player holds and we do not.
    fn release_player_buttons(&self) {
        let pressed = self.pressed();
        let mut inputs = Vec::new();
        Self::player_buttons(&pressed, &mut inputs);
        Self::send_all(&inputs);
    }

    fn player_buttons(pressed: &Pressed, inputs: &mut Vec<INPUT>) {
        for (vk, flag, ours) in [
            (VK_LBUTTON, MOUSEEVENTF_LEFTUP, pressed.left),
            (VK_RBUTTON, MOUSEEVENTF_RIGHTUP, pressed.right),
            (VK_MBUTTON, MOUSEEVENTF_MIDDLEUP, false),
        ] {
            // SAFETY: Reads the state of a mouse button.
            if !ours && unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000 != 0 {
                inputs.push(Self::make_mouse_input(0, 0, flag));
            }
        }
    }

    fn send_all(inputs: &[INPUT]) {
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

    /// Sends "up" for every key and mouse button that is down and that we did not press.
    fn release_what_the_player_holds(&self) {
        let pressed = self.pressed();
        let mut inputs = Vec::new();
        for vk in 0x08..0xFFu16 {
            // SAFETY: Both calls only read keyboard state and tables.
            let (down, scan) = unsafe {
                (
                    GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000 != 0,
                    MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX),
                )
            };
            // Ctrl, Shift and Alt are reported twice; the left and right ones are enough.
            if !down || scan == 0 || matches!(vk, VK_SHIFT | VK_CONTROL | VK_MENU) {
                continue;
            }
            let ours = KeyCode::from_scan_code((scan & 0xFF) as u16)
                .is_some_and(|key| pressed.keys & key.bit() != 0);
            if ours {
                continue;
            }
            let mut input = make_key_input(KeyCode::W, true);
            let extended = if scan & 0xFF00 != 0 {
                KEYEVENTF_EXTENDEDKEY
            } else {
                0
            };
            input.Anonymous.ki.wScan = (scan & 0xFF) as u16;
            input.Anonymous.ki.dwFlags = KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP | extended;
            inputs.push(input);
        }
        Self::player_buttons(&pressed, &mut inputs);
        Self::send_all(&inputs);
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
        Self::send_single_input(make_key_input(key, false))?;
        pressed.keys |= key.bit();
        Ok(())
    }

    fn key_up(&self, key: KeyCode) -> Result<(), String> {
        let mut pressed = self.pressed();
        if pressed.keys & key.bit() == 0 {
            return Ok(());
        }
        pressed.keys &= !key.bit();
        Self::send_single_input(make_key_input(key, true))
    }

    fn release_player_key(&self, key: KeyCode) -> Result<(), String> {
        let mut pressed = self.pressed();
        pressed.keys &= !key.bit();
        Self::send_single_input(make_key_input(key, true))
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

    fn set_all_input_blocked(&self, blocked: bool) -> Result<(), String> {
        if blocked {
            refuse_if_foreground_is_elevated()?;
        }
        self.hooks.set_all_input_blocked(blocked);
        if blocked {
            // The hooks sit on another thread. Letting go of the keys before they are in place
            // would be useless: a held key presses itself again.
            if !self.hooks.wait_for_input_block() {
                return Err("Windows не дала заблокировать клавиши".to_string());
            }
            self.release_what_the_player_holds();
        }
        Ok(())
    }

    fn set_weapon_locked(&self, locked: bool) -> Result<(), String> {
        if locked {
            refuse_if_foreground_is_elevated()?;
            self.release_player_buttons();
        }
        self.hooks.set_weapon_locked(locked);
        Ok(())
    }

    fn repeat_key(&self, key: KeyCode) -> Result<(), String> {
        let pressed = self.pressed();
        if pressed.keys & key.bit() == 0 {
            return Ok(());
        }
        Self::send_single_input(make_key_input(key, false))
    }

    fn set_lmb_release_blocked(&self, blocked: bool) -> Result<(), String> {
        self.hooks.set_lmb_release_blocked(blocked);
        Ok(())
    }

    fn set_movement_swapped(&self, swapped: bool) -> Result<(), String> {
        if swapped {
            refuse_if_foreground_is_elevated()?;
            // A key held since before the swap would keep pulling the player the old way.
            for key in [KeyCode::W, KeyCode::A, KeyCode::S, KeyCode::D] {
                self.release_player_key(key)?;
            }
        }
        self.hooks.set_movement_swapped(swapped);
        Ok(())
    }

    fn set_space_watched(&self, watched: bool) {
        self.hooks.set_space_watched(watched);
    }

    fn space_presses(&self) -> u32 {
        self.hooks.space_presses()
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

    fn show_ad_overlay(
        &self,
        image_path: Option<PathBuf>,
        sound_path: Option<PathBuf>,
        remaining: u32,
    ) -> Result<Box<dyn OverlayHandle>, String> {
        show_ad_overlay(image_path, sound_path, remaining)
    }

    fn show_roach_overlay(&self, seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        show_roach_overlay(seed)
    }

    fn show_keyhole_overlay(&self) -> Result<Box<dyn OverlayHandle>, String> {
        show_keyhole_overlay()
    }

    fn show_message_overlay(&self, message: &Message) -> Result<Box<dyn OverlayHandle>, String> {
        show_message_overlay(message)
    }

    fn play_footsteps(&self, seed: u64) -> Result<Box<dyn OverlayHandle>, String> {
        play_footsteps(seed)
    }

    fn release_all(&self) {
        self.hooks.release_all_hooks();
        close_all_overlays();

        let mut guard = self.pressed();
        let pressed = std::mem::take(&mut *guard);
        let mut inputs: Vec<INPUT> = KeyCode::ALL
            .into_iter()
            .filter(|key| pressed.keys & key.bit() != 0)
            .map(|key| make_key_input(key, true))
            .collect();
        if pressed.left {
            inputs.push(Self::make_mouse_input(0, 0, MOUSEEVENTF_LEFTUP));
        }
        if pressed.right {
            inputs.push(Self::make_mouse_input(0, 0, MOUSEEVENTF_RIGHTUP));
        }
        Self::send_all(&inputs);
    }
}
