//! Central owns in-flight work independently of any open dialog. The target
//! guard and UI generation prevent switching a read or a write to another DB.
use super::{spawn_core, state_error, task_error, CentralModel, SummaryChanged};
use crate::views::central::updates::Review;
use gpui::{Context, EventEmitter};
use skillport_core::{
    events::EventSink, ipc_error::IpcResult, operations::skill_update_inventory as inventory,
    services::central_updates::inventory::*, AppState,
};
use std::{collections::HashMap, sync::Arc};

pub(crate) mod holders;
mod queued;
pub use queued::QueuedSync;

pub enum Command {
    Force(ForceSkillUpdateRequest),
    RetryWrites(RetryWrites),
    PreviewMirror,
    Mirror(Arc<MirrorPlan>),
    PreviewReset,
    Reset {
        skills: Vec<String>,
        agents: Vec<String>,
    },
    Repository(Vec<String>),
    Sync(Box<SkillUpdateDecisions>),
    Retry(Vec<String>, Option<SkillRefreshMode>),
    Clear,
    Refresh,
    Load,
    Reread,
    Confirm(Vec<String>),
    Apply(Box<SkillUpdateDecisions>),
}
pub struct Confirm {
    pub id: String,
    pub target: String,
}
impl EventEmitter<Confirm> for CentralModel {}
/// A scoped scan is already complete when the platform sends this event.
pub struct Scanned {
    pub target: String,
    pub agent: String,
    pub review: Arc<Review>,
}
impl EventEmitter<Scanned> for CentralModel {}

#[derive(Default, Clone)]
pub struct Report {
    pub kind: Option<UpdateCenterJobKind>,
    pub succeeded: usize,
    pub skipped: usize,
    pub unstarted: usize,
    pub cancelled: bool,
    pub failures: Vec<SkillUpdateApplyFailure>,
    pub batch_failures: Vec<SkillUpdateApplyFailure>,
}
impl Report {
    pub fn summary(&self) -> WriteSummary {
        WriteSummary {
            succeeded: self.succeeded,
            skipped: self.skipped,
            unstarted: self.unstarted,
            cancelled: self.cancelled,
            failed: self.failures.len(),
            batch_failed: !self.batch_failures.is_empty(),
        }
    }
    fn write(
        kind: UpdateCenterJobKind,
        s: WriteSummary,
        failures: Vec<SkillUpdateApplyFailure>,
        remainder: WriteRemainder,
    ) -> Self {
        Self {
            kind: Some(kind),
            succeeded: s.succeeded,
            skipped: s.skipped,
            unstarted: s.unstarted,
            cancelled: s.cancelled,
            failures,
            batch_failures: remainder.batch_failures,
        }
    }
}
impl From<SkillUpdateApplyResult> for Report {
    fn from(r: SkillUpdateApplyResult) -> Self {
        Self::write(
            r.kind.unwrap_or(UpdateCenterJobKind::Apply),
            r.summary(),
            r.failures,
            r.remainder,
        )
    }
}
impl From<ForceSkillUpdateResult> for Report {
    fn from(r: ForceSkillUpdateResult) -> Self {
        Self::write(
            UpdateCenterJobKind::ForceUpdate,
            r.summary(),
            r.failed.into_iter().map(|f| f.into_diagnostic()).collect(),
            r.remainder,
        )
    }
}
impl From<ForceRepositoryMirrorResult> for Report {
    fn from(r: ForceRepositoryMirrorResult) -> Self {
        Self::write(
            UpdateCenterJobKind::ForceMirror,
            r.summary(),
            r.failed_repositories
                .into_iter()
                .map(SkillUpdateApplyFailure::repository)
                .chain(r.failed_items.into_iter().map(|f| f.into_diagnostic()))
                .chain(
                    r.deleted
                        .failed
                        .into_iter()
                        .map(SkillUpdateApplyFailure::from_central_delete),
                )
                .collect(),
            r.remainder,
        )
    }
}
pub struct Outcome {
    pub mirror: Option<Arc<MirrorPlan>>,
    pub reset:
        Option<Arc<skillport_core::services::central_skills::BatchDeleteCentralSkillPreviewResult>>,
    pub before_sync: Vec<String>,
    pub report: Option<Report>,
    pub review: IpcResult<Arc<Review>>,
}
/// Which command a finished event belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Refresh,
    /// Carries the retried repository ids.
    Retry(Vec<String>),
    Load,
    Preview,
    Write,
}
pub struct Updated {
    pub request: u64,
    pub kind: Kind,
    pub result: IpcResult<Outcome>,
}
impl EventEmitter<Updated> for CentralModel {}

impl CentralModel {
    pub fn target_epoch(&self) -> u64 {
        self.target_epoch
    }
    pub fn update_request(&self) -> u64 {
        self.update_request
    }
    pub fn update_kind(&self) -> Option<&Kind> {
        self.update_kind.as_ref()
    }
    pub fn confirm_update(&self, request: Confirm, cx: &mut Context<Self>) {
        if !self.mutating {
            cx.emit(request)
        }
    }
    pub fn run_update(
        &mut self,
        target: &str,
        scope: SkillRefreshScope,
        command: Command,
        queued: Option<Arc<QueuedSync>>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.mutating || self.library.as_ref().is_none_or(|l| l.target != target) {
            return false;
        }
        let Some(core) = self.core.clone() else {
            return false;
        };
        // Installed update states carry no repository id. The confirmation takes it from
        // the loaded library, so its rows name the repository instead of an unknown one.
        let repositories: HashMap<String, String> = match (&command, &self.library) {
            (Command::Confirm(ids), Some(library)) => library
                .rows
                .iter()
                .filter(|row| ids.contains(&row.skill.id))
                .filter_map(|row| {
                    let repository = row.skill.repository.as_ref()?;
                    Some((row.skill.id.clone(), repository.id.clone()))
                })
                .collect(),
            _ => HashMap::new(),
        };
        let id = super::next_job_id("desktop-update");
        let epoch = self.target_epoch;
        let kind = command.kind();
        let refresh = matches!(kind, Kind::Refresh | Kind::Retry(_));
        let write = matches!(
            command,
            Command::Apply(_) | Command::Sync(_) | Command::Reset { .. }
        );
        let job_progress = matches!(
            command,
            Command::Apply(_)
                | Command::Repository(_)
                | Command::Force(_)
                | Command::Mirror(_)
                | Command::RetryWrites(_)
        );
        if job_progress {
            self.progress.begin_update(&id)
        }
        if refresh {
            self.progress.begin_inventory(&id)
        }
        self.mutating = true;
        self.update_request += 1;
        self.update_kind = Some(kind);
        let request = self.update_request;
        let target = target.to_string();
        let job = id.clone();
        let events = self.events.clone();
        let work = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            AppState::for_target(
                &target,
                WriteReference::for_target_epoch(
                    epoch,
                    command.execute(&state, events, scope, job, repositories, queued),
                ),
            )
            .await
        });
        cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |model, cx| {
                if model.target_epoch != epoch || model.update_request != request {
                    return;
                }
                let Some(kind) = model.update_kind.take() else {
                    return;
                };
                model.mutating = false;
                model.progress.finish_inventory(&id);
                if job_progress {
                    use super::progress::Status;
                    if let Some(report) = result.as_ref().ok().and_then(|r| r.report.as_ref()) {
                        model.progress.settle_write(&id, report.summary());
                    } else {
                        let status = if result.as_ref().is_ok_and(|o| o.review.is_ok()) {
                            Status::Completed
                        } else {
                            Status::Failed
                        };
                        model.progress.finish_update(&id, status);
                    }
                }
                if (refresh || write || job_progress) && result.is_ok() {
                    model.reload(cx);
                    cx.emit(SummaryChanged);
                }
                cx.emit(Updated {
                    request,
                    kind,
                    result,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
        true
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reply {
    Load,
    Confirm,
    Repository,
    Mirror,
    Reset,
    Check,
    Clear,
    Write,
}

impl Command {
    pub(crate) fn reply(&self) -> Reply {
        match self {
            Self::Load | Self::Reread => Reply::Load,
            Self::Confirm(_) => Reply::Confirm,
            Self::Repository(_) => Reply::Repository,
            Self::PreviewMirror => Reply::Mirror,
            Self::PreviewReset => Reply::Reset,
            Self::Refresh | Self::Retry(..) => Reply::Check,
            Self::Clear => Reply::Clear,
            Self::Apply(_)
            | Self::Sync(_)
            | Self::Force(_)
            | Self::RetryWrites(_)
            | Self::Mirror(_)
            | Self::Reset { .. } => Reply::Write,
        }
    }

    fn kind(&self) -> Kind {
        if let Self::Retry(ids, _) = self {
            return Kind::Retry(ids.clone());
        }
        match self.reply() {
            Reply::Load => Kind::Load,
            Reply::Confirm | Reply::Repository | Reply::Mirror | Reply::Reset => Kind::Preview,
            Reply::Check => Kind::Refresh,
            Reply::Clear | Reply::Write => Kind::Write,
        }
    }
    async fn execute(
        self,
        state: &AppState,
        events: Arc<dyn EventSink>,
        scope: SkillRefreshScope,
        id: String,
        mut repositories: HashMap<String, String>,
        queued: Option<Arc<QueuedSync>>,
    ) -> IpcResult<Outcome> {
        let mut report = None;
        let mut before_sync = Vec::new();
        let review = match self {
            Self::RetryWrites(selection) => {
                let kind = selection.kind();
                let result = inventory::retry_failed_writes(events, state, id, selection).await?;
                report = Some(Report {
                    kind: Some(kind),
                    ..result.into()
                });
                inventory::get_skill_update_inventory(state, Some(scope))
                    .await
                    .map(Review::new)
            }
            Self::Force(request) => {
                if request.skill_ids.is_empty() {
                    return Err(task_error());
                }
                let result =
                    inventory::force_update_central_skills(events, state, id, request).await?;
                report = Some(result.into());
                inventory::get_skill_update_inventory(state, Some(scope))
                    .await
                    .map(Review::new)
            }
            Self::PreviewMirror => {
                let request = crate::views::central::updates::mirror_request(&scope)
                    .ok_or_else(task_error)?;
                let plan = inventory::preview_repository_mirror(state, id, request).await?;
                return Ok(Outcome {
                    mirror: Some(plan),
                    reset: None,
                    before_sync,
                    report,
                    review: Ok(Arc::new(Review::empty())),
                });
            }
            Self::Mirror(plan) => {
                let result = inventory::confirm_repository_mirror(events, state, id, plan).await?;
                report = Some(result.into());
                inventory::get_skill_update_inventory(state, Some(scope))
                    .await
                    .map(Review::new)
            }
            Self::PreviewReset => {
                let result =
                    skillport_core::operations::skills::preview_reset_unknown_source_skills(state)
                        .await?;
                return Ok(Outcome {
                    before_sync,
                    report,
                    mirror: None,
                    reset: Some(Arc::new(result.preview)),
                    review: Ok(Arc::new(Review::empty())),
                });
            }
            Self::Reset { skills, agents } => {
                if skills.is_empty() {
                    return Err(task_error());
                }
                let result = skillport_core::operations::skills::reset_unknown_source_skills(
                    state, skills, agents,
                )
                .await?;
                report = Some(Report {
                    succeeded: result.succeeded.len(),
                    failures: result
                        .failed
                        .into_iter()
                        .map(SkillUpdateApplyFailure::from_central_delete)
                        .collect(),
                    ..Default::default()
                });
                inventory::get_skill_update_inventory(state, Some(scope))
                    .await
                    .map(Review::new)
            }
            // Only the dedicated 1.x repository preview exposes remembered
            // skips. The ordinary inventory never fabricates these entries.
            Self::Repository(ids) => {
                #[allow(deprecated)]
                let snapshot =
                    skillport_core::operations::central_updates::check_central_repository_sync(
                        events, state, id, ids, None,
                    )
                    .await?;
                let mut r = Review::from_sync(snapshot);
                before_sync = r.take_update_queue();
                Ok(r)
            }
            Self::Sync(d) => {
                let decisions =
                    skillport_core::services::central_updates::CentralRepositorySyncDecisions {
                        keep_skill_ids: d.keep_missing,
                        delete_requests: d.delete_missing,
                        additions: d.import_additions,
                        skip_additions: d.skip_additions,
                        unskip_additions: d.unskip_additions,
                    };
                #[allow(deprecated)]
                let result =
                    skillport_core::operations::central_updates::apply_central_repository_sync(
                        events, state, decisions,
                    )
                    .await?;
                report = Some(Report {
                    succeeded: result.kept_skill_ids.len()
                        + result.delete_result.succeeded.len()
                        + result.unskipped_additions.len()
                        + result
                            .import_results
                            .iter()
                            .map(|i| i.imported_skills.len())
                            .sum::<usize>(),
                    skipped: result.skipped_additions.len(),
                    failures: result
                        .failed_repositories
                        .into_iter()
                        .map(|r| SkillUpdateApplyFailure::new("repository", r.repository_id))
                        .chain(
                            result
                                .delete_result
                                .failed
                                .into_iter()
                                .map(SkillUpdateApplyFailure::from_central_delete),
                        )
                        .collect(),
                    ..Default::default()
                });
                inventory::get_skill_update_inventory(state, Some(scope))
                    .await
                    .map(Review::new)
            }
            Self::Retry(ids, mode) => {
                inventory::retry_failed_update_repositories(events, state, scope, ids, mode, id)
                    .await
                    .map(Review::new)
            }
            Self::Clear => {
                inventory::clear_skill_update_inventory(state, Some(scope.clone())).await?;
                inventory::get_skill_update_inventory(state, Some(scope))
                    .await
                    .map(Review::new)
            }
            Self::Refresh => inventory::refresh_skill_update_inventory(events, state, scope, id)
                .await
                .map(Review::new),
            Self::Load | Self::Reread => inventory::get_skill_update_inventory(state, Some(scope))
                .await
                .map(Review::new),
            Self::Confirm(ids) => {
                let states =
                    skillport_core::operations::central_updates::get_central_skill_update_states(
                        state,
                    )
                    .await?;
                let ids: std::collections::HashSet<_> = ids.into_iter().collect();
                let mut review = Review::empty();
                review.data.updatable = states
                    .into_iter()
                    .filter(|s| {
                        ids.contains(&s.skill_id)
                            && s.status == skillport_core::db::SkillUpdateStatus::UpdateAvailable
                    })
                    .map(|state| UpdatableSkill {
                        repository_id: repositories.remove(&state.skill_id),
                        state,
                        diagnostics: None,
                    })
                    .collect();
                Ok(review)
            }
            Self::Apply(decisions) => {
                let remote = state
                    .resolve_target_context()
                    .await
                    .map_err(skillport_core::ipc_error::IpcError::from)?
                    .target()
                    .is_remote_like();
                if !permits_apply(&scope, &decisions, remote) {
                    return Err(task_error());
                }
                report = Some(
                    inventory::apply_skill_update_decisions(events, state, id, *decisions)
                        .await?
                        .into(),
                );
                inventory::get_skill_update_inventory(state, Some(scope))
                    .await
                    .map(Review::new)
            }
        };
        // 回读和复核的错误必须保留在 Outcome 内，不能用 ? 丢掉写入报告。
        let review = match (review, queued) {
            (Ok(review), Some(queue)) => queue.reread(state, review).await,
            (result, None) => result,
            (Err(error), _) => Err(error),
        };
        let review = match review {
            Ok(mut r) => {
                let ids: std::collections::BTreeSet<_> = r
                    .data
                    .remote_missing
                    .iter()
                    .map(|m| m.state.skill_id.clone())
                    .chain(
                        r.data
                            .remote_added
                            .iter()
                            .chain(&r.skipped)
                            .filter_map(|a| a.conflict_existing_skill_id.clone()),
                    )
                    .collect();
                if !ids.is_empty() {
                    match skillport_core::operations::skills::preview_delete_central_skills(
                        state,
                        ids.into_iter().collect(),
                    )
                    .await
                    {
                        Ok(preview) => {
                            r.previews = preview
                                .previews
                                .into_iter()
                                .map(|p| (p.skill_id.clone(), p))
                                .collect()
                        }
                        Err(e) => r.preview_error = Some(e),
                    }
                }
                Ok(Arc::new(r))
            }
            Err(e) => Err(e),
        };
        Ok(Outcome {
            reset: None,
            mirror: None,
            before_sync,
            report,
            review,
        })
    }
}

// Duplicate removal still dispatches a Local transport in core. Check the
// actual bound target here even when the dialog has already filtered paths.
fn permits_apply(scope: &SkillRefreshScope, plan: &SkillUpdateDecisions, remote: bool) -> bool {
    if remote && !plan.remove_platform_duplicates.is_empty() {
        return false;
    }
    if scope.kind != SkillRefreshScopeKind::Platform {
        return true;
    }
    let Some(ids) = &scope.agent_ids else {
        return false;
    };
    !ids.is_empty()
        && ids.iter().all(|id| !id.trim().is_empty())
        && plan.allowed_agent_ids.as_ref() == Some(ids)
        && plan
            .remove_platform_duplicates
            .iter()
            .all(|g| ids.contains(&g.agent_id))
        && plan
            .remove_deleted_platform_copies
            .iter()
            .all(|g| ids.contains(&g.agent_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submit_rechecks_platform_scope_and_transport_before_uninstall() {
        let mut scope = crate::views::central::updates::Opener {
            agents: vec!["one".into()],
            ..Default::default()
        }
        .request(SkillRefreshScopeKind::Platform, SkillRefreshMode::Sync);
        let mut plan = SkillUpdateDecisions {
            allowed_agent_ids: scope.agent_ids.clone(),
            remove_platform_duplicates: vec![PlatformDuplicateRemoval {
                agent_id: "one".into(),
                skill_id: "test".into(),
                paths: vec!["shared".into()],
            }],
            ..Default::default()
        };
        assert!(permits_apply(&scope, &plan, false));
        assert!(!permits_apply(&scope, &plan, true));
        plan.remove_platform_duplicates[0].agent_id = "two".into();
        assert!(!permits_apply(&scope, &plan, false));
        plan.remove_platform_duplicates.clear();
        plan.remove_deleted_platform_copies
            .push(DeletedPlatformCopyRemoval {
                agent_id: "one".into(),
                skill_id: "test".into(),
                paths: vec!["shared".into()],
            });
        assert!(permits_apply(&scope, &plan, true));
        plan.allowed_agent_ids = None;
        assert!(!permits_apply(&scope, &plan, false));
        scope.agent_ids = Some(vec![]);
        plan.allowed_agent_ids = scope.agent_ids.clone();
        assert!(!permits_apply(&scope, &plan, false));
    }
}
