//! Process-wide app data directory override.
//!
//! The 1.x policy (`~/.skillsmanage`, with the Windows legacy-HOME rule) is
//! the default. A shell that needs an isolated library (the 2.0 desktop binary
//! with `--data-dir` / `SKILLPORT_DATA_DIR`) installs an override once, before
//! anything resolves a path. Every path under the app data dir (database,
//! logs, locks, protected secrets, recovery dirs, target caches) then follows
//! it, so an isolated run never touches the real library. The 1.x Tauri shell
//! and the CLI never install one.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// Why an override was refused. Both cases are programming errors in the
/// shell's start-up order, not user input errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppDataDirOverrideError {
    #[error("the app data directory override is already set")]
    AlreadySet,
    #[error("the app data directory was resolved before the override was set")]
    AlreadyResolved,
    #[error("the app data directory override must be a non-empty path")]
    Empty,
}

/// Once-only override slot. `resolve` marks the slot as consulted, after
/// which an override is refused: paths resolved earlier would point at the
/// default directory while later ones point at the override.
pub(super) struct AppDataDirSlot {
    override_dir: OnceLock<PathBuf>,
    resolved: AtomicBool,
}

impl AppDataDirSlot {
    pub(super) const fn new() -> Self {
        Self {
            override_dir: OnceLock::new(),
            resolved: AtomicBool::new(false),
        }
    }

    pub(super) fn set(&self, dir: PathBuf) -> Result<(), AppDataDirOverrideError> {
        if dir.as_os_str().is_empty() {
            return Err(AppDataDirOverrideError::Empty);
        }
        if self.override_dir.get().is_some() {
            return Err(AppDataDirOverrideError::AlreadySet);
        }
        if self.resolved.load(Ordering::SeqCst) {
            return Err(AppDataDirOverrideError::AlreadyResolved);
        }
        self.override_dir
            .set(dir)
            .map_err(|_| AppDataDirOverrideError::AlreadySet)
    }

    pub(super) fn resolve(&self, default: impl FnOnce() -> PathBuf) -> PathBuf {
        self.resolved.store(true, Ordering::SeqCst);
        match self.override_dir.get() {
            Some(dir) => dir.clone(),
            None => default(),
        }
    }

    pub(super) fn overridden(&self) -> Option<&Path> {
        self.override_dir.get().map(PathBuf::as_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_resolved_fresh_without_an_override() {
        let slot = AppDataDirSlot::new();
        assert_eq!(slot.resolve(|| PathBuf::from("a")), PathBuf::from("a"));
        assert_eq!(slot.resolve(|| PathBuf::from("b")), PathBuf::from("b"));
        assert_eq!(slot.overridden(), None);
    }

    #[test]
    fn override_wins_and_is_never_replaced() {
        let slot = AppDataDirSlot::new();
        slot.set(PathBuf::from("isolated")).unwrap();
        assert_eq!(
            slot.set(PathBuf::from("other")),
            Err(AppDataDirOverrideError::AlreadySet)
        );
        let resolved = slot.resolve(|| panic!("default must not be consulted"));
        assert_eq!(resolved, PathBuf::from("isolated"));
        assert_eq!(slot.overridden(), Some(Path::new("isolated")));
    }

    #[test]
    fn override_after_first_resolution_is_refused() {
        let slot = AppDataDirSlot::new();
        slot.resolve(|| PathBuf::from("default"));
        assert_eq!(
            slot.set(PathBuf::from("late")),
            Err(AppDataDirOverrideError::AlreadyResolved)
        );
        assert_eq!(
            slot.resolve(|| PathBuf::from("default")),
            PathBuf::from("default")
        );
    }

    #[test]
    fn empty_override_is_refused() {
        let slot = AppDataDirSlot::new();
        assert_eq!(
            slot.set(PathBuf::new()),
            Err(AppDataDirOverrideError::Empty)
        );
    }
}
