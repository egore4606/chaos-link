use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, USER_AGENT};
use reqwest::redirect::Policy;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use thiserror::Error;
use url::Url;

use crate::guard::is_loopback_url;

pub const DIRECTORY_RENEW_SECONDS: u64 = 45;
pub const DIRECTORY_RETRY_BACKOFF_SECS: [u64; 7] = [2, 3, 5, 10, 20, 30, 60];

/// Computes the public proof for `/.well-known/chaos-link`:
/// lowercase hex of `SHA256("chaos-link-proof:" + secret)`.
pub fn directory_proof(secret: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"chaos-link-proof:");
    hasher.update(secret.as_bytes());
    let digest = hasher.finalize();
    hex_lower(&digest)
}

pub fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn is_valid_directory_secret(secret: &str) -> bool {
    secret.len() == 64
        && secret
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Validates that a configured directory URL is `https://` or loopback `http://`.
pub fn validate_directory_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw.trim()).ok()?;
    if url.scheme() == "https" || (url.scheme() == "http" && is_loopback_url(&url)) {
        Some(url)
    } else {
        None
    }
}

/// Validates and normalizes a Cloudflare quick tunnel URL (`https://<label>.trycloudflare.com`).
pub fn normalize_tunnel_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.len() > 250 {
        return None;
    }
    let rest = trimmed.strip_prefix("https://")?;
    let label = rest.strip_suffix(".trycloudflare.com")?;
    if label.is_empty() || label.starts_with('-') || label.ends_with('-') || label.contains("--") {
        return None;
    }
    if !label
        .bytes()
        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
    {
        return None;
    }
    Some(format!("https://{label}.trycloudflare.com"))
}

/// Extracts the first valid `https://<label>.trycloudflare.com` URL from a cloudflared log line.
pub fn extract_tunnel_url(line: &str) -> Option<String> {
    let mut search = line;
    while let Some(idx) = search.find("https://") {
        let candidate_slice = &search[idx..];
        let end = candidate_slice
            .find(|c: char| {
                !(c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == ':' || c == '/')
            })
            .unwrap_or(candidate_slice.len());
        let candidate = &candidate_slice[..end];
        if let Some(valid) = normalize_tunnel_url(candidate) {
            return Some(valid);
        }
        search = &candidate_slice["https://".len()..];
    }
    None
}

/// Builds the full invitation URL: `<joinUrl>&key=<encoded_password>`.
/// The fragment `#...` is never sent by browsers to the website.
pub fn build_invitation_url(join_url: &str, guest_password: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(guest_password.as_bytes()).collect();
    format!("{join_url}&key={encoded}")
}

/// Link that opens the same room with the host's rights.
pub fn build_admin_url(join_url: &str, admin_password: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(admin_password.as_bytes()).collect();
    format!("{join_url}&admin={encoded}")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryRegistration {
    pub code: String,
    pub endpoint: String,
    pub local_room: String,
    pub join_url: String,
    #[serde(default = "default_renew_after")]
    pub renew_after_seconds: u64,
}

fn default_renew_after() -> u64 {
    DIRECTORY_RENEW_SECONDS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithdrawOutcome {
    Withdrawn,
    Absent,
}

#[derive(Debug, Error)]
pub enum DirectoryError {
    #[error("directory server rejected request: {code}")]
    Server { status: u16, code: String },
    #[error("website lease expired or unauthorized")]
    LeaseExpired,
    #[error("network error: {0}")]
    Network(String),
    #[error("invalid response from website: {0}")]
    InvalidResponse(String),
}

#[derive(Debug, Clone)]
pub struct DirectoryClient {
    base_url: Url,
    http: reqwest::Client,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RegisterBody<'a> {
    tunnel_url: &'a str,
    local_room: &'a str,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: Option<String>,
}

impl DirectoryClient {
    pub fn new(base_url: Url, secret: &str) -> Result<Self, DirectoryError> {
        let mut headers = HeaderMap::new();
        let auth_val = HeaderValue::from_str(&format!("Bearer {secret}"))
            .map_err(|e| DirectoryError::InvalidResponse(e.to_string()))?;
        headers.insert(AUTHORIZATION, auth_val);
        headers.insert(USER_AGENT, HeaderValue::from_static("ChaosLink/1.0"));

        let http = reqwest::Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(15))
            .default_headers(headers)
            .build()
            .map_err(|e| DirectoryError::Network(e.to_string()))?;

        Ok(Self { base_url, http })
    }

    pub async fn register(
        &self,
        tunnel_url: &str,
        local_room: &str,
    ) -> Result<DirectoryRegistration, DirectoryError> {
        let endpoint = self
            .base_url
            .join("api/rooms")
            .map_err(|e| DirectoryError::InvalidResponse(e.to_string()))?;
        let response = self
            .http
            .post(endpoint)
            .json(&RegisterBody {
                tunnel_url,
                local_room,
            })
            .send()
            .await
            .map_err(|e| DirectoryError::Network(e.to_string()))?;

        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| DirectoryError::Network(e.to_string()))?;
        if !status.is_success() {
            let code = parse_error_code(&text, status);
            return Err(DirectoryError::Server {
                status: status.as_u16(),
                code,
            });
        }
        serde_json::from_str::<DirectoryRegistration>(&text)
            .map_err(|e| DirectoryError::InvalidResponse(e.to_string()))
    }

    pub async fn renew(&self, code: &str) -> Result<DirectoryRegistration, DirectoryError> {
        let endpoint = self
            .base_url
            .join(&format!("api/rooms/{code}"))
            .map_err(|e| DirectoryError::InvalidResponse(e.to_string()))?;
        let response = self
            .http
            .patch(endpoint)
            .send()
            .await
            .map_err(|e| DirectoryError::Network(e.to_string()))?;

        let status = response.status();
        if status == StatusCode::NOT_FOUND || status == StatusCode::UNAUTHORIZED {
            return Err(DirectoryError::LeaseExpired);
        }
        let text = response
            .text()
            .await
            .map_err(|e| DirectoryError::Network(e.to_string()))?;
        if !status.is_success() {
            let code = parse_error_code(&text, status);
            return Err(DirectoryError::Server {
                status: status.as_u16(),
                code,
            });
        }
        serde_json::from_str::<DirectoryRegistration>(&text)
            .map_err(|e| DirectoryError::InvalidResponse(e.to_string()))
    }

    pub async fn withdraw(&self, code: &str) -> Result<WithdrawOutcome, DirectoryError> {
        let endpoint = self
            .base_url
            .join(&format!("api/rooms/{code}"))
            .map_err(|e| DirectoryError::InvalidResponse(e.to_string()))?;
        let response = self
            .http
            .delete(endpoint)
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| DirectoryError::Network(e.to_string()))?;

        let status = response.status();
        if status.is_success() {
            Ok(WithdrawOutcome::Withdrawn)
        } else if status == StatusCode::NOT_FOUND {
            Ok(WithdrawOutcome::Absent)
        } else {
            let text = response.text().await.unwrap_or_default();
            let err_code = parse_error_code(&text, status);
            Err(DirectoryError::Server {
                status: status.as_u16(),
                code: err_code,
            })
        }
    }
}

fn parse_error_code(body: &str, status: StatusCode) -> String {
    serde_json::from_str::<ErrorBody>(body)
        .ok()
        .and_then(|parsed| parsed.error)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("http_{}", status.as_u16()))
}

pub fn retry_delay_for_failure(failures: usize) -> Duration {
    let idx = failures
        .saturating_sub(1)
        .min(DIRECTORY_RETRY_BACKOFF_SECS.len() - 1);
    Duration::from_secs(DIRECTORY_RETRY_BACKOFF_SECS[idx])
}
