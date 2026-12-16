//! Finishing start-up once the database opened: the part both desktop shells
//! share. A shell supplies a [`StartupHost`] (where the state is installed,
//! which credential store and event sink to use); core owns the order:
//! pending Central operation recovery, target-config recovery, one state
//! installation, the interrupted-operation sweep, and the background PAT /
//! AI key migrations and legacy Central migration on the core runtime.

use std::sync::Arc;

use super::{attempt_startup, StartupCoordinator, StartupError, StartupIssue, StartupStatus};
use crate::db::DbPool;
use crate::events::EventSink;
use crate::secrets::SecretStore;
use crate::{central_migration, observability, runtime, services, targets, AppState};

/// What a desktop shell provides to finish start-up.
pub trait StartupHost: Send + Sync {
    /// Install the application state; `false` when one is already installed.
    /// This is the process-local once boundary for the interrupted-operation
    /// sweep.
    fn install_state(&self, state: AppState) -> bool;
    /// The credential store the state and the secure-storage migrations use.
    fn secrets(&self) -> Arc<dyn SecretStore>;
    /// Receives `MigrationProgress` from the legacy Central migration.
    fn events(&self) -> Arc<dyn EventSink>;
}

/// One start-up attempt: open and check the database, then install the ready
/// state. Publishes `Checking` first and the outcome last on `coordinator`.
pub async fn run_startup_attempt(
    host: &dyn StartupHost,
    coordinator: &StartupCoordinator,
    backup_created: bool,
) -> StartupStatus {
    coordinator.set_status(StartupStatus::Checking);
    let status = match attempt_startup(coordinator.db_path()).await {
        Ok(pool) => match install_ready_state(host, pool).await {
            Ok(()) => StartupStatus::Ready,
            Err(_error) => {
                tracing::error!(
                    code = StartupIssue::DatabaseRecoveryFailed.code(),
                    "Startup application state installation failed"
                );
                StartupStatus::Fatal {
                    issue: StartupIssue::DatabaseRecoveryFailed,
                }
            }
        },
        Err(failure) => {
            tracing::error!(
                code = failure.issue.code(),
                diagnostic = ?failure.diagnostic,
                "Desktop startup prerequisites failed"
            );
            failure.status(backup_created)
        }
    };
    coordinator.set_status(status.clone());
    status
}

async fn install_ready_state(host: &dyn StartupHost, pool: DbPool) -> Result<(), StartupError> {
    if let Err(error) = services::central_operation::recover_pending_operations(
        &pool,
        &targets::ActiveTarget::Local,
    )
    .await
    {
        tracing::warn!(
            code = error.code(),
            "Local Central operation recovery remains pending"
        );
    }
    if targets::recover_target_config(&pool).await.is_err() {
        tracing::warn!(
            code = "target_config_recovery_failed",
            "Target configuration recovery remains pending"
        );
    }

    let secrets = host.secrets();
    if !host.install_state(AppState::new(pool.clone(), Arc::clone(&secrets))) {
        return Err(StartupError::StateAlreadyInstalled);
    }

    // Only the first successful state installation may sweep rows left by an
    // older process, so a retry cannot relabel a current operation as
    // interrupted.
    observability::mark_interrupted_operations_best_effort(&pool).await;

    let github_pat_migration_pool = pool.clone();
    let github_pat_migration_secrets = Arc::clone(&secrets);
    runtime::spawn(async move {
        if services::github_import::migrate_github_pat_on_startup(
            &github_pat_migration_pool,
            github_pat_migration_secrets.as_ref(),
        )
        .await
        .is_err()
        {
            tracing::warn!("Failed to run GitHub token secure-storage migration");
        }
    })
    .detach();

    let ai_api_key_migration_pool = pool.clone();
    runtime::spawn(async move {
        if services::ai_provider::migrate_ai_api_key_on_startup(
            &ai_api_key_migration_pool,
            secrets.as_ref(),
        )
        .await
        .is_err()
        {
            tracing::warn!("Failed to run AI API key secure-storage migration");
        }
    })
    .detach();

    // Publishes MigrationProgress (started -> completed/failed); best effort,
    // never blocks command availability.
    let migration_events = host.events();
    runtime::spawn(async move {
        central_migration::migrate_legacy_central_skills_with_progress(
            &pool,
            migration_events.as_ref(),
        )
        .await;
    })
    .detach();
    Ok(())
}
