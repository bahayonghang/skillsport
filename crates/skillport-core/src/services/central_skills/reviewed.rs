//! Revalidate an explicit set of removals inside the same target lock as
//! deletion. A later installation must not inherit earlier consent.
use super::{delete::batch, *};
use crate::{
    db::{self, DbPool},
    services::central_mutation,
    targets::{connect_remote_target, ActiveTarget},
};
use std::{
    collections::BTreeMap,
    sync::{atomic::AtomicBool, Arc},
};

pub(crate) type ReviewedDeletes = BTreeMap<String, ReviewedDelete>;
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub struct ReviewedCopy {
    pub agent_id: String,
    pub path: String,
    installed_at: String,
}
#[derive(PartialEq, Eq)]
pub struct ReviewedDelete {
    pub skill_id: String,
    pub central_path: String,
    pub auto_removed_agent_ids: Vec<String>,
    pub copy_installations: Vec<ReviewedCopy>,
    uid: String,
    repository: String,
    source_path: Option<String>,
}

pub(crate) async fn review_deletes(
    pool: &DbPool,
    target: &ActiveTarget,
    ids: &[String],
) -> Result<ReviewedDeletes, CentralSkillsError> {
    let preview = if target.is_remote_like() {
        preview_delete_central_skills_ssh_impl(pool, target, ids).await?
    } else {
        preview_delete_central_skills_impl(pool, ids).await?
    };
    if !preview.failed.is_empty() || preview.previews.len() != ids.len() {
        return Err(CentralSkillsError::DeleteReviewChanged);
    }
    let mut reviewed = BTreeMap::new();
    for mut item in preview.previews {
        if item.pending_recovery.is_some() {
            return Err(CentralSkillsError::DeleteReviewChanged);
        }
        let id = &item.skill_id;
        let skill = db::get_skill_by_id(pool, id)
            .await?
            .filter(|s| s.is_central)
            .ok_or(CentralSkillsError::DeleteReviewChanged)?;
        let assignment = db::get_skill_repository_assignment(pool, id).await?;
        let mut copies = item
            .copy_installations
            .into_iter()
            .map(|c| ReviewedCopy {
                agent_id: c.agent_id,
                path: c.installed_path,
                installed_at: c.installed_at,
            })
            .collect::<Vec<_>>();
        copies.sort();
        item.auto_removed_agent_ids.sort();
        reviewed.insert(
            id.clone(),
            ReviewedDelete {
                uid: skill.uid,
                repository: assignment.repository.id,
                source_path: assignment.source_path,
                skill_id: item.skill_id,
                central_path: item.central_path,
                auto_removed_agent_ids: item.auto_removed_agent_ids,
                copy_installations: copies,
            },
        );
    }
    Ok(reviewed)
}

pub(crate) async fn delete_reviewed(
    pool: &DbPool,
    target: &ActiveTarget,
    reviewed: &ReviewedDeletes,
    cancel: &AtomicBool,
    progress: batch::DeleteProgressCallback<'_>,
) -> Result<(BatchDeleteCentralSkillResult, bool), CentralSkillsError> {
    let _guard = central_mutation::acquire_target_mutation_guard(
        target,
        "delete reviewed Central skills",
        central_mutation::DEFAULT_CENTRAL_MUTATION_TIMEOUT,
    )
    .await?;
    let ids = reviewed.keys().cloned().collect::<Vec<_>>();
    if &review_deletes(pool, target, &ids).await? != reviewed {
        return Err(CentralSkillsError::DeleteReviewChanged);
    }
    let requests = reviewed
        .values()
        .map(|item| BatchDeleteCentralSkillRequest {
            skill_id: item.skill_id.clone(),
            remove_agent_ids: item
                .copy_installations
                .iter()
                .map(|copy| copy.agent_id.clone())
                .collect(),
            force: false,
        })
        .collect();
    let remote = if target.is_remote_like() {
        Some(Arc::new(connect_remote_target(target).await.map_err(
            |_| CentralSkillsError::Remote("Failed to connect to the selected target.".into()),
        )?))
    } else {
        None
    };
    let batch_id = uuid::Uuid::new_v4().to_string();
    let (outcomes, cancelled) = batch::delete_central_skills_under_guard_cancellable(
        pool,
        target,
        requests,
        Some(&batch_id),
        remote.as_ref(),
        Some(cancel),
        Some(progress),
    )
    .await?;
    Ok((batch::public_delete_batch_result(outcomes), cancelled))
}
