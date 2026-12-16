//! Opt-in only. A redirected profile does not isolate Windows Credential Manager.
use skillport_core::secrets::{SecretError, SecretStorageState, SecretStore};
use std::path::Path;

use super::PerfArgsError;

pub(super) fn validate_process() -> Result<(), PerfArgsError> {
    let error = PerfArgsError::MissingFixture;
    let data = crate::data_dir::requested_override(std::env::args_os().skip(1), None)
        .ok_or(error.clone())?;
    if !data.is_absolute() || data.file_name().is_none_or(|n| n != ".skillsmanage") {
        return Err(error);
    }
    let home = data.parent().ok_or(error.clone())?;
    for name in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
        if std::env::var_os(name).as_deref().map(Path::new) != Some(home) {
            return Err(error);
        }
    }
    let root = home.parent().ok_or(error.clone())?;
    let bytes = std::fs::read(root.join("fixture.json")).map_err(|_| error.clone())?;
    let manifest: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| error.clone())?;
    if manifest["schema"] != "skillport.perf-fixture.v1"
        || manifest["data_dir"].as_str().map(Path::new) != Some(data.as_path())
        || home.file_name().is_none_or(|n| n != "home")
        || !data.join("db.sqlite").is_file()
    {
        return Err(error);
    }
    Ok(())
}

pub(crate) struct NoSecrets;

impl SecretStore for NoSecrets {
    fn get(&self, _: &str) -> Result<Option<String>, SecretError> {
        Ok(None)
    }

    fn state(&self, _: &str) -> Result<SecretStorageState, SecretError> {
        Ok(SecretStorageState::Missing)
    }

    fn set(&self, _: &str, _: &str) -> Result<SecretStorageState, SecretError> {
        Err(SecretError::NoEntry)
    }

    fn delete(&self, _: &str) -> Result<(), SecretError> {
        Err(SecretError::NoEntry)
    }
}

#[test]
fn fixture_has_no_credentials_and_cannot_modify_them() {
    assert_eq!(NoSecrets.get("fixture"), Ok(None));
    assert_eq!(NoSecrets.state("fixture"), Ok(SecretStorageState::Missing));
    assert!(NoSecrets.set("fixture", "unused").is_err());
    assert!(NoSecrets.delete("fixture").is_err());
}
