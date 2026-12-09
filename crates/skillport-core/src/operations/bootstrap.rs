use crate::services::dashboard::*;
use crate::AppState;

pub async fn get_skill_counts_summary(
    state: &AppState,
) -> crate::ipc_error::IpcResult<SkillCountsSummary> {
    crate::ipc_boundary!(
        "get_skill_counts_summary",
        async move {
            let pool = state.active_db().await?;
            crate::services::dashboard::get_skill_counts_summary(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn get_dashboard_central_summary(
    state: &AppState,
) -> crate::ipc_error::IpcResult<DashboardCentralSummary> {
    crate::ipc_boundary!(
        "get_dashboard_central_summary",
        async move {
            let pool = state.active_db().await?;
            crate::services::dashboard::get_dashboard_central_summary(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn get_bootstrap_snapshot(
    state: &AppState,
) -> crate::ipc_error::IpcResult<BootstrapSnapshot> {
    crate::ipc_boundary!(
        "get_bootstrap_snapshot",
        async move {
            let pool = state.active_db().await?;
            crate::services::dashboard::get_bootstrap_snapshot(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}
