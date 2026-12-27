use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use thiserror::Error;

use crate::directory::is_valid_directory_secret;
use crate::models::{AppSecrets, AppSettings, EffectId, LegacyMigrationInfo, MigrationStatus};
use crate::storage::{load_secrets, save_secrets, save_settings, SecretProtector, StoragePaths};

/// Legacy Inno Setup AppId (`{3B8EE932-A6B7-4B20-96F0-11CB4DA6A62A}`).
pub const LEGACY_INNO_APP_ID: &str = "{3B8EE932-A6B7-4B20-96F0-11CB4DA6A62A}";
pub const LEGACY_UNINSTALL_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{3B8EE932-A6B7-4B20-96F0-11CB4DA6A62A}_is1";

#[derive(Debug, Clone)]
pub struct LegacyInstallInspection {
    pub install_dir: PathBuf,
    pub directory_secret: Option<String>,
    pub room_code: Option<String>,
    pub guest_password: Option<String>,
    pub directory_url: Option<String>,
    pub cooldowns: BTreeMap<EffectId, u32>,
    pub screamer_images: Vec<PathBuf>,
    pub screamer_sounds: Vec<PathBuf>,
    pub uninstaller_path: Option<PathBuf>,
}

impl LegacyInstallInspection {
    pub fn to_info(&self, status: MigrationStatus, error: Option<String>) -> LegacyMigrationInfo {
        LegacyMigrationInfo {
            status,
            install_dir: self.install_dir.to_string_lossy().to_string(),
            has_directory_secret: self.directory_secret.is_some(),
            room_code: self.room_code.clone(),
            has_guest_password: self.guest_password.is_some(),
            screamer_image_count: self.screamer_images.len(),
            screamer_sound_count: self.screamer_sounds.len(),
            has_uninstaller: self.uninstaller_path.is_some(),
            error,
        }
    }
}

#[derive(Debug, Error)]
pub enum MigrationError {
    #[error("I/O error while migrating {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("file verification failed for {0}: size or SHA-256 mismatch")]
    VerificationFailed(String),
    #[error("storage persistence verification failed: {0}")]
    StorageFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationCopySummary {
    pub copied_images: usize,
    pub copied_sounds: usize,
    pub imported_secret: bool,
    pub imported_room_code: bool,
    pub imported_password: bool,
    pub imported_cooldowns: usize,
}

/// Inspects a legacy Inno Setup installation directory (`%LOCALAPPDATA%\ChaosLink`).
/// Returns `None` if the directory does not look like an old Chaos Link installation.
pub fn inspect_legacy_install(
    install_dir: &Path,
    registry_uninstaller: Option<PathBuf>,
) -> Option<LegacyInstallInspection> {
    if !install_dir.is_dir() {
        return None;
    }

    let marker = install_dir.join(".chaos-link-install");
    let server_cfg_path = install_dir
        .join("app")
        .join("server")
        .join("appsettings.Production.json");
    let access_path = install_dir.join("runtime").join("access.json");

    if !marker.is_file() && !server_cfg_path.is_file() && !access_path.is_file() {
        return None;
    }

    let server_json = read_json_bom(&server_cfg_path);
    let access_json = read_json_bom(&access_path);

    let chaos_node = server_json
        .as_ref()
        .and_then(|v| get_case_insensitive(v, "ChaosLink"));

    let directory_secret = chaos_node
        .and_then(|v| get_string_ci(v, "DirectorySecret"))
        .filter(|s| is_valid_directory_secret(s));

    let room_code = access_json
        .as_ref()
        .and_then(|v| get_string_ci(v, "RoomCode"))
        .or_else(|| chaos_node.and_then(|v| get_string_ci(v, "RoomCode")))
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| is_valid_local_room(s));

    let guest_password = access_json
        .as_ref()
        .and_then(|v| get_string_ci(v, "ControllerToken"))
        .or_else(|| chaos_node.and_then(|v| get_string_ci(v, "ControllerToken")))
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() >= 4);

    let directory_url = chaos_node
        .and_then(|v| get_string_ci(v, "DirectoryUrl"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut cooldowns = BTreeMap::new();
    if let Some(cd_obj) = chaos_node
        .and_then(|v| get_case_insensitive(v, "Cooldowns"))
        .and_then(Value::as_object)
    {
        for (k, v) in cd_obj {
            if let (Some(effect_id), Some(secs)) = (EffectId::parse(k), v.as_u64()) {
                if secs <= 3600 {
                    cooldowns.insert(effect_id, secs as u32);
                }
            }
        }
    }

    let screamer_images = collect_user_files(&install_dir.join("screamer").join("images"));
    let screamer_sounds = collect_user_files(&install_dir.join("screamer").join("sounds"));

    let uninstaller_path = registry_uninstaller
        .filter(|p| p.is_file())
        .or_else(|| find_inno_uninstaller(install_dir));

    Some(LegacyInstallInspection {
        install_dir: install_dir.to_path_buf(),
        directory_secret,
        room_code,
        guest_password,
        directory_url,
        cooldowns,
        screamer_images,
        screamer_sounds,
        uninstaller_path,
    })
}

/// Copies and SHA-256-verifies all legacy screamer files, updates settings and secrets atomically,
/// and verifies the persisted settings/secrets can be loaded back cleanly.
///
/// This function NEVER deletes any legacy files. Only after this returns `Ok` may the caller
/// invoke the legacy Inno Setup uninstaller.
pub fn apply_legacy_migration(
    inspection: &LegacyInstallInspection,
    paths: &StoragePaths,
    protector: &dyn SecretProtector,
    settings: &mut AppSettings,
    secrets: &mut AppSecrets,
) -> Result<MigrationCopySummary, MigrationError> {
    let target_images_dir = PathBuf::from(&settings.screamer_images_dir);
    let target_sounds_dir = PathBuf::from(&settings.screamer_sounds_dir);

    fs::create_dir_all(&target_images_dir).map_err(|source| MigrationError::Io {
        path: target_images_dir.to_string_lossy().to_string(),
        source,
    })?;
    fs::create_dir_all(&target_sounds_dir).map_err(|source| MigrationError::Io {
        path: target_sounds_dir.to_string_lossy().to_string(),
        source,
    })?;

    // Step 1: Copy and verify every screamer image and sound BEFORE mutating settings or deleting anything.
    let mut copied_images = 0usize;
    for src in &inspection.screamer_images {
        copy_and_verify_into_dir(src, &target_images_dir)?;
        copied_images += 1;
    }

    let mut copied_sounds = 0usize;
    for src in &inspection.screamer_sounds {
        copy_and_verify_into_dir(src, &target_sounds_dir)?;
        copied_sounds += 1;
    }

    // Step 2: Prepare updated settings and secrets on copies first.
    let mut next_settings = settings.clone();
    let mut next_secrets = secrets.clone();
    let mut imported_secret = false;
    let mut imported_room_code = false;
    let mut imported_password = false;

    if let Some(secret) = &inspection.directory_secret {
        next_secrets.directory_secret = secret.clone();
        imported_secret = true;
    }
    if let Some(code) = &inspection.room_code {
        next_settings.local_room = code.clone();
        imported_room_code = true;
    }
    if let Some(password) = &inspection.guest_password {
        next_secrets.guest_password = password.clone();
        imported_password = true;
    }
    if let Some(url) = &inspection.directory_url {
        next_settings.directory_url = url.clone();
    }
    for (&effect_id, &secs) in &inspection.cooldowns {
        if let Some(cfg) = next_settings.effects.get_mut(&effect_id) {
            cfg.cooldown_seconds = secs.min(3600);
        }
    }
    next_settings.legacy_migration_done = true;
    next_settings.sanitize();

    // Step 3: Persist atomically and verify round-trip readback.
    save_secrets(paths, &next_secrets, protector)
        .map_err(|e| MigrationError::StorageFailed(e.to_string()))?;
    save_settings(paths, &next_settings)
        .map_err(|e| MigrationError::StorageFailed(e.to_string()))?;

    let verified_secrets =
        load_secrets(paths, protector).map_err(|e| MigrationError::StorageFailed(e.to_string()))?;
    if verified_secrets != next_secrets {
        return Err(MigrationError::StorageFailed(
            "persisted secrets did not match imported values".to_string(),
        ));
    }

    *settings = next_settings;
    *secrets = next_secrets;

    Ok(MigrationCopySummary {
        copied_images,
        copied_sounds,
        imported_secret,
        imported_room_code,
        imported_password,
        imported_cooldowns: inspection.cooldowns.len(),
    })
}

/// Copies `src` into `dest_dir` and verifies that destination byte length and SHA-256 digest
/// exactly match `src`. If a different file with the same name already exists, picks a non-colliding name.
pub fn copy_and_verify_into_dir(src: &Path, dest_dir: &Path) -> Result<PathBuf, MigrationError> {
    let file_name = src.file_name().ok_or_else(|| MigrationError::Io {
        path: src.to_string_lossy().to_string(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing file name"),
    })?;

    let (src_len, src_hash) = file_len_and_sha256(src)?;
    let mut candidate = dest_dir.join(file_name);

    if candidate.exists() {
        if let Ok((dst_len, dst_hash)) = file_len_and_sha256(&candidate) {
            if dst_len == src_len && dst_hash == src_hash {
                return Ok(candidate);
            }
        }
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let ext = src.extension().and_then(|e| e.to_str());
        let mut suffix = 1u32;
        loop {
            let name = match ext {
                Some(e) => format!("{stem}_migrated_{suffix}.{e}"),
                None => format!("{stem}_migrated_{suffix}"),
            };
            let next = dest_dir.join(name);
            if !next.exists() {
                candidate = next;
                break;
            }
            suffix += 1;
        }
    }

    fs::copy(src, &candidate).map_err(|source| MigrationError::Io {
        path: candidate.to_string_lossy().to_string(),
        source,
    })?;

    let (dst_len, dst_hash) = file_len_and_sha256(&candidate)?;
    if dst_len != src_len || dst_hash != src_hash {
        let _ = fs::remove_file(&candidate);
        return Err(MigrationError::VerificationFailed(
            src.to_string_lossy().to_string(),
        ));
    }
    Ok(candidate)
}

pub fn file_len_and_sha256(path: &Path) -> Result<(u64, [u8; 32]), MigrationError> {
    let mut file = File::open(path).map_err(|source| MigrationError::Io {
        path: path.to_string_lossy().to_string(),
        source,
    })?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|source| MigrationError::Io {
            path: path.to_string_lossy().to_string(),
            source,
        })?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hasher.update(&buf[..n]);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    Ok((total, digest))
}

fn collect_user_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.eq_ignore_ascii_case("README.md") || name.starts_with('.') {
            continue;
        }
        out.push(path);
    }
    out.sort();
    out
}

fn find_inno_uninstaller(install_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(install_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.starts_with("unins") && name.ends_with(".exe") {
            return Some(path);
        }
    }
    None
}

fn read_json_bom(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    let trimmed = text.trim_start_matches('\u{feff}');
    serde_json::from_str(trimmed).ok()
}

fn get_case_insensitive<'a>(val: &'a Value, key: &str) -> Option<&'a Value> {
    let obj = val.as_object()?;
    obj.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v)
}

fn get_string_ci(val: &Value, key: &str) -> Option<String> {
    get_case_insensitive(val, key)
        .and_then(Value::as_str)
        .map(ToString::to_string)
}

fn is_valid_local_room(s: &str) -> bool {
    (3..=8).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}
