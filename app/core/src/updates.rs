use reqwest::header::{ACCEPT, USER_AGENT};
use reqwest::redirect::Policy;
use semver::Version;
use serde::Deserialize;
use std::time::Duration;
use thiserror::Error;

use crate::models::UpdateInfo;
use crate::APP_VERSION;

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/egore4606/chaos-link/releases/latest";
pub const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/egore4606/chaos-link/";
pub const UPDATE_CHECK_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("network error: {0}")]
    Network(String),
    #[error("invalid GitHub release response: {0}")]
    InvalidResponse(String),
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Returns true only when automatic checks are enabled and at least 24 hours have passed
/// since the last check.
pub fn should_auto_check(check_updates: bool, last_check_at: Option<i64>, now_ms: i64) -> bool {
    if !check_updates {
        return false;
    }
    match last_check_at {
        None => true,
        Some(prev) => now_ms.saturating_sub(prev) >= UPDATE_CHECK_INTERVAL_MS,
    }
}

pub fn parse_github_release(
    body: &str,
    current_version: &str,
) -> Result<Option<UpdateInfo>, UpdateError> {
    let release: GithubRelease =
        serde_json::from_str(body).map_err(|e| UpdateError::InvalidResponse(e.to_string()))?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let current = Version::parse(current_version.trim_start_matches('v'))
        .map_err(|e| UpdateError::InvalidResponse(e.to_string()))?;
    let remote_str = release.tag_name.trim().trim_start_matches('v');
    let remote =
        Version::parse(remote_str).map_err(|e| UpdateError::InvalidResponse(e.to_string()))?;

    if !release.html_url.starts_with(ALLOWED_RELEASE_PREFIX) {
        return Err(UpdateError::InvalidResponse(
            "unexpected release URL host".to_string(),
        ));
    }

    if remote > current {
        Ok(Some(UpdateInfo {
            version: remote.to_string(),
            release_url: release.html_url,
            published_at: release.published_at,
        }))
    } else {
        Ok(None)
    }
}

/// Asks GitHub API for the latest release. Never downloads any binary.
pub async fn check_latest_release(
    current_version: &str,
) -> Result<Option<UpdateInfo>, UpdateError> {
    let client = reqwest::Client::builder()
        .redirect(Policy::limited(3))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| UpdateError::Network(e.to_string()))?;

    let response = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .header(USER_AGENT, format!("ChaosLink/{APP_VERSION}"))
        .header(ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| UpdateError::Network(e.to_string()))?;

    if response.status().as_u16() == 404 {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(UpdateError::Network(format!(
            "HTTP {}",
            response.status().as_u16()
        )));
    }
    let body = response
        .text()
        .await
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    parse_github_release(&body, current_version)
}
