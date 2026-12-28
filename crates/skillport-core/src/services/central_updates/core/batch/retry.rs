use super::*;
use crate::services::central_operation::UpdateManifest;
use crate::services::central_updates::inventory::{verify_retry_operation, WriteReference};
use CentralUpdateFailurePhase::{CopyRefresh, ResultFinalization};
use OperationPhase::{CopiesPending, DbCommitted};

impl PreparedUpdate {
    pub(super) async fn verify_retry(
        &self,
        pool: &DbPool,
        fs: &CentralFs,
        phase: OperationPhase,
    ) -> Result<(), CentralUpdatesError> {
        if let Some(reference) = &self.retry {
            verify_retry_operation(pool, fs, reference, &self.manifest, phase).await?;
        }
        Ok(())
    }
}

/// 新写入和仅补副本共用同一收尾路径。目标锁不会阻止用户在另一项写入时编辑文件。
pub(in crate::services::central_updates) async fn recover_retry_update(
    pool: &DbPool,
    fs: &CentralFs,
    reference: &WriteReference,
    manifest: &mut UpdateManifest,
    mut phase: OperationPhase,
) -> Result<(), CentralUpdateItemError> {
    let copy_error = |error| CentralUpdateItemError::new(CopyRefresh, error);
    let cleanup_error = |error| CentralUpdateItemError::new(ResultFinalization, error);
    if phase == DbCommitted && manifest.copies.iter().any(|copy| !copy.completed) {
        verify_retry_operation(pool, fs, reference, manifest, phase)
            .await
            .map_err(copy_error)?;
        fs_db_operations_repo::transition_fs_db_operation(
            pool,
            &manifest.operation_id,
            phase.as_str(),
            CopiesPending.as_str(),
        )
        .await
        .map_err(|error| copy_error(error.into()))?;
        phase = CopiesPending;
    }
    for i in 0..manifest.copies.len() {
        if manifest.copies[i].completed {
            continue;
        }
        let request = CopyRefreshRequest {
            skill_id: reference.skill().into(),
            source_dir: manifest.target.as_str().into(),
            target: manifest.copies[i].target.clone(),
        };
        // 每次只授权当前副本；上一个副本的完成状态先落库，再核对整组证据。
        verify_retry_operation(pool, fs, reference, manifest, phase)
            .await
            .map_err(copy_error)?;
        if let Err(error) = fs.refresh_retry_copy(manifest, request).await {
            record_update_error(pool, &manifest.operation_id, &error)
                .await
                .map_err(copy_error)?;
            return Err(copy_error(error));
        }
        manifest.copies[i].completed = true;
        persist_update_manifest(pool, &manifest.operation_id, phase.as_str(), manifest)
            .await
            .map_err(copy_error)?;
    }
    verify_retry_operation(pool, fs, reference, manifest, phase)
        .await
        .map_err(cleanup_error)?;
    if let Err(error) = fs.finalize_operation_update(manifest).await {
        record_update_error(pool, &manifest.operation_id, &error)
            .await
            .map_err(cleanup_error)?;
        return Err(cleanup_error(error));
    }
    fs_db_operations_repo::transition_fs_db_operation(
        pool,
        &manifest.operation_id,
        phase.as_str(),
        "completed",
    )
    .await
    .map_err(|error| cleanup_error(error.into()))?;
    Ok(())
}
