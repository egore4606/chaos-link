use reqwest::header::{ACCEPT, USER_AGENT};
use reqwest::redirect::Policy;
use semver::Version;
use serde::Deserialize;
use std::time::Duration;
use thiserror::Error;

use crate::models::{UpdateChannel, UpdateInfo};
use crate::APP_VERSION;

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/egore4606/chaos-link/releases/latest";
/// The newest releases together with test builds.
pub const GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/egore4606/chaos-link/releases?per_page=30";
pub const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/egore4606/chaos-link/";
pub const UPDATE_CHECK_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;
/// Test builds follow each other quickly.
pub const BETA_CHECK_INTERVAL_MS: i64 = 60 * 60 * 1000;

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

/// Returns true only when automatic checks are enabled and enough time has passed since the
/// last check: a day, or an hour for test builds.
pub fn should_auto_check(
    check_updates: bool,
    channel: UpdateChannel,
    last_check_at: Option<i64>,
    now_ms: i64,
) -> bool {
    if !check_updates {
        return false;
    }
    let interval = match channel {
        UpdateChannel::Stable => UPDATE_CHECK_INTERVAL_MS,
        UpdateChannel::Beta => BETA_CHECK_INTERVAL_MS,
    };
    match last_check_at {
        None => true,
        Some(prev) => now_ms.saturating_sub(prev) >= interval,
    }
}

fn parse_version(raw: &str) -> Result<Version, UpdateError> {
    Version::parse(raw.trim().trim_start_matches('v'))
        .map_err(|e| UpdateError::InvalidResponse(e.to_string()))
}

/// Reads one release (stable channel) or a list of them (beta channel) and decides what to offer.
pub fn choose_update(
    body: &str,
    current_version: &str,
    channel: UpdateChannel,
) -> Result<Option<UpdateInfo>, UpdateError> {
    let invalid = |e: serde_json::Error| UpdateError::InvalidResponse(e.to_string());
    let releases: Vec<GithubRelease> = match channel {
        UpdateChannel::Stable => vec![serde_json::from_str(body).map_err(invalid)?],
        UpdateChannel::Beta => serde_json::from_str(body).map_err(invalid)?,
    };
    let current = parse_version(current_version)?;
    let mut newest: Option<(Version, GithubRelease)> = None;
    for release in releases {
        if release.draft || (release.prerelease && channel == UpdateChannel::Stable) {
            continue;
        }
        let version = match parse_version(&release.tag_name) {
            Ok(version) => version,
            // One odd tag in the list must not hide the others.
            Err(_) if channel == UpdateChannel::Beta => continue,
            Err(e) => return Err(e),
        };
        if newest.as_ref().is_none_or(|(best, _)| version > *best) {
            newest = Some((version, release));
        }
    }
    let Some((version, release)) = newest else {
        return Ok(None);
    };
    if !release.html_url.starts_with(ALLOWED_RELEASE_PREFIX) {
        return Err(UpdateError::InvalidResponse(
            "unexpected release URL host".to_string(),
        ));
    }
    // Who leaves the beta gets the way back to the normal version, although it is older.
    let back_to_stable =
        channel == UpdateChannel::Stable && !current.pre.is_empty() && version < current;
    Ok((version > current || back_to_stable).then(|| UpdateInfo {
        beta: !version.pre.is_empty(),
        version: version.to_string(),
        release_url: release.html_url,
        published_at: release.published_at,
        back_to_stable,
    }))
}

/// Asks GitHub API for the latest release. Never downloads any binary.
pub async fn check_latest_release(
    current_version: &str,
    channel: UpdateChannel,
) -> Result<Option<UpdateInfo>, UpdateError> {
    let url = match channel {
        UpdateChannel::Stable => GITHUB_LATEST_RELEASE_URL,
        UpdateChannel::Beta => GITHUB_RELEASES_URL,
    };
    let client = reqwest::Client::builder()
        .redirect(Policy::limited(3))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| UpdateError::Network(e.to_string()))?;

    let response = client
        .get(url)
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
    choose_update(&body, current_version, channel)
}
