//! Start-up status and recovery operations. The shell supplies the
//! [`StartupHost`] and, for `exit_startup`, how to exit the process.

use crate::ipc_error::IpcResult;
use crate::observability::{
    OperationContext, OperationDefinition, OperationTarget, ReviewedDiagnostic, ReviewedFailure,
    SafeOperationResult,
};
use crate::services::startup::{
    backup_database_set, run_startup_attempt, StartupCoordinator, StartupError, StartupHost,
    StartupIssue, StartupStatus,
};
use crate::{AppState, OperationRunner};

fn reviewed_failure(definition: OperationDefinition) -> ReviewedFailure {
    ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
}

fn startup_result(status: &StartupStatus) -> SafeOperationResult {
    if *status == StartupStatus::Ready {
        SafeOperationResult::succeeded("Startup completed.")
    } else {
        SafeOperationResult::partial("Startup requires attention.")
    }
}

pub fn get_startup_status(coordinator: &StartupCoordinator) -> StartupStatus {
    coordinator.status()
}

pub async fn retry_startup(
    host: &dyn StartupHost,
    state: &AppState,
    coordinator: &StartupCoordinator,
) -> IpcResult<StartupStatus> {
    crate::ipc_boundary!(
        "retry_startup",
        async move {
            let definition = OperationRunner::definition("retry_startup");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    startup_result,
                    || async {
                        let _operation = coordinator.lock_operation().await;
                        if coordinator.status() == StartupStatus::Ready {
                            return Ok::<_, ReviewedFailure>(StartupStatus::Ready);
                        }
                        Ok(run_startup_attempt(host, coordinator, false).await)
                    },
                )
                .await
        }
        .await
    )
}

pub async fn rebuild_startup_database(
    host: &dyn StartupHost,
    state: &AppState,
    coordinator: &StartupCoordinator,
) -> IpcResult<StartupStatus> {
    crate::ipc_boundary!(
        "rebuild_startup_database",
        async move {
            let definition = OperationRunner::definition("rebuild_startup_database");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    startup_result,
                    || async {
                        let _operation = coordinator.lock_operation().await;
                        let previous = coordinator.status();
                        let diagnostic = match previous {
                            StartupStatus::RecoveryRequired {
                                diagnostic,
                                can_rebuild: true,
                                ..
                            } => diagnostic,
                            _ => return Err(reviewed_failure(definition)),
                        };

                        coordinator.set_status(StartupStatus::Checking);
                        match backup_database_set(coordinator.db_path()).await {
                            Ok(_) => Ok(run_startup_attempt(host, coordinator, true).await),
                            Err(error) => {
                                tracing::error!(
                                    code = StartupIssue::DatabaseRecoveryFailed.code(),
                                    "Startup database recovery backup failed"
                                );
                                let status =
                                    if matches!(error, StartupError::RecoveryRollback { .. }) {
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
                    },
                )
                .await
        }
        .await
    )
}

/// Record the exit request, then hand control to the shell's `exit`.
pub async fn exit_startup(state: &AppState, exit: impl FnOnce()) -> IpcResult<()> {
    crate::ipc_boundary!(
        "exit_startup",
        async move {
            let definition = OperationRunner::definition("exit_startup");
            state
                .operations()
                .record_terminal(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    SafeOperationResult::succeeded("Startup exit requested."),
                )
                .await;
            exit();
            Ok::<(), String>(())
        }
        .await
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::startup::StartupDiagnostic;

    #[test]
    fn startup_status_serialization_never_contains_paths_or_internal_errors() {
        let status = StartupStatus::RecoveryRequired {
            issue: StartupIssue::DatabaseOpenFailed,
            diagnostic: StartupDiagnostic::Corrupt,
            can_rebuild: true,
            backup_created: false,
        };

        let value = serde_json::to_value(status).unwrap();

        assert_eq!(value["phase"], "recovery_required");
        assert_eq!(value["issue"], "database_open_failed");
        assert_eq!(value["diagnostic"], "corrupt");
        assert_eq!(value["canRebuild"], true);
        assert_eq!(value["backupCreated"], false);
        let serialized = value.to_string();
        assert!(!serialized.contains("db.sqlite"));
        assert!(!serialized.contains("sqlx"));
    }

    #[tokio::test]
    async fn exit_startup_records_the_request_before_exiting() {
        let state = crate::test_support::app_state(crate::test_support::mem_pool().await);
        let exited = std::sync::atomic::AtomicBool::new(false);
        exit_startup(&state, || {
            exited.store(true, std::sync::atomic::Ordering::SeqCst)
        })
        .await
        .unwrap();
        assert!(exited.load(std::sync::atomic::Ordering::SeqCst));
        let page = crate::db::list_operation_logs(&state.db, Default::default())
            .await
            .unwrap();
        assert_eq!(page.entries[0].action, "exit_startup");
    }
}
