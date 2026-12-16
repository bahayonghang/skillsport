use crate::observability::{
    OperationContext, OperationSubjectKind, OperationTarget, ReviewedDiagnostic, ReviewedFailure,
    SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
use crate::services::agents::*;
use crate::targets::ActiveTarget;
use crate::AppState;
use crate::OperationRunner;

pub async fn get_agents(state: &AppState) -> crate::ipc_error::IpcResult<Vec<AgentWithStatus>> {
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

pub async fn list_platform_paths(
    state: &AppState,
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

pub async fn detect_agents(state: &AppState) -> crate::ipc_error::IpcResult<Vec<AgentWithStatus>> {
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

pub async fn add_custom_agent(
    state: &AppState,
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
            .run_reviewed(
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
                },
            )
            .await
    })
}

pub async fn update_custom_agent(
    state: &AppState,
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
            .run_reviewed(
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
                },
            )
            .await
    })
}

pub async fn remove_custom_agent(
    state: &AppState,
    agent_id: String,
) -> crate::ipc_error::IpcResult<()> {
    state
        .run_on_active_target(
            "remove_custom_agent",
            Some((OperationSubjectKind::Agent, SafeIdentifier::new(&agent_id))),
            |_| SafeOperationResult::succeeded("Custom agent removed."),
            |pool| async move {
                crate::services::agents::remove_custom_agent(&pool, &agent_id).await
            },
        )
        .await
}

pub async fn set_agent_enabled(
    state: &AppState,
    agent_id: String,
    is_enabled: bool,
) -> crate::ipc_error::IpcResult<AgentWithStatus> {
    let mode = if is_enabled { "enabled" } else { "disabled" };
    state
        .run_on_active_target(
            "set_agent_enabled",
            Some((OperationSubjectKind::Agent, SafeIdentifier::new(&agent_id))),
            move |_| {
                SafeOperationResult::succeeded("Agent enabled state updated.")
                    .stable(SafeDetailKey::Mode, mode)
            },
            |pool| async move {
                crate::services::agents::set_agent_enabled(&pool, &agent_id, is_enabled).await
            },
        )
        .await
}
