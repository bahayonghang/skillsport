//! Command boundary macros. The policy work (classification, correlation id,
//! Runtime evidence) lives in [`crate::OperationRunner::complete_boundary`];
//! these macros only start the timer before evaluating the command body.

/// Preserve existing command internals and convert only the final Tauri
/// rejection boundary into [`IpcError`].
#[macro_export]
macro_rules! ipc_boundary {
    ($command:literal, target_kind = $target_kind:expr, $expression:expr $(,)?) => {{
        let started_at = std::time::Instant::now();
        let result = $expression;
        $crate::OperationRunner::complete_boundary($command, started_at, Some($target_kind), result)
    }};
    ($command:literal, $expression:expr $(,)?) => {{
        let started_at = std::time::Instant::now();
        let result = $expression;
        $crate::OperationRunner::complete_boundary($command, started_at, None, result)
    }};
    ($expression:expr) => {{
        let result: Result<_, String> = $expression;
        result.map_err($crate::ipc_error::IpcError::from)
    }};
}

#[macro_export]
macro_rules! ipc_boundary_async {
    ($command:literal, target_kind = $target_kind:expr, $body:block $(,)?) => {{
        let started_at = std::time::Instant::now();
        let result = (async move $body).await;
        $crate::OperationRunner::complete_boundary(
            $command,
            started_at,
            Some($target_kind),
            result,
        )
    }};
    ($command:literal, $body:block $(,)?) => {{
        let started_at = std::time::Instant::now();
        let result = (async move $body).await;
        $crate::OperationRunner::complete_boundary($command, started_at, None, result)
    }};
    ($body:block) => {{
        let result: Result<_, String> = (async move $body).await;
        result.map_err($crate::ipc_error::IpcError::from)
    }};
}
