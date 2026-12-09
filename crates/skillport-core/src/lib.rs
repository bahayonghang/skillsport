//! SkillPort domain core: services, database, paths, targets, secrets, CLI API,
//! operation logs, and the command policy table.
//!
//! This crate must not depend on `tauri*` or `gpui*` crates. Desktop shells
//! (the 1.x Tauri shell, the 2.0 GPUI desktop) and `skillport-cli` depend on it.

pub mod central_migration;
pub mod cli_api;
pub mod db;
pub mod events;
pub mod fs_util;
mod hashing;
pub mod http_identity;
pub mod ipc_error;
pub mod ipc_registry;
pub mod logging;
pub mod observability;
pub mod operation_log;
pub mod operation_runner;
pub mod operations;
pub mod paths;
pub mod redaction;
pub mod runtime;
pub mod secrets;
pub mod services;
pub mod skill_time;
pub mod state;
pub mod targets;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use operation_runner::OperationRunner;
pub use services::central_updates::CentralUpdateSnapshotCache;
pub use state::{AiTagJobRegistry, AppState};

#[cfg(test)]
mod feature_unification_tests {
    /// The shipped 1.x binaries build serde_json without `preserve_order`, so
    /// maps serialize with sorted keys. gpui-pre enables `preserve_order`; if
    /// a test invocation selects skillport-desktop together with this crate,
    /// Cargo unifies the feature in and this assertion fails. Run the desktop
    /// crate in its own invocation (see scripts/check/run-ci.mjs).
    #[test]
    fn serde_json_maps_keep_the_sorted_key_order_of_the_shipped_binaries() {
        let value = serde_json::json!({ "b": 1, "a": { "d": 2, "c": 3 } });
        assert_eq!(value.to_string(), r#"{"a":{"c":3,"d":2},"b":1}"#);
    }
}
