//! Tauri IPC shells for central store location migration.
//!
//! Business logic lives in `crate::services::central_store_location`. This
//! module keeps the existing command names and payload shapes stable while
//! translating `State<AppState>` into service inputs.

use crate::OperationRunner;
use serde::Deserialize;

use crate::observability::{
    OperationContext, OperationTarget, OperationTargetKind, ReviewedDiagnostic, ReviewedFailure,
    SafeOperationResult,
};
use crate::services::central_store_location::{
    apply_central_store_location_change_impl, ensure_local_target,
    preview_central_store_location_change_impl, CentralStoreLocationChangeResult,
    CentralStoreLocationPreview,
};
use crate::AppState;

#[cfg_attr(feature = "ipc-codegen", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CentralStoreLocationPreviewRequest {
    pub target_path: String,
}

#[cfg_attr(feature = "ipc-codegen", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CentralStoreLocationApplyRequest {
    pub target_path: String,
    pub overwrite_existing: bool,
}

pub async fn preview_central_store_location_change(
    state: &AppState,
    request: CentralStoreLocationPreviewRequest,
) -> crate::ipc_error::IpcResult<CentralStoreLocationPreview> {
    crate::ipc_boundary!(
        "preview_central_store_location_change",
        target_kind = OperationTargetKind::Local,
        async move {
            let request_context = state.resolve_target_context().await?;
            let target = request_context.target().clone();
            ensure_local_target(&target).map_err(|e| e.to_string())?;
            let pool = request_context.db().clone();
            preview_central_store_location_change_impl(&pool, &request.target_path)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn apply_central_store_location_change(
    state: &AppState,
    request: CentralStoreLocationApplyRequest,
) -> crate::ipc_error::IpcResult<CentralStoreLocationChangeResult> {
    apply(state, request, None).await
}

pub async fn apply_confirmed_location(
    state: &AppState,
    preview: CentralStoreLocationPreview,
) -> crate::ipc_error::IpcResult<CentralStoreLocationChangeResult> {
    let request = CentralStoreLocationApplyRequest {
        target_path: preview.target_path.clone(),
        overwrite_existing: true,
    };
    apply(state, request, Some(preview)).await
}

async fn apply(
    state: &AppState,
    request: CentralStoreLocationApplyRequest,
    expected: Option<CentralStoreLocationPreview>,
) -> crate::ipc_error::IpcResult<CentralStoreLocationChangeResult> {
    crate::ipc_boundary!(
        "apply_central_store_location_change",
        target_kind = OperationTargetKind::Local,
        async move {
            let request_context = state.resolve_target_context().await?;
            let target = request_context.target().clone();
            ensure_local_target(&target).map_err(|e| e.to_string())?;
            let pool = request_context.db().clone();
            let definition = OperationRunner::definition("apply_central_store_location_change");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    |_| SafeOperationResult::succeeded("Central store location changed."),
                    || async {
                        if let Some(preview) = expected.as_ref() {
                            crate::services::central_store_location::apply_preview(
                                &pool,
                                &request.target_path,
                                preview,
                            )
                            .await
                        } else {
                            apply_central_store_location_change_impl(
                                &pool,
                                &request.target_path,
                                request.overwrite_existing,
                            )
                            .await
                        }
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                    },
                )
                .await
        }
        .await
    )
}
