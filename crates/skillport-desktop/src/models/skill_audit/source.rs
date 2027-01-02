//! Async backend seam (`SkillAuditSource`) and live implementation backed by
//! `skillport-core`'s registered `operations::skill_audit::*`.

use std::path::PathBuf;

use skillport_core::{
    operations::skill_audit::{
        skill_audit_execute, skill_audit_list_archives, skill_audit_restore_archive,
        skill_audit_scan, skill_audit_simulate, skill_audit_trash_archive,
        skill_audit_write_export,
    },
    services::skill_audit::{
        AuditBatchPlan, AuditBatchResult, AuditBatchSelection, AuditOptions, SkillArchiveRecord,
        SkillArchiveRestoreResult, SkillAuditReport,
    },
    AppState,
};

use crate::{
    core_state::CoreState,
    models::{
        central::library::check_target,
        core_future::{state_error, CoreFuture},
    },
};

/// Async backend seam for Skill Audit operations (views never call core services directly).
pub trait SkillAuditSource: Send + Sync + 'static {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport>;

    fn simulate(
        &self,
        report: SkillAuditReport,
        selections: Vec<AuditBatchSelection>,
    ) -> CoreFuture<AuditBatchPlan>;

    fn execute(&self, plan: AuditBatchPlan) -> CoreFuture<AuditBatchResult>;

    fn list_archives(&self) -> CoreFuture<Vec<SkillArchiveRecord>>;

    fn restore_archive(&self, archive_id: String) -> CoreFuture<SkillArchiveRestoreResult>;

    fn trash_archive(&self, archive_id: String) -> CoreFuture<()>;

    fn write_export(&self, path: PathBuf, content: String) -> CoreFuture<()>;
}

/// Production source backed by `skillport-core`'s registered `operations::skill_audit::*`.
pub struct LiveSkillAuditSource(pub CoreState);

impl SkillAuditSource for LiveSkillAuditSource {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            let report = skill_audit_scan(&state, options).await?;
            check_target(&state, "local").await?;
            Ok(report)
        }))
    }

    fn simulate(
        &self,
        report: SkillAuditReport,
        selections: Vec<AuditBatchSelection>,
    ) -> CoreFuture<AuditBatchPlan> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            let plan = skill_audit_simulate(&state, report, selections).await?;
            check_target(&state, "local").await?;
            Ok(plan)
        }))
    }

    fn execute(&self, plan: AuditBatchPlan) -> CoreFuture<AuditBatchResult> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            let result = skill_audit_execute(&state, plan).await?;
            check_target(&state, "local").await?;
            Ok(result)
        }))
    }

    fn list_archives(&self) -> CoreFuture<Vec<SkillArchiveRecord>> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            let records = skill_audit_list_archives(&state).await?;
            check_target(&state, "local").await?;
            Ok(records)
        }))
    }

    fn restore_archive(&self, archive_id: String) -> CoreFuture<SkillArchiveRestoreResult> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            let res = skill_audit_restore_archive(&state, archive_id).await?;
            check_target(&state, "local").await?;
            Ok(res)
        }))
    }

    fn trash_archive(&self, archive_id: String) -> CoreFuture<()> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            skill_audit_trash_archive(&state, archive_id).await?;
            check_target(&state, "local").await?;
            Ok(())
        }))
    }

    fn write_export(&self, path: PathBuf, content: String) -> CoreFuture<()> {
        let core = self.0.clone();
        let path_str = path.to_string_lossy().into_owned();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            skill_audit_write_export(&state, path_str, content).await?;
            check_target(&state, "local").await?;
            Ok(())
        }))
    }
}
