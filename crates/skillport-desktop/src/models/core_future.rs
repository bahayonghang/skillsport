//! The future type the shell models' sources return: it runs on the core
//! runtime and fails with the reviewed `IpcError` of the operation, so views
//! can show `i18n::format_backend_error` (never `error.to_string()`).
//!
//! Failures outside an operation (the core state cannot open, the bridged task
//! was cancelled) use the reviewed `internal.unexpected` envelope; the cause
//! goes to the log only.

use std::future::Future;
use std::pin::Pin;

use skillport_core::ipc_error::IpcError;

pub type CoreFuture<T> = Pin<Box<dyn Future<Output = Result<T, IpcError>> + Send>>;

const INTERNAL_CODE: &str = "internal.unexpected";
const INTERNAL_MESSAGE: &str = "The operation failed. See runtime logs for details.";

/// The shared core state could not be opened.
pub fn state_error(detail: String) -> IpcError {
    tracing::warn!(code = "core_state_unavailable", %detail, "Could not open the app state");
    IpcError::new(INTERNAL_CODE, INTERNAL_MESSAGE, true)
}

/// A bridged core task was cancelled or panicked.
pub fn task_error() -> IpcError {
    tracing::warn!(code = "core_task_failed", "A core task did not finish");
    IpcError::new(INTERNAL_CODE, INTERNAL_MESSAGE, true)
}
