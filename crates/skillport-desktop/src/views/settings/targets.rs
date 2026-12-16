//! SSH / WSL target forms (1.x `settingsViewModel.ts` target helpers and
//! `remoteTargetsSettingsLayout.ts`).
//!
//! The SSH password is typed here and handed straight to the core, which
//! keeps it in the `SecretStore`; `Debug` never prints it and the form drops
//! it after a save.

use std::fmt;

use skillport_core::targets::{
    CreateSshTargetRequest, CreateWslTargetRequest, SshAuthMethod, TargetCredentialStatus,
    TargetKind, TargetSummary, TestSshTargetRequest, TestWslTargetRequest, UpdateSshTargetRequest,
    UpdateWslTargetRequest,
};

pub const DEFAULT_SSH_PORT: u16 = 22;

/// A preview with only skipped or errored entries must never start an apply.
pub fn has_changes(
    preview: &skillport_core::services::local_remote_sync::LocalRemoteSyncPreview,
) -> bool {
    use skillport_core::services::local_remote_sync::LocalRemoteSyncItemStatus::{Add, Update};
    std::iter::once(&preview.repo)
        .chain(&preview.skills)
        .any(|item| matches!(item.status, Add | Update))
}

/// The SSH add / edit form (1.x `SshTargetFormState`).
#[derive(Clone, PartialEq, Eq)]
pub struct SshForm {
    pub label: String,
    pub host: String,
    pub username: String,
    pub port: String,
    pub auth: SshAuthMethod,
    pub key_path: String,
    pub password: String,
}

impl Default for SshForm {
    fn default() -> Self {
        Self {
            label: String::new(),
            host: String::new(),
            username: String::new(),
            port: DEFAULT_SSH_PORT.to_string(),
            auth: SshAuthMethod::Key,
            key_path: String::new(),
            password: String::new(),
        }
    }
}

impl fmt::Debug for SshForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshForm")
            .field("label", &self.label)
            .field("host", &self.host)
            .field("username", &self.username)
            .field("port", &self.port)
            .field("auth", &self.auth)
            .field("key_path", &self.key_path)
            .field("password", &"<redacted>")
            .finish()
    }
}

/// What the SSH requests carry (1.x `sshTargetPayload`).
#[derive(Clone, PartialEq, Eq)]
pub struct SshPayload {
    pub label: String,
    pub host: String,
    pub username: String,
    pub port: u16,
    pub auth: SshAuthMethod,
    pub key_path: Option<String>,
    pub password: Option<String>,
}

impl fmt::Debug for SshPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshPayload")
            .field("label", &self.label)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("auth", &self.auth)
            .field("key_path", &self.key_path)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl SshForm {
    /// 1.x `targetToSshTargetForm` (the password is never read back).
    pub fn from_target(target: &TargetSummary) -> Self {
        Self {
            label: target.label.clone(),
            host: target.host.clone().unwrap_or_default(),
            username: target.username.clone().unwrap_or_default(),
            port: target.port.unwrap_or(DEFAULT_SSH_PORT).to_string(),
            auth: target.auth_method.unwrap_or_default(),
            key_path: target.key_path.clone().unwrap_or_default(),
            password: String::new(),
        }
    }

    /// The port, when it is a valid one (empty means 22).
    pub fn port(&self) -> Option<u16> {
        let text = self.port.trim();
        if text.is_empty() {
            return Some(DEFAULT_SSH_PORT);
        }
        text.parse::<u16>().ok().filter(|port| *port > 0)
    }

    /// Label, host and user are required and the port must parse.
    pub fn is_complete(&self) -> bool {
        !self.label.trim().is_empty()
            && !self.host.trim().is_empty()
            && !self.username.trim().is_empty()
            && self.port().is_some()
    }

    /// 1.x `sshTargetPayload`: the key path only for key auth, the password
    /// only for password auth and only when typed (or when an empty one is
    /// meant to clear it).
    pub fn payload(&self, include_empty_password: bool) -> SshPayload {
        let password = (self.auth == SshAuthMethod::Password
            && (include_empty_password || !self.password.trim().is_empty()))
        .then(|| self.password.clone());
        SshPayload {
            label: self.label.trim().to_string(),
            host: self.host.trim().to_string(),
            username: self.username.trim().to_string(),
            port: self.port().unwrap_or(DEFAULT_SSH_PORT),
            auth: self.auth,
            key_path: (self.auth == SshAuthMethod::Key).then(|| self.key_path.trim().to_string()),
            password,
        }
    }
}

impl SshPayload {
    pub fn create(self) -> CreateSshTargetRequest {
        CreateSshTargetRequest {
            label: self.label,
            host: self.host,
            username: self.username,
            port: Some(self.port),
            auth_method: Some(self.auth),
            key_path: self.key_path,
            password: self.password,
            passphrase: None,
        }
    }

    pub fn update(self, id: String) -> UpdateSshTargetRequest {
        UpdateSshTargetRequest {
            id,
            label: self.label,
            host: self.host,
            username: self.username,
            port: Some(self.port),
            auth_method: Some(self.auth),
            key_path: self.key_path,
            password: self.password,
            passphrase: None,
        }
    }

    pub fn test(self, id: Option<String>) -> TestSshTargetRequest {
        TestSshTargetRequest {
            id,
            label: Some(self.label),
            host: Some(self.host),
            username: Some(self.username),
            port: Some(self.port),
            auth_method: Some(self.auth),
            key_path: self.key_path,
            password: self.password,
            passphrase: None,
        }
    }
}

/// The WSL add / edit form (1.x `WslTargetFormState`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WslForm {
    pub label: String,
    pub distribution: String,
}

impl WslForm {
    /// 1.x `targetToWslTargetForm`.
    pub fn from_target(target: &TargetSummary) -> Self {
        Self {
            label: target.label.clone(),
            distribution: target.distribution.clone().unwrap_or_default(),
        }
    }

    pub fn is_complete(&self) -> bool {
        !self.distribution.trim().is_empty()
    }

    /// 1.x `wslTargetPayload`; an empty label takes the distribution name.
    pub fn create(&self) -> CreateWslTargetRequest {
        let distribution = self.distribution.trim().to_string();
        let label = match self.label.trim() {
            "" => distribution.clone(),
            label => label.to_string(),
        };
        CreateWslTargetRequest {
            label,
            distribution,
        }
    }

    pub fn update(&self, id: String) -> UpdateWslTargetRequest {
        let CreateWslTargetRequest {
            label,
            distribution,
        } = self.create();
        UpdateWslTargetRequest {
            id,
            label,
            distribution,
        }
    }

    pub fn test(&self, id: Option<String>) -> TestWslTargetRequest {
        let CreateWslTargetRequest {
            label,
            distribution,
        } = self.create();
        TestWslTargetRequest {
            id,
            label: Some(label),
            distribution: Some(distribution),
        }
    }
}

/// 1.x `sshCredentialStatus`: only password SSH targets have one.
pub fn credential_status(target: &TargetSummary) -> Option<TargetCredentialStatus> {
    let password_ssh =
        target.kind == TargetKind::Ssh && target.auth_method == Some(SshAuthMethod::Password);
    password_ssh.then(|| {
        target
            .credential_status
            .unwrap_or(if target.has_stored_password == Some(true) {
                TargetCredentialStatus::Stored
            } else {
                TargetCredentialStatus::Missing
            })
    })
}

/// 1.x `targetDescription` parts after the auth / distribution label:
/// `user@host:port`, the remote OS and home (unknowns left to the caller).
pub fn ssh_address(target: &TargetSummary) -> String {
    format!(
        "{}@{}:{}",
        target.username.as_deref().unwrap_or_default(),
        target.host.as_deref().unwrap_or_default(),
        target.port.unwrap_or(DEFAULT_SSH_PORT)
    )
}
