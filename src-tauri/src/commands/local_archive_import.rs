//! Thin Tauri adapters over `skillport_core::operations::local_archive_import`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::local_archive_import::{
    ArchiveFingerprint, LocalArchiveImportResolution, LocalArchiveImportResult, LocalArchivePreview,
};
use skillport_core::AppState;
use tauri::State;

/// Preview a local `.zip` skill archive without writing anything.
///
/// Returns the archive fingerprint, resolved skill candidate, file tree,
/// and any Central conflict. The frontend never receives absolute user
/// paths; only the archive basename and relative paths are exposed.
#[tauri::command]
pub async fn preview_local_skill_archive(
    state: State<'_, AppState>,
    archive_path: String,
) -> IpcResult<LocalArchivePreview> {
    operations::local_archive_import::preview_local_skill_archive(&state, archive_path).await
}

/// Import a local `.zip` skill archive into Central.
///
/// The caller must pass the `expected_fingerprint` returned by preview so
/// the backend can verify the archive on disk is byte-identical to the one
/// the user confirmed. Mismatch returns `archive_changed_since_preview`
/// before any staging/Central/DB write.
#[tauri::command]
pub async fn import_local_skill_archive(
    state: State<'_, AppState>,
    archive_path: String,
    expected_fingerprint: ArchiveFingerprint,
    resolution: LocalArchiveImportResolution,
    renamed_skill_id: Option<String>,
) -> IpcResult<LocalArchiveImportResult> {
    operations::local_archive_import::import_local_skill_archive(
        &state,
        archive_path,
        expected_fingerprint,
        resolution,
        renamed_skill_id,
    )
    .await
}
