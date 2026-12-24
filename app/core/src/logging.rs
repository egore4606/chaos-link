use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};

/// Maximum single log file size (1 MiB) and file count (5) = 5 MiB total budget.
pub const MAX_LOG_FILE_BYTES: u64 = 1024 * 1024;
pub const MAX_LOG_FILES: usize = 5;

/// Redacts runtime secrets and secret-shaped tokens from log and diagnostic text.
#[derive(Debug, Default)]
pub struct SecretRedactor {
    secrets: RwLock<Vec<String>>,
}

impl SecretRedactor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_secrets(&self, values: Vec<String>) {
        let filtered: Vec<String> = values.into_iter().filter(|s| s.len() >= 4).collect();
        let mut guard = match self.secrets.write() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *guard = filtered;
    }

    pub fn redact(&self, input: &str) -> String {
        let mut out = input.to_string();
        {
            let guard = match self.secrets.read() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            for secret in guard.iter() {
                if !secret.is_empty() && out.contains(secret.as_str()) {
                    out = out.replace(secret.as_str(), "[REDACTED]");
                }
            }
        }
        out = redact_prefix_value(&out, "key=");
        out = redact_prefix_value(&out, "Bearer ");
        out = redact_prefix_value(&out, "bearer ");
        out = redact_json_field(&out, "token");
        out = redact_json_field(&out, "directorySecret");
        out = redact_json_field(&out, "guestPassword");
        out = redact_hex64(&out);
        out
    }
}

fn redact_prefix_value(input: &str, prefix: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(prefix) {
        result.push_str(&rest[..idx + prefix.len()]);
        let after = &rest[idx + prefix.len()..];
        let end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ',' | '}' | ')' | ']')
            })
            .unwrap_or(after.len());
        if end > 0 {
            result.push_str("[REDACTED]");
        }
        rest = &after[end..];
    }
    result.push_str(rest);
    result
}

fn redact_json_field(input: &str, field: &str) -> String {
    let needle = format!("\"{field}\"");
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(&needle) {
        let after_field = &rest[idx + needle.len()..];
        result.push_str(&rest[..idx + needle.len()]);
        let trimmed_ws = after_field.trim_start();
        let ws_len = after_field.len() - trimmed_ws.len();
        if let Some(after_colon) = trimmed_ws.strip_prefix(':') {
            let trimmed_val = after_colon.trim_start();
            let val_ws_len = after_colon.len() - trimmed_val.len();
            if let Some(inside_quote) = trimmed_val.strip_prefix('"') {
                if let Some(close_quote) = inside_quote.find('"') {
                    result.push_str(&after_field[..ws_len]);
                    result.push(':');
                    result.push_str(&after_colon[..val_ws_len]);
                    result.push_str("\"[REDACTED]\"");
                    rest = &inside_quote[close_quote + 1..];
                    continue;
                }
            }
        }
        rest = after_field;
    }
    result.push_str(rest);
    result
}

/// Redacts standalone 64-character lowercase/uppercase hex strings (e.g. DirectorySecret).
fn redact_hex64(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_hexdigit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i - start == 64 {
                out.push_str("[REDACTED_HEX64]");
            } else {
                out.push_str(&input[start..i]);
            }
        } else {
            let ch = input[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Size-bounded rotating log file writer (5 MiB total across up to 5 files).
pub struct RotatingLogWriter {
    logs_dir: PathBuf,
    max_file_bytes: u64,
    max_files: usize,
    redactor: std::sync::Arc<SecretRedactor>,
    lock: Mutex<()>,
    closed: AtomicBool,
}

impl RotatingLogWriter {
    pub fn new(logs_dir: PathBuf, redactor: std::sync::Arc<SecretRedactor>) -> Self {
        Self::with_limits(logs_dir, MAX_LOG_FILE_BYTES, MAX_LOG_FILES, redactor)
    }

    pub fn with_limits(
        logs_dir: PathBuf,
        max_file_bytes: u64,
        max_files: usize,
        redactor: std::sync::Arc<SecretRedactor>,
    ) -> Self {
        let _ = fs::create_dir_all(&logs_dir);
        Self {
            logs_dir,
            max_file_bytes: max_file_bytes.max(1024),
            max_files: max_files.max(2),
            redactor,
            lock: Mutex::new(()),
            closed: AtomicBool::new(false),
        }
    }

    /// Stops all further writes, so nothing recreates the folder after the user deleted it.
    pub fn close(&self) {
        let _guard = match self.lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        self.closed.store(true, Ordering::SeqCst);
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    pub fn current_log_path(&self) -> PathBuf {
        self.logs_dir.join("chaos-link.log")
    }

    fn rotated_path(&self, index: usize) -> PathBuf {
        self.logs_dir.join(format!("chaos-link.{index}.log"))
    }

    pub fn log_line(&self, level: &str, component: &str, message: &str) {
        let safe = self.redactor.redact(message);
        let ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ");
        let line = format!("{ts} [{level}] [{component}] {safe}\n");
        let _ = self.write_raw(line.as_bytes());
    }

    pub fn write_raw(&self, bytes: &[u8]) -> std::io::Result<()> {
        let _guard = match self.lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if self.closed.load(Ordering::SeqCst) {
            return Ok(());
        }
        fs::create_dir_all(&self.logs_dir)?;
        let current = self.current_log_path();
        let current_len = fs::metadata(&current).map(|m| m.len()).unwrap_or(0);
        if current_len + (bytes.len() as u64) > self.max_file_bytes {
            self.rotate_locked()?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&current)?;
        file.write_all(bytes)?;
        Ok(())
    }

    fn rotate_locked(&self) -> std::io::Result<()> {
        let oldest = self.rotated_path(self.max_files - 1);
        if oldest.exists() {
            let _ = fs::remove_file(&oldest);
        }
        for idx in (1..self.max_files - 1).rev() {
            let src = self.rotated_path(idx);
            let dst = self.rotated_path(idx + 1);
            if src.exists() {
                let _ = fs::rename(&src, &dst);
            }
        }
        let current = self.current_log_path();
        if current.exists() {
            let _ = fs::rename(&current, self.rotated_path(1));
        }
        Ok(())
    }
}
