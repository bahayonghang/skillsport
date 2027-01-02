//! Registered operations: the single entry both desktop shells call.
//!
//! One function per registered command (`ipc_registry`), named after it. Each
//! owns the whole operation: request-scoped target resolution, the
//! `OperationRunner` lifecycle (log context, success summary, reviewed
//! failure), the IPC error boundary and the service call. The 1.x Tauri
//! commands are thin adapters over these functions; GPUI models call them
//! through the desktop task bridge. Shell-only inputs arrive as core types:
//! an `Arc<dyn EventSink>` instead of a window handle, a picked path instead
//! of a native dialog.

pub mod agents;
pub mod app_runtime;
pub mod bootstrap;
pub mod central_clear;
pub mod central_metadata;
pub mod central_store_location;
pub mod central_updates;
pub mod collections;
pub mod deep_link;
pub mod fonts;
pub mod github_import;
pub mod linker;
pub mod local_archive_import;
pub mod local_remote_sync;
pub mod logs;
pub mod marketplace;
pub mod obsidian;
pub mod portable_bundle;
pub mod projects;
pub mod rules;
pub mod saved_views;
pub mod scanner;
pub mod settings;
pub mod skill_audit;
pub mod skill_update_inventory;
pub mod skills;
pub mod skills_cli;
pub mod startup;
pub mod tag_groups;
pub mod targets;
pub mod usage;

#[cfg(test)]
mod tests {
    #[test]
    fn operation_modules_do_not_mix_ambient_target_and_db_resolution() {
        fn visit(directory: &std::path::Path, violations: &mut Vec<String>) {
            for entry in std::fs::read_dir(directory).expect("read operations directory") {
                let path = entry.expect("operation directory entry").path();
                if path.is_dir() {
                    visit(&path, violations);
                } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                    let file = std::fs::read_to_string(&path).expect("read operation source");
                    let source = file.split("#[cfg(test)]").next().unwrap_or_default();
                    if source.contains("state.active_target()")
                        && source.contains("state.active_db()")
                    {
                        violations.push(path.display().to_string());
                    }
                }
            }
        }

        let mut violations = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/operations"),
            &mut violations,
        );
        assert!(
            violations.is_empty(),
            "operation modules must resolve one request-scoped TargetContext: {violations:?}"
        );
    }
}
