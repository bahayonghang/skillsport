//! `OperationRunner`: the single entry for every external operation.
//!
//! A desktop shell (the 1.x Tauri commands today, GPUI models in 2.0) names a
//! registered command and hands the runner its business future. The runner
//! owns everything the registry policy decides:
//!
//! - policy lookup from `ipc_registry` (`Operation` / `RuntimeOnly` /
//!   `Excluded`), so call sites never match on `CommandLogPolicy`;
//! - the Operation Log lifecycle for `Operation` policies (started row,
//!   terminal row, best-effort persistence, redaction of details);
//! - the IPC error boundary: classification into a reviewed [`IpcError`],
//!   correlation id, and one safe backend Runtime event on rejection
//!   (`Excluded` stays silent).
//!
//! Persisted fields are pinned by `operation_runner/golden_tests.rs`.

use std::future::Future;
use std::time::Instant;

use crate::db::DbPool;
use crate::ipc_error::{IpcError, IpcResult};
use crate::observability::{
    self, CommandLogPolicy, CommandPolicyEntry, OperationContext, OperationDefinition, OperationId,
    OperationTargetKind, ReviewedFailure, RuntimeFailureContext, RuntimeOnlyReason,
    SafeOperationResult,
};

/// Runs registered operations against one Operation Log pool (the Local
/// application database, never a target database). Cheap to clone.
#[derive(Clone)]
pub struct OperationRunner {
    log_pool: DbPool,
}

impl OperationRunner {
    pub fn new(log_pool: DbPool) -> Self {
        Self { log_pool }
    }

    /// Registry policy for `command`. Debug builds reject unregistered names;
    /// release builds fall back to a Runtime-only policy so a rejection still
    /// produces safe evidence.
    pub fn policy(command: &'static str) -> CommandPolicyEntry {
        crate::ipc_registry::command_policy(command)
            .copied()
            .unwrap_or_else(|| {
                debug_assert!(false, "operation is not registered: {command}");
                CommandPolicyEntry::runtime_only(command, RuntimeOnlyReason::InternalRefresh)
            })
    }

    /// Auditable definition of a registered `Operation` command.
    ///
    /// # Panics
    /// When `command` is not registered with an `operation(...)` policy. The
    /// registry is compile-time data, so this is a programming error caught by
    /// the first test that runs the command.
    pub fn definition(command: &'static str) -> OperationDefinition {
        match crate::ipc_registry::command_policy(command).map(|entry| entry.policy) {
            Some(CommandLogPolicy::Operation(definition)) => definition,
            _ => panic!("{command} must be registered with an operation policy"),
        }
    }

    /// Execute one auditable operation. Writes the Operation Log rows its
    /// lifecycle requires and returns the business value unchanged. A failure
    /// carries only the reviewed diagnostic and the row id as correlation id.
    pub async fn run_operation<R, F, Fut, BuildSuccess, Context>(
        &self,
        definition: OperationDefinition,
        context: Context,
        build_success: BuildSuccess,
        operation: F,
    ) -> IpcResult<R>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<R, ReviewedFailure>>,
        BuildSuccess: FnOnce(&R) -> SafeOperationResult,
        Context: Into<OperationContext>,
    {
        observability::run_operation(
            &self.log_pool,
            definition,
            context,
            build_success,
            operation,
        )
        .await
    }

    /// Record an already-computed terminal result under a fresh operation id.
    pub async fn record_terminal(
        &self,
        definition: OperationDefinition,
        context: impl Into<OperationContext>,
        result: SafeOperationResult,
    ) -> OperationId {
        observability::record_terminal(&self.log_pool, definition, context, result).await
    }

    /// Run `body` inside the named command boundary: time it, classify a
    /// rejection into a reviewed [`IpcError`] and emit the policy's Runtime
    /// evidence. Arguments and source errors never enter that evidence.
    pub async fn boundary<T, E, Fut>(
        command: &'static str,
        target_kind: Option<OperationTargetKind>,
        body: Fut,
    ) -> IpcResult<T>
    where
        Fut: Future<Output = Result<T, E>>,
        E: Into<IpcError>,
    {
        let started_at = Instant::now();
        let result = body.await;
        Self::complete_boundary(command, started_at, target_kind, result)
    }

    /// Synchronous tail of [`Self::boundary`] for callers that already timed
    /// the body (the `ipc_boundary!` macros).
    pub fn complete_boundary<T, E>(
        command: &'static str,
        started_at: Instant,
        target_kind: Option<OperationTargetKind>,
        result: Result<T, E>,
    ) -> IpcResult<T>
    where
        E: Into<IpcError>,
    {
        result.map_err(|error| {
            let duration_ms = u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
            let mut context =
                RuntimeFailureContext::new(Self::policy(command)).duration_ms(duration_ms);
            if let Some(target_kind) = target_kind {
                context = context.target_kind(target_kind);
            }
            observability::record_runtime_failure(context, error.into())
        })
    }
}

impl crate::AppState {
    /// Runner over this state's Operation Log pool.
    pub fn operations(&self) -> OperationRunner {
        OperationRunner::new(self.db.clone())
    }
}

#[cfg(test)]
mod golden_tests;
mod history;
