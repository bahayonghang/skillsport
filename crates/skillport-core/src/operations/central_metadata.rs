//! Tauri IPC shells for Central metadata and AI tagging commands.
//!
//! Repository/tag CRUD stays in this command module. AI tagging orchestration
//! lives in `crate::services::ai_tagging` and is re-exported here to keep IPC
//! payload type paths stable.

use crate::OperationRunner;
use std::sync::{atomic::Ordering, Arc};
use uuid::Uuid;

use crate::events::{CoreEvent, EventSink};

use crate::{
    db::{CentralTopTag, SkillAiTagReview, SkillRepository, SkillRepositoryWithStats, SkillTag},
    observability::{
        OperationContext, OperationSubjectKind, OperationTarget, ReviewedDiagnostic,
        ReviewedFailure, SafeDetailKey, SafeIdentifier, SafeOperationResult,
    },
    services::{ai_tagging, central_metadata},
    AppState,
};

pub use crate::services::ai_tagging::{
    AiTagProgressPayload, AiTagProgressStatus, SkillTagSuggestion, SkillTagSuggestionResult,
};

pub async fn get_skill_repositories(
    state: &AppState,
) -> crate::ipc_error::IpcResult<Vec<SkillRepositoryWithStats>> {
    crate::ipc_boundary!(
        "get_skill_repositories",
        async move {
            let pool = state.active_db().await?;
            central_metadata::list_repositories(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

#[allow(clippy::too_many_arguments)]
pub async fn create_or_update_skill_repository(
    state: &AppState,
    id: Option<String>,
    name: String,
    source_type: Option<String>,
    owner: Option<String>,
    repo: Option<String>,
    branch: Option<String>,
    url: Option<String>,
    is_unknown: Option<bool>,
) -> crate::ipc_error::IpcResult<SkillRepository> {
    state
        .run_on_active_target(
            "create_or_update_skill_repository",
            id.as_deref()
                .map(|id| (OperationSubjectKind::Repository, SafeIdentifier::new(id))),
            |repository: &SkillRepository| {
                SafeOperationResult::succeeded("Skill repository saved.").identifier(
                    SafeDetailKey::Identifier,
                    SafeIdentifier::new(&repository.id),
                )
            },
            |pool| async move {
                central_metadata::save_repository(
                    &pool,
                    &central_metadata::SkillRepositoryInput {
                        id,
                        name,
                        source_type,
                        owner,
                        repo,
                        branch,
                        url,
                        is_unknown,
                    },
                )
                .await
            },
        )
        .await
}

pub async fn assign_skills_to_repository(
    state: &AppState,
    repository_id: String,
    skill_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    let requested_count = skill_ids.len() as u64;
    state
        .run_on_active_target(
            "assign_skills_to_repository",
            Some((
                OperationSubjectKind::Repository,
                SafeIdentifier::new(&repository_id),
            )),
            move |_| {
                SafeOperationResult::succeeded("Repository assignments updated.")
                    .count(SafeDetailKey::RequestedCount, requested_count)
            },
            |pool| async move {
                central_metadata::assign_skills_to_repository(&pool, &repository_id, &skill_ids)
                    .await
            },
        )
        .await
}

pub async fn set_skill_repository_pinned(
    state: &AppState,
    repository_id: String,
    pinned: bool,
) -> crate::ipc_error::IpcResult<SkillRepository> {
    let mode = if pinned { "pinned" } else { "unpinned" };
    state
        .run_on_active_target(
            "set_skill_repository_pinned",
            Some((
                OperationSubjectKind::Repository,
                SafeIdentifier::new(&repository_id),
            )),
            move |_| {
                SafeOperationResult::succeeded("Repository pin updated.")
                    .stable(SafeDetailKey::Mode, mode)
            },
            |pool| async move {
                central_metadata::set_repository_pinned(&pool, &repository_id, pinned).await
            },
        )
        .await
}

pub async fn get_skill_tags(state: &AppState) -> crate::ipc_error::IpcResult<Vec<SkillTag>> {
    crate::ipc_boundary!(
        "get_skill_tags",
        async move {
            let pool = state.active_db().await?;
            central_metadata::list_tags(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

/// 仪表盘中央库热门标签 Top-N：`limit` 由 repo 层 clamp 到 1..=50。
pub async fn get_central_top_tags(
    state: &AppState,
    limit: u32,
) -> crate::ipc_error::IpcResult<Vec<CentralTopTag>> {
    crate::ipc_boundary!(
        "get_central_top_tags",
        async move {
            let pool = state.active_db().await?;
            central_metadata::list_top_tags(&pool, limit)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn create_skill_tag(
    state: &AppState,
    name: String,
    description: Option<String>,
    color: Option<String>,
) -> crate::ipc_error::IpcResult<SkillTag> {
    state
        .run_on_active_target(
            "create_skill_tag",
            None,
            |tag: &SkillTag| {
                SafeOperationResult::succeeded("Skill tag created.")
                    .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&tag.id))
            },
            |pool| async move {
                central_metadata::create_tag(&pool, &name, description.as_deref(), color.as_deref())
                    .await
            },
        )
        .await
}

pub async fn assign_skill_tags(
    state: &AppState,
    skill_ids: Vec<String>,
    tag_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    let affected_count = skill_ids.len().saturating_mul(tag_ids.len()) as u64;
    state
        .run_on_active_target(
            "assign_skill_tags",
            None,
            move |_| {
                SafeOperationResult::succeeded("Skill tags assigned.")
                    .count(SafeDetailKey::AffectedCount, affected_count)
            },
            |pool| async move {
                central_metadata::assign_tags_manually(&pool, &skill_ids, &tag_ids).await
            },
        )
        .await
}

pub async fn unassign_skill_tags(
    state: &AppState,
    skill_id: String,
    tag_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    let affected_count = tag_ids.len() as u64;
    state
        .run_on_active_target(
            "unassign_skill_tags",
            Some((OperationSubjectKind::Skill, SafeIdentifier::new(&skill_id))),
            move |_| {
                SafeOperationResult::succeeded("Skill tags unassigned.")
                    .count(SafeDetailKey::AffectedCount, affected_count)
            },
            |pool| async move { central_metadata::unassign_tags(&pool, &skill_id, &tag_ids).await },
        )
        .await
}

pub async fn get_pending_ai_tag_reviews(
    state: &AppState,
) -> crate::ipc_error::IpcResult<Vec<SkillAiTagReview>> {
    crate::ipc_boundary!(
        "get_pending_ai_tag_reviews",
        async move {
            let pool = state.active_db().await?;
            central_metadata::list_pending_ai_reviews(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn accept_ai_tag_review(
    state: &AppState,
    skill_id: String,
    tag_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    let affected_count = tag_ids.len() as u64;
    state
        .run_on_active_target(
            "accept_ai_tag_review",
            Some((OperationSubjectKind::Skill, SafeIdentifier::new(&skill_id))),
            move |_| {
                SafeOperationResult::succeeded("AI tag review accepted.")
                    .count(SafeDetailKey::AffectedCount, affected_count)
            },
            |pool| async move {
                central_metadata::accept_ai_review(&pool, &skill_id, &tag_ids).await
            },
        )
        .await
}

pub async fn skip_ai_tag_review(
    state: &AppState,
    skill_id: String,
) -> crate::ipc_error::IpcResult<()> {
    state
        .run_on_active_target(
            "skip_ai_tag_review",
            Some((OperationSubjectKind::Skill, SafeIdentifier::new(&skill_id))),
            |_| SafeOperationResult::succeeded("AI tag review skipped."),
            |pool| async move { central_metadata::skip_ai_review(&pool, &skill_id).await },
        )
        .await
}

pub async fn suggest_skill_tags(
    state: &AppState,
    skill_id: String,
) -> crate::ipc_error::IpcResult<Vec<SkillTagSuggestion>> {
    let secrets = Arc::clone(&state.secrets);
    state
        .run_on_active_target(
            "suggest_skill_tags",
            Some((OperationSubjectKind::Skill, SafeIdentifier::new(&skill_id))),
            |suggestions: &Vec<SkillTagSuggestion>| {
                SafeOperationResult::succeeded("AI tag suggestions generated.")
                    .count(SafeDetailKey::AffectedCount, suggestions.len() as u64)
            },
            |pool| async move {
                ai_tagging::suggest_skill_tags_for_skill_id(&pool, secrets.as_ref(), skill_id).await
            },
        )
        .await
}

pub async fn ai_tag_rate_profile(
    state: &AppState,
) -> crate::ipc_error::IpcResult<(usize, u64, bool)> {
    let settings = ai_tagging::get_ai_tag_rate_settings(&state.active_db().await?).await;
    Ok((
        settings.concurrency_limit,
        settings.interval_ms,
        settings.stop_on_rate_limit,
    ))
}

/// Native callers reserve a job ID before delivery so a late Started event
/// cannot take over the UI after a target change.
pub async fn bulk_suggest_in_job(
    events: Arc<dyn EventSink>,
    state: &AppState,
    skill_ids: Vec<String>,
    job_id: String,
) -> crate::ipc_error::IpcResult<(Vec<SkillTagSuggestionResult>, bool)> {
    run_tag_job(events, state, skill_ids, job_id).await
}

pub async fn bulk_suggest_skill_tags(
    events: Arc<dyn EventSink>,
    state: &AppState,
    skill_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<Vec<SkillTagSuggestionResult>> {
    run_tag_job(events, state, skill_ids, Uuid::new_v4().to_string())
        .await
        .map(|(rows, _)| rows)
}

async fn run_tag_job(
    events: Arc<dyn EventSink>,
    state: &AppState,
    skill_ids: Vec<String>,
    job_id: String,
) -> crate::ipc_error::IpcResult<(Vec<SkillTagSuggestionResult>, bool)> {
    crate::ipc_boundary_async!("bulk_suggest_skill_tags", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = OperationTarget::for_active(request_context.target());
        let context = OperationContext::new(audit_target);
        let pool = request_context.db().clone();
        let requested_count = skill_ids.len() as u64;
        let events = Arc::clone(&events);
        let local = matches!(
            request_context.target(),
            crate::targets::ActiveTarget::Local
        );
        let operation_job_id = job_id.clone();
        let cancel_flag = state.ai_tag_jobs.register(&job_id);
        let audit_cancel_flag = Arc::clone(&cancel_flag);
        let final_cancel_flag = Arc::clone(&cancel_flag);
        let secrets = Arc::clone(&state.secrets);
        let definition = OperationRunner::definition("bulk_suggest_skill_tags");
        let result = state
            .operations()
            .run_operation(
                definition,
                context,
                move |results: &Vec<SkillTagSuggestionResult>| {
                    let succeeded = results.iter().filter(|result| result.succeeded).count() as u64;
                    let failed = results.len() as u64 - succeeded;
                    let summary = if audit_cancel_flag.load(Ordering::SeqCst) {
                        SafeOperationResult::cancelled("AI tag suggestion cancelled.")
                    } else if failed > 0 {
                        SafeOperationResult::partial("AI tag suggestion partially completed.")
                    } else {
                        SafeOperationResult::succeeded("AI tag suggestion completed.")
                    };
                    summary
                        .count(SafeDetailKey::RequestedCount, requested_count)
                        .count(SafeDetailKey::SucceededCount, succeeded)
                        .count(SafeDetailKey::FailedCount, failed)
                },
                || async move {
                    ai_tagging::bulk_for_target(
                        &pool,
                        secrets.as_ref(),
                        skill_ids,
                        operation_job_id,
                        cancel_flag,
                        move |payload| events.emit(CoreEvent::AiTagProgress(payload)),
                        local,
                    )
                    .await
                    .map_err(|_| ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition)))
                },
            )
            .await;
        state.ai_tag_jobs.finish(&job_id);
        result.map(|rows| (rows, final_cancel_flag.load(Ordering::SeqCst)))
    })
}

pub async fn cancel_ai_tag_job(
    state: &AppState,
    job_id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("cancel_ai_tag_job", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = OperationTarget::for_active(request_context.target());
        let context = OperationContext::new(audit_target);
        let definition = OperationRunner::definition("cancel_ai_tag_job");
        let app_state = state;
        app_state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::cancelled("AI tag cancellation requested."),
                || async move {
                    if app_state.ai_tag_jobs.cancel(&job_id) {
                        Ok(())
                    } else {
                        Err(ReviewedFailure::new(ReviewedDiagnostic::unexpected(
                            definition,
                        )))
                    }
                },
            )
            .await
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn central_metadata_commands_have_named_boundaries_and_typed_audit_owners() {
        let source = include_str!("central_metadata.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        let compact = production.split_whitespace().collect::<Vec<_>>().join(" ");
        for command in [
            "get_skill_repositories",
            "create_or_update_skill_repository",
            "assign_skills_to_repository",
            "set_skill_repository_pinned",
            "get_skill_tags",
            "get_central_top_tags",
            "create_skill_tag",
            "assign_skill_tags",
            "unassign_skill_tags",
            "get_pending_ai_tag_reviews",
            "accept_ai_tag_review",
            "skip_ai_tag_review",
            "suggest_skill_tags",
            "bulk_suggest_skill_tags",
            "cancel_ai_tag_job",
        ] {
            assert!(production.contains(&format!("\"{command}\"")), "{command}");
        }
        for command in [
            "create_or_update_skill_repository",
            "assign_skills_to_repository",
            "set_skill_repository_pinned",
            "create_skill_tag",
            "assign_skill_tags",
            "unassign_skill_tags",
            "accept_ai_tag_review",
            "skip_ai_tag_review",
            "suggest_skill_tags",
            "bulk_suggest_skill_tags",
            "cancel_ai_tag_job",
        ] {
            // Typed audit owner: an explicit definition, or the canonical
            // active-target helper that derives it from the command name.
            assert!(
                production.contains(&format!("OperationRunner::definition(\"{command}\")"))
                    || compact.contains(&format!(".run_on_active_target( \"{command}\"")),
                "{command}"
            );
        }
        for banned in [
            "SafeIdentifier::new(&name)",
            "SafeIdentifier::new(&url)",
            "SafeIdentifier::new(&repo)",
            "error = %",
            "OperationLogEvent",
        ] {
            assert!(!production.contains(banned), "banned audit input: {banned}");
        }
    }
}
