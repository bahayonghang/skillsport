use crate::observability::{
    OperationContext, OperationSubjectKind, OperationTarget, ReviewedDiagnostic, ReviewedFailure,
    SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
#[allow(unused_imports)]
pub use crate::services::agents::*;
use crate::targets::ActiveTarget;
use crate::AppState;
use crate::OperationRunner;
use tauri::State;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_agents(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<Vec<AgentWithStatus>> {
    crate::ipc_boundary!(
        "get_agents",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            match active_target {
                ActiveTarget::Local => crate::services::agents::get_agents(&pool)
                    .await
                    .map_err(|e| e.to_string()),
                ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
                    crate::services::agents::get_agents_cached(&pool)
                        .await
                        .map_err(|e| e.to_string())
                }
            }
        }
        .await
    )
}

#[tauri::command]
pub async fn list_platform_paths(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<std::collections::HashMap<String, ResolvedPlatformPaths>> {
    crate::ipc_boundary!(
        "list_platform_paths",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let remote_home = active_target.remote_home();
            crate::services::agents::list_platform_paths(&pool, remote_home)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

#[tauri::command]
pub async fn detect_agents(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<Vec<AgentWithStatus>> {
    crate::ipc_boundary_async!("detect_agents", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let audit_target = OperationTarget::for_active(&active_target);
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("detect_agents");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |agents: &Vec<AgentWithStatus>| {
                    SafeOperationResult::succeeded("Agent detection completed.")
                        .count(SafeDetailKey::AffectedCount, agents.len() as u64)
                },
                || async move {
                    let result = match active_target {
                        ActiveTarget::Local => crate::services::agents::detect_agents(&pool).await,
                        ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
                            crate::services::agents::detect_remote_agents(&pool, &active_target)
                                .await
                        }
                    };
                    result.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn add_custom_agent(
    state: State<'_, AppState>,
    config: CustomAgentConfig,
) -> crate::ipc_error::IpcResult<AgentWithStatus> {
    crate::ipc_boundary_async!("add_custom_agent", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let audit_target = OperationTarget::for_active(&active_target);
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("add_custom_agent");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |agent: &AgentWithStatus| {
                    SafeOperationResult::succeeded("Custom agent added.")
                        .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&agent.id))
                },
                || async move {
                    crate::services::agents::add_custom_agent_for_home(
                        &pool,
                        config,
                        active_target.remote_home(),
                    )
                    .await
                    .map_err(|_| ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition)))
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn update_custom_agent(
    state: State<'_, AppState>,
    agent_id: String,
    config: UpdateCustomAgentConfig,
) -> crate::ipc_error::IpcResult<AgentWithStatus> {
    crate::ipc_boundary_async!("update_custom_agent", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let audit_target = OperationTarget::for_active(&active_target);
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("update_custom_agent");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::Agent, SafeIdentifier::new(&agent_id));
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Custom agent updated."),
                || async move {
                    crate::services::agents::update_custom_agent_for_home(
                        &pool,
                        &agent_id,
                        config,
                        active_target.remote_home(),
                    )
                    .await
                    .map_err(|_| ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition)))
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn remove_custom_agent(
    state: State<'_, AppState>,
    agent_id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("remove_custom_agent", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = OperationTarget::for_active(request_context.target());
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("remove_custom_agent");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::Agent, SafeIdentifier::new(&agent_id));
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Custom agent removed."),
                || async move {
                    crate::services::agents::remove_custom_agent(&pool, &agent_id)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn set_agent_enabled(
    state: State<'_, AppState>,
    agent_id: String,
    is_enabled: bool,
) -> crate::ipc_error::IpcResult<AgentWithStatus> {
    crate::ipc_boundary_async!("set_agent_enabled", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = OperationTarget::for_active(request_context.target());
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("set_agent_enabled");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::Agent, SafeIdentifier::new(&agent_id));
        let mode = if is_enabled { "enabled" } else { "disabled" };
        state
            .operations()
            .run_operation(
                definition,
                context,
                move |_| {
                    SafeOperationResult::succeeded("Agent enabled state updated.")
                        .stable(SafeDetailKey::Mode, mode)
                },
                || async move {
                    crate::services::agents::set_agent_enabled(&pool, &agent_id, is_enabled)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}
