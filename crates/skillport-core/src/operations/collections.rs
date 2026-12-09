use crate::db::Collection;
use crate::observability::{
    OperationContext, OperationSubjectKind, OperationTarget, SafeDetailKey, SafeIdentifier,
    SafeOperationResult,
};
use crate::services::collections::*;
use crate::services::installation::BatchInstallResult;
use crate::AppState;
use crate::OperationRunner;

// ─── Tauri Commands ───────────────────────────────────────────────────────────

/// Tauri command: create a new collection.
pub async fn create_collection(
    state: &AppState,
    name: String,
    description: Option<String>,
) -> crate::ipc_error::IpcResult<Collection> {
    state
        .run_on_active_target(
            "create_collection",
            None,
            |collection: &Collection| {
                SafeOperationResult::succeeded("Collection created.").identifier(
                    SafeDetailKey::Identifier,
                    SafeIdentifier::new(&collection.id),
                )
            },
            |pool| async move {
                crate::services::collections::create_collection(
                    &pool,
                    &name,
                    description.as_deref(),
                )
                .await
            },
        )
        .await
}

/// Tauri command: return all collections.
pub async fn get_collections(state: &AppState) -> crate::ipc_error::IpcResult<Vec<Collection>> {
    crate::ipc_boundary_async!("get_collections", {
        let pool = state.active_db().await?;
        crate::services::collections::get_collections(&pool)
            .await
            .map_err(|e| e.to_string())
    })
}

/// Tauri command: return a collection with its member skills.
pub async fn get_collection_detail(
    state: &AppState,
    collection_id: String,
) -> crate::ipc_error::IpcResult<CollectionDetail> {
    crate::ipc_boundary_async!("get_collection_detail", {
        let pool = state.active_db().await?;
        crate::services::collections::get_collection_detail(&pool, &collection_id)
            .await
            .map_err(|e| e.to_string())
    })
}

/// Tauri command: add a skill to a collection.
pub async fn add_skill_to_collection(
    state: &AppState,
    collection_id: String,
    skill_id: String,
) -> crate::ipc_error::IpcResult<()> {
    state
        .run_on_active_target(
            "add_skill_to_collection",
            Some((
                OperationSubjectKind::Collection,
                SafeIdentifier::new(&collection_id),
            )),
            |_| {
                SafeOperationResult::succeeded("Skill added to collection.")
                    .count(SafeDetailKey::AffectedCount, 1)
            },
            |pool| async move {
                crate::services::collections::add_skill_to_collection(
                    &pool,
                    &collection_id,
                    &skill_id,
                )
                .await
            },
        )
        .await
}

/// Tauri command: remove a skill from a collection.
pub async fn remove_skill_from_collection(
    state: &AppState,
    collection_id: String,
    skill_id: String,
) -> crate::ipc_error::IpcResult<()> {
    state
        .run_on_active_target(
            "remove_skill_from_collection",
            Some((
                OperationSubjectKind::Collection,
                SafeIdentifier::new(&collection_id),
            )),
            |_| {
                SafeOperationResult::succeeded("Skill removed from collection.")
                    .count(SafeDetailKey::AffectedCount, 1)
            },
            |pool| async move {
                crate::services::collections::remove_skill_from_collection(
                    &pool,
                    &collection_id,
                    &skill_id,
                )
                .await
            },
        )
        .await
}

/// Tauri command: delete a collection.
pub async fn delete_collection(
    state: &AppState,
    collection_id: String,
) -> crate::ipc_error::IpcResult<()> {
    state
        .run_on_active_target(
            "delete_collection",
            Some((
                OperationSubjectKind::Collection,
                SafeIdentifier::new(&collection_id),
            )),
            |_| SafeOperationResult::succeeded("Collection deleted."),
            |pool| async move {
                crate::services::collections::delete_collection(&pool, &collection_id).await
            },
        )
        .await
}

/// Tauri command: update a collection's name and description.
pub async fn update_collection(
    state: &AppState,
    collection_id: String,
    name: String,
    description: Option<String>,
) -> crate::ipc_error::IpcResult<Collection> {
    state
        .run_on_active_target(
            "update_collection",
            Some((
                OperationSubjectKind::Collection,
                SafeIdentifier::new(&collection_id),
            )),
            |_| SafeOperationResult::succeeded("Collection updated."),
            |pool| async move {
                crate::services::collections::update_collection(
                    &pool,
                    &collection_id,
                    &name,
                    description.as_deref(),
                )
                .await
            },
        )
        .await
}

/// Tauri command: install all skills in a collection to the given agents.
pub async fn batch_install_collection(
    state: &AppState,
    collection_id: String,
    agent_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<BatchInstallResult> {
    crate::ipc_boundary_async!("batch_install_collection", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let audit_target = OperationTarget::for_active(&active_target);
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("batch_install_collection");
        let context = OperationContext::new(audit_target).subject(
            OperationSubjectKind::Collection,
            SafeIdentifier::new(&collection_id),
        );
        state
            .operations()
            .run_reviewed(
                definition,
                context,
                move |result: &BatchInstallResult| {
                    let succeeded = result.succeeded.len() as u64;
                    let failed = result.failed.len() as u64;
                    let skipped = result.skipped.len() as u64;
                    let requested_count = succeeded + failed + skipped;
                    let summary = if failed == 0 {
                        SafeOperationResult::succeeded("Collection installed.")
                    } else {
                        SafeOperationResult::partial("Collection install partially completed.")
                    };
                    summary
                        .count(SafeDetailKey::RequestedCount, requested_count)
                        .count(SafeDetailKey::SucceededCount, succeeded)
                        .count(SafeDetailKey::FailedCount, failed)
                        .count(SafeDetailKey::SkippedCount, skipped)
                },
                || async move {
                    crate::services::collections::batch_install_collection(
                        &pool,
                        &active_target,
                        &collection_id,
                        &agent_ids,
                    )
                    .await
                },
            )
            .await
    })
}

/// Tauri command: export a collection to a JSON string.
pub async fn export_collection(
    state: &AppState,
    collection_id: String,
) -> crate::ipc_error::IpcResult<String> {
    state
        .run_on_active_target(
            "export_collection",
            Some((
                OperationSubjectKind::Collection,
                SafeIdentifier::new(&collection_id),
            )),
            |_| SafeOperationResult::succeeded("Collection exported."),
            |pool| async move {
                crate::services::collections::export_collection(&pool, &collection_id).await
            },
        )
        .await
}

/// Tauri command: import a collection from a JSON string.
pub async fn import_collection(
    state: &AppState,
    json: String,
) -> crate::ipc_error::IpcResult<Collection> {
    state
        .run_on_active_target(
            "import_collection",
            None,
            |collection: &Collection| {
                SafeOperationResult::succeeded("Collection imported.")
                    .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&collection.id))
            },
            |pool| async move {
                crate::services::collections::import_collection(&pool, &json).await
            },
        )
        .await
}
