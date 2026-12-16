//! Retry and rebuild without an `AppState` (the 2.0 desktop recovery view):
//! a corrupt database stays untouched on retry, rebuild keeps the original
//! bytes in a recovery directory and reaches `ready` with one installation.
//! Own process: HOME / USERPROFILE and the app data dir point at a temp dir,
//! so the legacy Central migration started by `ready` reads no real home.

use std::sync::{Arc, Mutex, OnceLock};

use skillport_core::events::{CoreEvent, EventSink};
use skillport_core::secrets::{SecretError, SecretStorageState, SecretStore};
use skillport_core::services::startup::{
    rebuild_startup_attempt, retry_startup_attempt, run_startup_attempt, RebuildUnavailable,
    StartupCoordinator, StartupDiagnostic, StartupHost, StartupIssue, StartupStatus,
};
use skillport_core::{paths, AppState};

/// Holds nothing; the start-up migrations find no stored secret.
struct NoSecrets;

impl SecretStore for NoSecrets {
    fn get(&self, _: &str) -> Result<Option<String>, SecretError> {
        Ok(None)
    }
    fn set(&self, _: &str, _: &str) -> Result<SecretStorageState, SecretError> {
        Ok(SecretStorageState::Stored)
    }
    fn delete(&self, _: &str) -> Result<(), SecretError> {
        Ok(())
    }
    fn state(&self, _: &str) -> Result<SecretStorageState, SecretError> {
        Ok(SecretStorageState::Missing)
    }
}

#[derive(Default)]
struct Recording(Mutex<Vec<CoreEvent>>);

impl EventSink for Recording {
    fn emit(&self, event: CoreEvent) {
        self.0.lock().unwrap().push(event);
    }
}

#[derive(Default)]
struct FakeHost {
    state: OnceLock<AppState>,
    installs: Mutex<usize>,
    events: Arc<Recording>,
}

impl StartupHost for FakeHost {
    fn install_state(&self, state: AppState) -> bool {
        *self.installs.lock().unwrap() += 1;
        self.state.set(state).is_ok()
    }
    fn secrets(&self) -> Arc<dyn SecretStore> {
        Arc::new(NoSecrets)
    }
    fn events(&self) -> Arc<dyn EventSink> {
        self.events.clone()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn retry_keeps_a_corrupt_database_and_rebuild_recovers_without_app_state() {
    let isolated = tempfile::tempdir().unwrap();
    let home = isolated.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    // Only this test runs in this process; nothing has read the variables.
    std::env::set_var("USERPROFILE", &home);
    std::env::set_var("HOME", &home);
    let data_dir = isolated.path().join("data");
    paths::set_app_data_dir_override(&data_dir).unwrap();
    std::fs::create_dir_all(&data_dir).unwrap();
    let db_path = paths::app_database_path();
    let original = b"this is not a sqlite database".to_vec();
    std::fs::write(&db_path, &original).unwrap();

    let host = FakeHost::default();
    let coordinator = StartupCoordinator::new(db_path.clone());
    let status = run_startup_attempt(&host, &coordinator, false).await;
    let expected = StartupStatus::RecoveryRequired {
        issue: StartupIssue::DatabaseOpenFailed,
        diagnostic: StartupDiagnostic::Corrupt,
        can_rebuild: true,
        backup_created: false,
    };
    assert_eq!(status, expected);

    // Retry repeats the normal path and leaves the file alone.
    assert_eq!(retry_startup_attempt(&host, &coordinator).await, expected);
    assert_eq!(std::fs::read(&db_path).unwrap(), original);
    assert_eq!(*host.installs.lock().unwrap(), 0);

    // Rebuild: original bytes retained, clean database, one installation.
    let rebuilt = rebuild_startup_attempt(&host, &coordinator).await;
    assert_eq!(rebuilt, Ok(StartupStatus::Ready));
    assert_eq!(coordinator.status(), StartupStatus::Ready);
    assert_eq!(*host.installs.lock().unwrap(), 1);
    let retained: Vec<_> = std::fs::read_dir(&data_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("db.sqlite"))
        .filter(|candidate| candidate.is_file())
        .collect();
    assert_eq!(retained.len(), 1, "one recovery directory");
    assert_eq!(std::fs::read(&retained[0]).unwrap(), original);

    // Ready: retry does nothing, rebuild is refused.
    assert_eq!(
        retry_startup_attempt(&host, &coordinator).await,
        StartupStatus::Ready
    );
    assert_eq!(*host.installs.lock().unwrap(), 1);
    assert_eq!(
        rebuild_startup_attempt(&host, &coordinator).await,
        Err(RebuildUnavailable)
    );
}
