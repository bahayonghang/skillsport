//! Local-only Skill Audit domain entity (SkillPort 2.11, SA-04).
//!
//! Keeps audit scan state, Local target boundary enforcement, generation-based
//! stale-reply cancellation, and scan options (`unused_days`, `include_projects`)
//! inside a GPUI `Entity` decoupled from core via [`SkillAuditSource`].

#[cfg(test)]
mod tests;

use std::sync::Arc;

use gpui::{App, Context, Entity, Task};
use skillport_core::{
    ipc_error::IpcError,
    services::skill_audit::{
        run_local_skill_audit, AuditEnvironmentConfig, AuditOptions, SkillAuditError,
        SkillAuditReport, DEFAULT_UNUSED_THRESHOLD_DAYS,
    },
    targets::TargetKind,
    AppState,
};

use crate::{
    bridge::spawn_core,
    core_state::CoreState,
    i18n::format_backend_error,
    models::{
        central::library::check_target,
        core_future::{state_error, task_error, CoreFuture},
        target::TargetModel,
    },
};

/// Async backend seam for Skill Audit scans (views never call core services directly).
///
/// Wave 2 integration swaps [`LiveSkillAuditSource::scan`] to
/// `operations::skill_audit::skill_audit_scan` without touching views or models.
pub trait SkillAuditSource: Send + Sync + 'static {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport>;
}

/// Production source backed by `skillport-core`'s Local Skill Audit engine.
pub struct LiveSkillAuditSource(pub CoreState);

impl SkillAuditSource for LiveSkillAuditSource {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            let pool = state.active_db().await.map_err(state_error)?;
            let report =
                run_local_skill_audit(Some(&pool), AuditEnvironmentConfig::from_process(), options)
                    .await
                    .map_err(map_audit_error)?;
            check_target(&state, "local").await?;
            Ok(report)
        }))
    }
}

fn map_audit_error(err: SkillAuditError) -> IpcError {
    match err {
        SkillAuditError::LocalOnly => IpcError::new(
            "target.local_only",
            "Skill Audit is only available on the Local target.",
            false,
        ),
        SkillAuditError::InvalidUnusedDays(_) => IpcError::new(
            "input.invalid",
            "Invalid unused threshold days (expected 30, 60, or 90).",
            false,
        ),
        other => {
            tracing::warn!(
                code = "skill_audit_scan_failed",
                error = %other,
                "Local skill audit failed"
            );
            IpcError::new(
                "internal.unexpected",
                "The operation failed. See runtime logs for details.",
                true,
            )
        }
    }
}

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

/// Domain entity owning Local Skill Audit state and async scan coordination.
pub struct SkillAuditModel {
    source: Arc<dyn SkillAuditSource>,
    is_local: bool,
    generation: u64,
    in_flight: Option<Task<()>>,
    refreshing: bool,
    unused_days: u32,
    include_projects: bool,
    state: LoadState,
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

    /// Snapshot of options sent to the backend for the current/next scan.
    pub fn last_options(&self) -> AuditOptions {
        AuditOptions {
            unused_threshold_days: self.unused_days,
            include_projects: self.include_projects,
            ..AuditOptions::default()
        }
    }

    /// Update the Local-only guard from `TargetModel`.
    ///
    /// Moving off Local (or into an active target switch) bumps `generation`,
    /// drops any in-flight scan task, and clears cached Local state so stale
    /// replies can never write back.
    pub fn set_local(&mut self, local: bool, cx: &mut Context<Self>) {
        if self.is_local == local {
            return;
        }
        self.is_local = local;
        if !local {
            self.generation = self.generation.wrapping_add(1);
            self.in_flight = None;
            self.refreshing = false;
            self.state = LoadState::Idle;
        }
        cx.notify();
    }

    /// Start a Local audit scan. Ignored when not on Local.
    ///
    /// Any prior in-flight scan is superseded via generation counter + task drop.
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
                m.state = match reply {
                    Ok(report) => LoadState::Ready(Arc::new(report)),
                    Err(err) => LoadState::Error(format_backend_error(&err).to_string()),
                };
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Ensure an initial Local scan runs when entering the page on Local.
    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.is_local && matches!(self.state, LoadState::Idle) && !self.refreshing {
            self.scan(cx);
        }
    }

    /// Change stale window (`30 | 60 | 90`) and re-scan if currently on Local.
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

    /// Toggle read-only registered project skills inclusion and re-scan on Local.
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
}
