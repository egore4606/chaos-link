use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{CONSENT_VERSION, DEFAULT_DIRECTORY_URL};

/// Which releases the app offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    Stable,
    /// Test builds as well. They come out earlier and may have faults.
    Beta,
}

impl Default for UpdateChannel {
    /// Whoever installed a test build by hand keeps getting them until they choose otherwise.
    fn default() -> Self {
        if crate::APP_VERSION.contains('-') {
            Self::Beta
        } else {
            Self::Stable
        }
    }
}

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ru,
    En,
    Uk,
}

impl Language {
    pub fn from_locale_hint(locale: &str) -> Self {
        let lower = locale.trim().to_ascii_lowercase();
        if lower.starts_with("ru") {
            Self::Ru
        } else if lower.starts_with("uk") {
            Self::Uk
        } else {
            Self::En
        }
    }
}

/// Canonical identifier for each Chaos Link effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectId {
    Knife,
    Reload,
    Jump,
    DropWeapon,
    MouseJerk,
    HoldCtrl,
    BlockWasd,
    BlockLmb,
    GrenadeFeet,
    Flash,
    Screamer,
    SwapWasd,
    Roach,
    FakeAd,
    Keyhole,
    Footsteps,
    Message,
    Pistol,
    SpamLmb,
    SpamRmb,
    SilentReload,
    RandomBuy,
    SpecialBuy,
}

impl EffectId {
    pub const ALL: [EffectId; 23] = [
        EffectId::Knife,
        EffectId::Reload,
        EffectId::Jump,
        EffectId::DropWeapon,
        EffectId::MouseJerk,
        EffectId::HoldCtrl,
        EffectId::BlockWasd,
        EffectId::BlockLmb,
        EffectId::GrenadeFeet,
        EffectId::Flash,
        EffectId::Screamer,
        EffectId::SwapWasd,
        EffectId::Roach,
        EffectId::FakeAd,
        EffectId::Keyhole,
        EffectId::Footsteps,
        EffectId::Message,
        EffectId::Pistol,
        EffectId::SpamLmb,
        EffectId::SpamRmb,
        EffectId::SilentReload,
        EffectId::RandomBuy,
        EffectId::SpecialBuy,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EffectId::Knife => "knife",
            EffectId::Reload => "reload",
            EffectId::Jump => "jump",
            EffectId::DropWeapon => "drop_weapon",
            EffectId::MouseJerk => "mouse_jerk",
            EffectId::HoldCtrl => "hold_ctrl",
            EffectId::BlockWasd => "block_wasd",
            EffectId::BlockLmb => "block_lmb",
            EffectId::GrenadeFeet => "grenade_feet",
            EffectId::Flash => "flash",
            EffectId::Screamer => "screamer",
            EffectId::SwapWasd => "swap_wasd",
            EffectId::Roach => "roach",
            EffectId::FakeAd => "fake_ad",
            EffectId::Keyhole => "keyhole",
            EffectId::Footsteps => "footsteps",
            EffectId::Message => "message",
            EffectId::Pistol => "pistol",
            EffectId::SpamLmb => "spam_lmb",
            EffectId::SpamRmb => "spam_rmb",
            EffectId::SilentReload => "silent_reload",
            EffectId::RandomBuy => "random_buy",
            EffectId::SpecialBuy => "special_buy",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "knife" => Some(EffectId::Knife),
            "reload" => Some(EffectId::Reload),
            "jump" => Some(EffectId::Jump),
            "drop_weapon" => Some(EffectId::DropWeapon),
            "mouse_jerk" => Some(EffectId::MouseJerk),
            "hold_ctrl" => Some(EffectId::HoldCtrl),
            "block_wasd" => Some(EffectId::BlockWasd),
            "block_lmb" => Some(EffectId::BlockLmb),
            "grenade_feet" => Some(EffectId::GrenadeFeet),
            "flash" => Some(EffectId::Flash),
            "screamer" => Some(EffectId::Screamer),
            "swap_wasd" => Some(EffectId::SwapWasd),
            "roach" => Some(EffectId::Roach),
            "fake_ad" => Some(EffectId::FakeAd),
            "keyhole" => Some(EffectId::Keyhole),
            "footsteps" => Some(EffectId::Footsteps),
            "message" => Some(EffectId::Message),
            "pistol" => Some(EffectId::Pistol),
            "spam_lmb" => Some(EffectId::SpamLmb),
            "spam_rmb" => Some(EffectId::SpamRmb),
            "silent_reload" => Some(EffectId::SilentReload),
            "random_buy" => Some(EffectId::RandomBuy),
            "special_buy" => Some(EffectId::SpecialBuy),
            _ => None,
        }
    }
}

/// Static metadata for an effect.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EffectDefinition {
    pub id: EffectId,
    /// Default label sent to guests on the website.
    pub default_label: String,
    pub category: String,
    pub icon: String,
    pub default_cooldown_seconds: u32,
    pub default_duration_seconds: u32,
    pub supports_duration: bool,
    pub min_duration_seconds: u32,
    pub max_duration_seconds: u32,
}

/// User-configurable per-effect settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EffectConfig {
    pub enabled: bool,
    pub cooldown_seconds: u32,
    pub duration_seconds: u32,
}

/// The steps of `grenade_feet`, one after another, in milliseconds. The host tunes them, because
/// animations differ between grenades and updates of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GrenadeTimings {
    /// How long the key 4 is held.
    pub key_ms: u32,
    /// From the key to looking down, while the grenade is drawn.
    pub draw_ms: u32,
    /// How long turning the view down takes.
    pub look_ms: u32,
    /// From looking down to crouching.
    pub crouch_ms: u32,
    /// From crouching to pressing the right mouse button.
    pub aim_ms: u32,
    /// How long the right mouse button is held.
    pub throw_ms: u32,
    /// From the throw to standing up.
    pub stand_ms: u32,
    /// From standing up until the player may do something again.
    pub release_ms: u32,
}

impl Default for GrenadeTimings {
    fn default() -> Self {
        Self {
            key_ms: 50,
            draw_ms: 1_800,
            look_ms: 140,
            crouch_ms: 150,
            aim_ms: 2_000,
            throw_ms: 140,
            stand_ms: 150,
            release_ms: 1_850,
        }
    }
}

impl GrenadeTimings {
    /// The longest a single step may take. All input is blocked meanwhile.
    pub const MAX_STEP_MS: u32 = 5_000;
    /// CS2 may miss a key or button that is pressed for a shorter time.
    pub const MIN_PRESS_MS: u32 = 20;

    pub fn sanitized(self) -> Self {
        let pause = |ms: u32| ms.min(Self::MAX_STEP_MS);
        let press = |ms: u32| ms.clamp(Self::MIN_PRESS_MS, Self::MAX_STEP_MS);
        Self {
            key_ms: press(self.key_ms),
            draw_ms: pause(self.draw_ms),
            look_ms: pause(self.look_ms),
            crouch_ms: pause(self.crouch_ms),
            aim_ms: pause(self.aim_ms),
            throw_ms: press(self.throw_ms),
            stand_ms: pause(self.stand_ms),
            release_ms: pause(self.release_ms),
        }
    }

    pub fn total_ms(&self) -> u64 {
        [
            self.key_ms,
            self.draw_ms,
            self.look_ms,
            self.crouch_ms,
            self.aim_ms,
            self.throw_ms,
            self.stand_ms,
            self.release_ms,
        ]
        .into_iter()
        .map(u64::from)
        .sum()
    }
}

/// What `random_buy` may buy. An item is a cell of the buy menu, written the way it is typed:
/// 42 is column 4, row 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BuySettings {
    /// How many different items one press buys.
    pub count: u32,
    pub items: Vec<u8>,
}

impl BuySettings {
    pub const MAX_COUNT: u32 = 5;
    /// Rows in the columns equipment, pistols, mid-tier, rifles and grenades.
    const ROWS: [u8; 5] = [4, 5, 5, 5, 5];

    pub fn all_items() -> Vec<u8> {
        (1..=5u8)
            .zip(Self::ROWS)
            .flat_map(|(column, rows)| (1..=rows).map(move |row| column * 10 + row))
            .collect()
    }

    /// How many items a friend may pick for one `special_buy`.
    pub const MAX_ORDER: usize = 8;

    /// What a friend picked: existing cells, each once, in the order of picking.
    pub fn clean_order(raw: &[u8]) -> Vec<u8> {
        let known = Self::all_items();
        let mut order = Vec::new();
        for item in raw {
            if known.contains(item) && !order.contains(item) && order.len() < Self::MAX_ORDER {
                order.push(*item);
            }
        }
        order
    }

    /// Drops cells that do not exist. An empty list means "anything".
    pub fn sanitized(self) -> Self {
        let mut items: Vec<u8> = Self::all_items()
            .into_iter()
            .filter(|item| self.items.contains(item))
            .collect();
        if items.is_empty() {
            items = Self::all_items();
        }
        Self {
            count: self.count.clamp(1, Self::MAX_COUNT),
            items,
        }
    }
}

impl Default for BuySettings {
    fn default() -> Self {
        Self {
            count: 1,
            items: Self::all_items(),
        }
    }
}

/// Combined view of an effect for the desktop UI (definition + settings + runtime cooldown/active).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EffectView {
    pub id: EffectId,
    pub default_label: String,
    pub category: String,
    pub icon: String,
    pub enabled: bool,
    pub cooldown_seconds: u32,
    pub duration_seconds: u32,
    pub supports_duration: bool,
    pub min_duration_seconds: u32,
    pub max_duration_seconds: u32,
    pub next_available_at: i64,
    pub active_until: i64,
}

/// Room lifecycle step during starting or reconnecting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomStep {
    StartingServer,
    StartingTunnel,
    RegisteringRoom,
    ReconnectingTunnel,
    ReRegisteringRoom,
}

/// Structured room error with machine code and recovery hint code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomError {
    pub code: String,
    pub detail: Option<String>,
}

/// High-level room status exposed to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RoomStatus {
    Stopped,
    Starting {
        step: RoomStep,
    },
    Online {
        started_at: i64,
    },
    Reconnecting {
        step: RoomStep,
        attempt: u32,
        reason: Option<String>,
    },
    Error {
        error: RoomError,
    },
}

/// Invitation details for the host to share with friends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InvitationInfo {
    pub invitation_url: Option<String>,
    pub room_code: Option<String>,
    pub local_room: String,
    pub guest_password: String,
    pub tunnel_url: Option<String>,
    /// Link that lets the host run the room from a phone. Never shown to guests.
    pub admin_url: Option<String>,
}

/// Guest currently connected to the room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestInfo {
    pub id: String,
    pub name: String,
    pub joined_at: i64,
    pub last_action_at: Option<i64>,
    pub last_action_effect_id: Option<EffectId>,
    pub blocked_until: i64,
    pub blocked_permanently: bool,
    /// The host on a phone.
    pub is_admin: bool,
}

/// Active block entry (allows unblocking guests even after they disconnect).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockEntry {
    pub id: String,
    pub name: String,
    pub has_address_block: bool,
    pub blocked_until: i64,
    pub blocked_permanently: bool,
}

/// Journal entry recorded in memory (up to 500 entries).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub event_id: String,
    pub timestamp: i64,
    pub actor: String,
    pub effect_id: String,
    pub effect_label: String,
    pub status: String,
    pub detail: String,
}

/// Pending effect test with 3-second countdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTestInfo {
    pub effect_id: EffectId,
    pub execute_at: i64,
}

/// Elevation & foreground elevated game detection status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ElevatedStatus {
    pub app_is_elevated: bool,
    pub foreground_is_elevated: bool,
    pub foreground_process: Option<String>,
}

/// Global emergency hotkey registration state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub shortcut: String,
    pub registered: bool,
    pub conflict: bool,
    pub error: Option<String>,
}

impl Default for HotkeyStatus {
    fn default() -> Self {
        Self {
            shortcut: "Ctrl+Shift+F12".to_string(),
            registered: false,
            conflict: false,
            error: None,
        }
    }
}

/// Available release notice from GitHub API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub release_url: String,
    pub published_at: Option<String>,
    /// A test build.
    pub beta: bool,
    /// The normal version is older than the installed test build.
    pub back_to_stable: bool,
    /// The app can install it itself. Otherwise only the release page helps.
    pub can_install: bool,
}

/// How far the update the user asked for has come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpdateProgress {
    Downloading { percent: u8 },
    Installing,
    Failed { reason: UpdateFailure },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateFailure {
    Network,
    Damaged,
    Disk,
    /// Windows or an antivirus did not let the installer start.
    Blocked,
}

/// Notice emitted when a corrupt settings/secrets file was quarantined and reset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorruptFileNotice {
    pub file_name: String,
    pub backup_path: String,
    pub reason: String,
}

/// State of optional migration from the old Inno Setup installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationStatus {
    Available,
    InProgress,
    Completed,
    Failed,
    Dismissed,
}

/// Details about a detected legacy Inno Setup installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyMigrationInfo {
    pub status: MigrationStatus,
    pub install_dir: String,
    pub has_directory_secret: bool,
    pub room_code: Option<String>,
    pub has_guest_password: bool,
    pub screamer_image_count: usize,
    pub screamer_sound_count: usize,
    pub has_uninstaller: bool,
    pub error: Option<String>,
}

/// Screamer media folder summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScreamerFoldersInfo {
    pub images_dir: String,
    pub sounds_dir: String,
    pub image_count: usize,
    pub sound_count: usize,
}

/// Persistent non-secret settings saved in `%APPDATA%\ChaosLink\settings.json`.
///
/// Missing fields fall back to defaults, so a settings file from an older version stays valid
/// after an update that adds a setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub language: Language,
    pub consent_accepted: bool,
    pub consent_version: u32,
    pub start_with_windows: bool,
    pub auto_start_room: bool,
    pub close_to_tray: bool,
    pub tray_explained: bool,
    pub emergency_hotkey: String,
    pub check_updates: bool,
    pub update_channel: UpdateChannel,
    pub last_update_check_at: Option<i64>,
    pub directory_url: String,
    pub local_room: String,
    pub screamer_images_dir: String,
    pub screamer_sounds_dir: String,
    pub legacy_migration_done: bool,
    /// Which set of built-in screamers was copied, so that deleted ones do not come back.
    pub starter_screamers: u32,
    pub grenade_timings: GrenadeTimings,
    pub buy: BuySettings,
    #[serde(deserialize_with = "known_effects")]
    pub effects: BTreeMap<EffectId, EffectConfig>,
}

/// Skips effects this version does not have: the file may come from a newer test build, and
/// going back must not cost the host all other settings.
fn known_effects<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<EffectId, EffectConfig>, D::Error> {
    let all = BTreeMap::<String, EffectConfig>::deserialize(deserializer)?;
    Ok(all
        .into_iter()
        .filter_map(|(id, config)| EffectId::parse(&id).map(|id| (id, config)))
        .collect())
}

impl Default for AppSettings {
    /// Empty room code and folders are filled in by `storage::load_or_initialize`.
    fn default() -> Self {
        Self::default_with(Language::Ru, String::new(), String::new(), String::new())
    }
}

impl AppSettings {
    /// Raise when a default changes that existing hosts should get as well.
    const SCHEMA_VERSION: u32 = 2;

    pub fn default_with(
        language: Language,
        local_room: String,
        screamer_images_dir: String,
        screamer_sounds_dir: String,
    ) -> Self {
        let mut effects = BTreeMap::new();
        for def in crate::effects::all_effect_definitions() {
            effects.insert(
                def.id,
                EffectConfig {
                    enabled: true,
                    cooldown_seconds: def.default_cooldown_seconds,
                    duration_seconds: def.default_duration_seconds,
                },
            );
        }
        Self {
            schema_version: Self::SCHEMA_VERSION,
            language,
            consent_accepted: false,
            consent_version: CONSENT_VERSION,
            start_with_windows: false,
            auto_start_room: false,
            close_to_tray: true,
            tray_explained: false,
            emergency_hotkey: "Ctrl+Shift+F12".to_string(),
            check_updates: true,
            update_channel: UpdateChannel::default(),
            last_update_check_at: None,
            directory_url: DEFAULT_DIRECTORY_URL.to_string(),
            local_room,
            screamer_images_dir,
            screamer_sounds_dir,
            legacy_migration_done: false,
            starter_screamers: 0,
            grenade_timings: GrenadeTimings::default(),
            buy: BuySettings::default(),
            effects,
        }
    }

    /// Ensure every effect exists and values are within valid bounds.
    pub fn sanitize(&mut self) {
        self.grenade_timings = self.grenade_timings.sanitized();
        self.buy = std::mem::take(&mut self.buy).sanitized();
        if self.schema_version < 2 {
            // Ten seconds without legs were too long. Whoever chose another time keeps it.
            if let Some(wasd) = self.effects.get_mut(&EffectId::BlockWasd) {
                if wasd.duration_seconds == 10 {
                    wasd.duration_seconds = 4;
                }
            }
        }
        self.schema_version = self.schema_version.max(Self::SCHEMA_VERSION);
        for def in crate::effects::all_effect_definitions() {
            let entry = self.effects.entry(def.id).or_insert(EffectConfig {
                enabled: true,
                cooldown_seconds: def.default_cooldown_seconds,
                duration_seconds: def.default_duration_seconds,
            });
            entry.cooldown_seconds = entry.cooldown_seconds.min(3600);
            if def.supports_duration {
                entry.duration_seconds = entry
                    .duration_seconds
                    .clamp(def.min_duration_seconds, def.max_duration_seconds);
            } else {
                entry.duration_seconds = def.default_duration_seconds;
            }
            if def.id == EffectId::GrenadeFeet {
                // The website shows friends for how long it runs.
                entry.duration_seconds = (self.grenade_timings.total_ms() as u32 + 500) / 1000;
            }
        }
        if crate::hotkey::parse_hotkey(&self.emergency_hotkey).is_err() {
            self.emergency_hotkey = "Ctrl+Shift+F12".to_string();
        }
    }
}

/// Sensitive values encrypted at rest with DPAPI (`%APPDATA%\ChaosLink\secrets.dpapi`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSecrets {
    pub directory_secret: String,
    pub guest_password: String,
    /// Opens the room with the host's rights. Empty in files written before 1.1.0.
    #[serde(default)]
    pub admin_password: String,
}

/// Complete immutable snapshot sent to the React frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub app_version: String,
    pub server_time: i64,
    pub room_status: RoomStatus,
    pub paused: bool,
    pub invitation: InvitationInfo,
    pub guests: Vec<GuestInfo>,
    pub active_blocks: Vec<BlockEntry>,
    pub effects: Vec<EffectView>,
    pub pending_test: Option<PendingTestInfo>,
    pub journal: Vec<JournalEntry>,
    pub settings: AppSettings,
    pub screamer_folders: ScreamerFoldersInfo,
    pub elevated: ElevatedStatus,
    /// CS2 owns the screen, so nothing can be drawn over it.
    pub exclusive_fullscreen: bool,
    pub hotkey: HotkeyStatus,
    pub update_available: Option<UpdateInfo>,
    pub update_progress: Option<UpdateProgress>,
    pub legacy_migration: Option<LegacyMigrationInfo>,
    pub corrupt_files: Vec<CorruptFileNotice>,
    pub show_tray_notice: bool,
}

/// Update payload for modifying a single effect's configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectConfigPatch {
    pub enabled: Option<bool>,
    pub cooldown_seconds: Option<u32>,
    pub duration_seconds: Option<u32>,
}

/// Update payload for general settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub language: Option<Language>,
    pub start_with_windows: Option<bool>,
    pub auto_start_room: Option<bool>,
    pub close_to_tray: Option<bool>,
    pub emergency_hotkey: Option<String>,
    pub check_updates: Option<bool>,
    pub update_channel: Option<UpdateChannel>,
    pub screamer_images_dir: Option<String>,
    pub screamer_sounds_dir: Option<String>,
    /// Always the whole set: a missing step gets its default.
    pub grenade_timings: Option<GrenadeTimings>,
    pub buy: Option<BuySettings>,
}
