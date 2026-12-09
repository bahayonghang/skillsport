//! Settings and scan-directory service: validation policy, protected-key
//! guard and audit details for the settings commands.

mod error;
pub mod policy;
use self::policy::validate_setting;
use crate::db::{self, DbPool, ScanDirectory};
use crate::observability::{
    OperationDefinition, OperationTarget, OperationTargetKind, ReviewedDiagnostic, ReviewedFailure,
};
use crate::paths::{expand_home_path, expand_remote_home_path, path_to_string};
use crate::secrets::{AI_API_KEY_SECRET_KEY, GITHUB_PAT_SECRET_KEY};
pub use error::SettingsError;
#[cfg(test)]
use serde_json::json;
use std::collections::HashMap;

pub fn reviewed_failure(definition: OperationDefinition) -> ReviewedFailure {
    ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
}

pub fn audit_target(
    target: &crate::targets::ActiveTarget,
) -> (OperationTargetKind, OperationTarget) {
    match target {
        crate::targets::ActiveTarget::Local => {
            (OperationTargetKind::Local, OperationTarget::local())
        }
        crate::targets::ActiveTarget::Ssh(target) => (
            OperationTargetKind::Ssh,
            OperationTarget::new(OperationTargetKind::Ssh, &target.id),
        ),
        crate::targets::ActiveTarget::Wsl(target) => (
            OperationTargetKind::Wsl,
            OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        ),
    }
}

// ─── Core Implementations (testable without Tauri State) ──────────────────────

pub const PROTECTED_SETTINGS_KEYS: &[&str] = &[GITHUB_PAT_SECRET_KEY, AI_API_KEY_SECRET_KEY];

pub fn is_protected_settings_key(key: &str) -> bool {
    let trimmed = key.trim();
    PROTECTED_SETTINGS_KEYS
        .iter()
        .any(|protected_key| trimmed.eq_ignore_ascii_case(protected_key))
        || trimmed
            .to_ascii_lowercase()
            .starts_with(&format!("{}__", AI_API_KEY_SECRET_KEY))
}

pub fn protected_settings_error(key: &str) -> SettingsError {
    SettingsError::ProtectedKey(key.trim().to_string())
}

/// Return all scan directories, built-in first then custom ordered by added_at.
pub async fn get_scan_directories_impl(pool: &DbPool) -> Result<Vec<ScanDirectory>, SettingsError> {
    db::get_scan_directories(pool)
        .await
        .map_err(SettingsError::from)
}

/// Add a new custom (non-builtin) scan directory.
/// Returns the newly created record.
pub async fn add_scan_directory_impl(
    pool: &DbPool,
    path: &str,
    label: Option<&str>,
) -> Result<ScanDirectory, SettingsError> {
    add_scan_directory_impl_for_home(pool, path, label, None).await
}

pub async fn add_scan_directory_impl_for_home(
    pool: &DbPool,
    path: &str,
    label: Option<&str>,
    remote_home: Option<&str>,
) -> Result<ScanDirectory, SettingsError> {
    let path = path.trim();
    if path.is_empty() {
        return Err(SettingsError::ScanDirectoryPathEmpty);
    }
    let expanded_path = expand_scan_directory_path(path, remote_home);
    db::add_scan_directory(pool, &expanded_path, label)
        .await
        .map_err(SettingsError::from)
}

pub fn expand_scan_directory_path(path: &str, remote_home: Option<&str>) -> String {
    match remote_home {
        Some(home) => expand_remote_home_path(path, home),
        None => path_to_string(&expand_home_path(path)),
    }
}

/// Remove a custom (non-builtin) scan directory by path.
/// Returns an error if the directory is built-in or not found.
pub async fn remove_scan_directory_impl(pool: &DbPool, path: &str) -> Result<(), SettingsError> {
    db::remove_scan_directory(pool, path)
        .await
        .map_err(SettingsError::from)
}

/// Toggle the `is_active` flag on a scan directory by path.
pub async fn set_scan_directory_active_impl(
    pool: &DbPool,
    path: &str,
    is_active: bool,
) -> Result<(), SettingsError> {
    db::toggle_scan_directory(pool, path, is_active)
        .await
        .map_err(SettingsError::from)
}

/// Get a settings value by key. Returns `None` if the key is not set.
pub async fn get_setting_impl(pool: &DbPool, key: &str) -> Result<Option<String>, SettingsError> {
    if is_protected_settings_key(key) {
        return Err(protected_settings_error(key));
    }
    db::get_setting(pool, key)
        .await
        .map_err(SettingsError::from)
}

/// Get multiple settings values by key. Missing keys map to `None`.
pub async fn get_settings_impl(
    pool: &DbPool,
    keys: &[String],
) -> Result<HashMap<String, Option<String>>, SettingsError> {
    if let Some(key) = keys.iter().find(|key| is_protected_settings_key(key)) {
        return Err(protected_settings_error(key));
    }
    db::get_settings(pool, keys)
        .await
        .map_err(SettingsError::from)
}

/// Set (upsert) a settings value.
pub async fn set_setting_impl(pool: &DbPool, key: &str, value: &str) -> Result<(), SettingsError> {
    validate_setting(key, value)?;
    db::set_setting(pool, key, value)
        .await
        .map_err(SettingsError::from)
}

/// Set (upsert) multiple settings values in one batch.
pub async fn set_settings_impl(
    pool: &DbPool,
    values: &HashMap<String, String>,
) -> Result<(), SettingsError> {
    for (key, value) in values {
        validate_setting(key, value)?;
    }
    db::set_settings(pool, values)
        .await
        .map_err(SettingsError::from)
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests;
