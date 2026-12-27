//! Keys, and which of them the player uses for what in CS2.
//!
//! CS2 keeps the player's own bindings in a small text file. It lists only what differs from the
//! defaults, and a key that was taken away stands there as `<unbound>`. The files are only read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

macro_rules! keys {
    ($($name:ident $scan:literal $vk:literal $cs2:literal,)*) => {
        /// Everything CS2 can bind: keys of the keyboard, mouse buttons and the wheel.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum KeyCode { $($name,)* }

        impl KeyCode {
            pub const ALL: &'static [KeyCode] = &[$(KeyCode::$name,)*];
            /// Scan code, virtual key, name in the files of CS2.
            const TABLE: &'static [(u16, u16, &'static str)] = &[$(($scan, $vk, $cs2),)*];
        }
    };
}

// Scan codes are PC/AT set 1, with 0xE0 in front for the extended keys. Zero means the mouse.
keys! {
    Num1 0x02 0x31 "1", Num2 0x03 0x32 "2", Num3 0x04 0x33 "3", Num4 0x05 0x34 "4",
    Num5 0x06 0x35 "5", Num6 0x07 0x36 "6", Num7 0x08 0x37 "7", Num8 0x09 0x38 "8",
    Num9 0x0A 0x39 "9", Num0 0x0B 0x30 "0", Minus 0x0C 0xBD "-", Equals 0x0D 0xBB "=",
    Q 0x10 0x51 "q", W 0x11 0x57 "w", E 0x12 0x45 "e", R 0x13 0x52 "r", T 0x14 0x54 "t",
    Y 0x15 0x59 "y", U 0x16 0x55 "u", I 0x17 0x49 "i", O 0x18 0x4F "o", P 0x19 0x50 "p",
    LBracket 0x1A 0xDB "[", RBracket 0x1B 0xDD "]",
    A 0x1E 0x41 "a", S 0x1F 0x53 "s", D 0x20 0x44 "d", F 0x21 0x46 "f", G 0x22 0x47 "g",
    H 0x23 0x48 "h", J 0x24 0x4A "j", K 0x25 0x4B "k", L 0x26 0x4C "l",
    Semicolon 0x27 0xBA ";", Apostrophe 0x28 0xDE "'", Backquote 0x29 0xC0 "`",
    Backslash 0x2B 0xDC "\\",
    Z 0x2C 0x5A "z", X 0x2D 0x58 "x", C 0x2E 0x43 "c", V 0x2F 0x56 "v", B 0x30 0x42 "b",
    N 0x31 0x4E "n", M 0x32 0x4D "m", Comma 0x33 0xBC ",", Period 0x34 0xBE ".",
    Slash 0x35 0xBF "/",
    Tab 0x0F 0x09 "TAB", Enter 0x1C 0x0D "ENTER", Space 0x39 0x20 "SPACE",
    Backspace 0x0E 0x08 "BACKSPACE", CapsLock 0x3A 0x14 "CAPSLOCK",
    LCtrl 0x1D 0xA2 "CTRL", RCtrl 0xE01D 0xA3 "RCTRL", LShift 0x2A 0xA0 "SHIFT",
    RShift 0x36 0xA1 "RSHIFT", LAlt 0x38 0xA4 "ALT", RAlt 0xE038 0xA5 "RALT",
    F1 0x3B 0x70 "F1", F2 0x3C 0x71 "F2", F3 0x3D 0x72 "F3", F4 0x3E 0x73 "F4",
    F5 0x3F 0x74 "F5", F6 0x40 0x75 "F6", F7 0x41 0x76 "F7", F8 0x42 0x77 "F8",
    F9 0x43 0x78 "F9", F10 0x44 0x79 "F10", F11 0x57 0x7A "F11", F12 0x58 0x7B "F12",
    Insert 0xE052 0x2D "INS", Delete 0xE053 0x2E "DEL", Home 0xE047 0x24 "HOME",
    End 0xE04F 0x23 "END", PageUp 0xE049 0x21 "PGUP", PageDown 0xE051 0x22 "PGDN",
    Up 0xE048 0x26 "UPARROW", Down 0xE050 0x28 "DOWNARROW", Left 0xE04B 0x25 "LEFTARROW",
    Right 0xE04D 0x27 "RIGHTARROW",
    Kp0 0x52 0x60 "KP_0", Kp1 0x4F 0x61 "KP_1", Kp2 0x50 0x62 "KP_2", Kp3 0x51 0x63 "KP_3",
    Kp4 0x4B 0x64 "KP_4", Kp5 0x4C 0x65 "KP_5", Kp6 0x4D 0x66 "KP_6", Kp7 0x47 0x67 "KP_7",
    Kp8 0x48 0x68 "KP_8", Kp9 0x49 0x69 "KP_9", KpDelete 0x53 0x6E "KP_DEL",
    KpDivide 0xE035 0x6F "KP_DIVIDE", KpMultiply 0x37 0x6A "KP_MULTIPLY",
    KpMinus 0x4A 0x6D "KP_MINUS", KpPlus 0x4E 0x6B "KP_PLUS", KpEnter 0xE01C 0x0D "KP_ENTER",
    Mouse1 0 0x01 "MOUSE1", Mouse2 0 0x02 "MOUSE2", Mouse3 0 0x04 "MOUSE3",
    Mouse4 0 0x05 "MOUSE4", Mouse5 0 0x06 "MOUSE5",
    WheelUp 0 0 "MWHEELUP", WheelDown 0 0 "MWHEELDOWN",
}

// `bit` has to fit.
const _: () = assert!(KeyCode::ALL.len() <= 128);

impl KeyCode {
    fn row(self) -> (u16, u16, &'static str) {
        Self::TABLE[self as usize]
    }

    /// Hardware scan code, the same on every keyboard layout. Zero for the mouse.
    pub fn scan_code(self) -> u16 {
        self.row().0
    }

    /// Windows virtual key. Zero for the wheel.
    pub fn virtual_key(self) -> u16 {
        self.row().1
    }

    pub fn is_mouse(self) -> bool {
        self.scan_code() == 0
    }

    pub fn is_wheel(self) -> bool {
        matches!(self, KeyCode::WheelUp | KeyCode::WheelDown)
    }

    pub fn from_scan_code(scan: u16) -> Option<Self> {
        Self::find(|row| scan != 0 && row.0 == scan)
    }

    pub fn from_virtual_key(vk: u16) -> Option<Self> {
        Self::find(|row| vk != 0 && row.1 == vk)
    }

    /// The name of a key in the files of CS2, in any case.
    pub fn from_cs2_name(name: &str) -> Option<Self> {
        let name = match name.to_ascii_uppercase().as_str() {
            "SEMICOLON" => ";",
            "KP_SLASH" => "KP_DIVIDE",
            "KP_INS" => "KP_0",
            "KP_END" => "KP_1",
            "KP_DOWNARROW" => "KP_2",
            "KP_PGDN" => "KP_3",
            "KP_LEFTARROW" => "KP_4",
            "KP_RIGHTARROW" => "KP_6",
            "KP_HOME" => "KP_7",
            "KP_UPARROW" => "KP_8",
            "KP_PGUP" => "KP_9",
            _ => name,
        };
        Self::find(|row| row.2.eq_ignore_ascii_case(name))
    }

    fn find(wanted: impl Fn(&(u16, u16, &'static str)) -> bool) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|key| wanted(&Self::TABLE[*key as usize]))
    }

    /// The digit key 1 to 5. The buy menu reads these keys themselves, whatever they are bound to.
    pub fn digit(number: u8) -> Self {
        match number {
            1 => KeyCode::Num1,
            2 => KeyCode::Num2,
            3 => KeyCode::Num3,
            4 => KeyCode::Num4,
            _ => KeyCode::Num5,
        }
    }

    pub fn bit(self) -> u128 {
        1u128 << (self as u8)
    }
}

/// What effects do in the game with a key of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    MainWeapon,
    Pistol,
    Knife,
    Grenade,
    Reload,
    Drop,
    BuyMenu,
    Jump,
    Duck,
    Forward,
    Back,
    Left,
    Right,
    SecondaryFire,
}

impl Action {
    fn command(self) -> &'static str {
        match self {
            Action::MainWeapon => "slot1",
            Action::Pistol => "slot2",
            Action::Knife => "slot3",
            Action::Grenade => "slot4",
            Action::Reload => "+reload",
            Action::Drop => "drop",
            Action::BuyMenu => "buymenu",
            Action::Jump => "+jump",
            Action::Duck => "+duck",
            Action::Forward => "+forward",
            Action::Back => "+back",
            Action::Left => "+left",
            Action::Right => "+right",
            Action::SecondaryFire => "+attack2",
        }
    }

    /// What the settings of the game call it.
    fn title(self) -> &'static str {
        match self {
            Action::MainWeapon => "основное оружие",
            Action::Pistol => "пистолет",
            Action::Knife => "нож",
            Action::Grenade => "гранаты",
            Action::Reload => "перезарядка",
            Action::Drop => "выбросить оружие",
            Action::BuyMenu => "меню закупки",
            Action::Jump => "прыжок",
            Action::Duck => "присесть",
            Action::Forward => "вперёд",
            Action::Back => "назад",
            Action::Left => "влево",
            Action::Right => "вправо",
            Action::SecondaryFire => "альтернативный огонь",
        }
    }
}

/// `game/csgo/cfg/user_keys_default.vcfg`, as far as effects care.
const DEFAULTS: &[(KeyCode, &str)] = &[
    (KeyCode::Num1, "slot1"),
    (KeyCode::Num2, "slot2"),
    (KeyCode::Num3, "slot3"),
    (KeyCode::Num4, "slot4"),
    (KeyCode::Num5, "slot5"),
    (KeyCode::Num6, "slot6"),
    (KeyCode::Num7, "slot7"),
    (KeyCode::Num8, "slot8"),
    (KeyCode::Num9, "slot9"),
    (KeyCode::Num0, "slot10"),
    (KeyCode::X, "slot12"),
    (KeyCode::Q, "lastinv"),
    (KeyCode::WheelDown, "invnext"),
    (KeyCode::WheelUp, "invprev"),
    (KeyCode::G, "drop"),
    (KeyCode::R, "+reload"),
    (KeyCode::B, "buymenu"),
    (KeyCode::F3, "autobuy"),
    (KeyCode::F4, "rebuy"),
    (KeyCode::Delete, "sellbackall"),
    (KeyCode::Space, "+jump"),
    (KeyCode::LCtrl, "+duck"),
    (KeyCode::W, "+forward"),
    (KeyCode::S, "+back"),
    (KeyCode::A, "+left"),
    (KeyCode::D, "+right"),
    (KeyCode::Mouse1, "+attack"),
    (KeyCode::Mouse2, "+attack2"),
];

/// Commands that change, drop, reload or buy a weapon.
fn changes_weapon(command: &str) -> bool {
    let command = command.to_ascii_lowercase();
    let slot = command
        .strip_prefix("slot")
        .is_some_and(|number| number.parse::<u8>().is_ok());
    slot || matches!(
        command.as_str(),
        "lastinv"
            | "invnext"
            | "invprev"
            | "drop"
            | "+reload"
            | "buymenu"
            | "buy"
            | "autobuy"
            | "rebuy"
            | "sellbackall"
    )
}

/// The first words of the commands on one key: `+jump; slot3` gives `+jump` and `slot3`.
fn commands(binding: &str) -> impl Iterator<Item = &str> {
    binding
        .split(';')
        .filter_map(|part| part.split_whitespace().next())
}

/// The part of the player's CS2 settings that effects depend on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameConfig {
    bindings: BTreeMap<KeyCode, String>,
    /// The digits buy in the buy menu. The player can turn that off in the game.
    pub digits_buy: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            bindings: DEFAULTS
                .iter()
                .map(|(key, command)| (*key, command.to_string()))
                .collect(),
            digits_buy: true,
        }
    }
}

impl GameConfig {
    /// Lays the player's files over the defaults of the game.
    pub fn parse(keys: &str, convars: &str) -> Self {
        let mut config = Self::default();
        let mut inside = false;
        for line in keys.lines().map(str::trim) {
            if line.eq_ignore_ascii_case("\"bindings\"") {
                inside = true;
            } else if line.starts_with('}') {
                inside = false;
            } else if let (true, Some((name, binding))) = (inside, pair(line)) {
                // A key we do not know cannot be pressed by us either.
                if let Some(key) = KeyCode::from_cs2_name(name) {
                    config.bindings.insert(key, binding.to_string());
                }
            }
        }
        for (name, value) in convars.lines().filter_map(|line| pair(line.trim())) {
            // Settings of one player may carry the number of the player: `name$0`.
            let name = name.split('$').next().unwrap_or(name);
            if name.eq_ignore_ascii_case("cl_buywheel_nonumberpurchasing") {
                config.digits_buy = matches!(value, "0" | "false" | "");
            }
        }
        config
    }

    /// The key the player uses for an action.
    pub fn key(&self, action: Action) -> Result<KeyCode, String> {
        let command = action.command();
        let is_default = |key: KeyCode| DEFAULTS.iter().any(|(k, c)| *k == key && *c == command);
        let bound = self
            .bindings
            .iter()
            .filter(|(_, binding)| commands(binding).any(|c| c.eq_ignore_ascii_case(command)))
            // A key that does nothing else is better, then the usual one, then one that can be held.
            .min_by_key(|(key, binding)| {
                (
                    commands(binding).count(),
                    !is_default(**key),
                    key.is_wheel(),
                    key.is_mouse(),
                )
            })
            .map(|(key, _)| *key);
        bound
            .or_else(|| self.wrapped(command))
            .ok_or_else(|| format!("В CS2 не назначена клавиша: {}", action.title()))
    }

    /// Some players replace a command with a script of their own, `+jump` with `+my_jump`. The
    /// usual key then still does the same thing.
    fn wrapped(&self, command: &str) -> Option<KeyCode> {
        let key = DEFAULTS.iter().find(|(_, c)| *c == command)?.0;
        let word = command.trim_start_matches('+');
        self.bindings.get(&key)?.contains(word).then_some(key)
    }

    /// Forward, back, left, right.
    pub fn movement(&self) -> Result<[KeyCode; 4], String> {
        Ok([
            self.key(Action::Forward)?,
            self.key(Action::Back)?,
            self.key(Action::Left)?,
            self.key(Action::Right)?,
        ])
    }

    /// Every key with which the player could change, drop, reload or buy a weapon.
    pub fn weapon_keys(&self) -> Vec<KeyCode> {
        self.bindings
            .iter()
            .filter(|(_, binding)| commands(binding).any(changes_weapon))
            .map(|(key, _)| *key)
            .collect()
    }
}

/// `"name"  "value"`. Nothing is escaped in these files: the backslash key is written `"\"`.
fn pair(line: &str) -> Option<(&str, &str)> {
    let (name, rest) = line.strip_prefix('"')?.split_once('"')?;
    let value = rest.trim_start().strip_prefix('"')?;
    Some((name, &value[..value.rfind('"')?]))
}

/// Reads the settings of whoever plays now. `player` is the account Steam is signed in with;
/// without it the account that changed its keys last is taken.
pub fn read_game_config(steam: &Path, player: Option<u32>) -> Option<GameConfig> {
    let accounts = steam.join("userdata");
    let folder = player
        .filter(|id| *id != 0)
        .map(|id| accounts.join(id.to_string()).join("730"))
        .filter(|folder| keys_file(folder).is_some())
        .or_else(|| {
            std::fs::read_dir(&accounts)
                .ok()?
                .flatten()
                .map(|account| account.path().join("730"))
                .filter_map(|folder| Some((changed(&keys_file(&folder)?), folder)))
                .max()
                .map(|(_, folder)| folder)
        })?;
    let read = |path: PathBuf| {
        std::fs::read(path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .ok()
    };
    let keys = read(keys_file(&folder)?)?;
    let convars = read(folder.join("local/cfg/cs2_user_convars_0_slot0.vcfg")).unwrap_or_default();
    Some(GameConfig::parse(&keys, &convars))
}

fn changed(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|file| file.modified()).ok()
}

/// The file the game itself uses, or the copy for the Steam cloud.
fn keys_file(folder: &Path) -> Option<PathBuf> {
    [
        "local/cfg/cs2_user_keys_0_slot0.vcfg",
        "remote/cs2_user_keys.vcfg",
    ]
    .into_iter()
    .map(|name| folder.join(name))
    .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(lines: &str) -> GameConfig {
        GameConfig::parse(
            &format!("\"config\"\r\n{{\r\n\t\"bindings\"\r\n\t{{\r\n{lines}\r\n\t}}\r\n}}"),
            "",
        )
    }

    #[test]
    fn table_and_enum_agree() {
        for key in KeyCode::ALL.iter().copied() {
            assert_eq!(KeyCode::from_cs2_name(key.row().2), Some(key));
            if !key.is_mouse() {
                assert_eq!(KeyCode::from_scan_code(key.scan_code()), Some(key));
            }
        }
        assert_eq!(KeyCode::Delete.scan_code(), 0xE053);
        assert_eq!(KeyCode::from_virtual_key(0x42), Some(KeyCode::B));
    }

    #[test]
    fn without_changes_the_usual_keys_count() {
        for config in [GameConfig::default(), with("")] {
            assert_eq!(config.key(Action::Knife), Ok(KeyCode::Num3));
            assert_eq!(config.key(Action::Duck), Ok(KeyCode::LCtrl));
            assert_eq!(config.key(Action::BuyMenu), Ok(KeyCode::B));
            assert!(config.digits_buy);
        }
    }

    #[test]
    fn moved_keys_are_found() {
        let config = with(
            "\"1\"\t\t\"<unbound>\"\n\"MWHEELUP\"\t\t\"slot1\"\n\"3\"\t\t\"<unbound>\"\n\"MOUSE5\"\t\t\"slot3\"\n\"\\\"\t\t\"drop\"\n\"g\"\t\t\"+lookatweapon\"\n\"KP_ENTER\"\t\t\"buymenu\"\n\"b\"\t\t\"<unbound>\"",
        );
        assert_eq!(config.key(Action::MainWeapon), Ok(KeyCode::WheelUp));
        assert_eq!(config.key(Action::Knife), Ok(KeyCode::Mouse5));
        assert_eq!(config.key(Action::Drop), Ok(KeyCode::Backslash));
        assert_eq!(config.key(Action::BuyMenu), Ok(KeyCode::KpEnter));
        assert_eq!(config.key(Action::Pistol), Ok(KeyCode::Num2));
        let weapon = config.weapon_keys();
        assert!(weapon.contains(&KeyCode::Mouse5) && weapon.contains(&KeyCode::Q));
        assert!(!weapon.contains(&KeyCode::Num3) && !weapon.contains(&KeyCode::W));
    }

    #[test]
    fn a_plain_key_wins_over_a_script_and_the_usual_one_over_the_wheel() {
        let config = with("\"MWHEELDOWN\" \"+jump\"\n\"3\" \"slot3; -attack\"\n\"v\" \"slot3\"");
        assert_eq!(config.key(Action::Jump), Ok(KeyCode::Space));
        assert_eq!(config.key(Action::Knife), Ok(KeyCode::V));
    }

    #[test]
    fn scripts_keep_the_usual_key_and_missing_keys_are_reported() {
        let config = with("\"SPACE\" \"+duck_jump\"\n\"4\" \"<unbound>\"\n\"g\" \"slot8\"");
        assert_eq!(config.key(Action::Jump), Ok(KeyCode::Space));
        assert!(config.key(Action::Grenade).unwrap_err().contains("гранаты"));
        assert!(config.key(Action::Drop).is_err());
    }

    #[test]
    fn buying_with_digits_can_be_off() {
        for (value, on) in [("true", false), ("1", false), ("false", true), ("0", true)] {
            let line = format!("\"cl_buywheel_nonumberpurchasing$0\"\t\t\"{value}\"");
            assert_eq!(GameConfig::parse("", &line).digits_buy, on);
        }
    }

    #[test]
    fn the_signed_in_player_comes_first() {
        let steam = tempfile::tempdir().unwrap();
        for (id, key) in [("11", "f"), ("22", "h")] {
            let folder = steam.path().join("userdata").join(id).join("730/local/cfg");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(
                folder.join("cs2_user_keys_0_slot0.vcfg"),
                format!("\"bindings\"\n{{\n\"{key}\" \"slot3\"\n\"3\" \"<unbound>\"\n}}"),
            )
            .unwrap();
        }
        let knife = |player| {
            read_game_config(steam.path(), player)
                .unwrap()
                .key(Action::Knife)
        };
        assert_eq!(knife(Some(11)), Ok(KeyCode::F));
        assert_eq!(knife(Some(22)), Ok(KeyCode::H));
        assert!(knife(None).is_ok() && knife(Some(33)).is_ok());
        assert!(read_game_config(&steam.path().join("nowhere"), Some(11)).is_none());
    }
}
