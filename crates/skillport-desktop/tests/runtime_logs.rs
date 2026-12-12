//! One process-wide directory override, installed before any core operation.
use skillport_desktop::{
    core_state::CoreState,
    models::logs::{Filter, RuntimeFile},
};

#[tokio::test]
async fn exact_runtime_evidence_is_independent_of_full_file_export_and_selected_file_clear() {
    let root = tempfile::tempdir().unwrap();
    skillport_core::paths::set_app_data_dir_override(root.path()).unwrap();
    let core = CoreState::new(root.path().join("test.db"));
    let logs = root.path().join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let id = "123e4567-e89b-42d3-a456-426614174000";
    let file = "skillport-2026-08-20.log";
    let other = "skillport-2026-08-19.log";
    let input = format!(
        "{}ERROR skillport::ipc: one event_source=backend source=ipc.failure operation_id={id}\n\
         ERROR skillport::frontend: two event_source=frontend operation_id=\"{id}\"\n\
         INFO skillport::frontend: unlinked operation_id=\"\" source=frontend\n\
         WARN legacy operation_id=unreviewed\n",
        "INFO legacy token=planted\n".repeat(220)
    );
    std::fs::write(logs.join(file), input).unwrap();
    std::fs::write(logs.join(other), "INFO other").unwrap();
    let files = RuntimeFile::list().await.unwrap();
    assert_eq!(files.len(), 2);
    let selected = &files[0];
    assert_eq!(selected.name(), file);
    let tail = selected.read(Filter::default()).await.unwrap();
    assert_eq!((tail.lines.len(), tail.offset, tail.total), (200, 24, 224));
    assert_eq!(tail.lines[197].operation_id.as_deref(), Some(id));
    assert!(tail.lines[198].raw.contains("unlinked"));
    assert!(tail.lines[199].raw.is_empty());
    let filter = Filter {
        id: format!(" {id} "),
        query: " one ".into(),
        source: " ipc.failure ".into(),
        event: "backend".into(),
        level: "error".into(),
        ..Filter::default()
    };
    let result = selected.read(filter).await.unwrap();
    assert_eq!(result.total, 1);
    assert_eq!(result.lines[0].operation_id.as_deref(), Some(id));
    let export = root.path().join("out.log");
    selected.save(&core, export.clone()).await.unwrap();
    let saved = std::fs::read_to_string(export).unwrap();
    assert!(saved.contains("two"));
    assert!(!saved.contains("planted"));
    assert_eq!(selected.clear(&core).await.unwrap(), 1);
    let files = RuntimeFile::list().await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name(), other);
}
