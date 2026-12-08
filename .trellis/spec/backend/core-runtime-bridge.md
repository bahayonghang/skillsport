# Core Runtime And Desktop Task Bridge Contract

## 1. Scope / Trigger

Apply this contract when a shell (the 2.0 GPUI desktop, the 1.x Tauri shell, the CLI) starts
core async work, when core code spawns tasks or blocking work, or when wiring application quit.
Spec decision D30 (`docs/specs/2.0-gpui/spec.md`).

## 2. Signatures

```rust
// crates/skillport-core/src/runtime.rs
pub const MAX_WORKER_THREADS: usize = 4;
pub fn worker_threads_for(logical_cores: usize) -> usize; // min(4, cores), >= 1

pub fn global() -> &'static CoreRuntime;                  // lazy, one per process
pub fn spawn<F>(future: F) -> TaskHandle<F::Output>       // F: Future + Send + 'static
pub fn spawn_blocking<F, R>(task: F) -> TaskHandle<R>     // F: FnOnce() -> R + Send + 'static
pub fn shutdown(timeout: Duration) -> bool;               // quit hook; true on first call

pub struct CoreRuntime;   // new(workers), spawn, spawn_blocking, shutdown, is_shut_down, worker_threads
pub struct TaskHandle<T>; // Future<Output = Result<T, TaskError>> + Send + Unpin; Drop = abort
impl<T> TaskHandle<T> { pub fn detach(self); } // fire-and-forget: no abort on drop
pub enum TaskError { Cancelled, Panicked(String), ShutDown }
```

Desktop adapter (landed in #90 / W0-06; core keeps no GPUI dependency):

```rust
// crates/skillport-desktop/src/bridge.rs
pub fn spawn_core<F>(cx: &App, future: F) -> gpui::Task<Result<F::Output, TaskError>>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    cx.background_spawn(skillport_core::runtime::spawn(future))
}

// Quit hook: cx.on_app_quit(|_| async { runtime::shutdown(SHUTDOWN_TIMEOUT) }).detach()
pub fn install_quit_hook(cx: &mut App);
```

Owning models keep the bridged `Task` in a field and replace it on reload
(`crates/skillport-desktop/src/models/central.rs`, `CentralModel::reload`); the replaced task is
dropped, which aborts the stale core load, and a generation counter ignores any late result.

## 3. Contracts

- Core owns exactly one multi-thread tokio runtime per process, with `min(4, logical cores)`
  async workers, all drivers enabled, threads named `skillport-core`.
- Tokio-dependent futures (sqlx, reqwest, `tokio::fs`/`time`/`process`, `run_blocking_fs_with`,
  any core service future) must not be awaited directly inside GPUI `cx.spawn` or
  `background_spawn`. Start them with `runtime::spawn` (through the desktop `bridge`) and await
  the `TaskHandle`; the handle needs no tokio context.
- Dropping a `TaskHandle` aborts the task: a pending async task's future is dropped at its next
  yield point. A `spawn_blocking` closure that has not started never runs; once started it runs
  to completion. A GPUI `Task` wrapping the handle therefore cancels core work when dropped.
- `TaskHandle::detach` gives up the handle without aborting: the task runs to completion, its
  output and panic are dropped, and `shutdown` still cancels it. Core services use it for
  background work started by an operation (usage local rescan in
  `services/usage/refresh_page.rs`, the Tauri `add_project` rescan).
- `shutdown(timeout)` is the single quit hook: it marks the runtime shut down, drops every
  pending async task, waits at most `timeout` for running blocking closures, and is idempotent.
  Later `spawn` / `spawn_blocking` calls resolve to `TaskError::ShutDown` without running.
  From inside a tokio context it shuts down in the background and ignores `timeout`.
- `crates/skillport-core` never references `tauri::async_runtime` (or any `tauri*` / `gpui*`
  crate). The 1.x Tauri shell keeps `tauri::async_runtime` for its own plumbing (startup
  migrations, window focus, the folder picker) and does not call `runtime::shutdown`.
- Core code already running on a tokio runtime may use `tokio::spawn` for detached sub-tasks
  (for example `services/usage/scan_flight.rs`); entry points reached from non-tokio threads use
  `runtime::spawn`.
- `fs_util::run_blocking_fs_with` runs its closure on the core runtime's blocking pool through
  `runtime::spawn_blocking`; the blocking-FS rules in [spawn-blocking-io.md](./spawn-blocking-io.md)
  are unchanged, and progress/event emission stays on the async side.

## 4. Validation & Error Matrix

| Condition | Required result |
| --- | --- |
| Task returns a value | `Ok(value)` |
| Task panics | `Err(TaskError::Panicked(message))`; `run_blocking_fs_with` maps it to the domain `TaskJoin` variant |
| Handle dropped before completion | Task aborted; nobody observes a result |
| Runtime shut down while task pending | Future dropped; awaiting handle yields `Err(TaskError::ShutDown)` |
| Spawn after shutdown | Never runs; `Err(TaskError::ShutDown)` |
| Blocking closure still running at shutdown | `shutdown` returns after at most `timeout`; the closure finishes on its detached thread |
| Core future awaited directly in `cx.spawn` | Panics "no reactor running" or hangs; forbidden |

## 5. Good / Base / Bad Cases

- Good: a view calls `bridge::spawn_core(cx, central_skills::list(pool))`, stores the returned
  `Task` on the entity, and replaces it on refresh so the stale load is aborted.
- Base: a core service already on the runtime calls `tokio::spawn` for a single-flight scan.
- Bad: `cx.spawn(async move |_, _| central_skills::list(pool).await)`; the sqlx future polls
  without a tokio reactor.

## 6. Tests Required

- `runtime/tests.rs` covers worker sizing, completion from a non-tokio executor, abort-on-drop,
  panic mapping, shutdown of pending tasks, idempotent shutdown and post-shutdown spawns, the
  bounded wait for blocking work, and the global runtime's worker count.
- `fs_util` tests cover running without an ambient tokio runtime and panic-to-`join_error`
  mapping.
- `crates/skillport-desktop/src/bridge/tests.rs` covers the bridged output and that dropping a
  bridged `Task` aborts the core task (GPUI `TestAppContext` with `allow_parking`).

## 7. Wrong vs Correct

```rust
// Wrong: GPUI executor polls a tokio-dependent future.
cx.spawn(async move |this, cx| {
    let skills = central_skills::list(&pool).await?; // no tokio reactor here
    this.update(cx, |view, _| view.skills = skills)
});

// Correct: the core runtime polls it; GPUI awaits the abort-on-drop handle.
let load = bridge::spawn_core(cx, async move { central_skills::list(&pool).await });
cx.spawn(async move |this, cx| {
    let skills = load.await??;
    this.update(cx, |view, _| view.skills = skills)
});
```
