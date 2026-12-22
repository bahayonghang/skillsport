//! `TargetModel`: the active target (Local / SSH / WSL) and SSH reachability
//! (port of 1.x `stores/targetStore.ts` + `lib/sshLibraryGate.ts`, the parts
//! the title-bar switcher needs; target CRUD stays with W2-17 Settings).
//!
//! [`TargetState`] is pure; the entity runs it against a [`TargetSource`]
//! (production: `operations::targets` on the shared core state).

use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Task};
use skillport_core::events::EventSink;
use skillport_core::ipc_error::IpcError;
use skillport_core::operations;
use skillport_core::targets::{TargetKind, TargetSummary, TestSshTargetRequest};

use super::core_future::{state_error, task_error, CoreFuture};
use crate::bridge::spawn_core;
use crate::core_state::CoreState;

/// SSH reachability of the active target (1.x `SshReachability`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reachability {
    /// Local / WSL, or nothing to check.
    Idle,
    Checking(String),
    Reachable(String),
    Unreachable(String),
}

/// Why a switch failed.
#[derive(Debug, Clone, PartialEq)]
pub enum SwitchError {
    /// The SSH probe ran and the host did not answer.
    Unreachable {
        label: String,
    },
    Backend(IpcError),
}

/// The placeholder before the first list arrives (1.x `LOCAL_TARGET`).
pub fn local_target() -> TargetSummary {
    TargetSummary {
        id: "local".to_string(),
        kind: TargetKind::Local,
        label: "Local".to_string(),
        host: None,
        username: None,
        port: None,
        distribution: None,
        auth_method: None,
        key_path: None,
        remote_home: None,
        remote_os: None,
        cache_db_path: None,
        has_stored_password: None,
        credential_status: None,
        credential_error: None,
        symlink_enabled: None,
        is_active: true,
    }
}

fn same_ssh_endpoint(left: &TargetSummary, right: &TargetSummary) -> bool {
    left.kind == TargetKind::Ssh
        && right.kind == TargetKind::Ssh
        && left.id == right.id
        && left.host == right.host
        && left.port.unwrap_or(22) == right.port.unwrap_or(22)
        && left.username == right.username
}

/// What a switch request needs to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchPlan {
    /// Already active, unknown, or another switch is running.
    Nothing,
    /// Local / WSL: set it active.
    Activate(String),
    /// SSH: probe first, activate only when reachable.
    ProbeThenActivate { id: String, label: String },
}

#[derive(Debug, Clone)]
pub struct TargetState {
    targets: Vec<TargetSummary>,
    active: TargetSummary,
    resolved: bool,
    reachability: Reachability,
    probe_serial: u64,
    switching: Option<String>,
    error: Option<SwitchError>,
}

impl Default for TargetState {
    fn default() -> Self {
        Self {
            targets: vec![local_target()],
            active: local_target(),
            resolved: false,
            reachability: Reachability::Idle,
            probe_serial: 0,
            switching: None,
            error: None,
        }
    }
}

impl TargetState {
    pub fn targets(&self) -> &[TargetSummary] {
        &self.targets
    }

    pub fn active(&self) -> &TargetSummary {
        &self.active
    }

    /// False until the first list arrives: the placeholder Local target is not
    /// proof of a local library (1.x `targetsResolved`).
    pub fn is_resolved(&self) -> bool {
        self.resolved
    }

    /// True once the target list resolved and (for SSH) the active endpoint
    /// passed its reachability probe.
    pub fn is_live(&self) -> bool {
        self.resolved
            && (self.active.kind != TargetKind::Ssh
                || matches!(&self.reachability, Reachability::Reachable(id) if id == &self.active.id))
    }

    pub fn reachability(&self) -> &Reachability {
        &self.reachability
    }

    pub fn switching(&self) -> Option<&str> {
        self.switching.as_deref()
    }

    pub fn error(&self) -> Option<&SwitchError> {
        self.error.as_ref()
    }

    /// Apply a loaded list. Returns the SSH probe to start `(target, serial)`,
    /// if any. A still-reachable SSH endpoint is not probed again.
    pub fn apply_list(&mut self, targets: Vec<TargetSummary>) -> Option<(String, u64)> {
        let targets = if targets.is_empty() {
            vec![local_target()]
        } else {
            targets
        };
        let active = targets
            .iter()
            .find(|t| t.is_active)
            .unwrap_or(&targets[0])
            .clone();
        let keep = same_ssh_endpoint(&self.active, &active)
            && self.reachability == Reachability::Reachable(active.id.clone());
        let probe = active.kind == TargetKind::Ssh && !keep;
        if probe {
            self.probe_serial += 1;
            self.reachability = Reachability::Checking(active.id.clone());
        } else if active.kind != TargetKind::Ssh {
            self.reachability = Reachability::Idle;
        }
        self.targets = targets;
        self.active = active;
        self.resolved = true;
        probe.then(|| (self.active.id.clone(), self.probe_serial))
    }

    /// The list could not be read: keep the placeholder but stop waiting.
    pub fn fail_list(&mut self) {
        self.resolved = true;
    }

    /// Apply a background probe; stale probes (another probe or switch since)
    /// change nothing.
    pub fn finish_probe(&mut self, target: &str, serial: u64, reachable: bool) -> bool {
        if serial != self.probe_serial
            || self.active.kind != TargetKind::Ssh
            || self.active.id != target
        {
            return false;
        }
        self.reachability = if reachable {
            Reachability::Reachable(target.to_string())
        } else {
            Reachability::Unreachable(target.to_string())
        };
        true
    }

    pub fn begin_switch(&mut self, target: &str) -> SwitchPlan {
        if self.switching.is_some() || target == self.active.id {
            return SwitchPlan::Nothing;
        }
        let Some(candidate) = self.targets.iter().find(|t| t.id == target) else {
            return SwitchPlan::Nothing;
        };
        let plan = if candidate.kind == TargetKind::Ssh {
            SwitchPlan::ProbeThenActivate {
                id: target.to_string(),
                label: candidate.label.clone(),
            }
        } else {
            SwitchPlan::Activate(target.to_string())
        };
        self.switching = Some(target.to_string());
        self.error = None;
        plan
    }

    /// The target is now active (the list reload follows).
    pub fn finish_switch(&mut self, active: TargetSummary) {
        self.reachability = if active.kind == TargetKind::Ssh {
            Reachability::Reachable(active.id.clone())
        } else {
            Reachability::Idle
        };
        self.probe_serial += 1;
        for target in &mut self.targets {
            target.is_active = target.id == active.id;
        }
        self.active = active;
        self.switching = None;
    }

    pub fn fail_switch(&mut self, error: SwitchError) {
        self.switching = None;
        self.error = Some(error);
    }

    pub fn clear_error(&mut self) {
        self.error = None;
    }
}

/// Where targets come from. Futures run on the core runtime.
pub trait TargetSource: Send + Sync + 'static {
    fn list(&self) -> CoreFuture<Vec<TargetSummary>>;
    fn activate(&self, target: String) -> CoreFuture<TargetSummary>;
    /// `Ok(true)` when the SSH host answered.
    fn probe_ssh(&self, target: String) -> CoreFuture<bool>;
}

/// `operations::targets` on the shared core state.
pub struct CoreTargetSource {
    core: CoreState,
    events: Arc<dyn EventSink>,
}

impl CoreTargetSource {
    pub fn new(core: CoreState, events: Arc<dyn EventSink>) -> Self {
        Self { core, events }
    }
}

impl TargetSource for CoreTargetSource {
    fn list(&self) -> CoreFuture<Vec<TargetSummary>> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            operations::targets::list_targets(&state).await
        })
    }

    fn activate(&self, target: String) -> CoreFuture<TargetSummary> {
        let core = self.core.clone();
        let events = self.events.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            operations::targets::set_active_target(&state, events, target).await
        })
    }

    fn probe_ssh(&self, target: String) -> CoreFuture<bool> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            // 1.x `sshProbeRequest`: the stored target, by id only.
            let request = TestSshTargetRequest {
                id: Some(target),
                label: None,
                host: None,
                username: None,
                port: None,
                auth_method: None,
                key_path: None,
                password: None,
                passphrase: None,
            };
            Ok(operations::targets::test_ssh_target(&state, request)
                .await?
                .ok)
        })
    }
}

/// Emitted after a switch succeeded; the shell reloads target-scoped data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSwitched(pub String);

pub struct TargetModel {
    state: TargetState,
    source: Arc<dyn TargetSource>,
    list_task: Option<Task<()>>,
    probe_task: Option<Task<()>>,
    switch_task: Option<Task<()>>,
}

impl EventEmitter<TargetSwitched> for TargetModel {}

impl TargetModel {
    /// Create the entity and load the list.
    pub fn create(source: Arc<dyn TargetSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut model = Self {
                state: TargetState::default(),
                source,
                list_task: None,
                probe_task: None,
                switch_task: None,
            };
            model.reload(cx);
            model
        })
    }

    pub fn state(&self) -> &TargetState {
        &self.state
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let list = spawn_core(cx, self.source.list());
        self.list_task = Some(cx.spawn(async move |this, cx| {
            let result = list.await;
            let _ = this.update(cx, |model, cx| {
                match result {
                    Ok(Ok(targets)) => {
                        // Deleting the active target in Settings falls back to
                        // Local in the core. Refresh dependent pages just as an
                        // explicit switch would, without emitting on first load.
                        let previous = model
                            .state
                            .is_resolved()
                            .then(|| model.state.active().id.clone());
                        if let Some((target, serial)) = model.state.apply_list(targets) {
                            model.probe(target, serial, cx);
                        }
                        let active = &model.state.active().id;
                        if previous.as_ref().is_some_and(|id| id != active) {
                            cx.emit(TargetSwitched(active.clone()));
                        }
                    }
                    _ => {
                        tracing::warn!(code = "targets_list_failed", "Could not list targets");
                        model.state.fail_list();
                    }
                }
                cx.notify();
            });
        }));
    }

    /// Check the active SSH target again (the "retry" of an unreachable flag).
    pub fn retry_probe(&mut self, cx: &mut Context<Self>) {
        if self.state.active.kind != TargetKind::Ssh || self.state.switching.is_some() {
            return;
        }
        self.state.probe_serial += 1;
        let target = self.state.active.id.clone();
        self.state.reachability = Reachability::Checking(target.clone());
        let serial = self.state.probe_serial;
        self.probe(target, serial, cx);
        cx.notify();
    }

    fn probe(&mut self, target: String, serial: u64, cx: &mut Context<Self>) {
        let probe = spawn_core(cx, self.source.probe_ssh(target.clone()));
        self.probe_task = Some(cx.spawn(async move |this, cx| {
            let reachable = matches!(probe.await, Ok(Ok(true)));
            let _ = this.update(cx, |model, cx| {
                if model.state.finish_probe(&target, serial, reachable) {
                    cx.notify();
                }
            });
        }));
    }

    pub fn switch(&mut self, target: &str, cx: &mut Context<Self>) {
        let plan = self.state.begin_switch(target);
        let (target, ssh_label) = match plan {
            SwitchPlan::Nothing => return,
            SwitchPlan::Activate(target) => (target, None),
            SwitchPlan::ProbeThenActivate { id, label } => (id, Some(label)),
        };
        cx.notify();
        let source = self.source.clone();
        self.switch_task = Some(cx.spawn(async move |this, cx| {
            let work = cx.update(|cx| {
                spawn_core(cx, async move {
                    if let Some(label) = ssh_label {
                        if !source
                            .probe_ssh(target.clone())
                            .await
                            .map_err(SwitchError::Backend)?
                        {
                            return Err(SwitchError::Unreachable { label });
                        }
                    }
                    source.activate(target).await.map_err(SwitchError::Backend)
                })
            });
            let result = work
                .await
                .unwrap_or_else(|_| Err(SwitchError::Backend(task_error())));
            let _ = this.update(cx, |model, cx| {
                match result {
                    Ok(active) => {
                        let id = active.id.clone();
                        model.state.finish_switch(active);
                        cx.emit(TargetSwitched(id));
                        model.reload(cx);
                    }
                    Err(error) => model.state.fail_switch(error),
                }
                cx.notify();
            });
        }));
    }

    pub fn clear_error(&mut self, cx: &mut Context<Self>) {
        self.state.clear_error();
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
