//! [`SettingsDataSource`] over the core operations on the shared state.
//! Every call is the reviewed operation the 1.x command used; secrets pass
//! through to the `SecretStore`-backed operations.

use std::collections::HashMap;

use skillport_core::db::ScanDirectory;
use skillport_core::operations;
use skillport_core::operations::marketplace::AiConnectionTestResult;
use skillport_core::services::agents::{
    AgentWithStatus, CustomAgentConfig, UpdateCustomAgentConfig,
};
use skillport_core::services::ai_provider::AiApiKeyState;
use skillport_core::services::github_import::{GitHubPatState, GitHubPatTestResult};
use skillport_core::services::local_remote_sync::{
    LocalRemoteSyncApplyRequest, LocalRemoteSyncApplyResult, LocalRemoteSyncPreview,
    LocalRemoteSyncPreviewRequest,
};
use skillport_core::targets::{
    CreateSshTargetRequest, CreateWslTargetRequest, SshTargetTestResult,
    TargetConfigQuarantineStatus, TargetSummary, TestSshTargetRequest, TestWslTargetRequest,
    UpdateSshTargetRequest, UpdateWslTargetRequest, WslDistributionSummary, WslTargetTestResult,
};

use super::SettingsDataSource;
use crate::core_state::CoreState;
use crate::models::core_future::{state_error, CoreFuture};

pub struct CoreSettingsDataSource {
    core: CoreState,
    expected: Option<String>,
}

impl CoreSettingsDataSource {
    pub fn new(core: CoreState) -> Self {
        Self {
            core,
            expected: None,
        }
    }

    pub(crate) fn for_target(core: CoreState, target: String) -> Self {
        Self {
            core,
            expected: Some(target),
        }
    }
}

/// `operations::<path>(&state, args..)` on the shared state.
macro_rules! op {
    ($self:ident, |$state:ident| $call:expr) => {{
        let core = $self.core.clone();
        let target = $self.expected.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            let $state = &state;
            let operation = $call;
            match target {
                Some(id) => skillport_core::AppState::for_target(&id, operation).await,
                None => operation.await,
            }
        })
    }};
}

impl SettingsDataSource for CoreSettingsDataSource {
    fn settings(&self, keys: Vec<String>) -> CoreFuture<HashMap<String, Option<String>>> {
        op!(self, |s| operations::settings::get_settings(s, keys))
    }

    fn set_settings(&self, values: HashMap<String, String>) -> CoreFuture<()> {
        op!(self, |s| operations::settings::set_settings(s, values))
    }

    fn scan_directories(&self) -> CoreFuture<Vec<ScanDirectory>> {
        op!(self, |s| operations::settings::get_scan_directories(s))
    }

    fn add_scan_directory(&self, path: String) -> CoreFuture<ScanDirectory> {
        op!(self, |s| operations::settings::add_scan_directory(
            s, path, None
        ))
    }

    fn remove_scan_directory(&self, path: String) -> CoreFuture<()> {
        op!(self, |s| operations::settings::remove_scan_directory(
            s, path
        ))
    }

    fn set_scan_directory_active(&self, path: String, active: bool) -> CoreFuture<()> {
        op!(self, |s| operations::settings::set_scan_directory_active(
            s, path, active
        ))
    }

    fn github_pat(&self) -> CoreFuture<GitHubPatState> {
        op!(self, |s| operations::github_import::get_github_pat(s))
    }

    fn set_github_pat(&self, value: String) -> CoreFuture<GitHubPatState> {
        op!(self, |s| operations::github_import::set_github_pat(
            s, value
        ))
    }

    fn clear_github_pat(&self) -> CoreFuture<GitHubPatState> {
        op!(self, |s| operations::github_import::clear_github_pat(s))
    }

    fn test_github_pat(&self) -> CoreFuture<GitHubPatTestResult> {
        op!(self, |s| operations::github_import::test_github_pat(s))
    }

    fn ai_key(&self, provider: String) -> CoreFuture<AiApiKeyState> {
        op!(self, |s| operations::settings::get_ai_api_key_state(
            s,
            Some(provider)
        ))
    }

    fn set_ai_key(&self, provider: String, value: String) -> CoreFuture<AiApiKeyState> {
        op!(self, |s| operations::settings::set_ai_api_key(
            s,
            value,
            Some(provider)
        ))
    }

    fn clear_ai_key(&self, provider: String) -> CoreFuture<AiApiKeyState> {
        op!(self, |s| operations::settings::clear_ai_api_key(
            s,
            Some(provider)
        ))
    }

    fn test_ai(&self) -> CoreFuture<AiConnectionTestResult> {
        op!(self, |s| operations::marketplace::test_ai_connection(s))
    }

    fn add_platform(&self, config: CustomAgentConfig) -> CoreFuture<AgentWithStatus> {
        op!(self, |s| operations::agents::add_custom_agent(s, config))
    }

    fn update_platform(
        &self,
        id: String,
        config: UpdateCustomAgentConfig,
    ) -> CoreFuture<AgentWithStatus> {
        op!(self, |s| operations::agents::update_custom_agent(
            s, id, config
        ))
    }

    fn remove_platform(&self, id: String) -> CoreFuture<()> {
        op!(self, |s| operations::agents::remove_custom_agent(s, id))
    }

    fn set_platform_enabled(&self, id: String, enabled: bool) -> CoreFuture<AgentWithStatus> {
        op!(self, |s| operations::agents::set_agent_enabled(
            s, id, enabled
        ))
    }

    fn quarantine(&self) -> CoreFuture<TargetConfigQuarantineStatus> {
        op!(self, |s| {
            operations::targets::get_target_config_quarantine_status(s)
        })
    }

    fn wsl_distributions(&self) -> CoreFuture<Vec<WslDistributionSummary>> {
        Box::pin(operations::targets::list_wsl_distributions())
    }

    fn create_ssh(&self, request: CreateSshTargetRequest) -> CoreFuture<TargetSummary> {
        op!(self, |s| operations::targets::create_ssh_target(s, request))
    }

    fn update_ssh(&self, request: UpdateSshTargetRequest) -> CoreFuture<TargetSummary> {
        op!(self, |s| operations::targets::update_ssh_target(s, request))
    }

    fn test_ssh(&self, request: TestSshTargetRequest) -> CoreFuture<SshTargetTestResult> {
        op!(self, |s| operations::targets::test_ssh_target(s, request))
    }

    fn update_password(&self, id: String, password: String) -> CoreFuture<SshTargetTestResult> {
        op!(self, |s| operations::targets::update_ssh_target_password(
            s, id, password
        ))
    }

    fn create_wsl(&self, request: CreateWslTargetRequest) -> CoreFuture<TargetSummary> {
        op!(self, |s| operations::targets::create_wsl_target(s, request))
    }

    fn update_wsl(&self, request: UpdateWslTargetRequest) -> CoreFuture<TargetSummary> {
        op!(self, |s| operations::targets::update_wsl_target(s, request))
    }

    fn test_wsl(&self, request: TestWslTargetRequest) -> CoreFuture<WslTargetTestResult> {
        op!(self, |s| operations::targets::test_wsl_target(s, request))
    }

    fn delete_target(&self, id: String) -> CoreFuture<()> {
        op!(self, |s| operations::targets::delete_target(s, id))
    }

    fn sync_preview(&self, target: String) -> CoreFuture<LocalRemoteSyncPreview> {
        let request = LocalRemoteSyncPreviewRequest {
            target_id: target,
            repo_path: None,
        };
        op!(self, |s| {
            operations::local_remote_sync::preview_local_remote_sync(s, request)
        })
    }

    fn sync_apply(&self, target: String) -> CoreFuture<LocalRemoteSyncApplyResult> {
        let request = LocalRemoteSyncApplyRequest {
            target_id: target,
            repo_path: None,
        };
        op!(self, |s| {
            operations::local_remote_sync::apply_local_remote_sync(s, request)
        })
    }
}
