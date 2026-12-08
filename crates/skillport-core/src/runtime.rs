//! Process-wide tokio runtime owned by core (spec D30).
//!
//! Core futures depend on tokio (sqlx, reqwest, `tokio::fs`, timers,
//! `spawn_blocking`) and panic when polled outside a tokio context. Desktop
//! executors (GPUI `cx.spawn` / `background_spawn`) are not tokio, so a shell
//! never awaits a core future directly: it starts the work with [`spawn`] /
//! [`spawn_blocking`] and awaits the returned [`TaskHandle`], which needs no
//! tokio context. Dropping the handle aborts the task, so a desktop `Task`
//! that wraps the handle keeps GPUI's "drop = cancel" semantics.
//!
//! Code already running on a tokio runtime may still use `tokio::spawn` for
//! detached sub-tasks. The 1.x Tauri shell keeps its own async runtime for its
//! plumbing; core never references Tauri. Contract:
//! `.trellis/spec/backend/core-runtime-bridge.md`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};

use tokio::runtime::{Builder, Handle, Runtime};
use tokio::task::JoinHandle;

/// Maximum number of async worker threads the core runtime starts.
pub const MAX_WORKER_THREADS: usize = 4;

/// Worker threads for a machine with `logical_cores` logical CPUs:
/// `min(4, logical_cores)`, and at least one.
pub fn worker_threads_for(logical_cores: usize) -> usize {
    logical_cores.clamp(1, MAX_WORKER_THREADS)
}

/// Why a [`TaskHandle`] resolved without the task's output.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TaskError {
    /// The task was aborted before it produced a value.
    #[error("task was cancelled")]
    Cancelled,
    /// The task panicked; carries the panic message when it was a string.
    #[error("task panicked: {0}")]
    Panicked(String),
    /// The runtime was shut down before the task produced a value.
    #[error("core runtime is shut down")]
    ShutDown,
}

/// A multi-thread tokio runtime with abort-on-drop task handles.
pub struct CoreRuntime {
    runtime: std::sync::Mutex<Option<Runtime>>,
    handle: Handle,
    shut_down: Arc<AtomicBool>,
}

impl CoreRuntime {
    /// Build a multi-thread runtime with `worker_threads` async workers and
    /// all tokio drivers (IO, time) enabled.
    pub fn new(worker_threads: usize) -> std::io::Result<Self> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(worker_threads.max(1))
            .thread_name("skillport-core")
            .enable_all()
            .build()?;
        let handle = runtime.handle().clone();
        Ok(Self {
            runtime: std::sync::Mutex::new(Some(runtime)),
            handle,
            shut_down: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Spawn `future` on this runtime's async workers.
    pub fn spawn<F>(&self, future: F) -> TaskHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        if self.is_shut_down() {
            return TaskHandle::shut_down();
        }
        TaskHandle::new(self.handle.spawn(future), Arc::clone(&self.shut_down))
    }

    /// Run `task` on this runtime's blocking thread pool.
    ///
    /// Dropping the handle before the pool starts `task` means it never runs;
    /// once started, a blocking closure always runs to completion.
    pub fn spawn_blocking<F, R>(&self, task: F) -> TaskHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        if self.is_shut_down() {
            return TaskHandle::shut_down();
        }
        TaskHandle::new(
            self.handle.spawn_blocking(task),
            Arc::clone(&self.shut_down),
        )
    }

    /// Number of async worker threads this runtime started.
    pub fn worker_threads(&self) -> usize {
        self.handle.metrics().num_workers()
    }

    /// Whether [`CoreRuntime::shutdown`] has been called.
    pub fn is_shut_down(&self) -> bool {
        self.shut_down.load(Ordering::Acquire)
    }

    /// Shut the runtime down: drop every pending async task, wait at most
    /// `timeout` for running blocking closures, and make later spawns resolve
    /// to [`TaskError::ShutDown`] without running.
    ///
    /// Returns `true` for the call that performed the shutdown and `false`
    /// afterwards. Called from inside a tokio context, it cannot block, so it
    /// shuts down in the background and ignores `timeout`.
    pub fn shutdown(&self, timeout: std::time::Duration) -> bool {
        if self.shut_down.swap(true, Ordering::AcqRel) {
            return false;
        }
        let runtime = self
            .runtime
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(runtime) = runtime {
            if Handle::try_current().is_ok() {
                runtime.shutdown_background();
            } else {
                runtime.shutdown_timeout(timeout);
            }
        }
        true
    }
}

static GLOBAL: OnceLock<CoreRuntime> = OnceLock::new();

/// The process-wide core runtime, started on first use with
/// [`worker_threads_for`] the machine's logical cores.
///
/// # Panics
///
/// Panics if the operating system refuses to start the runtime threads.
pub fn global() -> &'static CoreRuntime {
    GLOBAL.get_or_init(|| {
        let logical = std::thread::available_parallelism().map_or(1, usize::from);
        CoreRuntime::new(worker_threads_for(logical))
            .expect("failed to start the skillport-core tokio runtime")
    })
}

/// Spawn `future` on the process-wide core runtime. See [`CoreRuntime::spawn`].
pub fn spawn<F>(future: F) -> TaskHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    global().spawn(future)
}

/// Run `task` on the process-wide runtime's blocking pool. See
/// [`CoreRuntime::spawn_blocking`].
pub fn spawn_blocking<F, R>(task: F) -> TaskHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    global().spawn_blocking(task)
}

/// Shutdown hook for the process-wide runtime; call once on application
/// quit. See [`CoreRuntime::shutdown`].
pub fn shutdown(timeout: std::time::Duration) -> bool {
    global().shutdown(timeout)
}

/// Handle to a task on a [`CoreRuntime`].
///
/// Awaiting it needs no tokio context, so any executor may poll it. Dropping
/// it aborts the task.
#[must_use = "dropping a TaskHandle aborts the task"]
pub struct TaskHandle<T> {
    /// `None` when the task was never spawned because the runtime was shut down.
    join: Option<JoinHandle<T>>,
    shut_down: Arc<AtomicBool>,
}

impl<T> TaskHandle<T> {
    fn new(join: JoinHandle<T>, shut_down: Arc<AtomicBool>) -> Self {
        Self {
            join: Some(join),
            shut_down,
        }
    }

    fn shut_down() -> Self {
        Self {
            join: None,
            shut_down: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Let the task run to completion without a handle (fire-and-forget).
    /// Runtime shutdown still cancels it; its output and panics are dropped.
    pub fn detach(mut self) {
        self.join.take();
    }
}

impl<T> Future for TaskHandle<T> {
    type Output = Result<T, TaskError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let shut_down = Arc::clone(&self.shut_down);
        let Some(join) = self.join.as_mut() else {
            return Poll::Ready(Err(TaskError::ShutDown));
        };
        Pin::new(join).poll(cx).map(|result| {
            result.map_err(|error| {
                if error.is_panic() {
                    TaskError::Panicked(panic_message(error.into_panic()))
                } else if shut_down.load(Ordering::Acquire) {
                    TaskError::ShutDown
                } else {
                    TaskError::Cancelled
                }
            })
        })
    }
}

impl<T> Drop for TaskHandle<T> {
    fn drop(&mut self) {
        if let Some(join) = &self.join {
            join.abort();
        }
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload
            .downcast_ref::<&'static str>()
            .map(|message| (*message).to_owned())
            .unwrap_or_else(|| "non-string panic payload".to_owned()),
    }
}

#[cfg(test)]
pub(crate) mod tests;
