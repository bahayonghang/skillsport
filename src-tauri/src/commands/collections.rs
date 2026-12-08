use crate::db::Collection;
use crate::observability::{
    OperationContext, OperationSubjectKind, OperationTarget, OperationTargetKind,
    ReviewedDiagnostic, ReviewedFailure, SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
#[allow(unused_imports)]
pub use crate::services::collections::*;
use crate::services::installation::BatchInstallResult;
use crate::targets::ActiveTarget;
use crate::AppState;
use crate::OperationRunner;
use tauri::State;

// ─── Tauri Commands ───────────────────────────────────────────────────────────

/// Tauri command: create a new collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn create_collection(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
) -> crate::ipc_error::IpcResult<Collection> {
    crate::ipc_boundary_async!("create_collection", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("create_collection");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |collection: &Collection| {
                    SafeOperationResult::succeeded("Collection created.").identifier(
                        SafeDetailKey::Identifier,
                        SafeIdentifier::new(&collection.id),
                    )
                },
                || async move {
                    create_collection_impl(&pool, &name, description.as_deref())
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

/// Tauri command: return all collections.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_collections(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<Vec<Collection>> {
    crate::ipc_boundary_async!("get_collections", {
        let pool = state.active_db().await?;
        get_collections_impl(&pool).await
    })
}

/// Tauri command: return a collection with its member skills.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_collection_detail(
    state: State<'_, AppState>,
    collection_id: String,
) -> crate::ipc_error::IpcResult<CollectionDetail> {
    crate::ipc_boundary_async!("get_collection_detail", {
        let pool = state.active_db().await?;
        get_collection_detail_impl(&pool, &collection_id).await
    })
}

/// Tauri command: add a skill to a collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn add_skill_to_collection(
    state: State<'_, AppState>,
    collection_id: String,
    skill_id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("add_skill_to_collection", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("add_skill_to_collection");
        let context = OperationContext::new(audit_target).subject(
            OperationSubjectKind::Collection,
            SafeIdentifier::new(&collection_id),
        );
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| {
                    SafeOperationResult::succeeded("Skill added to collection.")
                        .count(SafeDetailKey::AffectedCount, 1)
                },
                || async move {
                    add_skill_to_collection_impl(&pool, &collection_id, &skill_id)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

/// Tauri command: remove a skill from a collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn remove_skill_from_collection(
    state: State<'_, AppState>,
    collection_id: String,
    skill_id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("remove_skill_from_collection", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("remove_skill_from_collection");
        let context = OperationContext::new(audit_target).subject(
            OperationSubjectKind::Collection,
            SafeIdentifier::new(&collection_id),
        );
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| {
                    SafeOperationResult::succeeded("Skill removed from collection.")
                        .count(SafeDetailKey::AffectedCount, 1)
                },
                || async move {
                    remove_skill_from_collection_impl(&pool, &collection_id, &skill_id)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

/// Tauri command: delete a collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn delete_collection(
    state: State<'_, AppState>,
    collection_id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("delete_collection", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("delete_collection");
        let context = OperationContext::new(audit_target).subject(
            OperationSubjectKind::Collection,
            SafeIdentifier::new(&collection_id),
        );
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Collection deleted."),
                || async move {
                    delete_collection_impl(&pool, &collection_id)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

/// Tauri command: update a collection's name and description.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn update_collection(
    state: State<'_, AppState>,
    collection_id: String,
    name: String,
    description: Option<String>,
) -> crate::ipc_error::IpcResult<Collection> {
    crate::ipc_boundary_async!("update_collection", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("update_collection");
        let context = OperationContext::new(audit_target).subject(
            OperationSubjectKind::Collection,
            SafeIdentifier::new(&collection_id),
        );
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Collection updated."),
                || async move {
                    update_collection_impl(&pool, &collection_id, &name, description.as_deref())
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

/// Tauri command: install all skills in a collection to the given agents.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn batch_install_collection(
    state: State<'_, AppState>,
    collection_id: String,
    agent_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<BatchInstallResult> {
    crate::ipc_boundary_async!("batch_install_collection", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let audit_target = match &active_target {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("batch_install_collection");
        let context = OperationContext::new(audit_target).subject(
            OperationSubjectKind::Collection,
            SafeIdentifier::new(&collection_id),
        );
        state
            .operations()
            .run_operation(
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
                    batch_install_collection_impl(&pool, &active_target, &collection_id, &agent_ids)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

/// Tauri command: export a collection to a JSON string.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn export_collection(
    state: State<'_, AppState>,
    collection_id: String,
) -> crate::ipc_error::IpcResult<String> {
    crate::ipc_boundary_async!("export_collection", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("export_collection");
        let context = OperationContext::new(audit_target).subject(
            OperationSubjectKind::Collection,
            SafeIdentifier::new(&collection_id),
        );
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Collection exported."),
                || async move {
                    export_collection_impl(&pool, &collection_id)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

/// Tauri command: import a collection from a JSON string.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn import_collection(
    state: State<'_, AppState>,
    json: String,
) -> crate::ipc_error::IpcResult<Collection> {
    crate::ipc_boundary_async!("import_collection", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("import_collection");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |collection: &Collection| {
                    SafeOperationResult::succeeded("Collection imported.").identifier(
                        SafeDetailKey::Identifier,
                        SafeIdentifier::new(&collection.id),
                    )
                },
                || async move {
                    import_collection_impl(&pool, &json).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}
