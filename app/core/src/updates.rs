use reqwest::header::{ACCEPT, USER_AGENT};
use reqwest::redirect::Policy;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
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
/// The only place installers are downloaded from.
pub const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/egore4606/chaos-link/releases/download/";
pub const INSTALLER_NAME: &str = "ChaosLink-Setup.exe";
/// Ten times the usual size. Anything bigger is not our installer.
const MAX_INSTALLER_BYTES: u64 = 250 * 1024 * 1024;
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

/// Why an installer could not be fetched.
#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("network error: {0}")]
    Network(String),
    #[error("the file is damaged: {0}")]
    Damaged(String),
    #[error("cannot write the file: {0}")]
    Disk(#[from] std::io::Error),
}

/// The installer of a release, with the size and checksum GitHub states for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// What is offered to the user and the file behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    pub info: UpdateInfo,
    pub installer: Option<Installer>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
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
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

impl GithubRelease {
    /// An installer without a checksum, or from another place, can only be fetched by hand.
    fn installer(&self) -> Option<Installer> {
        let asset = self.assets.iter().find(|a| a.name == INSTALLER_NAME)?;
        let sha256 = asset.digest.as_deref()?.strip_prefix("sha256:")?;
        let valid = asset
            .browser_download_url
            .starts_with(ALLOWED_DOWNLOAD_PREFIX)
            && (1..=MAX_INSTALLER_BYTES).contains(&asset.size)
            && sha256.len() == 64
            && sha256.bytes().all(|b| b.is_ascii_hexdigit());
        valid.then(|| Installer {
            url: asset.browser_download_url.clone(),
            size: asset.size,
            sha256: sha256.to_ascii_lowercase(),
        })
    }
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
) -> Result<Option<UpdateOffer>, UpdateError> {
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
    if version <= current && !back_to_stable {
        return Ok(None);
    }
    let installer = release.installer();
    Ok(Some(UpdateOffer {
        info: UpdateInfo {
            beta: !version.pre.is_empty(),
            version: version.to_string(),
            release_url: release.html_url,
            published_at: release.published_at,
            back_to_stable,
            can_install: installer.is_some(),
        },
        installer,
    }))
}

/// Asks GitHub API for the latest release. Downloads nothing.
pub async fn check_latest_release(
    current_version: &str,
    channel: UpdateChannel,
) -> Result<Option<UpdateOffer>, UpdateError> {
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

/// Downloads the installer into `dir`, which is emptied first, and returns its path. The file
/// gets its final name only after size and checksum were right. `on_percent` hears about every
/// new percent.
pub async fn download_installer(
    installer: &Installer,
    dir: &Path,
    on_percent: impl FnMut(u8),
) -> Result<PathBuf, DownloadError> {
    if !installer.url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err(DownloadError::Damaged("unexpected address".to_string()));
    }
    // GitHub hands the download over to its file servers, always with HTTPS.
    let client = reqwest::Client::builder()
        .redirect(Policy::limited(5))
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| DownloadError::Network(e.to_string()))?;
    fetch_installer(&client, installer, dir, on_percent).await
}

/// The part of [`download_installer`] that does not care where the file comes from.
pub async fn fetch_installer(
    client: &reqwest::Client,
    installer: &Installer,
    dir: &Path,
    mut on_percent: impl FnMut(u8),
) -> Result<PathBuf, DownloadError> {
    let network = |e: reqwest::Error| DownloadError::Network(e.to_string());
    clear_downloads(dir);
    fs::create_dir_all(dir)?;
    let partial = dir.join("download.part");
    let mut response = client
        .get(&installer.url)
        .header(USER_AGENT, format!("ChaosLink/{APP_VERSION}"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(network)?;

    let mut file = fs::File::create(&partial)?;
    let mut hasher = Sha256::new();
    let mut received = 0_u64;
    let mut percent = 0_u8;
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        received += chunk.len() as u64;
        if received > installer.size {
            return Err(DownloadError::Damaged("longer than announced".to_string()));
        }
        file.write_all(&chunk)?;
        hasher.update(&chunk);
        let now = (received * 100 / installer.size) as u8;
        if now != percent {
            percent = now;
            on_percent(percent);
        }
    }
    file.sync_all()?;
    drop(file);
    if received != installer.size {
        return Err(DownloadError::Network("the download broke off".to_string()));
    }
    let sha256: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if sha256 != installer.sha256 {
        return Err(DownloadError::Damaged("wrong checksum".to_string()));
    }
    let path = dir.join(INSTALLER_NAME);
    fs::rename(&partial, &path)?;
    Ok(path)
}

/// Removes installers of earlier updates. One that is still running stays until next time.
pub fn clear_downloads(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}
