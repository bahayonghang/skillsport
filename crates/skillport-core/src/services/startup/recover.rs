//! The recovery actions themselves: retry and rebuild, serialized on the
//! coordinator. They need no `AppState`, because there is none while start-up
//! is failing (startup-recovery.md: "startup commands depend on the
//! coordinator, never `AppState`"). `operations::startup` wraps them in the
//! Operation Log for the 1.x shell; the 2.0 desktop calls them directly.

use super::{
    backup_database_set, run_startup_attempt, StartupCoordinator, StartupError, StartupHost,
    StartupIssue, StartupStatus,
};

/// Rebuild was asked for while the status does not offer it (only a
/// confirmed-corrupt `recovery_required` database can be rebuilt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("startup.rebuild_unavailable: Database rebuild is not available.")]
pub struct RebuildUnavailable;

/// Repeat the normal directory / open / migrate / seed path without touching
/// the failed database. Already `ready`: nothing runs again.
pub async fn retry_startup_attempt(
    host: &dyn StartupHost,
    coordinator: &StartupCoordinator,
) -> StartupStatus {
    let _operation = coordinator.lock_operation().await;
    if coordinator.status() == StartupStatus::Ready {
        return StartupStatus::Ready;
    }
    run_startup_attempt(host, coordinator, false).await
}

/// Move the corrupt database set into a retained recovery directory, then
/// start on a clean database. A failed backup stays on the recovery surface
/// (or turns fatal when the rollback was incomplete).
pub async fn rebuild_startup_attempt(
    host: &dyn StartupHost,
    coordinator: &StartupCoordinator,
) -> Result<StartupStatus, RebuildUnavailable> {
    let _operation = coordinator.lock_operation().await;
    let diagnostic = match coordinator.status() {
        StartupStatus::RecoveryRequired {
            diagnostic,
            can_rebuild: true,
            ..
        } => diagnostic,
        _ => return Err(RebuildUnavailable),
    };

    coordinator.set_status(StartupStatus::Checking);
    match backup_database_set(coordinator.db_path()).await {
        Ok(_) => Ok(run_startup_attempt(host, coordinator, true).await),
        Err(error) => {
            tracing::error!(
                code = StartupIssue::DatabaseRecoveryFailed.code(),
                "Startup database recovery backup failed"
            );
            let status = if matches!(error, StartupError::RecoveryRollback { .. }) {
                StartupStatus::Fatal {
                    issue: StartupIssue::DatabaseRecoveryFailed,
                }
            } else {
                StartupStatus::RecoveryRequired {
                    issue: StartupIssue::DatabaseRecoveryFailed,
                    diagnostic,
                    can_rebuild: coordinator.db_path().is_file(),
                    backup_created: false,
                }
            };
            coordinator.set_status(status.clone());
            Ok(status)
        }
    }
}
