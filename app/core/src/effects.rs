use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::SeedableRng;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tracing::warn;

use crate::keys::Action;
pub use crate::keys::{GameConfig, KeyCode};
use crate::models::{BuySettings, EffectDefinition, EffectId, GrenadeTimings};
use crate::WATCHDOG_MARGIN_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MouseButton {
    Left,
    Right,
}

/// Longest text a friend can put on the player's screen.
pub const MESSAGE_MAX_CHARS: usize = 80;

/// What a friend wrote and who it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub author: String,
}

/// One line without control or direction characters, cut to the limit. `None` if nothing is left.
pub fn clean_message(raw: &str) -> Option<String> {
    let visible: String = raw
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
        })
        .collect();
    let line = visible
        .split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let text: String = line.join(" ").chars().take(MESSAGE_MAX_CHARS).collect();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Handle to an active topmost overlay window. Dropping it closes the overlay.
pub trait OverlayHandle: Send {
    fn close(self: Box<Self>);
    /// How many more times the player has to press Space to get rid of the ad.
    fn set_remaining(&self, _presses: u32) {}
}

/// Platform abstraction for keyboard/mouse synthesis, hooks, and overlays.
/// Implemented natively via Win32 on Windows and faked in unit tests on Linux.
pub trait InputBackend: Send + Sync {
    fn key_down(&self, key: KeyCode) -> Result<(), String>;
    /// Releases a key pressed with `key_down`; does nothing if this app is not holding it.
    fn key_up(&self, key: KeyCode) -> Result<(), String>;
    /// Releases a key the player holds. Needed around a key block, where the hook may have
    /// swallowed the player's own release and the game would think the key is still down.
    fn release_player_key(&self, key: KeyCode) -> Result<(), String> {
        self.key_up(key)
    }
    fn mouse_move_relative(&self, dx: i32, dy: i32) -> Result<(), String>;
    fn mouse_down(&self, button: MouseButton) -> Result<(), String>;
    fn mouse_up(&self, button: MouseButton) -> Result<(), String>;
    fn apply_blocked_key_mask(&self, mask: u128) -> Result<(), String>;
    fn set_lmb_release_blocked(&self, blocked: bool) -> Result<(), String>;
    /// Lets go of everything the player holds and ignores the keyboard and the mouse, except the
    /// emergency hotkey.
    fn set_all_input_blocked(&self, blocked: bool) -> Result<(), String>;
    /// Lets go of the mouse buttons and ignores them and the wheel, so that the player can neither
    /// shoot nor change the weapon. Moving the mouse still works.
    fn set_weapon_locked(&self, locked: bool) -> Result<(), String>;
    /// Presses a held key again, the way a real keyboard does, in case the game missed it.
    fn repeat_key(&self, key: KeyCode) -> Result<(), String>;
    /// Makes forward act as back and left as right, and the other way round, for the player's keys
    /// in the order of [`GameConfig::movement`]. `None` ends it.
    fn set_movement_swapped(&self, keys: Option<[KeyCode; 4]>) -> Result<(), String>;
    /// The player's own keys. Read anew for every effect, they may change at any time.
    fn game_config(&self) -> GameConfig {
        GameConfig::default()
    }
    /// Whether a menu of the game is open: only then CS2 shows the mouse cursor. `None` if there
    /// is no way to tell.
    fn menu_open(&self) -> Option<bool> {
        None
    }
    /// Counts how often the player presses Space, without taking the key away from the game.
    fn set_space_watched(&self, watched: bool);
    /// All presses counted so far. Only the difference between two calls means anything.
    fn space_presses(&self) -> u32;
    fn ensure_cs2_foreground(&self) -> Result<(), String>;
    fn show_flash_overlay(&self) -> Result<Box<dyn OverlayHandle>, String>;
    fn show_screamer_overlay(
        &self,
        image_path: Option<PathBuf>,
        sound_path: Option<PathBuf>,
    ) -> Result<Box<dyn OverlayHandle>, String>;
    /// A banner in the middle of the screen. Without files it shows the built-in parody.
    fn show_ad_overlay(
        &self,
        image_path: Option<PathBuf>,
        sound_path: Option<PathBuf>,
        remaining: u32,
    ) -> Result<Box<dyn OverlayHandle>, String>;
    fn show_roach_overlay(&self, seed: u64) -> Result<Box<dyn OverlayHandle>, String>;
    /// Everything is black except a keyhole around the crosshair.
    fn show_keyhole_overlay(&self) -> Result<Box<dyn OverlayHandle>, String>;
    fn show_message_overlay(&self, message: &Message) -> Result<Box<dyn OverlayHandle>, String>;
    /// Somebody walks behind the player. Dropping the handle stops the sound.
    fn play_footsteps(&self, seed: u64) -> Result<Box<dyn OverlayHandle>, String>;
    fn release_all(&self);
}

/// Static definitions of all Chaos Link effects (matching the website catalogue and defaults).
pub fn all_effect_definitions() -> Vec<EffectDefinition> {
    vec![
        EffectDefinition {
            id: EffectId::Knife,
            default_label: "Достать нож".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "knife".to_string(),
            default_cooldown_seconds: 30,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
        EffectDefinition {
            id: EffectId::Reload,
            default_label: "Перезарядка".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "rotate-ccw".to_string(),
            default_cooldown_seconds: 30,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
        EffectDefinition {
            id: EffectId::Jump,
            default_label: "Прыжок".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "arrow-up".to_string(),
            default_cooldown_seconds: 30,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
        EffectDefinition {
            id: EffectId::DropWeapon,
            default_label: "Выбросить оружие".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "trash-2".to_string(),
            default_cooldown_seconds: 45,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
        EffectDefinition {
            id: EffectId::MouseJerk,
            default_label: "Срыв прицела".to_string(),
            category: "Управление".to_string(),
            icon: "crosshair".to_string(),
            default_cooldown_seconds: 45,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
        EffectDefinition {
            id: EffectId::HoldCtrl,
            default_label: "Присесть".to_string(),
            category: "Управление".to_string(),
            icon: "square-chevron-down".to_string(),
            default_cooldown_seconds: 60,
            default_duration_seconds: 10,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 60,
        },
        EffectDefinition {
            id: EffectId::BlockWasd,
            default_label: "Заблокировать WASD".to_string(),
            category: "Управление".to_string(),
            icon: "keyboard".to_string(),
            default_cooldown_seconds: 75,
            default_duration_seconds: 4,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 60,
        },
        EffectDefinition {
            id: EffectId::BlockLmb,
            default_label: "Зажать ЛКМ".to_string(),
            category: "Управление".to_string(),
            icon: "mouse-pointer-2".to_string(),
            default_cooldown_seconds: 75,
            default_duration_seconds: 10,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 60,
        },
        EffectDefinition {
            id: EffectId::GrenadeFeet,
            default_label: "Граната под себя".to_string(),
            category: "Управление".to_string(),
            icon: "bomb".to_string(),
            default_cooldown_seconds: 90,
            default_duration_seconds: 6,
            supports_duration: false,
            min_duration_seconds: 6,
            max_duration_seconds: 6,
        },
        EffectDefinition {
            id: EffectId::Flash,
            default_label: "Белая вспышка".to_string(),
            category: "Экран и звук".to_string(),
            icon: "sun".to_string(),
            default_cooldown_seconds: 45,
            default_duration_seconds: 3,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 30,
        },
        EffectDefinition {
            id: EffectId::Screamer,
            default_label: "Скример".to_string(),
            category: "Экран и звук".to_string(),
            icon: "volume-2".to_string(),
            default_cooldown_seconds: 90,
            default_duration_seconds: 3,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 30,
        },
        EffectDefinition {
            id: EffectId::SwapWasd,
            default_label: "Пьяные ноги".to_string(),
            category: "Управление".to_string(),
            icon: "shuffle".to_string(),
            default_cooldown_seconds: 75,
            default_duration_seconds: 10,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 60,
        },
        EffectDefinition {
            id: EffectId::Roach,
            default_label: "Таракан".to_string(),
            category: "Экран и звук".to_string(),
            icon: "bug".to_string(),
            default_cooldown_seconds: 75,
            default_duration_seconds: 12,
            supports_duration: true,
            min_duration_seconds: 3,
            max_duration_seconds: 60,
        },
        EffectDefinition {
            id: EffectId::FakeAd,
            default_label: "Реклама".to_string(),
            category: "Экран и звук".to_string(),
            icon: "megaphone".to_string(),
            default_cooldown_seconds: 90,
            default_duration_seconds: 12,
            supports_duration: true,
            min_duration_seconds: 3,
            max_duration_seconds: 30,
        },
        EffectDefinition {
            id: EffectId::Keyhole,
            default_label: "Замочная скважина".to_string(),
            category: "Экран и звук".to_string(),
            icon: "key-round".to_string(),
            default_cooldown_seconds: 75,
            default_duration_seconds: 8,
            supports_duration: true,
            min_duration_seconds: 2,
            max_duration_seconds: 30,
        },
        EffectDefinition {
            id: EffectId::Footsteps,
            default_label: "Шаги за спиной".to_string(),
            category: "Экран и звук".to_string(),
            icon: "footprints".to_string(),
            default_cooldown_seconds: 60,
            default_duration_seconds: 7,
            supports_duration: true,
            min_duration_seconds: 3,
            max_duration_seconds: 20,
        },
        EffectDefinition {
            id: EffectId::Message,
            default_label: "Послание".to_string(),
            category: "Экран и звук".to_string(),
            icon: "message-square".to_string(),
            default_cooldown_seconds: 45,
            default_duration_seconds: 5,
            supports_duration: true,
            min_duration_seconds: 2,
            max_duration_seconds: 15,
        },
        EffectDefinition {
            id: EffectId::Pistol,
            default_label: "Достать пистолет".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "pistol".to_string(),
            default_cooldown_seconds: 30,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
        EffectDefinition {
            id: EffectId::SpamLmb,
            default_label: "Спам ЛКМ".to_string(),
            category: "Управление".to_string(),
            icon: "mouse-pointer-click".to_string(),
            default_cooldown_seconds: 45,
            default_duration_seconds: 2,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 15,
        },
        EffectDefinition {
            id: EffectId::SpamRmb,
            default_label: "Спам ПКМ".to_string(),
            category: "Управление".to_string(),
            icon: "mouse-pointer-click".to_string(),
            default_cooldown_seconds: 45,
            default_duration_seconds: 2,
            supports_duration: true,
            min_duration_seconds: 1,
            max_duration_seconds: 15,
        },
        EffectDefinition {
            id: EffectId::SilentReload,
            default_label: "Тихая перезарядка".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "volume-x".to_string(),
            default_cooldown_seconds: 60,
            default_duration_seconds: 5,
            supports_duration: true,
            min_duration_seconds: 2,
            max_duration_seconds: 12,
        },
        EffectDefinition {
            id: EffectId::RandomBuy,
            default_label: "Случайная закупка".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "shopping-cart".to_string(),
            default_cooldown_seconds: 60,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
        EffectDefinition {
            id: EffectId::SpecialBuy,
            default_label: "Специальная закупка".to_string(),
            category: "Быстрые действия".to_string(),
            icon: "shopping-cart".to_string(),
            default_cooldown_seconds: 60,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        },
    ]
}

pub fn definition_for(id: EffectId) -> EffectDefinition {
    all_effect_definitions()
        .into_iter()
        .find(|def| def.id == id)
        .unwrap_or(EffectDefinition {
            id,
            default_label: id.as_str().to_string(),
            category: "Быстрые действия".to_string(),
            icon: "zap".to_string(),
            default_cooldown_seconds: 30,
            default_duration_seconds: 0,
            supports_duration: false,
            min_duration_seconds: 0,
            max_duration_seconds: 0,
        })
}

/// Exact same deterministic jerk calculation as `ahk/Effects.ahk`.
pub fn mouse_jerk_delta(seed: i32) -> (i32, i32) {
    let abs_seed = i64::from(seed).unsigned_abs();
    let mag_x = ((abs_seed % 1000) as i32) + 1400;
    let x = if abs_seed.is_multiple_of(2) {
        -mag_x
    } else {
        mag_x
    };
    let mag_y = ((abs_seed % 900) as i32) + 1100;
    let y = if (abs_seed / 7).is_multiple_of(2) {
        -mag_y
    } else {
        mag_y
    };
    (x, y)
}

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];
const SOUND_EXTENSIONS: &[&str] = &["wav", "mp3", "ogg"];

fn list_media_files(dir: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if extensions
            .iter()
            .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// Picks a picture and a sound for the ad from one folder. Files that share a name belong together.
/// A sound alone is not enough: the built-in ad has a voice of its own.
pub fn choose_ad_media(dir: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    if list_media_files(dir, IMAGE_EXTENSIONS).is_empty() {
        return (None, None);
    }
    choose_screamer_media(dir, dir)
}

/// Counts valid user screamer images and sounds in the configured directories.
pub fn count_screamer_media(images_dir: &Path, sounds_dir: &Path) -> (usize, usize) {
    let images = list_media_files(images_dir, IMAGE_EXTENSIONS);
    let sounds = list_media_files(sounds_dir, SOUND_EXTENSIONS);
    (images.len(), sounds.len())
}

/// Picks a random image and sound for the screamer effect.
/// If a sound shares the same base filename (stem) as the chosen image, it is preferred.
pub fn choose_screamer_media(
    images_dir: &Path,
    sounds_dir: &Path,
) -> (Option<PathBuf>, Option<PathBuf>) {
    let mut rng = rand::thread_rng();
    let images = list_media_files(images_dir, IMAGE_EXTENSIONS);
    let sounds = list_media_files(sounds_dir, SOUND_EXTENSIONS);

    let chosen_image = images.choose(&mut rng).cloned();
    let chosen_sound = match &chosen_image {
        Some(img) => {
            let stem = img.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let matching: Vec<&PathBuf> = sounds
                .iter()
                .filter(|snd| {
                    snd.file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| !stem.is_empty() && s.eq_ignore_ascii_case(stem))
                })
                .collect();
            if !matching.is_empty() {
                matching.choose(&mut rng).map(|p| (*p).clone())
            } else {
                sounds.choose(&mut rng).cloned()
            }
        }
        None => sounds.choose(&mut rng).cloned(),
    };
    (chosen_image, chosen_sound)
}

/// Chooses different items for one press of `random_buy`.
pub fn choose_purchases(buy: &BuySettings, seed: i32) -> Vec<u8> {
    let mut rng = StdRng::seed_from_u64(u64::from(seed.unsigned_abs()));
    buy.items
        .choose_multiple(&mut rng, buy.count as usize)
        .copied()
        .collect()
}

#[derive(Debug, Default)]
struct ActiveHolds {
    key_blocks: HashMap<KeyCode, u32>,
    held_keys: HashMap<KeyCode, u32>,
    held_mouse: HashMap<MouseButton, u32>,
    lmb_release_blocks: u32,
    movement_swaps: u32,
    input_blocks: u32,
    space_watches: u32,
    weapon_locks: u32,
}

impl ActiveHolds {
    fn blocked_mask(&self) -> u128 {
        let mut mask = 0u128;
        for (&key, &count) in &self.key_blocks {
            if count > 0 {
                mask |= key.bit();
            }
        }
        mask
    }
}

/// Timing parameters for [`EffectEngine`] (allows fast tests without changing production timing).
#[derive(Debug, Clone, Copy)]
pub struct EffectTimings {
    pub tap_hold_ms: u64,
    pub knife_hold_ms: u64,
    pub min_timed_ms: u64,
    pub grenade: GrenadeTimings,
    pub key_repeat_ms: u64,
    /// Between "take the main weapon" and "drop it".
    pub switch_ms: u64,
    /// One click of the mouse spam: this long down and this long up.
    pub click_ms: u64,
    /// How long the game gets to open the buy menu or to go one level deeper.
    pub menu_ms: u64,
    /// The longest wait for the buy menu to appear or to go away.
    pub menu_limit_ms: u64,
    pub ad_poll_ms: u64,
    pub watchdog_margin_ms: u64,
}

/// Presses of Space that close the ad early.
pub const AD_CLOSE_PRESSES: u32 = 5;

impl Default for EffectTimings {
    fn default() -> Self {
        Self {
            tap_hold_ms: 50,
            knife_hold_ms: 100,
            min_timed_ms: 1_000,
            grenade: GrenadeTimings::default(),
            key_repeat_ms: 300,
            switch_ms: 120,
            click_ms: 35,
            menu_ms: 130,
            menu_limit_ms: 700,
            ad_poll_ms: 40,
            watchdog_margin_ms: WATCHDOG_MARGIN_MS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectExecutionOutcome {
    pub status: &'static str,
    pub detail: String,
}

/// Coordinates native effect execution, refcounted key/mouse holds and blocks,
/// instant cancellation (emergency stop / pause / room stop / session lock),
/// and per-effect watchdog limits.
pub struct EffectEngine {
    backend: Arc<dyn InputBackend>,
    holds: Arc<Mutex<ActiveHolds>>,
    cancel_epoch: Arc<AtomicU64>,
    cancel_notify: Arc<Notify>,
    timings: EffectTimings,
    grenade: Mutex<GrenadeTimings>,
    buy: Mutex<BuySettings>,
    ads_dir: PathBuf,
}

impl EffectEngine {
    pub fn new(backend: Arc<dyn InputBackend>) -> Self {
        Self::with_timings(backend, EffectTimings::default())
    }

    pub fn with_timings(backend: Arc<dyn InputBackend>, timings: EffectTimings) -> Self {
        Self {
            backend,
            holds: Arc::new(Mutex::new(ActiveHolds::default())),
            cancel_epoch: Arc::new(AtomicU64::new(0)),
            cancel_notify: Arc::new(Notify::new()),
            grenade: Mutex::new(timings.grenade),
            buy: Mutex::default(),
            timings,
            ads_dir: PathBuf::new(),
        }
    }

    /// Folder with the player's own ads.
    pub fn with_ads_dir(mut self, dir: PathBuf) -> Self {
        self.ads_dir = dir;
        self
    }

    /// Counts from the next grenade on.
    pub fn set_grenade_timings(&self, timings: GrenadeTimings) {
        *self.lock_grenade() = timings;
    }

    /// Counts from the next purchase on.
    pub fn set_buy_settings(&self, buy: BuySettings) {
        *self.lock_buy() = buy;
    }

    fn lock_buy(&self) -> std::sync::MutexGuard<'_, BuySettings> {
        self.buy.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_grenade(&self) -> std::sync::MutexGuard<'_, GrenadeTimings> {
        match self.grenade.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    pub fn current_epoch(&self) -> u64 {
        self.cancel_epoch.load(Ordering::SeqCst)
    }

    /// Cancels all active effects immediately and releases every held key, mouse button, and block.
    pub fn cancel_all(&self) {
        self.cancel_epoch.fetch_add(1, Ordering::SeqCst);
        self.cancel_notify.notify_waiters();
        {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            holds.key_blocks.clear();
            holds.held_keys.clear();
            holds.held_mouse.clear();
            holds.lmb_release_blocks = 0;
            holds.movement_swaps = 0;
            holds.input_blocks = 0;
            holds.space_watches = 0;
            holds.weapon_locks = 0;
        }
        self.backend.release_all();
    }

    /// Executes a single effect with full RAII cleanup and watchdog enforcement.
    pub async fn execute(
        &self,
        effect_id: EffectId,
        duration_ms: u64,
        seed: i32,
        screamer_images_dir: &Path,
        screamer_sounds_dir: &Path,
        epoch_at_start: u64,
    ) -> EffectExecutionOutcome {
        self.execute_with(
            effect_id,
            duration_ms,
            seed,
            screamer_images_dir,
            screamer_sounds_dir,
            epoch_at_start,
            None,
            &[],
        )
        .await
    }

    /// Like [`Self::execute`], with what a friend wrote for the `message` effect or picked for
    /// `special_buy`.
    #[allow(clippy::too_many_arguments)]
    pub async fn execute_with(
        &self,
        effect_id: EffectId,
        duration_ms: u64,
        seed: i32,
        screamer_images_dir: &Path,
        screamer_sounds_dir: &Path,
        epoch_at_start: u64,
        message: Option<&Message>,
        items: &[u8],
    ) -> EffectExecutionOutcome {
        if self.cancel_epoch.load(Ordering::SeqCst) != epoch_at_start {
            return EffectExecutionOutcome {
                status: "failed",
                detail: "Отменено".to_string(),
            };
        }

        let local_cancel = Arc::new(AtomicBool::new(false));
        let local_notify = Arc::new(Notify::new());

        let watchdog_limit = self.watchdog_duration_for(effect_id, duration_ms);
        let watchdog_handle = if let Some(limit) = watchdog_limit {
            let cancel_flag = Arc::clone(&local_cancel);
            let notify = Arc::clone(&local_notify);
            let backend = Arc::clone(&self.backend);
            Some(AbortOnDrop(tokio::spawn(async move {
                tokio::time::sleep(limit).await;
                if !cancel_flag.swap(true, Ordering::SeqCst) {
                    warn!("Effect watchdog triggered for {effect_id:?} after {limit:?}");
                    notify.notify_waiters();
                    backend.release_all();
                }
            })))
        } else {
            None
        };

        let result = self
            .run_effect_inner(
                effect_id,
                duration_ms,
                seed,
                screamer_images_dir,
                screamer_sounds_dir,
                epoch_at_start,
                &local_cancel,
                &local_notify,
                message,
                items,
            )
            .await;

        drop(watchdog_handle);

        match result {
            Ok(()) => EffectExecutionOutcome {
                status: "executed",
                detail: format!("Выполнено: {}", effect_id.as_str()),
            },
            Err(err) => EffectExecutionOutcome {
                status: "failed",
                detail: err,
            },
        }
    }

    fn watchdog_duration_for(&self, effect_id: EffectId, duration_ms: u64) -> Option<Duration> {
        let margin = self.timings.watchdog_margin_ms;
        match effect_id {
            EffectId::HoldCtrl
            | EffectId::BlockWasd
            | EffectId::BlockLmb
            | EffectId::SwapWasd
            | EffectId::Flash
            | EffectId::Screamer
            | EffectId::Roach
            | EffectId::FakeAd
            | EffectId::Keyhole
            | EffectId::Footsteps
            | EffectId::SpamLmb
            | EffectId::SpamRmb
            | EffectId::SilentReload
            | EffectId::Message => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                Some(Duration::from_millis(effective.saturating_add(margin)))
            }
            EffectId::GrenadeFeet => {
                let total = self.lock_grenade().total_ms();
                Some(Duration::from_millis(total.saturating_add(margin)))
            }
            _ => None,
        }
    }

    async fn sleep_interruptible(
        &self,
        ms: u64,
        epoch_at_start: u64,
        local_cancel: &AtomicBool,
        local_notify: &Notify,
    ) -> Result<(), String> {
        if ms == 0 {
            return if self.is_cancelled(epoch_at_start, local_cancel) {
                Err("Отменено".to_string())
            } else {
                Ok(())
            };
        }
        let global_fut = self.cancel_notify.notified();
        let local_fut = local_notify.notified();
        tokio::pin!(global_fut);
        tokio::pin!(local_fut);
        global_fut.as_mut().enable();
        local_fut.as_mut().enable();

        if self.is_cancelled(epoch_at_start, local_cancel) {
            return Err("Отменено".to_string());
        }

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(ms)) => Ok(()),
            _ = global_fut => Err("Отменено".to_string()),
            _ = local_fut => Err("Превышено время эффекта".to_string()),
        }
    }

    fn is_cancelled(&self, epoch_at_start: u64, local_cancel: &AtomicBool) -> bool {
        self.cancel_epoch.load(Ordering::SeqCst) != epoch_at_start
            || local_cancel.load(Ordering::SeqCst)
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_effect_inner(
        &self,
        effect_id: EffectId,
        duration_ms: u64,
        seed: i32,
        screamer_images_dir: &Path,
        screamer_sounds_dir: &Path,
        epoch_at_start: u64,
        local_cancel: &AtomicBool,
        local_notify: &Notify,
        message: Option<&Message>,
        items: &[u8],
    ) -> Result<(), String> {
        let game = self.backend.game_config();
        match effect_id {
            EffectId::Knife | EffectId::Pistol => {
                self.backend.ensure_cs2_foreground()?;
                let _hold =
                    self.acquire_key_hold(game.key(if effect_id == EffectId::Knife {
                        Action::Knife
                    } else {
                        Action::Pistol
                    })?)?;
                self.sleep_interruptible(
                    self.timings.knife_hold_ms,
                    epoch_at_start,
                    local_cancel,
                    local_notify,
                )
                .await?;
                Ok(())
            }
            EffectId::Reload => {
                let _hold = self.acquire_key_hold(game.key(Action::Reload)?)?;
                self.sleep_interruptible(
                    self.timings.tap_hold_ms,
                    epoch_at_start,
                    local_cancel,
                    local_notify,
                )
                .await?;
                Ok(())
            }
            EffectId::Jump => {
                let _hold = self.acquire_key_hold(game.key(Action::Jump)?)?;
                self.sleep_interruptible(
                    self.timings.tap_hold_ms,
                    epoch_at_start,
                    local_cancel,
                    local_notify,
                )
                .await?;
                Ok(())
            }
            EffectId::DropWeapon => {
                // The knife cannot be dropped. First the pistol, then the main weapon: whoever has
                // no main weapon ends up with the pistol.
                let tap =
                    |key, after| self.tap(key, after, epoch_at_start, local_cancel, local_notify);
                let (pistol, main, drop) = (
                    game.key(Action::Pistol)?,
                    game.key(Action::MainWeapon)?,
                    game.key(Action::Drop)?,
                );
                let _block = self.acquire_key_block(&game.weapon_keys())?;
                tap(pistol, self.timings.tap_hold_ms).await?;
                tap(main, self.timings.switch_ms).await?;
                tap(drop, 0).await
            }
            EffectId::SpamLmb | EffectId::SpamRmb => {
                let button = if effect_id == EffectId::SpamLmb {
                    MouseButton::Left
                } else {
                    MouseButton::Right
                };
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let ends = tokio::time::Instant::now() + Duration::from_millis(effective);
                while tokio::time::Instant::now() < ends {
                    let click = self.acquire_mouse_hold(button)?;
                    self.sleep_interruptible(
                        self.timings.click_ms,
                        epoch_at_start,
                        local_cancel,
                        local_notify,
                    )
                    .await?;
                    drop(click);
                    self.sleep_interruptible(
                        self.timings.click_ms,
                        epoch_at_start,
                        local_cancel,
                        local_notify,
                    )
                    .await?;
                }
                Ok(())
            }
            EffectId::SilentReload => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let reload = game.key(Action::Reload)?;
                // CS2 reloads silently, and slowly, while R is held. Shooting or another weapon
                // would end it, so neither works meanwhile.
                let _lock = self.acquire_weapon_lock()?;
                let _block = self.acquire_key_block(&game.weapon_keys())?;
                let _hold = self.acquire_key_hold(reload)?;
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::RandomBuy | EffectId::SpecialBuy => {
                let items = if effect_id == EffectId::RandomBuy {
                    choose_purchases(&self.lock_buy(), seed)
                } else {
                    BuySettings::clean_order(items)
                };
                self.buy_items(&game, &items, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::MouseJerk => {
                let (dx, dy) = mouse_jerk_delta(seed);
                self.backend.mouse_move_relative(dx, dy)
            }
            EffectId::HoldCtrl => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                // The player's own Ctrl is ignored meanwhile: letting go of it would stand them up.
                let duck = game.key(Action::Duck)?;
                let _block = self.acquire_key_block(&[duck])?;
                let _hold = self.acquire_key_hold(duck)?;
                let ends = tokio::time::Instant::now() + Duration::from_millis(effective);
                loop {
                    let left = ends.saturating_duration_since(tokio::time::Instant::now());
                    if left.is_zero() {
                        return Ok(());
                    }
                    let pause = (left.as_millis() as u64).clamp(1, self.timings.key_repeat_ms);
                    self.sleep_interruptible(pause, epoch_at_start, local_cancel, local_notify)
                        .await?;
                    let _ = self.backend.repeat_key(duck);
                }
            }
            EffectId::BlockWasd => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let _block = self.acquire_key_block(&game.movement()?)?;
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::BlockLmb => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let _lmb_block = self.acquire_lmb_release_block()?;
                let _mouse_hold = self.acquire_mouse_hold(MouseButton::Left)?;
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::GrenadeFeet => {
                let steps = *self.lock_grenade();
                let wait = |ms: u32| {
                    self.sleep_interruptible(
                        u64::from(ms),
                        epoch_at_start,
                        local_cancel,
                        local_notify,
                    )
                };
                let (grenade, duck, fire) = (
                    game.key(Action::Grenade)?,
                    game.key(Action::Duck)?,
                    game.key(Action::SecondaryFire)?,
                );
                // The player can only watch, from the first moment until after the explosion.
                let _input_block = self.acquire_input_block()?;

                let grenade_key = self.acquire_key_hold(grenade)?;
                wait(steps.key_ms).await?;
                drop(grenade_key);
                wait(steps.draw_ms).await?;

                // Straight down, in four moves.
                for quarter in 1..=4 {
                    self.backend.mouse_move_relative(0, 2200)?;
                    wait(steps.look_ms * quarter / 4 - steps.look_ms * (quarter - 1) / 4).await?;
                }
                wait(steps.crouch_ms).await?;

                let crouch = self.acquire_key_hold(duck)?;
                wait(steps.aim_ms).await?;
                // The right button throws underhand, when it is let go.
                let throw: Box<dyn Send> = if fire == KeyCode::Mouse2 {
                    Box::new(self.acquire_mouse_hold(MouseButton::Right)?)
                } else {
                    Box::new(self.acquire_key_hold(fire)?)
                };
                wait(steps.throw_ms).await?;
                drop(throw);
                wait(steps.stand_ms).await?;

                // The grenade is on its way. Stand up and wait for it.
                drop(crouch);
                wait(steps.release_ms).await
            }
            EffectId::Flash => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let overlay = self.backend.show_flash_overlay()?;
                let _guard = OverlayGuard(Some(overlay));
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::Screamer => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let (image, sound) =
                    choose_screamer_media(screamer_images_dir, screamer_sounds_dir);
                let overlay = self.backend.show_screamer_overlay(image, sound)?;
                let _guard = OverlayGuard(Some(overlay));
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::SwapWasd => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let _swap = self.acquire_movement_swap(game.movement()?)?;
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::Roach => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let overlay = self
                    .backend
                    .show_roach_overlay(u64::from(seed.unsigned_abs()))?;
                let _guard = OverlayGuard(Some(overlay));
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::FakeAd => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let (image, sound) = choose_ad_media(&self.ads_dir);
                let _watch = self.acquire_space_watch();
                let before = self.backend.space_presses();
                let guard = OverlayGuard(Some(self.backend.show_ad_overlay(
                    image,
                    sound,
                    AD_CLOSE_PRESSES,
                )?));
                let ends = tokio::time::Instant::now() + Duration::from_millis(effective);
                let mut shown = AD_CLOSE_PRESSES;
                while tokio::time::Instant::now() < ends {
                    self.sleep_interruptible(
                        self.timings.ad_poll_ms,
                        epoch_at_start,
                        local_cancel,
                        local_notify,
                    )
                    .await?;
                    let pressed = self.backend.space_presses().wrapping_sub(before);
                    let remaining = AD_CLOSE_PRESSES.saturating_sub(pressed);
                    if remaining == 0 {
                        break;
                    }
                    if remaining != shown {
                        shown = remaining;
                        if let Some(overlay) = &guard.0 {
                            overlay.set_remaining(remaining);
                        }
                    }
                }
                Ok(())
            }
            EffectId::Keyhole => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let _guard = OverlayGuard(Some(self.backend.show_keyhole_overlay()?));
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::Footsteps => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let sound = self
                    .backend
                    .play_footsteps(u64::from(seed.unsigned_abs()))?;
                let _guard = OverlayGuard(Some(sound));
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
            EffectId::Message => {
                let effective = duration_ms.max(self.timings.min_timed_ms);
                let message = message.ok_or("Нет текста")?;
                let _guard = OverlayGuard(Some(self.backend.show_message_overlay(message)?));
                self.sleep_interruptible(effective, epoch_at_start, local_cancel, local_notify)
                    .await
            }
        }
    }

    /// Buys cells of the buy menu one after another. It does not matter whether the player has the
    /// menu open: it is closed first, so that every purchase starts from the same place.
    async fn buy_items(
        &self,
        game: &GameConfig,
        items: &[u8],
        epoch_at_start: u64,
        local_cancel: &AtomicBool,
        local_notify: &Notify,
    ) -> Result<(), String> {
        if items.is_empty() {
            return Err("Не выбрано, что купить".to_string());
        }
        if !game.digits_buy {
            return Err("В настройках CS2 выключена покупка цифрами".to_string());
        }
        let menu = game.key(Action::BuyMenu)?;
        self.backend.ensure_cs2_foreground()?;
        let tap = |key, after| self.tap(key, after, epoch_at_start, local_cancel, local_notify);
        let wait = |open| self.wait_for_menu(open, epoch_at_start, local_cancel, local_notify);

        // The player's own digits would buy something else.
        let mut keys = game.weapon_keys();
        for digit in (1..=5).map(KeyCode::digit) {
            if !keys.contains(&digit) {
                keys.push(digit);
            }
        }
        let _block = self.acquire_key_block(&keys)?;

        if self.backend.menu_open() == Some(true) {
            tap(menu, 0).await?;
            if !wait(false).await? {
                return Err("В игре открыто другое меню".to_string());
            }
        }
        for item in items {
            // Opened anew for every item, so that the first digit is always a column.
            tap(menu, 0).await?;
            if !wait(true).await? {
                return Err("Меню закупки не открылось: не та зона или время вышло".to_string());
            }
            for digit in [item / 10, item % 10] {
                // Without the menu a digit would change the weapon.
                if self.backend.menu_open() == Some(false) {
                    return Err("Меню закупки закрылось".to_string());
                }
                tap(KeyCode::digit(digit), self.timings.menu_ms).await?;
            }
            if self.backend.menu_open() != Some(false) {
                tap(menu, 0).await?;
                wait(false).await?;
            }
        }
        Ok(())
    }

    /// Waits until the menu is open or closed, and then a moment for the game to follow. `false`
    /// if that does not happen.
    async fn wait_for_menu(
        &self,
        open: bool,
        epoch_at_start: u64,
        local_cancel: &AtomicBool,
        local_notify: &Notify,
    ) -> Result<bool, String> {
        const POLL_MS: u64 = 10;
        let pause = |ms| self.sleep_interruptible(ms, epoch_at_start, local_cancel, local_notify);
        let ends = tokio::time::Instant::now() + Duration::from_millis(self.timings.menu_limit_ms);
        while self.backend.menu_open().is_some_and(|now| now != open) {
            if tokio::time::Instant::now() >= ends {
                return Ok(false);
            }
            pause(POLL_MS).await?;
        }
        pause(self.timings.menu_ms).await?;
        Ok(true)
    }

    /// Presses a key briefly and waits a moment.
    async fn tap(
        &self,
        key: KeyCode,
        after_ms: u64,
        epoch_at_start: u64,
        local_cancel: &AtomicBool,
        local_notify: &Notify,
    ) -> Result<(), String> {
        let hold = self.acquire_key_hold(key)?;
        self.sleep_interruptible(
            self.timings.tap_hold_ms,
            epoch_at_start,
            local_cancel,
            local_notify,
        )
        .await?;
        drop(hold);
        self.sleep_interruptible(after_ms, epoch_at_start, local_cancel, local_notify)
            .await
    }

    fn acquire_key_hold(&self, key: KeyCode) -> Result<KeyHoldGuard, String> {
        {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            *holds.held_keys.entry(key).or_insert(0) += 1;
        }
        if let Err(err) = self.backend.key_down(key) {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if let Some(c) = holds.held_keys.get_mut(&key) {
                *c = c.saturating_sub(1);
            }
            return Err(err);
        }
        Ok(KeyHoldGuard {
            key,
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        })
    }

    fn acquire_mouse_hold(&self, button: MouseButton) -> Result<MouseHoldGuard, String> {
        {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            *holds.held_mouse.entry(button).or_insert(0) += 1;
        }
        if let Err(err) = self.backend.mouse_down(button) {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if let Some(c) = holds.held_mouse.get_mut(&button) {
                *c = c.saturating_sub(1);
            }
            return Err(err);
        }
        Ok(MouseHoldGuard {
            button,
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        })
    }

    fn acquire_key_block(&self, keys: &[KeyCode]) -> Result<KeyBlockGuard, String> {
        let mask = {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            for &key in keys {
                *holds.key_blocks.entry(key).or_insert(0) += 1;
            }
            holds.blocked_mask()
        };
        if let Err(err) = self.backend.apply_blocked_key_mask(mask) {
            let prev_mask = {
                let mut holds = match self.holds.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                for &key in keys {
                    if let Some(c) = holds.key_blocks.get_mut(&key) {
                        *c = c.saturating_sub(1);
                    }
                }
                holds.blocked_mask()
            };
            let _ = self.backend.apply_blocked_key_mask(prev_mask);
            return Err(err);
        }
        for &key in keys {
            let _ = self.backend.release_player_key(key);
        }
        Ok(KeyBlockGuard {
            keys: keys.to_vec(),
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        })
    }

    fn acquire_input_block(&self) -> Result<InputBlockGuard, String> {
        self.holds().input_blocks += 1;
        let guard = InputBlockGuard {
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        };
        self.backend.set_all_input_blocked(true)?;
        Ok(guard)
    }

    fn holds(&self) -> std::sync::MutexGuard<'_, ActiveHolds> {
        self.holds.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn acquire_movement_swap(&self, keys: [KeyCode; 4]) -> Result<MovementSwapGuard, String> {
        self.holds().movement_swaps += 1;
        // The guard undoes the count and the swap if the backend refuses.
        let guard = MovementSwapGuard {
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        };
        self.backend.set_movement_swapped(Some(keys))?;
        Ok(guard)
    }

    fn acquire_weapon_lock(&self) -> Result<WeaponLockGuard, String> {
        self.holds().weapon_locks += 1;
        let guard = WeaponLockGuard {
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        };
        self.backend.set_weapon_locked(true)?;
        Ok(guard)
    }

    fn acquire_space_watch(&self) -> SpaceWatchGuard {
        self.holds().space_watches += 1;
        self.backend.set_space_watched(true);
        SpaceWatchGuard {
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        }
    }

    fn acquire_lmb_release_block(&self) -> Result<LmbReleaseBlockGuard, String> {
        {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            holds.lmb_release_blocks += 1;
        }
        if let Err(err) = self.backend.set_lmb_release_blocked(true) {
            let still = {
                let mut holds = match self.holds.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                holds.lmb_release_blocks = holds.lmb_release_blocks.saturating_sub(1);
                holds.lmb_release_blocks > 0
            };
            let _ = self.backend.set_lmb_release_blocked(still);
            return Err(err);
        }
        Ok(LmbReleaseBlockGuard {
            holds: Arc::clone(&self.holds),
            backend: Arc::clone(&self.backend),
        })
    }
}

impl Drop for EffectEngine {
    fn drop(&mut self) {
        self.cancel_all();
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct KeyHoldGuard {
    key: KeyCode,
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for KeyHoldGuard {
    fn drop(&mut self) {
        let should_release = {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            match holds.held_keys.get_mut(&self.key) {
                Some(count) if *count > 1 => {
                    *count -= 1;
                    false
                }
                _ => {
                    holds.held_keys.remove(&self.key);
                    true
                }
            }
        };
        if should_release {
            let _ = self.backend.key_up(self.key);
        }
    }
}

struct MouseHoldGuard {
    button: MouseButton,
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for MouseHoldGuard {
    fn drop(&mut self) {
        let should_release = {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            match holds.held_mouse.get_mut(&self.button) {
                Some(count) if *count > 1 => {
                    *count -= 1;
                    false
                }
                _ => {
                    holds.held_mouse.remove(&self.button);
                    true
                }
            }
        };
        if should_release {
            let _ = self.backend.mouse_up(self.button);
        }
    }
}

struct KeyBlockGuard {
    keys: Vec<KeyCode>,
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for KeyBlockGuard {
    fn drop(&mut self) {
        let mask = {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            for &key in &self.keys {
                if let Some(count) = holds.key_blocks.get_mut(&key) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        holds.key_blocks.remove(&key);
                    }
                }
            }
            holds.blocked_mask()
        };
        let _ = self.backend.apply_blocked_key_mask(mask);
        for &key in &self.keys {
            let _ = self.backend.release_player_key(key);
        }
    }
}

struct InputBlockGuard {
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for InputBlockGuard {
    fn drop(&mut self) {
        let still = {
            let mut holds = self.holds.lock().unwrap_or_else(|e| e.into_inner());
            holds.input_blocks = holds.input_blocks.saturating_sub(1);
            holds.input_blocks > 0
        };
        if !still {
            let _ = self.backend.set_all_input_blocked(false);
        }
    }
}

struct LmbReleaseBlockGuard {
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for LmbReleaseBlockGuard {
    fn drop(&mut self) {
        let still_blocked = {
            let mut holds = match self.holds.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            holds.lmb_release_blocks = holds.lmb_release_blocks.saturating_sub(1);
            holds.lmb_release_blocks > 0
        };
        if !still_blocked {
            let _ = self.backend.set_lmb_release_blocked(false);
        }
    }
}

struct MovementSwapGuard {
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for MovementSwapGuard {
    fn drop(&mut self) {
        let still = {
            let mut holds = self.holds.lock().unwrap_or_else(|e| e.into_inner());
            holds.movement_swaps = holds.movement_swaps.saturating_sub(1);
            holds.movement_swaps > 0
        };
        if !still {
            let _ = self.backend.set_movement_swapped(None);
        }
    }
}

struct WeaponLockGuard {
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for WeaponLockGuard {
    fn drop(&mut self) {
        let still = {
            let mut holds = self.holds.lock().unwrap_or_else(|e| e.into_inner());
            holds.weapon_locks = holds.weapon_locks.saturating_sub(1);
            holds.weapon_locks > 0
        };
        if !still {
            let _ = self.backend.set_weapon_locked(false);
        }
    }
}

struct SpaceWatchGuard {
    holds: Arc<Mutex<ActiveHolds>>,
    backend: Arc<dyn InputBackend>,
}

impl Drop for SpaceWatchGuard {
    fn drop(&mut self) {
        let still = {
            let mut holds = self.holds.lock().unwrap_or_else(|e| e.into_inner());
            holds.space_watches = holds.space_watches.saturating_sub(1);
            holds.space_watches > 0
        };
        if !still {
            self.backend.set_space_watched(false);
        }
    }
}

struct OverlayGuard(Option<Box<dyn OverlayHandle>>);

impl Drop for OverlayGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.close();
        }
    }
}
