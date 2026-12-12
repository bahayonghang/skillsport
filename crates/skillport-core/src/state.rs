//! Process-wide application state shared by desktop command shells.
//!
//! The 1.x Tauri shell installs one `AppState` as managed app state; the
//! state itself holds only core types so later shells can own it too.

use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use crate::db::DbPool;
use crate::services::central_updates::CentralUpdateSnapshotCache;
use crate::{secrets, services, targets};

tokio::task_local! {
    static EXPECTED_TARGET: String;
}

/// Application state shared across desktop commands.
pub struct AppState {
    pub db: DbPool,
    pub ai_tag_jobs: AiTagJobRegistry,
    pub central_update_jobs: services::exclusive_job::ExclusiveJobRegistry,
    /// Short-lived GitHub repository snapshots shared by Central update check
    /// and update commands. This lets "check, then update" reuse the archive
    /// that was just downloaded without copying credentials into target DBs.
    pub central_update_snapshots: CentralUpdateSnapshotCache,
    pub portable_bundle_jobs: services::exclusive_job::ExclusiveJobRegistry,
    /// Skills CLI global add/remove family: exclusive within itself for
    /// cancel/progress only; filesystem mutual exclusion comes from the
    /// Local target mutation guard.
    pub skills_cli_jobs: services::exclusive_job::ExclusiveJobRegistry,
    /// Central clear-all family: one clear job per process for progress and
    /// cancellation; filesystem exclusion comes from the target mutation guard.
    pub central_clear_jobs: services::exclusive_job::ExclusiveJobRegistry,
    /// Commands receive this injectable store from AppState so unit tests do
    /// not need to touch the real OS credential vault.
    pub secrets: Arc<dyn secrets::SecretStore>,
    pub targets: targets::TargetRegistry,
}

impl AppState {
    /// Production state over the Local pool: empty job registries with their
    /// reviewed busy codes, no cached snapshots, the Local active target.
    pub fn new(db: DbPool, secrets: Arc<dyn secrets::SecretStore>) -> Self {
        use services::exclusive_job::ExclusiveJobRegistry;
        Self {
            db,
            ai_tag_jobs: AiTagJobRegistry::default(),
            central_update_jobs: ExclusiveJobRegistry::new(
                "job.central_update_busy",
                "A Central update job is already running.",
            ),
            central_update_snapshots: CentralUpdateSnapshotCache::default(),
            portable_bundle_jobs: ExclusiveJobRegistry::new(
                "job.portability_busy",
                "A portability job is already running.",
            ),
            skills_cli_jobs: ExclusiveJobRegistry::new(
                "job.skills_cli_busy",
                "A Skills CLI job is already running.",
            ),
            central_clear_jobs: ExclusiveJobRegistry::new(
                "job.central_clear_busy",
                "A Central clear job is already running.",
            ),
            secrets,
            targets: targets::TargetRegistry::default(),
        }
    }

    /// Bind a foreground selection to operations polled in this future. Check
    /// every resolution, including each agent in a multi-operation uninstall.
    /// Spawned tasks do not inherit this scope. Operations must freeze the
    /// context before handing work to a background task.
    pub async fn for_target<T>(
        expected: &str,
        operation: impl std::future::Future<Output = T>,
    ) -> T {
        EXPECTED_TARGET.scope(expected.to_owned(), operation).await
    }

    pub async fn resolve_target_context(&self) -> Result<targets::TargetContext, String> {
        let expected = EXPECTED_TARGET.try_with(Clone::clone).ok();
        self.targets
            .resolve_expected_context(&self.db, expected.as_deref())
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn active_db(&self) -> Result<DbPool, String> {
        Ok(self.resolve_target_context().await?.db().clone())
    }

    pub async fn active_target(&self) -> Result<targets::ActiveTarget, String> {
        self.targets
            .active_target(&self.db)
            .await
            .map_err(|e| e.to_string())
    }
}

#[derive(Default)]
pub struct AiTagJobRegistry {
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl AiTagJobRegistry {
    pub fn register(&self, job_id: &str) -> Arc<AtomicBool> {
        let cancel_flag = Arc::new(AtomicBool::new(false));
        match self.jobs.lock() {
            Ok(mut jobs) => {
                jobs.insert(job_id.to_string(), Arc::clone(&cancel_flag));
            }
            Err(_error) => {
                tracing::warn!("AI tag job registry lock is poisoned during register");
            }
        }
        cancel_flag
    }

    pub fn cancel(&self, job_id: &str) -> bool {
        let Ok(jobs) = self.jobs.lock() else {
            tracing::warn!("AI tag job registry lock is poisoned during cancel");
            return false;
        };
        let Some(cancel_flag) = jobs.get(job_id) else {
            return false;
        };
        cancel_flag.store(true, Ordering::SeqCst);
        true
    }

    pub fn finish(&self, job_id: &str) {
        match self.jobs.lock() {
            Ok(mut jobs) => {
                jobs.remove(job_id);
            }
            Err(_error) => {
                tracing::warn!("AI tag job registry lock is poisoned during finish");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn target_bound_operation_rejects_a_different_resolution_without_leaking_to_other_futures(
    ) {
        use crate::operations::skills::preview_delete_central_skills;
        let state = crate::test_support::app_state(crate::test_support::mem_pool().await);
        let preview = || preview_delete_central_skills(&state, vec!["sample".to_owned()]);
        let (stale, local, unbound) = tokio::join!(
            AppState::for_target("wsl-test", preview()),
            AppState::for_target("local", preview()),
            preview()
        );
        assert!(stale.is_err());
        assert!(local.is_ok());
        assert!(unbound.is_ok());
    }

    #[test]
    fn ai_tag_job_registry_poisoning_returns_controlled_fallbacks() {
        let registry = Arc::new(AiTagJobRegistry::default());
        let poisoned = Arc::clone(&registry);
        let _ = std::thread::spawn(move || {
            let _guard = poisoned.jobs.lock().expect("lock");
            panic!("poison AI job registry");
        })
        .join();

        let cancel_flag = registry.register("job-after-poison");

        assert!(!cancel_flag.load(Ordering::SeqCst));
        assert!(!registry.cancel("job-after-poison"));
        registry.finish("job-after-poison");
    }

    #[test]
    fn app_state_does_not_restore_shared_update_or_portability_cancel_flags() {
        let source = include_str!("state.rs");
        let central_field = ["pub central_update_", "cancel:"].concat();
        let portability_field = ["pub portable_bundle_", "cancel:"].concat();
        assert!(!source.contains(&central_field));
        assert!(!source.contains(&portability_field));
    }
}
