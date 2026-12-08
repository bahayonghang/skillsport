//! Tauri command shell for `scan_all_skills`. Business logic lives in
//! `crate::services::scanner`; this file resolves the target and records the
//! operation through `OperationRunner`.

use tauri::State;

use crate::observability::{
    OperationContext, OperationTarget, ReviewedDiagnostic, ReviewedFailure, SafeDetailKey,
    SafeOperationResult,
};
use crate::services::scanner::scan_active_target;
use crate::AppState;
use crate::OperationRunner;

// Re-export public types + helpers used by other modules.
pub use crate::services::scanner::{
    detect_link_type, parse_skill_md, parse_skill_md_content, scan_directory, ScanResult,
    ScannedSkill, SkillInfo,
};

/// Tauri command: scan all agent skill directories and persist the results to
/// SQLite. Returns a `ScanResult` with per-agent skill counts.
#[tauri::command]
pub async fn scan_all_skills(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<ScanResult> {
    crate::ipc_boundary!(
        "scan_all_skills",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let definition = OperationRunner::definition("scan_all_skills");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::for_active(&active_target)),
                    |result: &ScanResult| {
                        SafeOperationResult::succeeded("Skill scan completed.")
                            .count(SafeDetailKey::AffectedCount, result.total_skills as u64)
                            .count(SafeDetailKey::SucceededCount, result.agents_scanned as u64)
                    },
                    || async {
                        scan_active_target(&pool, &active_target)
                            .await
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
