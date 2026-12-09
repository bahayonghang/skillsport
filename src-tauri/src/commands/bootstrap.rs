#[allow(unused_imports)]
pub use crate::services::dashboard::*;
use crate::AppState;
use tauri::State;

#[tauri::command]
pub async fn get_skill_counts_summary(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<SkillCountsSummary> {
    crate::ipc_boundary!(
        "get_skill_counts_summary",
        async move {
            let pool = state.active_db().await?;
            get_skill_counts_summary_impl(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

#[tauri::command]
pub async fn get_dashboard_central_summary(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<DashboardCentralSummary> {
    crate::ipc_boundary!(
        "get_dashboard_central_summary",
        async move {
            let pool = state.active_db().await?;
            get_dashboard_central_summary_impl(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

#[tauri::command]
pub async fn get_bootstrap_snapshot(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<BootstrapSnapshot> {
    crate::ipc_boundary!(
        "get_bootstrap_snapshot",
        async move {
            let pool = state.active_db().await?;
            get_bootstrap_snapshot_impl(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}
