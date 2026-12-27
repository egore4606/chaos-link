#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod diagnostics;
pub mod directory;
pub mod effects;
pub mod footsteps;
pub mod guard;
pub mod hotkey;
pub mod keys;
pub mod logging;
pub mod migration;
pub mod models;
pub mod roach;
pub mod room;
pub mod server;
pub mod storage;
pub mod updates;

pub const APP_VERSION: &str = env!("CHAOS_LINK_VERSION");
pub const DEFAULT_DIRECTORY_URL: &str = "https://chaos.egore4606.eu";
pub const PROTOCOL_VERSION: u32 = 1;
pub const CONSENT_VERSION: u32 = 1;
pub const MAX_JOURNAL_ENTRIES: usize = 500;
pub const MAX_SNAPSHOT_EVENTS: usize = 24;
pub const MAX_CONTROLLERS: usize = 60;
pub const MAX_WS_MESSAGE_BYTES: usize = 16 * 1024;
/// Effects start at once: every millisecond between the friend's press and the game counts.
pub const DEFAULT_EXECUTION_LEAD_MS: i64 = 0;
pub const TEST_COUNTDOWN_MS: u64 = 3_000;
pub const WATCHDOG_MARGIN_MS: u64 = 2_000;
