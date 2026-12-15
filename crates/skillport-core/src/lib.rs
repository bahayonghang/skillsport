//! SkillPort domain core: services, database, paths, targets, secrets, CLI API,
//! operation logs, and the command policy table.
//!
//! This crate must not depend on `tauri*` or `gpui*` crates. The 2.0 GPUI
//! desktop shell (`skillport-desktop`) and `skillport-cli` depend on it.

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
