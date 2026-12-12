//! Application updates from the Tauri v2 release feed (spec §7.3).

use base64::{engine::general_purpose::STANDARD, Engine as _};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
use skillport_core::services::bounded_ingestion::{
    read_response_bytes_with_progress, read_response_text_bounded, BoundedReadError, ReadLimit,
};
use std::time::Duration;

mod install;

pub const REPO_URL: &str = "https://github.com/bahayonghang/skillsport";
const BUILD_KEY: Option<&str> = option_env!("TAURI_UPDATER_PUBLIC_KEY");

fn windows_installer_supported() -> bool {
    skillport_core::operations::app_runtime::app_runtime_info().windows_updater_supported
}

pub fn automatic_check_enabled() -> bool {
    automatic(windows_installer_supported(), BUILD_KEY)
}

fn automatic(windows: bool, key: Option<&str>) -> bool {
    !windows || public_key(key).is_ok()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

pub struct Updater {
    client: reqwest::Client,
    repo: String,
    windows: bool,
    key: Option<String>,
}

impl Updater {
    pub fn production() -> Result<Self, UpdateError> {
        let client = reqwest::Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .user_agent(concat!("SkillPort/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| UpdateError::Network)?;
        Ok(Self {
            client,
            repo: REPO_URL.into(),
            windows: windows_installer_supported(),
            key: BUILD_KEY.map(str::to_owned),
        })
    }

    pub async fn check(&self) -> Result<Option<Release>, UpdateError> {
        let endpoint = format!("{}/releases/latest/download/latest.json", self.repo);
        let response = self
            .client
            .get(endpoint)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| UpdateError::Network)?;
        let feed = read_response_text_bounded(response, ReadLimit::new("latest.json", 512 * 1024))
            .await
            .map_err(|error| match error {
                BoundedReadError::Http { .. } | BoundedReadError::Timeout { .. } => {
                    UpdateError::Network
                }
                _ => UpdateError::Metadata,
            })?;
        let mut release =
            parse_release(&feed, env!("CARGO_PKG_VERSION"), self.windows, &self.repo)?;
        if let Some(release) = release
            .as_mut()
            .filter(|_| !automatic(self.windows, self.key.as_deref()))
        {
            release.delivery = Delivery::MissingKey;
        }
        Ok(release)
    }

    async fn download(
        &self,
        release: &Release,
        mut progress: impl FnMut(Progress),
    ) -> Result<Vec<u8>, UpdateError> {
        let asset = release.installer()?;
        let response = self
            .client
            .get(&asset.url)
            .timeout(Duration::from_secs(300))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| UpdateError::Download)?;
        let total = response.content_length();
        let bytes = read_response_bytes_with_progress(
            response,
            ReadLimit::new("NSIS", 128 * 1024 * 1024),
            |downloaded| progress(Progress { downloaded, total }),
        )
        .await
        .map_err(|error| match error {
            BoundedReadError::LimitExceeded { .. } => UpdateError::TooLarge,
            _ => UpdateError::Interrupted,
        })?;
        if bytes.is_empty() || total.is_some_and(|size| size != bytes.len() as u64) {
            return Err(UpdateError::Interrupted);
        }
        Ok(bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateError {
    Task,
    Network,
    Download,
    Interrupted,
    TooLarge,
    Stage,
    Launch,
    Metadata,
    PublicKey,
    Signature,
}

// Both the release public key and the .sig file wrap minisign text in
// standard base64, including the trusted and untrusted comment lines.
fn unwrap_text(wrapped: &str) -> Option<String> {
    String::from_utf8(STANDARD.decode(wrapped.trim()).ok()?).ok()
}

fn public_key(wrapped: Option<&str>) -> Result<PublicKey, UpdateError> {
    wrapped
        .and_then(unwrap_text)
        .and_then(|text| PublicKey::decode(&text).ok())
        .ok_or(UpdateError::PublicKey)
}

struct VerifiedInstaller(Vec<u8>);

fn verify_installer(
    key: Option<&str>,
    signature: &str,
    bytes: Vec<u8>,
) -> Result<VerifiedInstaller, UpdateError> {
    let key = public_key(key)?;
    let signature = unwrap_text(signature)
        .and_then(|text| Signature::decode(&text).ok())
        .ok_or(UpdateError::Signature)?;
    // Accept legacy Ed and modern ED signatures, like the 1.x verifier.
    key.verify(&bytes, &signature, true)
        .map_err(|_| UpdateError::Signature)?;
    Ok(VerifiedInstaller(bytes))
}

#[derive(Deserialize)]
struct Feed {
    version: String,
    notes: Option<String>,
    pub_date: Option<String>,
    #[serde(default)]
    platforms: std::collections::HashMap<String, Installer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Installer {
    url: String,
    signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub delivery: Delivery,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivery {
    Windows(Installer),
    DownloadPage,
    MissingKey,
}

impl Release {
    fn installer(&self) -> Result<&Installer, UpdateError> {
        match &self.delivery {
            Delivery::Windows(installer) => Ok(installer),
            Delivery::MissingKey => Err(UpdateError::PublicKey),
            Delivery::DownloadPage => Err(UpdateError::Metadata),
        }
    }
}

fn parse_release(
    text: &str,
    installed: &str,
    windows: bool,
    repo: &str,
) -> Result<Option<Release>, UpdateError> {
    let mut feed: Feed = serde_json::from_str(text).map_err(|_| UpdateError::Metadata)?;
    let version = feed.version.strip_prefix('v').unwrap_or(&feed.version);
    let latest = Version::parse(version).map_err(|_| UpdateError::Metadata)?;
    let current = Version::parse(installed).map_err(|_| UpdateError::Metadata)?;
    if !latest.cmp_precedence(&current).is_gt() {
        return Ok(None);
    }
    let delivery = if windows {
        // The minisign signature covers the installer, not latest.json. Never
        // turn a feed field into an arbitrary request or a local filename.
        let expected =
            format!("{repo}/releases/download/v{version}/skillport_{version}_windows_x64_nsis.exe");
        Delivery::Windows(
            feed.platforms
                .remove("windows-x86_64-nsis")
                .or_else(|| feed.platforms.remove("windows-x86_64"))
                .filter(|asset| asset.url == expected)
                .ok_or(UpdateError::Metadata)?,
        )
    } else {
        Delivery::DownloadPage
    };
    Ok(Some(Release {
        version: version.to_owned(),
        notes: feed.notes,
        pub_date: feed.pub_date,
        delivery,
    }))
}

#[cfg(test)]
mod tests;
