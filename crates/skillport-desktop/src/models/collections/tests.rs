use super::*;

#[tokio::test]
async fn editor_rejects_blank_names_and_wrong_targets_and_persists_normalized_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.sqlite");
    let core = crate::core_state::CoreState::new(path.clone());
    let create = || Change::Save(None, " Library ".into(), " ".into());
    assert!(create().apply(&core, "other").await.is_err());
    assert!(Change::Save(None, "  ".into(), "".into())
        .apply(&core, "local")
        .await
        .is_err());
    assert!(list(&core, "local").await.unwrap().is_empty());
    let id = create()
        .apply(&core, "local")
        .await
        .unwrap()
        .created
        .unwrap();
    let selected = detail(&core, "local", id.clone()).await.unwrap();
    assert_eq!(selected.name, "Library");
    assert!(selected.description.is_none());
    Change::Save(Some(id.clone()), "My library".into(), " Notes ".into())
        .apply(&core, "local")
        .await
        .unwrap();
    let reopened = crate::core_state::CoreState::new(path);
    let edited = list(&reopened, "local").await.unwrap().pop().unwrap();
    assert_eq!(edited.name, "My library");
    assert_eq!(edited.description.as_deref(), Some("Notes"));
    Change::Delete(id).apply(&core, "local").await.unwrap();
    assert!(list(&reopened, "local").await.unwrap().is_empty());
}

async fn seed(dir: &tempfile::TempDir) -> (CoreState, String) {
    let core = CoreState::new(dir.path().join("db.sqlite"));
    let state = core.get().await.unwrap();
    let central = dir.path().join("central");
    skillport_core::test_support::set_agent_dir(&state.db, "central", &central).await;
    skillport_core::test_support::seed_central_skill(
        &state.db,
        &central.join("alpha"),
        "alpha",
        "Example",
    )
    .await;
    let id = Change::Save(None, "Example".into(), "".into())
        .apply(&core, "local")
        .await
        .unwrap()
        .created
        .unwrap();
    (core, id)
}

#[tokio::test]
async fn picker_reports_partial_success_and_removing_membership_preserves_the_skill() {
    let dir = tempfile::tempdir().unwrap();
    let (core, id) = seed(&dir).await;
    let add = || {
        Change::Add(vec![
            (id.clone(), "alpha".into()),
            ("deleted".into(), "alpha".into()),
        ])
    };
    let report = add().apply(&core, "local").await.unwrap();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.succeeded, 1);
    assert_eq!(
        detail(&core, "local", id.clone()).await.unwrap().skills[0].id,
        "alpha"
    );
    Change::Remove(id.clone(), "alpha".into())
        .apply(&core, "local")
        .await
        .unwrap();
    assert!(detail(&core, "local", id.clone())
        .await
        .unwrap()
        .skills
        .is_empty());
    assert_eq!(add().apply(&core, "local").await.unwrap().succeeded, 1);
}

#[tokio::test]
async fn exported_json_round_trips_and_import_skips_unknown_ids_but_rejects_bad_files() {
    let dir = tempfile::tempdir().unwrap();
    let (core, id) = seed(&dir).await;
    Change::Add(vec![(id.clone(), "alpha".into())])
        .apply(&core, "local")
        .await
        .unwrap();
    let path = dir.path().join("collection.json");
    Change::Export(id, path.clone())
        .apply(&core, "local")
        .await
        .unwrap();
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["skills"], serde_json::json!(["alpha"]));
    json["skills"] = serde_json::json!(["alpha", "missing"]);
    json["name"] = serde_json::json!("Imported");
    std::fs::write(&path, json.to_string()).unwrap();
    let imported = Change::Import(path.clone())
        .apply(&core, "local")
        .await
        .unwrap()
        .created
        .unwrap();
    let selected = detail(&core, "local", imported).await.unwrap();
    assert_eq!(selected.name, "Imported");
    assert_eq!(selected.skills.len(), 1);
    assert_eq!(selected.skills[0].id, "alpha");
    json["name"] = serde_json::json!(" ");
    for text in [json.to_string(), "{".to_string()] {
        std::fs::write(&path, text).unwrap();
        assert!(Change::Import(path.clone())
            .apply(&core, "local")
            .await
            .is_err());
    }
    assert_eq!(list(&core, "local").await.unwrap().len(), 2);
}

#[tokio::test]
async fn batch_install_reports_failed_pairs_even_when_the_operation_returns_ok() {
    let dir = tempfile::tempdir().unwrap();
    let (core, id) = seed(&dir).await;
    let state = core.get().await.unwrap();
    let root = dir.path().join("fixture-skills");
    let mut agent = skillport_core::db::get_agent_by_id(&state.db, "claude-code")
        .await
        .unwrap()
        .unwrap();
    agent.id = "fixture".into();
    agent.global_skills_dir = root.to_string_lossy().into_owned();
    agent.is_builtin = false;
    skillport_core::db::insert_custom_agent(&state.db, &agent)
        .await
        .unwrap();
    Change::Add(vec![(id.clone(), "alpha".into())])
        .apply(&core, "local")
        .await
        .unwrap();
    assert!(Change::Install(id.clone(), vec![])
        .apply(&core, "local")
        .await
        .is_err());
    let install = || Change::Install(id.clone(), vec!["fixture".into(), "missing".into()]);
    assert!(install().apply(&core, "another").await.is_err());
    assert!(!root.exists());
    let result = install().apply(&core, "local").await.unwrap();
    assert_eq!(result.succeeded, 1, "{:?}", result.failed);
    assert_eq!(result.failed, ["alpha:missing"]);
    assert!(root.join("alpha/SKILL.md").exists());
}
