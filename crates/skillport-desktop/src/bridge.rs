//! tokio -> GPUI task bridge (spec D30, `.trellis/spec/backend/core-runtime-bridge.md`).
//!
//! Core futures (sqlx, reqwest, core services) need the core tokio runtime.
//! GPUI executors have no tokio reactor, so never `.await` a core future inside
//! `cx.spawn` / `background_spawn`. Start it with [`spawn_core`], keep the
//! returned GPUI `Task` on the owning entity, and drop or replace the task to
//! abort the core work.

use std::future::Future;
use std::time::Duration;

use gpui::{App, AppContext as _, Task};
use skillport_core::runtime::{self, TaskError};

/// How long the quit hook waits for running blocking core work.
pub const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

/// Run `future` on the core runtime and expose it as a GPUI `Task`.
///
/// Dropping the returned task drops the core `TaskHandle`, which aborts the
/// core task at its next yield point.
pub fn spawn_core<F>(cx: &App, future: F) -> Task<Result<F::Output, TaskError>>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    cx.background_spawn(runtime::spawn(future))
}

/// Register the quit hook that shuts the core runtime down. The hook runs on
/// the GPUI main thread (no tokio context), so the timeout applies.
pub fn install_quit_hook(cx: &mut App) {
    cx.on_app_quit(|_| async {
        runtime::shutdown(SHUTDOWN_TIMEOUT);
    })
    .detach();
}

#[cfg(test)]
mod tests;
