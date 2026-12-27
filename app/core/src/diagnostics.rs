use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use thiserror::Error;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::logging::SecretRedactor;
use crate::models::{AppSettings, ElevatedStatus, HotkeyStatus, RoomStatus, ScreamerFoldersInfo};
use crate::APP_VERSION;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsSummary {
    pub exported_at: String,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub room_status: RoomStatus,
    pub paused: bool,
    pub guest_count: usize,
    pub elevated: ElevatedStatus,
    pub hotkey: HotkeyStatus,
    pub screamer_folders: ScreamerFoldersInfo,
}

impl DiagnosticsSummary {
    pub fn new(
        room_status: RoomStatus,
        paused: bool,
        guest_count: usize,
        elevated: ElevatedStatus,
        hotkey: HotkeyStatus,
        screamer_folders: ScreamerFoldersInfo,
    ) -> Self {
        Self {
            exported_at: chrono::Utc::now().to_rfc3339(),
            app_version: APP_VERSION.to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            room_status,
            paused,
            guest_count,
            elevated,
            hotkey,
            screamer_folders,
        }
    }
}

#[derive(Debug, Error)]
pub enum DiagnosticsError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Exports logs and sanitized settings into a `.zip` archive without any passwords or secrets.
pub fn export_diagnostics_zip(
    output_path: &Path,
    logs_dir: &Path,
    settings: &AppSettings,
    summary: &DiagnosticsSummary,
    redactor: &SecretRedactor,
) -> Result<(), DiagnosticsError> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let temp_path =
        output_path.with_file_name(format!(".diagnostics.tmp.{}.zip", Uuid::new_v4().simple()));

    let write_result = (|| -> Result<(), DiagnosticsError> {
        let file = File::create(&temp_path)?;
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let summary_json = redactor.redact(&serde_json::to_string_pretty(summary)?);
        zip.start_file("diagnostics.json", options)?;
        zip.write_all(summary_json.as_bytes())?;

        let settings_json = redactor.redact(&serde_json::to_string_pretty(settings)?);
        zip.start_file("settings-sanitized.json", options)?;
        zip.write_all(settings_json.as_bytes())?;

        if logs_dir.is_dir() {
            let mut log_files: Vec<_> = fs::read_dir(logs_dir)?
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("log"))
                })
                .collect();
            log_files.sort();

            for path in log_files {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if let Ok(content) = fs::read_to_string(&path) {
                    let safe = redactor.redact(&content);
                    zip.start_file(format!("logs/{name}"), options)?;
                    zip.write_all(safe.as_bytes())?;
                }
            }
        }

        zip.finish()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    fs::rename(&temp_path, output_path)?;
    Ok(())
}
