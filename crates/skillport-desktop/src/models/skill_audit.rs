//! Local-only Skill Audit domain entity (SkillPort 2.11, SA-04 & SA-05).
//!
//! Keeps audit scan state, Local target boundary enforcement, generation-based
//! stale-reply cancellation, `mount_key` staging with auto `reconcile`,
//! `simulate_batch_plan` net-delta projection, lock-protected execution &
//! single-item retry, and Skill Archive management inside a GPUI `Entity`
//! decoupled from core via [`SkillAuditSource`].

mod archives;
mod source;
mod staging;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, Context, Entity, Task};
use skillport_core::{
    services::skill_audit::{
        AuditBatchPlan, AuditBatchResult, AuditBatchSelection, AuditExecutionItemResult,
        AuditExecutionStatus, AuditOptimizationAction, AuditOptions, SkillAuditReport,
        SkillOwnership, DEFAULT_UNUSED_THRESHOLD_DAYS,
    },
    targets::TargetKind,
};

pub use archives::{ArchiveNotice, ArchivesState};
pub use source::{LiveSkillAuditSource, SkillAuditSource};
pub use staging::{can_deduplicate_to_symlink, is_item_writable, is_mount_writable, StagingQueue};

use crate::{
    bridge::spawn_core,
    i18n::format_backend_error,
    models::{core_future::task_error, target::TargetModel},
};

/// Whether `target` is currently settled on the Local target.
pub fn is_target_local(target: &Entity<TargetModel>, cx: &App) -> bool {
    let state = target.read(cx).state();
    state.is_resolved()
        && state.switching().is_none()
        && state.active().kind == TargetKind::Local
        && state.active().id == "local"
}

/// Current load lifecycle of the Local Skill Audit snapshot.
#[derive(Debug, Clone)]
pub enum LoadState {
    Idle,
    Loading,
    Ready(Arc<SkillAuditReport>),
    Error(String),
}

/// Domain entity owning Local Skill Audit state, staging queue, execution, and archives.
pub struct SkillAuditModel {
    source: Arc<dyn SkillAuditSource>,
    is_local: bool,
    generation: u64,
    in_flight: Option<Task<()>>,
    refreshing: bool,
    unused_days: u32,
    include_projects: bool,
    state: LoadState,
    // Staging & async simulation via `operations::skill_audit::skill_audit_simulate` (TKR-03, TKR-15, TKR-17)
    staged: StagingQueue,
    staged_plan: Option<AuditBatchPlan>,
    sim_generation: u64,
    sim_task: Option<Task<()>>,
    simulating: bool,
    // Execution & single-item retry
    exec_generation: u64,
    exec_task: Option<Task<()>>,
    executing: bool,
    retrying_mount: Option<String>,
    last_execution: Option<Result<AuditBatchResult, String>>,
    // Archive history
    archive_generation: u64,
    archive_task: Option<Task<()>>,
    archive_mutation_task: Option<Task<()>>,
    archives: ArchivesState,
    archive_busy_id: Option<String>,
    archive_error: Option<String>,
    archive_notice: Option<ArchiveNotice>,
}

impl SkillAuditModel {
    pub fn new(source: Arc<dyn SkillAuditSource>) -> Self {
        Self {
            source,
            is_local: false,
            generation: 0,
            in_flight: None,
            refreshing: false,
            unused_days: DEFAULT_UNUSED_THRESHOLD_DAYS,
            include_projects: false,
            state: LoadState::Idle,
            staged: StagingQueue::default(),
            staged_plan: None,
            sim_generation: 0,
            sim_task: None,
            simulating: false,
            exec_generation: 0,
            exec_task: None,
            executing: false,
            retrying_mount: None,
            last_execution: None,
            archive_generation: 0,
            archive_task: None,
            archive_mutation_task: None,
            archives: ArchivesState::Idle,
            archive_busy_id: None,
            archive_error: None,
            archive_notice: None,
        }
    }

    pub fn is_local(&self) -> bool {
        self.is_local
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_refreshing(&self) -> bool {
        self.refreshing
    }

    pub fn unused_days(&self) -> u32 {
        self.unused_days
    }

    pub fn include_projects(&self) -> bool {
        self.include_projects
    }

    pub fn state(&self) -> &LoadState {
        &self.state
    }

    pub fn report(&self) -> Option<&Arc<SkillAuditReport>> {
        match &self.state {
            LoadState::Ready(report) => Some(report),
            _ => None,
        }
    }

    pub fn last_options(&self) -> AuditOptions {
        AuditOptions {
            unused_threshold_days: self.unused_days,
            include_projects: self.include_projects,
            ..AuditOptions::default()
        }
    }

    // ---- Staging getters ----

    pub fn staged_count(&self) -> usize {
        self.staged.len()
    }

    pub fn is_mount_staged(&self, mount_key: &str) -> bool {
        self.staged.contains_mount(mount_key)
    }

    pub fn staged_mount_keys(&self) -> Vec<String> {
        self.staged.mount_keys()
    }

    pub fn staged_requested_action(&self, mount_key: &str) -> Option<AuditOptimizationAction> {
        self.staged.requested_action(mount_key)
    }

    pub fn staged_plan(&self) -> Option<&AuditBatchPlan> {
        self.staged_plan.as_ref()
    }

    pub fn is_simulating(&self) -> bool {
        self.simulating
    }

    pub fn exec_generation(&self) -> u64 {
        self.exec_generation
    }

    pub fn outside_filter_count(&self, visible_rows: &[usize]) -> usize {
        match self.report() {
            Some(report) => self.staged.outside_filter_count(report, visible_rows),
            None => 0,
        }
    }

    // ---- Execution getters ----

    pub fn is_executing(&self) -> bool {
        self.executing || self.retrying_mount.is_some()
    }

    pub fn retrying_mount(&self) -> Option<&str> {
        self.retrying_mount.as_deref()
    }

    pub fn last_execution(&self) -> Option<&Result<AuditBatchResult, String>> {
        self.last_execution.as_ref()
    }

    // ---- Local guard & scan ----

    pub fn set_local(&mut self, local: bool, cx: &mut Context<Self>) {
        if self.is_local == local {
            return;
        }
        self.is_local = local;
        if !local {
            self.generation = self.generation.wrapping_add(1);
            self.sim_generation = self.sim_generation.wrapping_add(1);
            self.exec_generation = self.exec_generation.wrapping_add(1);
            self.archive_generation = self.archive_generation.wrapping_add(1);
            self.in_flight = None;
            self.sim_task = None;
            self.exec_task = None;
            self.archive_task = None;
            self.archive_mutation_task = None;
            self.refreshing = false;
            self.simulating = false;
            self.executing = false;
            self.retrying_mount = None;
            self.last_execution = None;
            self.state = LoadState::Idle;
            self.staged.clear();
            self.staged_plan = None;
            self.archives = ArchivesState::Idle;
            self.archive_busy_id = None;
            self.archive_error = None;
            self.archive_notice = None;
        }
        cx.notify();
    }

    pub fn scan(&mut self, cx: &mut Context<Self>) {
        if !self.is_local {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let gen = self.generation;
        self.refreshing = true;
        if !matches!(self.state, LoadState::Ready(_)) {
            self.state = LoadState::Loading;
        }
        let options = self.last_options();
        let future = spawn_core(cx, self.source.scan(options));
        self.in_flight = Some(cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.generation != gen || !m.is_local {
                    return;
                }
                m.in_flight = None;
                m.refreshing = false;
                match reply {
                    Ok(report) => {
                        m.staged.reconcile(&report);
                        m.state = LoadState::Ready(Arc::new(report));
                        m.recompute_staged_plan(cx);
                    }
                    Err(err) => {
                        m.state = LoadState::Error(format_backend_error(&err).to_string());
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.is_local && matches!(self.state, LoadState::Idle) && !self.refreshing {
            self.scan(cx);
        }
    }

    pub fn set_unused_days(&mut self, days: u32, cx: &mut Context<Self>) {
        if !matches!(days, 30 | 60 | 90) || self.unused_days == days {
            return;
        }
        self.unused_days = days;
        if self.is_local {
            self.scan(cx);
        } else {
            cx.notify();
        }
    }

    pub fn set_include_projects(&mut self, include: bool, cx: &mut Context<Self>) {
        if self.include_projects == include {
            return;
        }
        self.include_projects = include;
        if self.is_local {
            self.scan(cx);
        } else {
            cx.notify();
        }
    }

    // ---- Staging mutations ----

    fn cancel_simulation(&mut self) {
        self.sim_generation = self.sim_generation.wrapping_add(1);
        self.sim_task = None;
        self.simulating = false;
    }

    fn recompute_staged_plan(&mut self, cx: &mut Context<Self>) {
        self.cancel_simulation();
        let Some(report) = self.report().cloned() else {
            self.staged_plan = None;
            return;
        };
        if !self.is_local || self.staged.is_empty() {
            self.staged_plan = None;
            return;
        }
        let gen = self.sim_generation;
        let selections = self.staged.selections();
        self.simulating = true;
        let future = spawn_core(cx, self.source.simulate((*report).clone(), selections));
        self.sim_task = Some(cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.sim_generation != gen || !m.is_local {
                    return;
                }
                m.sim_task = None;
                m.simulating = false;
                match reply {
                    Ok(plan) => m.staged_plan = Some(plan),
                    Err(_) => m.staged_plan = None,
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Persist an exported Skill Audit report off the UI thread through the
    /// registered `operations::skill_audit::skill_audit_write_export` seam.
    pub fn write_export(
        &self,
        path: PathBuf,
        content: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let future = spawn_core(cx, self.source.write_export(path, content));
        cx.spawn(async move |_, _| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            reply.map_err(|err| format_backend_error(&err).to_string())
        })
    }

    pub fn toggle_stage_mount(
        &mut self,
        mount_key: &str,
        display_key: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(report) = self.report().cloned() else {
            return false;
        };
        let changed = self.staged.toggle(&report, mount_key, display_key);
        if changed {
            self.recompute_staged_plan(cx);
            cx.notify();
        }
        changed
    }

    pub fn set_mount_action(
        &mut self,
        mount_key: &str,
        action: Option<AuditOptimizationAction>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(report) = self.report().cloned() else {
            return false;
        };
        let changed = self.staged.set_action(&report, mount_key, action);
        if changed {
            self.recompute_staged_plan(cx);
            cx.notify();
        }
        changed
    }

    pub fn stage_range_visible(
        &mut self,
        visible_rows: &[usize],
        fallback_start: Option<usize>,
        target_row: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(report) = self.report().cloned() else {
            return false;
        };
        let changed =
            self.staged
                .stage_range_visible(&report, visible_rows, fallback_start, target_row);
        if changed {
            self.recompute_staged_plan(cx);
            cx.notify();
        }
        changed
    }

    pub fn select_all_visible_writable(
        &mut self,
        visible_rows: &[usize],
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(report) = self.report().cloned() else {
            return false;
        };
        let changed = self.staged.select_all_visible(&report, visible_rows);
        if changed {
            self.recompute_staged_plan(cx);
            cx.notify();
        }
        changed
    }

    pub fn unstage_visible(&mut self, visible_rows: &[usize], cx: &mut Context<Self>) -> bool {
        let Some(report) = self.report().cloned() else {
            return false;
        };
        let changed = self.staged.unstage_visible(&report, visible_rows);
        if changed {
            self.recompute_staged_plan(cx);
            cx.notify();
        }
        changed
    }

    pub fn clear_staged(&mut self, cx: &mut Context<Self>) {
        self.cancel_simulation();
        if self.staged.clear() || self.staged_plan.is_some() {
            self.staged_plan = None;
            cx.notify();
        }
    }

    // ---- Execution & per-item retry ----

    pub fn clear_last_execution(&mut self, cx: &mut Context<Self>) {
        if self.last_execution.take().is_some() {
            cx.notify();
        }
    }

    pub fn execute_plan(&mut self, plan: AuditBatchPlan, cx: &mut Context<Self>) {
        if !self.is_local || self.is_executing() || plan.items.is_empty() {
            return;
        }
        self.exec_generation = self.exec_generation.wrapping_add(1);
        let gen = self.exec_generation;
        self.executing = true;
        self.last_execution = None;
        let future = spawn_core(cx, self.source.execute(plan));
        self.exec_task = Some(cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.exec_generation != gen || !m.is_local {
                    return;
                }
                m.exec_task = None;
                m.executing = false;
                match reply {
                    Ok(result) => {
                        let succeeded: Vec<String> = result
                            .items
                            .iter()
                            .filter(|i| i.status == AuditExecutionStatus::Succeeded)
                            .map(|i| i.mount_key.clone())
                            .collect();
                        m.staged.remove_mounts(succeeded.iter().map(String::as_str));
                        m.recompute_staged_plan(cx);
                        m.last_execution = Some(Ok(result));
                        m.scan(cx);
                    }
                    Err(err) => {
                        m.last_execution = Some(Err(format_backend_error(&err).to_string()));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Re-simulate and execute a single failed or drifted mount cleanly against the
    /// latest audit report, merging the outcome back into `last_execution`.
    pub fn retry_execution_item(
        &mut self,
        mount_key: String,
        prior_action: AuditOptimizationAction,
        cx: &mut Context<Self>,
    ) {
        if !self.is_local || self.is_executing() {
            return;
        }
        let Some(report) = self.report().cloned() else {
            return;
        };
        self.exec_generation = self.exec_generation.wrapping_add(1);
        let gen = self.exec_generation;
        self.retrying_mount = Some(mount_key.clone());

        let requested = (prior_action == AuditOptimizationAction::DeduplicateToSymlink)
            .then_some(AuditOptimizationAction::DeduplicateToSymlink);
        let selection = AuditBatchSelection {
            mount_key: mount_key.clone(),
            requested_action: requested,
        };
        let source = self.source.clone();
        let mk_for_task = mount_key.clone();
        let future = spawn_core(cx, async move {
            let plan = source.simulate((*report).clone(), vec![selection]).await?;
            if plan.items.is_empty() {
                let blocked_item = plan.blocked.into_iter().next();
                let item = match blocked_item {
                    Some(b) => AuditExecutionItemResult {
                        mount_key: b.mount_key,
                        path: b.path,
                        slug: b.slug,
                        affected_agents: b.affected_agents,
                        action: prior_action,
                        status: AuditExecutionStatus::Blocked,
                        archive_id: None,
                        reason_code: Some(b.reason_code),
                        message: b.message,
                    },
                    None => AuditExecutionItemResult {
                        mount_key: mk_for_task,
                        path: String::new(),
                        slug: String::new(),
                        affected_agents: Vec::new(),
                        action: prior_action,
                        status: AuditExecutionStatus::Blocked,
                        archive_id: None,
                        reason_code: Some("mount_not_found".into()),
                        message: format!(
                            "Mount is no longer eligible ({:?})",
                            SkillOwnership::Unknown
                        ),
                    },
                };
                return Ok(AuditBatchResult {
                    items: vec![item],
                    succeeded_count: 0,
                    skipped_drift_count: 0,
                    blocked_count: 1,
                    failed_count: 0,
                });
            }
            source.execute(plan).await
        });

        self.exec_task = Some(cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.exec_generation != gen || !m.is_local {
                    return;
                }
                m.exec_task = None;
                m.retrying_mount = None;
                match reply {
                    Ok(single_res) => {
                        if let Some(updated) = single_res.items.into_iter().next() {
                            if updated.status == AuditExecutionStatus::Succeeded {
                                m.staged.remove_mounts([updated.mount_key.as_str()]);
                                m.recompute_staged_plan(cx);
                            }
                            m.merge_retry_item(updated);
                        }
                        m.scan(cx);
                    }
                    Err(err) => {
                        let msg = format_backend_error(&err).to_string();
                        m.merge_retry_error(&mount_key, msg);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn merge_retry_item(&mut self, updated: AuditExecutionItemResult) {
        if let Some(Ok(batch)) = self.last_execution.as_mut() {
            if let Some(slot) = batch
                .items
                .iter_mut()
                .find(|i| i.mount_key == updated.mount_key)
            {
                *slot = updated;
            } else {
                batch.items.push(updated);
            }
            recount_batch_result(batch);
        }
    }

    fn merge_retry_error(&mut self, mount_key: &str, message: String) {
        if let Some(Ok(batch)) = self.last_execution.as_mut() {
            if let Some(slot) = batch.items.iter_mut().find(|i| i.mount_key == mount_key) {
                slot.status = AuditExecutionStatus::Failed;
                slot.message = message;
            }
            recount_batch_result(batch);
        }
    }
}

fn recount_batch_result(batch: &mut AuditBatchResult) {
    batch.succeeded_count = batch
        .items
        .iter()
        .filter(|i| i.status == AuditExecutionStatus::Succeeded)
        .count();
    batch.skipped_drift_count = batch
        .items
        .iter()
        .filter(|i| i.status == AuditExecutionStatus::SkippedDrift)
        .count();
    batch.blocked_count = batch
        .items
        .iter()
        .filter(|i| i.status == AuditExecutionStatus::Blocked)
        .count();
    batch.failed_count = batch
        .items
        .iter()
        .filter(|i| i.status == AuditExecutionStatus::Failed)
        .count();
}
