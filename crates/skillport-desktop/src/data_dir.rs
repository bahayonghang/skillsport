//! Isolated app data for the desktop binary (`--data-dir` / `SKILLPORT_DATA_DIR`).
//!
//! The default is the 1.x policy unchanged: `paths::app_data_dir()`
//! (`~/.skillsmanage`, with the Windows legacy-HOME rule). The override is a
//! development / test switch that points the shell at an isolated copy (for
//! example a backup of a real library) so a 2.0 build never migrates, seeds or
//! locks the real directory during verification. W3-05 ("isolated app data")
//! builds on it.
//!
//! `main` installs it through `skillport_core::paths::set_app_data_dir_override`
//! before anything resolves a path, so the whole app data directory moves:
//! database, logs, the Central mutation lock, protected secrets and the
//! recovery and cache dirs. The 1.x Tauri shell never installs one.

use std::ffi::OsString;
use std::path::PathBuf;

use skillport_core::paths::{self, AppDataDirOverrideError};

pub const DATA_DIR_ENV: &str = "SKILLPORT_DATA_DIR";
pub const DATA_DIR_FLAG: &str = "--data-dir";

/// Pure selection: `--data-dir <path>` or `--data-dir=<path>` wins over the
/// environment variable; empty values count as absent.
pub fn requested_override(
    args: impl IntoIterator<Item = OsString>,
    env_value: Option<OsString>,
) -> Option<PathBuf> {
    let mut args = args.into_iter();
    let mut from_flag = None;
    while let Some(arg) = args.next() {
        if arg == DATA_DIR_FLAG {
            from_flag = args.next();
        } else if let Some(value) = arg
            .to_str()
            .and_then(|text| text.strip_prefix(DATA_DIR_FLAG))
            .and_then(|rest| rest.strip_prefix('='))
        {
            from_flag = Some(OsString::from(value));
        }
    }
    from_flag
        .or(env_value)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Read the process arguments and environment and install the override, if
/// any. Call first thing in `main`.
pub fn install_from_process() -> Result<Option<PathBuf>, AppDataDirOverrideError> {
    let requested = requested_override(std::env::args_os().skip(1), std::env::var_os(DATA_DIR_ENV));
    if let Some(dir) = &requested {
        paths::set_app_data_dir_override(dir.clone())?;
    }
    Ok(requested)
}

#[cfg(test)]
mod tests {
    use super::{requested_override, DATA_DIR_FLAG};
    use std::ffi::OsString;
    use std::path::PathBuf;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_flag_and_no_env_keeps_the_default() {
        assert_eq!(requested_override(args(&[]), None), None);
        assert_eq!(requested_override(args(&[]), Some(OsString::new())), None);
        assert_eq!(requested_override(args(&[DATA_DIR_FLAG, ""]), None), None);
    }

    #[test]
    fn env_points_at_the_isolated_copy() {
        assert_eq!(
            requested_override(args(&[]), Some(OsString::from("isolated-copy"))),
            Some(PathBuf::from("isolated-copy"))
        );
    }

    #[test]
    fn flag_wins_over_env_in_both_spellings() {
        let env = Some(OsString::from("from-env"));
        assert_eq!(
            requested_override(args(&[DATA_DIR_FLAG, "from-flag"]), env.clone()),
            Some(PathBuf::from("from-flag"))
        );
        assert_eq!(
            requested_override(args(&["--data-dir=from-flag"]), env),
            Some(PathBuf::from("from-flag"))
        );
    }
}
