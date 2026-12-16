//! Command boundary macros: syntax over [`crate::OperationRunner::boundary`]
//! and its synchronous tail [`crate::OperationRunner::complete_boundary`],
//! which own the policy work (timing, classification, correlation id, Runtime
//! evidence). The macros add nothing but the call.

/// Convert a command's final result into a reviewed [`IpcError`] at the named
/// boundary. Arguments are evaluated left to right, so the clock starts before
/// `$expression` runs.
#[macro_export]
macro_rules! ipc_boundary {
    ($command:literal, target_kind = $target_kind:expr, $expression:expr $(,)?) => {
        $crate::OperationRunner::complete_boundary(
            $command,
            ::std::time::Instant::now(),
            Some($target_kind),
            $expression,
        )
    };
    ($command:literal, $expression:expr $(,)?) => {
        $crate::OperationRunner::complete_boundary(
            $command,
            ::std::time::Instant::now(),
            None,
            $expression,
        )
    };
    ($expression:expr) => {{
        let result: Result<_, String> = $expression;
        result.map_err($crate::ipc_error::IpcError::from)
    }};
}

/// [`ipc_boundary!`] for an `async move` body.
#[macro_export]
macro_rules! ipc_boundary_async {
    ($command:literal, target_kind = $target_kind:expr, $body:block $(,)?) => {
        $crate::OperationRunner::boundary($command, Some($target_kind), async move $body).await
    };
    ($command:literal, $body:block $(,)?) => {
        $crate::OperationRunner::boundary($command, None, async move $body).await
    };
    ($body:block) => {{
        let result: Result<_, String> = (async move $body).await;
        result.map_err($crate::ipc_error::IpcError::from)
    }};
}
