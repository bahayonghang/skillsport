//! `StartupModel`: the start-up status behind the shell (the 2.0 counterpart
//! of 1.x `stores/startupStore.ts` and the migration toasts of
//! `components/layout/AppShell.tsx`).
//!
//! The first start-up attempt starts on the core runtime before GPUI does
//! ([`CoreStartup::begin`]), so the database opens and migrates while the
//! GPU device and the window are being created. The shell draws its skeletons
//! meanwhile and swaps the body for the recovery view when the attempt needs
//! recovery. [`StartupState`] is the pure part (tested without GPUI); the
//! entity runs the actions through a [`StartupSource`].

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Task};
use skillport_core::events::{EventSink, MigrationProgress};
use skillport_core::runtime::{self, TaskHandle};
use skillport_core::secrets::{SecretStore, SystemSecretStore};
use skillport_core::services::startup::{
    rebuild_startup_attempt, retry_startup_attempt, run_startup_attempt, StartupCoordinator,
    StartupHost, StartupStatus,
};
use skillport_core::AppState;

use crate::bridge::spawn_core;
use crate::core_state::CoreState;

/// How long the legacy Central migration may run before the shell says so.
/// Most runs (nothing to move) finish well inside it and show nothing.
pub const MIGRATION_NOTICE_DELAY: Duration = Duration::from_millis(400);

pub type StartupFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Runs the start-up attempts. Futures run on the core runtime.
pub trait StartupSource: Send + Sync + 'static {
    /// The outcome of the attempt the app started before the window. `None`:
    /// the attempt did not finish (cancelled or panicked).
    fn initial(&self) -> StartupFuture<Option<StartupStatus>>;
    /// Repeat the normal path without touching the failed database.
    fn retry(&self) -> StartupFuture<StartupStatus>;
    /// Keep the corrupt database in a recovery directory and start clean.
    /// `None`: the current status offers no rebuild.
    fn rebuild(&self) -> StartupFuture<Option<StartupStatus>>;
}

/// The desktop [`StartupHost`]: installs the ready state into the shared
/// [`CoreState`] the models wait on.
pub struct DesktopStartupHost {
    core: CoreState,
    events: Arc<dyn EventSink>,
    secrets: Arc<dyn SecretStore>,
}

impl DesktopStartupHost {
    pub fn new(core: CoreState, events: Arc<dyn EventSink>, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            core,
            events,
            secrets,
        }
    }
}

impl StartupHost for DesktopStartupHost {
    fn install_state(&self, state: AppState) -> bool {
        self.core.install(state)
    }

    fn secrets(&self) -> Arc<dyn SecretStore> {
        self.secrets.clone()
    }

    fn events(&self) -> Arc<dyn EventSink> {
        self.events.clone()
    }
}

/// The production source: `services::startup` on one coordinator.
pub struct CoreStartup {
    coordinator: Arc<StartupCoordinator>,
    host: Arc<DesktopStartupHost>,
    initial: Mutex<Option<TaskHandle<StartupStatus>>>,
}

impl CoreStartup {
    /// Start the first attempt on the core runtime now. It holds the
    /// coordinator lease like 1.x `setup`, so a recovery action can never
    /// overlap it.
    pub fn begin(
        core: CoreState,
        db_path: std::path::PathBuf,
        events: Arc<dyn EventSink>,
    ) -> Arc<Self> {
        let coordinator = Arc::new(StartupCoordinator::new(db_path));
        let secrets: Arc<dyn SecretStore> = if crate::perf::fixture_enabled() {
            Arc::new(crate::perf::fixture::NoSecrets)
        } else {
            Arc::new(SystemSecretStore::default())
        };
        let host = Arc::new(DesktopStartupHost::new(core, events, secrets));
        let initial = runtime::spawn({
            let coordinator = coordinator.clone();
            let host = host.clone();
            async move {
                let _operation = coordinator.lock_operation().await;
                crate::perf::mark("startup-attempt-start");
                let status = run_startup_attempt(host.as_ref(), &coordinator, false).await;
                crate::perf::mark("startup-attempt-done");
                status
            }
        });
        Arc::new(Self {
            coordinator,
            host,
            initial: Mutex::new(Some(initial)),
        })
    }
}

impl StartupSource for CoreStartup {
    fn initial(&self) -> StartupFuture<Option<StartupStatus>> {
        let handle = self
            .initial
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let coordinator = self.coordinator.clone();
        Box::pin(async move {
            match handle {
                Some(handle) => handle.await.ok(),
                // Asked again (a second shell): whatever the coordinator holds.
                None => Some(coordinator.status()),
            }
        })
    }

    fn retry(&self) -> StartupFuture<StartupStatus> {
        let coordinator = self.coordinator.clone();
        let host = self.host.clone();
        Box::pin(async move { retry_startup_attempt(host.as_ref(), &coordinator).await })
    }

    fn rebuild(&self) -> StartupFuture<Option<StartupStatus>> {
        let coordinator = self.coordinator.clone();
        let host = self.host.clone();
        Box::pin(async move {
            rebuild_startup_attempt(host.as_ref(), &coordinator)
                .await
                .ok()
        })
    }
}

/// A recovery action in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    Retry,
    Rebuild,
}

/// What the shell shows for start-up (pure).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupState {
    status: StartupStatus,
    /// The initial attempt did not report a status (1.x
    /// `startup.issues.stateUnavailable`).
    unavailable: bool,
    action: Option<RecoveryAction>,
    action_failed: bool,
}

impl Default for StartupState {
    fn default() -> Self {
        Self {
            status: StartupStatus::Checking,
            unavailable: false,
            action: None,
            action_failed: false,
        }
    }
}

impl StartupState {
    pub fn status(&self) -> &StartupStatus {
        &self.status
    }

    pub fn is_ready(&self) -> bool {
        !self.unavailable && self.status == StartupStatus::Ready
    }

    /// The status could not be read at all.
    pub fn is_unavailable(&self) -> bool {
        self.unavailable
    }

    /// The recovery view replaces the shell body.
    pub fn needs_recovery(&self) -> bool {
        self.unavailable
            || matches!(
                self.status,
                StartupStatus::RecoveryRequired { .. } | StartupStatus::Fatal { .. }
            )
    }

    pub fn can_rebuild(&self) -> bool {
        !self.unavailable
            && matches!(
                self.status,
                StartupStatus::RecoveryRequired {
                    can_rebuild: true,
                    ..
                }
            )
    }

    pub fn action(&self) -> Option<RecoveryAction> {
        self.action
    }

    /// The last action did not finish (1.x `startup.actionError`).
    pub fn action_failed(&self) -> bool {
        self.action_failed
    }

    /// The initial attempt finished.
    pub fn settle(&mut self, status: Option<StartupStatus>) {
        match status {
            Some(status) => {
                self.status = status;
                self.unavailable = false;
            }
            None => self.unavailable = true,
        }
    }

    /// Start `action`. `false` (nothing changes) while another action runs,
    /// off the recovery surface, or for a rebuild the status does not offer.
    pub fn begin(&mut self, action: RecoveryAction) -> bool {
        let allowed = match action {
            RecoveryAction::Retry => self.needs_recovery(),
            RecoveryAction::Rebuild => self.can_rebuild(),
        };
        if !allowed || self.action.is_some() {
            return false;
        }
        self.action = Some(action);
        self.action_failed = false;
        true
    }

    /// The running action ended. `None`: it did not finish (the task failed
    /// or the rebuild was refused); the status stays as it was.
    pub fn finish(&mut self, status: Option<StartupStatus>) {
        self.action = None;
        match status {
            Some(status) => self.settle(Some(status)),
            None => self.action_failed = true,
        }
    }
}

/// The legacy Central migration, as far as the shell shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MigrationState {
    #[default]
    Idle,
    /// Started less than [`MIGRATION_NOTICE_DELAY`] ago: nothing shown yet.
    Running,
    /// Still running after the delay: the shell shows the notice.
    Visible,
}

/// A finished migration worth a toast (1.x: completed with something copied
/// or failed, or a failure).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupEvent {
    MigrationCompleted {
        copied: usize,
        skipped: usize,
        failed: usize,
    },
    MigrationFailed,
}

pub struct StartupModel {
    state: StartupState,
    migration: MigrationState,
    pending_migration: Option<StartupEvent>,
    migration_generation: u64,
    source: Arc<dyn StartupSource>,
    task: Option<Task<()>>,
    migration_task: Option<Task<()>>,
    /// Carries `needs_recovery` of the initial attempt (once).
    settled: async_channel::Sender<bool>,
    settled_rx: async_channel::Receiver<bool>,
}

impl EventEmitter<StartupEvent> for StartupModel {}

impl StartupModel {
    /// Create the model and wait for the initial attempt.
    pub fn create(source: Arc<dyn StartupSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx: &mut Context<Self>| {
            let initial = spawn_core(cx, source.initial());
            let task = cx.spawn(async move |this, cx| {
                let status = initial.await.ok().flatten();
                let _ = this.update(cx, |model: &mut Self, cx| {
                    model.state.settle(status);
                    let _ = model.settled.try_send(model.state.needs_recovery());
                    cx.notify();
                });
            });
            let (settled, settled_rx) = async_channel::bounded(1);
            Self {
                state: StartupState::default(),
                migration: MigrationState::Idle,
                pending_migration: None,
                migration_generation: 0,
                source,
                task: Some(task),
                migration_task: None,
                settled,
                settled_rx,
            }
        })
    }

    /// Resolves once the initial attempt settled on the recovery surface;
    /// never when it reached `ready`. The app opens the window at once then,
    /// instead of waiting for settings that cannot load.
    pub fn recovery_needed(&self) -> impl Future<Output = ()> + 'static {
        let settled = self.settled_rx.clone();
        async move {
            if settled.recv().await != Ok(true) {
                std::future::pending::<()>().await;
            }
        }
    }

    pub fn state(&self) -> &StartupState {
        &self.state
    }

    pub fn migration(&self) -> MigrationState {
        self.migration
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if !self.state.begin(RecoveryAction::Retry) {
            return;
        }
        let retry = spawn_core(cx, self.source.retry());
        self.run(async move { retry.await.ok() }, cx);
    }

    pub fn rebuild(&mut self, cx: &mut Context<Self>) {
        if !self.state.begin(RecoveryAction::Rebuild) {
            return;
        }
        let rebuild = spawn_core(cx, self.source.rebuild());
        self.run(async move { rebuild.await.ok().flatten() }, cx);
    }

    /// Exit from the recovery view (1.x `exit_startup`). There is no
    /// Operation Log to record it in while start-up is failing.
    pub fn exit(&mut self, cx: &mut Context<Self>) {
        if self.state.action().is_none() {
            cx.quit();
        }
    }

    fn run(
        &mut self,
        outcome: impl Future<Output = Option<StartupStatus>> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.task = Some(cx.spawn(async move |this, cx| {
            let status = outcome.await;
            let _ = this.update(cx, |model, cx| {
                model.state.finish(status);
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// A terminal event can precede window creation. Both the mount and
    /// the live subscriber drain this same slot, so only one toast is shown.
    pub fn take_migration_notice(&mut self) -> Option<StartupEvent> {
        self.pending_migration.take()
    }

    fn report_migration(&mut self, event: StartupEvent, cx: &mut Context<Self>) {
        self.pending_migration = Some(event.clone());
        cx.emit(event);
    }

    /// `CoreEvent::MigrationProgress` from the legacy Central migration.
    pub fn on_migration(&mut self, progress: &MigrationProgress, cx: &mut Context<Self>) {
        self.migration_generation += 1;
        match progress {
            MigrationProgress::Started => {
                self.migration = MigrationState::Running;
                let generation = self.migration_generation;
                self.migration_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(MIGRATION_NOTICE_DELAY).await;
                    let _ = this.update(cx, |model, cx| {
                        if model.migration_generation == generation
                            && model.migration == MigrationState::Running
                        {
                            model.migration = MigrationState::Visible;
                            cx.notify();
                        }
                    });
                }));
            }
            MigrationProgress::Completed {
                copied,
                skipped,
                failed,
            } => {
                self.migration = MigrationState::Idle;
                self.migration_task = None;
                if *copied > 0 || *failed > 0 {
                    self.report_migration(
                        StartupEvent::MigrationCompleted {
                            copied: *copied,
                            skipped: *skipped,
                            failed: *failed,
                        },
                        cx,
                    );
                }
            }
            MigrationProgress::Failed { .. } => {
                self.migration = MigrationState::Idle;
                self.migration_task = None;
                self.report_migration(StartupEvent::MigrationFailed, cx);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
