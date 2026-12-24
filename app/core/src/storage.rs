use rand::RngCore;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

use crate::directory::{hex_lower, is_valid_directory_secret};
use crate::models::{AppSecrets, AppSettings, CorruptFileNotice, Language};

const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Entropy bound to DPAPI secret encryption (`CryptProtectData`).
pub const DPAPI_ENTROPY: &[u8] = b"ChaosLink-Secrets-v1";

/// Abstraction over OS secret encryption (DPAPI on Windows, plain store for Linux unit tests).
pub trait SecretProtector: Send + Sync {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, String>;
    fn unprotect(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String>;
}

/// Pass-through protector used strictly in platform-independent unit tests.
#[derive(Debug, Default)]
pub struct PlainSecretProtector;

impl SecretProtector for PlainSecretProtector {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plaintext.to_vec())
    }

    fn unprotect(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(ciphertext.to_vec())
    }
}

#[derive(Debug, Clone)]
pub struct StoragePaths {
    /// `%APPDATA%\ChaosLink` — settings, DPAPI secrets, default screamer folders.
    pub config_dir: PathBuf,
    /// `%LOCALAPPDATA%\ChaosLink-data` — logs, WebView2 user data, non-secret runtime state.
    pub data_dir: PathBuf,
}

impl StoragePaths {
    pub fn new(config_dir: PathBuf, data_dir: PathBuf) -> Self {
        Self {
            config_dir,
            data_dir,
        }
    }

    pub fn settings_path(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn secrets_path(&self) -> PathBuf {
        self.config_dir.join("secrets.dpapi")
    }

    pub fn default_screamer_images_dir(&self) -> PathBuf {
        self.config_dir.join("screamer").join("images")
    }

    pub fn default_screamer_sounds_dir(&self) -> PathBuf {
        self.config_dir.join("screamer").join("sounds")
    }

    /// The player's own pictures and sounds for the ad effect.
    pub fn ads_dir(&self) -> PathBuf {
        self.config_dir.join("ads")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn webview_dir(&self) -> PathBuf {
        self.data_dir.join("webview")
    }

    /// Installers the app has downloaded to update itself.
    pub fn updates_dir(&self) -> PathBuf {
        self.data_dir.join("updates")
    }

    pub fn runtime_status_path(&self) -> PathBuf {
        self.data_dir.join("status.json")
    }

    pub fn ensure_directories(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.config_dir)?;
        fs::create_dir_all(self.default_screamer_images_dir())?;
        fs::create_dir_all(self.default_screamer_sounds_dir())?;
        fs::create_dir_all(self.ads_dir())?;
        fs::create_dir_all(self.logs_dir())?;
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("secret protection error: {0}")]
    SecretProtection(String),
}

#[derive(Debug, Clone)]
pub struct LoadedStorage {
    pub settings: AppSettings,
    pub secrets: AppSecrets,
    pub corrupt_files: Vec<CorruptFileNotice>,
}

pub fn generate_room_code() -> String {
    generate_code_chars(4)
}

pub fn generate_guest_password() -> String {
    generate_code_chars(8)
}

/// Long enough that nobody guesses it: it gives the host's rights.
pub fn generate_admin_password() -> String {
    generate_code_chars(20)
}

pub fn generate_directory_secret() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex_lower(&bytes)
}

fn generate_code_chars(len: usize) -> String {
    let mut buf = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.into_iter()
        .map(|b| CODE_ALPHABET[(b as usize) % CODE_ALPHABET.len()] as char)
        .collect()
}

/// Atomically writes `bytes` to `path` by writing to a sibling temp file, fsyncing,
/// and renaming over the destination.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let temp_name = format!(
        ".{file_name}.tmp.{}.{}",
        std::process::id(),
        Uuid::new_v4().simple()
    );
    let temp_path = path.with_file_name(temp_name);
    {
        let mut file = File::create(&temp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    if let Err(err) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    Ok(())
}

/// Moves a corrupt file aside to `<path>.corrupt.<timestamp>` so the user never silently loses it.
fn quarantine_corrupt_file(path: &Path) -> Option<PathBuf> {
    if !path.exists() {
        return None;
    }
    let ts = chrono::Utc::now().timestamp();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("corrupt");
    let mut backup = path.with_file_name(format!("{file_name}.corrupt.{ts}"));
    if backup.exists() {
        backup = path.with_file_name(format!(
            "{file_name}.corrupt.{ts}.{}",
            Uuid::new_v4().simple()
        ));
    }
    fs::rename(path, &backup).ok()?;
    Some(backup)
}

pub fn save_settings(paths: &StoragePaths, settings: &AppSettings) -> Result<(), StorageError> {
    let bytes = serde_json::to_vec_pretty(settings)?;
    write_atomic(&paths.settings_path(), &bytes)?;
    Ok(())
}

pub fn save_secrets(
    paths: &StoragePaths,
    secrets: &AppSecrets,
    protector: &dyn SecretProtector,
) -> Result<(), StorageError> {
    let plain = serde_json::to_vec(secrets)?;
    let encrypted = protector
        .protect(&plain)
        .map_err(StorageError::SecretProtection)?;
    write_atomic(&paths.secrets_path(), &encrypted)?;
    Ok(())
}

pub fn load_secrets(
    paths: &StoragePaths,
    protector: &dyn SecretProtector,
) -> Result<AppSecrets, StorageError> {
    let raw = fs::read(paths.secrets_path())?;
    let decrypted = protector
        .unprotect(&raw)
        .map_err(StorageError::SecretProtection)?;
    let secrets: AppSecrets = serde_json::from_slice(&decrypted)?;
    if !is_valid_directory_secret(&secrets.directory_secret) || secrets.guest_password.len() < 4 {
        return Err(StorageError::SecretProtection(
            "decrypted secrets failed validation".to_string(),
        ));
    }
    Ok(secrets)
}

/// Loads settings and secrets from disk, creating defaults on first start or quarantining
/// corrupt files aside and replacing them with clean defaults.
pub fn load_or_initialize(
    paths: &StoragePaths,
    protector: &dyn SecretProtector,
    default_language: Language,
) -> Result<LoadedStorage, StorageError> {
    paths.ensure_directories()?;
    let mut corrupt_files = Vec::new();

    let default_images = paths
        .default_screamer_images_dir()
        .to_string_lossy()
        .to_string();
    let default_sounds = paths
        .default_screamer_sounds_dir()
        .to_string_lossy()
        .to_string();

    let settings_path = paths.settings_path();
    let mut settings = if settings_path.exists() {
        match fs::read(&settings_path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
                let trimmed = text.trim_start_matches('\u{feff}');
                serde_json::from_str::<AppSettings>(trimmed).map_err(|e| e.to_string())
            }) {
            Ok(mut parsed) => {
                if parsed.local_room.trim().len() < 3 {
                    parsed.local_room = generate_room_code();
                }
                if parsed.screamer_images_dir.trim().is_empty() {
                    parsed.screamer_images_dir = default_images.clone();
                }
                if parsed.screamer_sounds_dir.trim().is_empty() {
                    parsed.screamer_sounds_dir = default_sounds.clone();
                }
                parsed.sanitize();
                parsed
            }
            Err(reason) => {
                let backup = quarantine_corrupt_file(&settings_path)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                corrupt_files.push(CorruptFileNotice {
                    file_name: "settings.json".to_string(),
                    backup_path: backup,
                    reason,
                });
                let fresh = AppSettings::default_with(
                    default_language,
                    generate_room_code(),
                    default_images.clone(),
                    default_sounds.clone(),
                );
                save_settings(paths, &fresh)?;
                fresh
            }
        }
    } else {
        let fresh = AppSettings::default_with(
            default_language,
            generate_room_code(),
            default_images.clone(),
            default_sounds.clone(),
        );
        save_settings(paths, &fresh)?;
        fresh
    };

    // Ensure configured screamer directories exist if they are inside our config dir.
    let _ = fs::create_dir_all(&settings.screamer_images_dir);
    let _ = fs::create_dir_all(&settings.screamer_sounds_dir);
    settings.sanitize();

    let secrets_path = paths.secrets_path();
    let secrets = if secrets_path.exists() {
        match load_secrets(paths, protector) {
            Ok(mut loaded) => {
                if loaded.admin_password.len() < 16 {
                    loaded.admin_password = generate_admin_password();
                    save_secrets(paths, &loaded, protector)?;
                }
                loaded
            }
            Err(err) => {
                let backup = quarantine_corrupt_file(&secrets_path)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                corrupt_files.push(CorruptFileNotice {
                    file_name: "secrets.dpapi".to_string(),
                    backup_path: backup,
                    reason: err.to_string(),
                });
                let fresh = AppSecrets {
                    directory_secret: generate_directory_secret(),
                    guest_password: generate_guest_password(),
                    admin_password: generate_admin_password(),
                };
                save_secrets(paths, &fresh, protector)?;
                fresh
            }
        }
    } else {
        let fresh = AppSecrets {
            directory_secret: generate_directory_secret(),
            guest_password: generate_guest_password(),
            admin_password: generate_admin_password(),
        };
        save_secrets(paths, &fresh, protector)?;
        fresh
    };

    Ok(LoadedStorage {
        settings,
        secrets,
        corrupt_files,
    })
}

/// Removes all user configuration, secrets, default screamer files, and logs.
/// Every folder is attempted; the first failure is reported so the caller can retry.
pub fn delete_user_data(paths: &StoragePaths) -> Result<(), StorageError> {
    let mut first_error = None;
    for dir in [&paths.config_dir, &paths.data_dir] {
        if let Err(err) = fs::remove_dir_all(dir) {
            if err.kind() != std::io::ErrorKind::NotFound && first_error.is_none() {
                first_error = Some(err);
            }
        }
    }
    match first_error {
        Some(err) => Err(err.into()),
        None => Ok(()),
    }
}
