//! Where the desktop shell finds its database.
//!
//! The default is the 1.x policy unchanged: `paths::app_data_dir()`
//! (`~/.skillsmanage`, with the Windows legacy-HOME rule). `SKILLPORT_DATA_DIR`
//! is a development / test override that points the shell at an isolated copy
//! (for example a backup of a real library) so a 2.0 build never migrates,
//! seeds or locks the real directory during verification. W3-05 ("isolated
//! app data") builds on it.
//!
//! The override only moves the database this crate opens. Core helpers that
//! call `paths::app_data_dir()` themselves (logs, the Central mutation lock)
//! are not redirected; the W0 skeleton calls none of them.

use std::ffi::OsString;
use std::path::PathBuf;

use skillport_core::paths;

pub const DATA_DIR_ENV: &str = "SKILLPORT_DATA_DIR";
pub const DATABASE_FILE_NAME: &str = "db.sqlite";

/// The app data directory and whether it came from the override.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    pub path: PathBuf,
    pub overridden: bool,
}

impl DataDir {
    pub fn database(&self) -> PathBuf {
        self.path.join(DATABASE_FILE_NAME)
    }
}

/// Pure resolution: a non-empty override wins, otherwise the default.
pub fn resolve_from(
    override_value: Option<OsString>,
    default: impl FnOnce() -> PathBuf,
) -> DataDir {
    match override_value.filter(|value| !value.is_empty()) {
        Some(value) => DataDir {
            path: PathBuf::from(value),
            overridden: true,
        },
        None => DataDir {
            path: default(),
            overridden: false,
        },
    }
}

pub fn resolve() -> DataDir {
    resolve_from(std::env::var_os(DATA_DIR_ENV), paths::app_data_dir)
}

#[cfg(test)]
mod tests {
    use super::{resolve_from, DATABASE_FILE_NAME};
    use std::ffi::OsString;
    use std::path::PathBuf;

    #[test]
    fn default_policy_is_used_without_an_override() {
        let dir = resolve_from(None, || PathBuf::from("default-home/.skillsmanage"));
        assert!(!dir.overridden);
        assert_eq!(dir.path, PathBuf::from("default-home/.skillsmanage"));
        let empty = resolve_from(Some(OsString::new()), || PathBuf::from("fallback"));
        assert!(!empty.overridden);
        assert_eq!(empty.path, PathBuf::from("fallback"));
    }

    #[test]
    fn override_points_at_the_isolated_copy() {
        let dir = resolve_from(Some(OsString::from("isolated-copy")), || {
            panic!("default must not be consulted when overridden")
        });
        assert!(dir.overridden);
        assert_eq!(
            dir.database(),
            PathBuf::from("isolated-copy").join(DATABASE_FILE_NAME)
        );
    }
}
