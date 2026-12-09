//! Pins the 1.x IPC contract of the domain errors that replaced
//! `Result<T, String>` in the services moved by W0: every variant keeps its
//! historical Display sentence, and the IPC boundary (which stringifies the
//! error and runs the legacy mapper) still yields the same code.

use crate::ipc_error::IpcError;
use crate::paths::AgentPathSpecNotFound;
use crate::services::agents::AgentsError;
use crate::services::central_metadata::CentralMetadataError;
use crate::services::collections::CollectionsError;
use crate::services::dashboard::DashboardError;
use crate::services::saved_views::SavedViewsError;
use crate::services::settings::SettingsError;
use crate::services::tag_groups::TagGroupsError;
use crate::services::usage::UsageError;

const INVALID: &str = "input.invalid";
const NOT_FOUND: &str = "resource.not_found";
const CONFLICT: &str = "resource.conflict";
const UNEXPECTED: &str = "internal.unexpected";

/// Display text and the IPC code the boundary produces from it.
fn assert_ipc(error: impl std::fmt::Display, display: &str, code: &str) {
    let text = error.to_string();
    assert_eq!(text, display);
    let ipc = IpcError::from(text);
    assert_eq!(ipc.code, code, "{display}");
    assert!(
        !ipc.message.contains("'"),
        "payload must not echo ids: {display}"
    );
}

fn unique_violation() -> sqlx::Error {
    sqlx::Error::Protocol("UNIQUE constraint failed: saved_views.name".to_string())
}

#[test]
fn saved_views_errors_keep_their_1x_ipc_codes() {
    assert_ipc(
        SavedViewsError::NameEmpty,
        "Saved view name cannot be empty",
        INVALID,
    );
    assert_ipc(
        SavedViewsError::QueryEmpty,
        "Saved view query cannot be empty",
        INVALID,
    );
    assert_ipc(
        SavedViewsError::NotFound("v1".into()),
        "Saved view 'v1' not found",
        NOT_FOUND,
    );
    let db = SavedViewsError::from(unique_violation());
    assert_eq!(IpcError::from(db.to_string()).code, CONFLICT);
}

#[test]
fn tag_groups_errors_keep_their_1x_ipc_codes() {
    assert_ipc(
        TagGroupsError::NameEmpty,
        "Tag group name cannot be empty",
        INVALID,
    );
    assert_ipc(
        TagGroupsError::NotFound("g1".into()),
        "Tag group 'g1' not found",
        NOT_FOUND,
    );
}

#[test]
fn collections_errors_keep_their_1x_ipc_codes() {
    assert_ipc(
        CollectionsError::NameEmpty,
        "Collection name cannot be empty",
        INVALID,
    );
    assert_ipc(
        CollectionsError::ImportedNameEmpty,
        "Imported collection name cannot be empty",
        INVALID,
    );
    assert_ipc(
        CollectionsError::NotFound("c1".into()),
        "Collection 'c1' not found",
        NOT_FOUND,
    );
    assert_ipc(
        CollectionsError::NotFoundAfterUpdate("c1".into()),
        "Collection 'c1' not found after update",
        NOT_FOUND,
    );
    let json = serde_json::from_str::<serde_json::Value>("{").unwrap_err();
    let json_text = json.to_string();
    let invalid = CollectionsError::InvalidJson(json);
    assert_eq!(
        invalid.to_string(),
        format!("Invalid collection JSON: {json_text}")
    );
    assert_eq!(IpcError::from(invalid.to_string()).code, UNEXPECTED);
}

#[test]
fn agents_errors_keep_their_1x_ipc_codes() {
    assert_ipc(AgentsError::IdEmpty, "Agent ID cannot be empty", INVALID);
    assert_ipc(
        AgentsError::DisplayNameEmpty,
        "Agent display name cannot be empty",
        INVALID,
    );
    assert_ipc(
        AgentsError::GlobalSkillsDirEmpty,
        "Agent global skills directory cannot be empty",
        INVALID,
    );
    assert_ipc(
        AgentsError::CreatedAgentMissing,
        "Failed to retrieve newly created agent",
        UNEXPECTED,
    );
    let spec = AgentPathSpecNotFound("ghost".into());
    let spec_text = spec.to_string();
    assert_eq!(AgentsError::from(spec).to_string(), spec_text);
    // Remote keeps the TargetsError Display, so the SSH-password family
    // still maps to its reviewed credential code.
    let remote = AgentsError::Remote(
        "SSH password for target 'prod' is not available. Open Settings, enter the password \
         for this target, save it, and retry."
            .into(),
    );
    assert_eq!(
        IpcError::from(remote.to_string()).code,
        "credential.ssh_password_unavailable"
    );
}

#[test]
fn settings_errors_keep_their_1x_ipc_codes() {
    assert_ipc(
        SettingsError::ScanDirectoryPathEmpty,
        "Scan directory path cannot be empty",
        INVALID,
    );
    assert_ipc(
        SettingsError::ValueInvalid,
        "setting_value_invalid: The setting value is invalid.",
        INVALID,
    );
    let forbidden = IpcError::from(SettingsError::KeyForbidden.to_string());
    assert_eq!(
        SettingsError::KeyForbidden.to_string(),
        "setting_key_forbidden: This setting cannot be changed through the generic settings API."
    );
    assert_eq!(forbidden.code, "permission.denied");
    assert_eq!(
        forbidden.message,
        "This setting cannot be changed through the generic settings API."
    );
    let protected = SettingsError::ProtectedKey("github_pat".into());
    assert_eq!(
        protected.to_string(),
        "Setting 'github_pat' is managed by secure storage; use the dedicated command instead."
    );
    let ipc = IpcError::from(protected.to_string());
    assert_eq!(ipc.code, UNEXPECTED);
    assert!(!ipc.message.contains("github_pat"));
}

#[test]
fn metadata_dashboard_and_usage_db_errors_pass_the_repository_text_through() {
    for text in [
        CentralMetadataError::from(unique_violation()).to_string(),
        DashboardError::from(unique_violation()).to_string(),
        UsageError::from(unique_violation()).to_string(),
    ] {
        assert_eq!(text, unique_violation().to_string());
        assert_eq!(IpcError::from(text).code, CONFLICT);
    }
}
