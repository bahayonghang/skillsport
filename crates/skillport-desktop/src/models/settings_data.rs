//! The data behind the Settings categories other than Appearance (W2-17):
//! scan directories and the Central update-check mode, the GitHub PAT and the
//! AI provider, custom platforms and their visibility, and SSH / WSL targets
//! with the local -> remote sync.
//!
//! Every read and write goes through one [`SettingsDataSource`] (the core
//! operations with an in-memory pool and mock secret store in tests). Secrets (PAT, AI
//! key, SSH password) are passed through to the `SecretStore`-backed
//! operations and never kept: the models hold only the returned status
//! (configured, storage state, fingerprint).
//!
//! Each category model loads on first use ([`ensure_loaded`]), so opening the
//! app does not read the keyring or list WSL distributions.
//!
//! [`ensure_loaded`]: SkillSourcesModel::ensure_loaded

mod core_source;
mod integrations;
mod platforms;
mod skill_sources;
mod targets;

use std::collections::HashMap;

use gpui::{Context, Task};
use skillport_core::db::ScanDirectory;
use skillport_core::ipc_error::IpcError;
use skillport_core::operations::marketplace::AiConnectionTestResult;
use skillport_core::secrets::SecretStorageState;
use skillport_core::services::agents::{
    AgentWithStatus, CustomAgentConfig, UpdateCustomAgentConfig,
};
use skillport_core::services::ai_provider::AiApiKeyState;
use skillport_core::services::github_import::{GitHubPatState, GitHubPatTestResult};
use skillport_core::services::local_remote_sync::{
    LocalRemoteSyncApplyResult, LocalRemoteSyncPreview,
};
use skillport_core::targets::{
    CreateSshTargetRequest, CreateWslTargetRequest, SshTargetTestResult,
    TargetConfigQuarantineStatus, TargetSummary, TestSshTargetRequest, TestWslTargetRequest,
    UpdateSshTargetRequest, UpdateWslTargetRequest, WslDistributionSummary, WslTargetTestResult,
};

use super::core_future::{task_error, CoreFuture};
use crate::bridge::spawn_core;

pub use core_source::CoreSettingsDataSource;
pub use integrations::{AiTest, IntegrationsModel, PatTest};
pub use platforms::{PlatformSettingsModel, VISIBILITY_KEY};
pub use skill_sources::{
    DirectoriesChanged, SkillSourcesModel, UpdateCheckMode, UPDATE_CHECK_MODE_KEY,
};
pub use targets::{RemoteTargetsModel, SyncState, TargetTest};

/// The operations the Settings categories call.
pub trait SettingsDataSource: Send + Sync + 'static {
    // Settings values (policy-validated in the core).
    fn settings(&self, keys: Vec<String>) -> CoreFuture<HashMap<String, Option<String>>>;
    fn set_settings(&self, values: HashMap<String, String>) -> CoreFuture<()>;

    // Scan directories.
    fn scan_directories(&self) -> CoreFuture<Vec<ScanDirectory>>;
    fn add_scan_directory(&self, path: String) -> CoreFuture<ScanDirectory>;
    fn remove_scan_directory(&self, path: String) -> CoreFuture<()>;
    fn set_scan_directory_active(&self, path: String, active: bool) -> CoreFuture<()>;

    // GitHub PAT (SecretStore).
    fn github_pat(&self) -> CoreFuture<GitHubPatState>;
    fn set_github_pat(&self, value: String) -> CoreFuture<GitHubPatState>;
    fn clear_github_pat(&self) -> CoreFuture<GitHubPatState>;
    fn test_github_pat(&self) -> CoreFuture<GitHubPatTestResult>;

    // AI provider key (SecretStore) and connection test.
    fn ai_key(&self, provider: String) -> CoreFuture<AiApiKeyState>;
    fn set_ai_key(&self, provider: String, value: String) -> CoreFuture<AiApiKeyState>;
    fn clear_ai_key(&self, provider: String) -> CoreFuture<AiApiKeyState>;
    fn test_ai(&self) -> CoreFuture<AiConnectionTestResult>;

    // Platforms.
    fn add_platform(&self, config: CustomAgentConfig) -> CoreFuture<AgentWithStatus>;
    fn update_platform(
        &self,
        id: String,
        config: UpdateCustomAgentConfig,
    ) -> CoreFuture<AgentWithStatus>;
    fn remove_platform(&self, id: String) -> CoreFuture<()>;
    fn set_platform_enabled(&self, id: String, enabled: bool) -> CoreFuture<AgentWithStatus>;

    // Targets (the SSH password goes to the SecretStore in the core).
    fn quarantine(&self) -> CoreFuture<TargetConfigQuarantineStatus>;
    fn wsl_distributions(&self) -> CoreFuture<Vec<WslDistributionSummary>>;
    fn create_ssh(&self, request: CreateSshTargetRequest) -> CoreFuture<TargetSummary>;
    fn update_ssh(&self, request: UpdateSshTargetRequest) -> CoreFuture<TargetSummary>;
    fn test_ssh(&self, request: TestSshTargetRequest) -> CoreFuture<SshTargetTestResult>;
    fn update_password(&self, id: String, password: String) -> CoreFuture<SshTargetTestResult>;
    fn create_wsl(&self, request: CreateWslTargetRequest) -> CoreFuture<TargetSummary>;
    fn update_wsl(&self, request: UpdateWslTargetRequest) -> CoreFuture<TargetSummary>;
    fn test_wsl(&self, request: TestWslTargetRequest) -> CoreFuture<WslTargetTestResult>;
    fn delete_target(&self, id: String) -> CoreFuture<()>;
    fn sync_preview(&self, target: String) -> CoreFuture<LocalRemoteSyncPreview>;
    fn sync_apply(&self, target: String) -> CoreFuture<LocalRemoteSyncApplyResult>;
}

/// Where a category's first read stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Load {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(IpcError),
}

impl Load {
    pub fn is_ready(&self) -> bool {
        *self == Load::Ready
    }
}

/// Called once a dialog's save finished (`Ok` closes it).
pub type Done = Box<dyn FnOnce(Result<(), IpcError>, &mut gpui::App)>;

/// A secret's status as the page shows it (never the value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretStatus {
    pub configured: bool,
    pub storage: SecretStorageState,
    /// A short hash prefix the core reports (`sha256:…`), never the value.
    pub fingerprint: Option<String>,
    pub error: Option<String>,
}

impl From<GitHubPatState> for SecretStatus {
    fn from(state: GitHubPatState) -> Self {
        Self {
            configured: state.configured,
            storage: state.storage_state,
            fingerprint: None,
            error: state.error,
        }
    }
}

impl From<AiApiKeyState> for SecretStatus {
    fn from(state: AiApiKeyState) -> Self {
        Self {
            configured: state.configured,
            storage: state.storage_state,
            fingerprint: state.fingerprint,
            error: state.error,
        }
    }
}

/// Run `future` on the core runtime and hand the result to `done` on the
/// UI thread (then notify). The task is detached: `done` sees a dropped
/// model as a no-op.
pub(crate) fn run<M: 'static, T: Send + 'static>(
    cx: &mut Context<M>,
    future: CoreFuture<T>,
    done: impl FnOnce(&mut M, Result<T, IpcError>, &mut Context<M>) + 'static,
) {
    let work = spawn_core(cx, future);
    let task: Task<()> = cx.spawn(async move |this, cx| {
        let result = work.await.unwrap_or_else(|_| Err(task_error()));
        let _ = this.update(cx, |model, cx| {
            done(model, result, cx);
            cx.notify();
        });
    });
    task.detach();
}

#[cfg(test)]
mod tests;
