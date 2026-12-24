use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: HotkeyKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HotkeyKey {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Pause,
    ScrollLock,
    Escape,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Letter(char),
    Digit(char),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum HotkeyError {
    #[error("hotkey string is empty")]
    Empty,
    #[error("hotkey must include at least one modifier (Ctrl, Alt, Shift, or Win)")]
    MissingModifier,
    #[error("hotkey must specify exactly one key")]
    MissingOrMultipleKeys,
    #[error("unsupported hotkey token: {0}")]
    UnsupportedToken(String),
}

impl HotkeyKey {
    /// Win32 Virtual-Key code (`VK_*`).
    pub fn to_win32_vk(self) -> u32 {
        match self {
            HotkeyKey::F1 => 0x70,
            HotkeyKey::F2 => 0x71,
            HotkeyKey::F3 => 0x72,
            HotkeyKey::F4 => 0x73,
            HotkeyKey::F5 => 0x74,
            HotkeyKey::F6 => 0x75,
            HotkeyKey::F7 => 0x76,
            HotkeyKey::F8 => 0x77,
            HotkeyKey::F9 => 0x78,
            HotkeyKey::F10 => 0x79,
            HotkeyKey::F11 => 0x7A,
            HotkeyKey::F12 => 0x7B,
            HotkeyKey::Pause => 0x13,
            HotkeyKey::ScrollLock => 0x91,
            HotkeyKey::Escape => 0x1B,
            HotkeyKey::Backspace => 0x08,
            HotkeyKey::Delete => 0x2E,
            HotkeyKey::Home => 0x24,
            HotkeyKey::End => 0x23,
            HotkeyKey::PageUp => 0x21,
            HotkeyKey::PageDown => 0x22,
            HotkeyKey::Letter(c) => c.to_ascii_uppercase() as u32,
            HotkeyKey::Digit(c) => c as u32,
        }
    }

    pub fn label(self) -> String {
        match self {
            HotkeyKey::F1 => "F1".to_string(),
            HotkeyKey::F2 => "F2".to_string(),
            HotkeyKey::F3 => "F3".to_string(),
            HotkeyKey::F4 => "F4".to_string(),
            HotkeyKey::F5 => "F5".to_string(),
            HotkeyKey::F6 => "F6".to_string(),
            HotkeyKey::F7 => "F7".to_string(),
            HotkeyKey::F8 => "F8".to_string(),
            HotkeyKey::F9 => "F9".to_string(),
            HotkeyKey::F10 => "F10".to_string(),
            HotkeyKey::F11 => "F11".to_string(),
            HotkeyKey::F12 => "F12".to_string(),
            HotkeyKey::Pause => "Pause".to_string(),
            HotkeyKey::ScrollLock => "ScrollLock".to_string(),
            HotkeyKey::Escape => "Escape".to_string(),
            HotkeyKey::Backspace => "Backspace".to_string(),
            HotkeyKey::Delete => "Delete".to_string(),
            HotkeyKey::Home => "Home".to_string(),
            HotkeyKey::End => "End".to_string(),
            HotkeyKey::PageUp => "PageUp".to_string(),
            HotkeyKey::PageDown => "PageDown".to_string(),
            HotkeyKey::Letter(c) => c.to_ascii_uppercase().to_string(),
            HotkeyKey::Digit(c) => c.to_string(),
        }
    }
}

impl HotkeySpec {
    pub fn canonical_string(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.win {
            parts.push("Win".to_string());
        }
        parts.push(self.key.label());
        parts.join("+")
    }

    /// Win32 `MOD_*` bitmask including `MOD_NOREPEAT` (0x4000).
    pub fn to_win32_modifiers(&self) -> u32 {
        let mut mods = 0x4000u32; // MOD_NOREPEAT
        if self.alt {
            mods |= 0x0001; // MOD_ALT
        }
        if self.ctrl {
            mods |= 0x0002; // MOD_CONTROL
        }
        if self.shift {
            mods |= 0x0004; // MOD_SHIFT
        }
        if self.win {
            mods |= 0x0008; // MOD_WIN
        }
        mods
    }
}

pub fn parse_hotkey(input: &str) -> Result<HotkeySpec, HotkeyError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(HotkeyError::Empty);
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut key: Option<HotkeyKey> = None;

    for raw in trimmed.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            return Err(HotkeyError::UnsupportedToken(String::new()));
        }
        let upper = token.to_ascii_uppercase();
        match upper.as_str() {
            "CTRL" | "CONTROL" => ctrl = true,
            "ALT" => alt = true,
            "SHIFT" => shift = true,
            "WIN" | "SUPER" | "META" => win = true,
            other => {
                if key.is_some() {
                    return Err(HotkeyError::MissingOrMultipleKeys);
                }
                let parsed = match other {
                    "F1" => HotkeyKey::F1,
                    "F2" => HotkeyKey::F2,
                    "F3" => HotkeyKey::F3,
                    "F4" => HotkeyKey::F4,
                    "F5" => HotkeyKey::F5,
                    "F6" => HotkeyKey::F6,
                    "F7" => HotkeyKey::F7,
                    "F8" => HotkeyKey::F8,
                    "F9" => HotkeyKey::F9,
                    "F10" => HotkeyKey::F10,
                    "F11" => HotkeyKey::F11,
                    "F12" => HotkeyKey::F12,
                    "PAUSE" => HotkeyKey::Pause,
                    "SCROLLLOCK" | "SCRLK" => HotkeyKey::ScrollLock,
                    "ESC" | "ESCAPE" => HotkeyKey::Escape,
                    "BACKSPACE" => HotkeyKey::Backspace,
                    "DEL" | "DELETE" => HotkeyKey::Delete,
                    "HOME" => HotkeyKey::Home,
                    "END" => HotkeyKey::End,
                    "PAGEUP" | "PGUP" => HotkeyKey::PageUp,
                    "PAGEDOWN" | "PGDN" => HotkeyKey::PageDown,
                    s if s.len() == 1 => {
                        let ch = s.chars().next().unwrap_or(' ');
                        if ch.is_ascii_uppercase() {
                            HotkeyKey::Letter(ch)
                        } else if ch.is_ascii_digit() {
                            HotkeyKey::Digit(ch)
                        } else {
                            return Err(HotkeyError::UnsupportedToken(token.to_string()));
                        }
                    }
                    _ => return Err(HotkeyError::UnsupportedToken(token.to_string())),
                };
                key = Some(parsed);
            }
        }
    }

    if !(ctrl || alt || shift || win) {
        return Err(HotkeyError::MissingModifier);
    }
    let key = key.ok_or(HotkeyError::MissingOrMultipleKeys)?;
    Ok(HotkeySpec {
        ctrl,
        alt,
        shift,
        win,
        key,
    })
}
