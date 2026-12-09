//! Core start-up end to end in an isolated app data dir: database check,
//! one state installation, the interrupted-operation sweep and the
//! background migrations, all owned by `services::startup` and driven by a
//! fake host. Own process: it installs the app data dir override, so nothing
//! resolves the real `~/.skillsmanage`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use skillport_core::central_migration::{
    CentralStoreMigrationSummary, CENTRAL_STORE_MIGRATION_SETTING_KEY,
};
use skillport_core::events::{CoreEvent, EventSink, MigrationProgress};
use skillport_core::secrets::{SecretError, SecretStorageState, SecretStore};
use skillport_core::services::startup::{
    run_startup_attempt, StartupCoordinator, StartupHost, StartupIssue, StartupStatus,
};
use skillport_core::{db, paths, AppState};

#[derive(Default)]
struct MemorySecrets(Mutex<HashMap<String, String>>);

impl SecretStore for MemorySecrets {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<SecretStorageState, SecretError> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(SecretStorageState::Stored)
    }
    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
    fn state(&self, key: &str) -> Result<SecretStorageState, SecretError> {
        Ok(if self.0.lock().unwrap().contains_key(key) {
            SecretStorageState::Stored
        } else {
            SecretStorageState::Missing
        })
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
    secrets: Arc<MemorySecrets>,
    events: Arc<Recording>,
}

impl StartupHost for FakeHost {
    fn install_state(&self, state: AppState) -> bool {
        self.state.set(state).is_ok()
    }
    fn secrets(&self) -> Arc<dyn SecretStore> {
        self.secrets.clone()
    }
    fn events(&self) -> Arc<dyn EventSink> {
        self.events.clone()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn startup_installs_state_once_and_runs_the_background_migrations() {
    let isolated = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(isolated.path()).unwrap();
    let db_path = paths::app_database_path();
    assert!(db_path.starts_with(isolated.path()));

    // Pre-seed the legacy Central migration marker so the migration reports
    // completion without scanning any home directory.
    let seed = db::open_database(&db_path).await.unwrap();
    let summary = CentralStoreMigrationSummary {
        source_path: String::new(),
        target_path: String::new(),
        copied: 0,
        skipped_existing: 0,
        failed: 0,
        failures: Vec::new(),
        completed_at: "2026-12-09T00:00:00Z".into(),
    };
    db::set_setting(
        &seed,
        CENTRAL_STORE_MIGRATION_SETTING_KEY,
        &serde_json::to_string(&summary).unwrap(),
    )
    .await
    .unwrap();
    seed.close().await;

    let host = FakeHost::default();
    let coordinator = StartupCoordinator::new(db_path);
    let status = run_startup_attempt(&host, &coordinator, false).await;
    assert_eq!(status, StartupStatus::Ready);
    assert_eq!(coordinator.status(), StartupStatus::Ready);
    assert!(host.state.get().is_some(), "ready state installed");

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let events = host.events.0.lock().unwrap().clone();
        if events.iter().any(|event| {
            matches!(
                event,
                CoreEvent::MigrationProgress(MigrationProgress::Completed { .. })
            )
        }) {
            assert!(matches!(
                events.first(),
                Some(CoreEvent::MigrationProgress(MigrationProgress::Started))
            ));
            break;
        }
        assert!(Instant::now() < deadline, "migration progress: {events:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // A second installation is refused: the sweep and migrations run once.
    let again = run_startup_attempt(&host, &coordinator, false).await;
    assert_eq!(
        again,
        StartupStatus::Fatal {
            issue: StartupIssue::DatabaseRecoveryFailed
        }
    );
}
