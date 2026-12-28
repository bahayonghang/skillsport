use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::db::repos::fs_db_operations_repo;
use crate::db::repos::installations_repo;
use crate::db::{self, DbPool, SkillUpdateState};
use crate::services::central_updates::error::CentralUpdatesError;
use crate::services::central_updates::fs::{CentralFs, CopyRefreshRequest};
use crate::services::central_updates::types::{CentralUpdateFailurePhase, CentralUpdateItemError};

use super::super::state_from_remote;
use super::{
    BatchUpdateProgressEvent, BatchUpdateProgressObserver, PreparedUpdate, SkillUpdatePlan,
};

pub(super) async fn refresh_and_finalize_copies(
    pool: &DbPool,
    fs: &CentralFs,
    mut updates: Vec<PreparedUpdate>,
    results: &mut [Option<Result<SkillUpdateState, CentralUpdateItemError>>],
    observer: Option<BatchUpdateProgressObserver<'_>>,
) {
    let total_copies = updates
        .iter()
        .map(|update| update.copy_requests.len())
        .sum();
    if total_copies > 0 {
        if let Some(observer) = observer {
            observer(BatchUpdateProgressEvent::RefreshingCopies {
                batch_index: None,
                batch_total: None,
                total_copies,
            });
        }
    }
    let mut requests = Vec::new();
    for update in &mut updates {
        if let Some(reference) = &update.retry {
            results[update.index] = Some(
                super::recover_retry_update(
                    pool,
                    fs,
                    reference,
                    &mut update.manifest,
                    super::OperationPhase::CopiesPending,
                )
                .await
                .map(|()| state_from_remote(&update.plan.skill, &update.plan.remote, true)),
            );
        } else {
            requests.append(&mut update.copy_requests);
        }
    }
    if requests.is_empty() {
        return;
    }
    let copy_chunk_observer = |batch_index: usize, batch_total: usize| {
        if let Some(observer) = observer {
            observer(BatchUpdateProgressEvent::RefreshingCopies {
                batch_index: Some(batch_index),
                batch_total: Some(batch_total),
                total_copies,
            });
        }
    };
    let mut copy_results = fs
        .refresh_copy_installs_cancellable_with_observer(
            requests,
            None,
            observer.map(|_| &copy_chunk_observer as &_),
        )
        .await
        .into_iter()
        .map(|outcome| (outcome.target, outcome.result))
        .collect::<HashMap<_, _>>();

    for mut update in updates.into_iter().filter(|update| update.retry.is_none()) {
        let mut first_error = None;
        for copy in &mut update.manifest.copies {
            match copy_results.remove(&copy.target) {
                Some(Ok(())) => copy.completed = true,
                Some(Err(error)) if first_error.is_none() => first_error = Some(error),
                Some(Err(_)) => {}
                None if first_error.is_none() => {
                    first_error = Some(CentralUpdatesError::Batch(
                        "Copy refresh returned no outcome for a planned target.".to_string(),
                    ));
                }
                None => {}
            }
        }
        let result = match persist_update_manifest(
            pool,
            &update.operation_id,
            "copies_pending",
            &update.manifest,
        )
        .await
        {
            Err(error) => Err(CentralUpdateItemError::new(
                CentralUpdateFailurePhase::CopyRefresh,
                error,
            )),
            Ok(()) => {
                if let Some(error) = first_error {
                    let error = match record_update_error(pool, &update.operation_id, &error).await
                    {
                        Ok(()) => error,
                        Err(record_error) => record_error,
                    };
                    Err(CentralUpdateItemError::new(
                        CentralUpdateFailurePhase::CopyRefresh,
                        error,
                    ))
                } else if let Err(error) = fs.finalize_operation_update(&update.manifest).await {
                    let error = record_update_error(pool, &update.operation_id, &error)
                        .await
                        .err()
                        .unwrap_or(error);
                    Err(CentralUpdateItemError::new(
                        CentralUpdateFailurePhase::ResultFinalization,
                        error,
                    ))
                } else if let Err(error) = fs_db_operations_repo::transition_fs_db_operation(
                    pool,
                    &update.operation_id,
                    "copies_pending",
                    "completed",
                )
                .await
                {
                    Err(CentralUpdateItemError::new(
                        CentralUpdateFailurePhase::ResultFinalization,
                        error.into(),
                    ))
                } else {
                    Ok(state_from_remote(
                        &update.plan.skill,
                        &update.plan.remote,
                        true,
                    ))
                }
            }
        };
        results[update.index] = Some(result);
    }
}

pub(super) async fn insert_update_operation(
    pool: &DbPool,
    fs: &CentralFs,
    plan: &SkillUpdatePlan,
    batch_id: &str,
    operation_id: &str,
    manifest: &crate::services::central_operation::UpdateManifest,
) -> Result<(), CentralUpdatesError> {
    let manifest_json = serde_json::to_string(
        &crate::services::central_operation::OperationManifest::Update(manifest.clone()),
    )
    .map_err(|error| CentralUpdatesError::Json(error.to_string()))?;
    fs_db_operations_repo::insert_fs_db_operation(
        pool,
        db::NewFsDbOperation {
            id: operation_id,
            batch_id: Some(batch_id),
            target_id: fs.target_id(),
            target_kind: fs.target_kind(),
            operation_kind: crate::services::central_operation::OperationKind::CentralUpdate
                .as_str(),
            skill_id: &plan.skill.id,
            manifest_version: crate::services::central_operation::MANIFEST_VERSION,
            manifest_json: &manifest_json,
            old_fingerprint: manifest.old_fingerprint.as_deref(),
            new_fingerprint: Some(&manifest.new_fingerprint),
        },
    )
    .await?;
    Ok(())
}

pub(super) async fn persist_update_manifest(
    pool: &DbPool,
    operation_id: &str,
    phase: &str,
    manifest: &crate::services::central_operation::UpdateManifest,
) -> Result<(), CentralUpdatesError> {
    let manifest_json = serde_json::to_string(
        &crate::services::central_operation::OperationManifest::Update(manifest.clone()),
    )
    .map_err(|error| CentralUpdatesError::Json(error.to_string()))?;
    fs_db_operations_repo::update_fs_db_operation_manifest(
        pool,
        operation_id,
        phase,
        &manifest_json,
    )
    .await?;
    Ok(())
}

pub(super) async fn record_update_error(
    pool: &DbPool,
    operation_id: &str,
    error: &CentralUpdatesError,
) -> Result<(), CentralUpdatesError> {
    let (code, message) = match error {
        CentralUpdatesError::CentralOperation(error) => (error.code(), error.redacted_message()),
        CentralUpdatesError::Swap { phase, .. } => (phase.as_str(), error.stable_error_code()),
        CentralUpdatesError::Db(_) => ("update_db", "Database update failed".to_string()),
        CentralUpdatesError::Remote(_) => ("update_remote", "Remote update failed".to_string()),
        _ => ("update_failed", "Central update failed".to_string()),
    };
    fs_db_operations_repo::record_fs_db_operation_error(pool, operation_id, code, &message).await?;
    Ok(())
}

pub(super) async fn copy_refresh_requests(
    pool: &DbPool,
    skill_id: &str,
    source_dir: &Path,
) -> Result<Vec<CopyRefreshRequest>, CentralUpdatesError> {
    let installations = installations_repo::get_skill_installations(pool, skill_id).await?;
    let mut seen_targets = HashSet::new();
    Ok(installations
        .into_iter()
        .filter(|installation| installation.link_type == "copy")
        .filter_map(|installation| {
            if seen_targets.insert(installation.installed_path.clone()) {
                Some(CopyRefreshRequest {
                    skill_id: skill_id.to_string(),
                    source_dir: source_dir.to_path_buf(),
                    target: installation.installed_path,
                })
            } else {
                None
            }
        })
        .collect())
}
