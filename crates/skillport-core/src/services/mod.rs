//! Service layer: business logic separated from the desktop command shells.
//!
//! Each service module owns the orchestration / domain logic for a slice
//! of functionality. `commands/*` modules call into services and translate
//! results into IPC responses (status, log records, error formatting).

pub mod agents;
pub mod ai_provider;
pub mod ai_tagging;
pub mod bounded_ingestion;
pub mod central_metadata;
pub mod central_mutation;
pub mod central_operation;
pub mod central_skills;
pub mod central_store_location;
pub mod central_updates;
pub mod collections;
pub mod dashboard;
pub mod deep_link;
pub mod exclusive_job;
pub mod github_import;
pub mod installation;
pub mod local_archive_import;
pub mod local_remote_sync;
pub mod marketplace;
pub mod obsidian;
pub mod portable_bundle;
pub mod projects;
pub mod resource_budget;
pub mod rules;
pub mod saved_views;
pub mod scanner;
pub mod serde_helpers;
pub mod settings;
pub mod skill_audit;
pub mod skills_cli;
pub mod startup;
pub mod tag_groups;
pub mod usage;

#[cfg(test)]
mod domain_error_ipc_tests;
