//! Its own process because the data directory override is process-wide.
use skillport_core::{db, paths};
use skillport_desktop::{core_state::CoreState, models::central::core_source};

#[tokio::test]
async fn central_source_follows_the_active_database() {
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::new(paths::app_database_path());
    let state = core.get().await.unwrap();
    let local = &state.db;
    db::upsert_skill(
        local,
        &db::Skill {
            id: "local-only".into(),
            uid: "test-uid".into(),
            name: "Local only".into(),
            file_path: dir.path().join("SKILL.md").to_string_lossy().into_owned(),
            description: None,
            canonical_path: None,
            is_central: true,
            source: None,
            content: None,
            scanned_at: "2026-01-01T00:00:00Z".into(),
            fs_created_at: None,
            fs_updated_at: None,
        },
    )
    .await
    .unwrap();
    db::set_setting(
        local,
        "wsl_targets_v1",
        r#"[{
        "id":"wsl-test","label":"Test","distribution":"Ubuntu",
        "remoteHome":"/home/test","remoteOs":"linux","symlinkEnabled":true
    }]"#,
    )
    .await
    .unwrap();
    let read = core_source(core.clone());
    let library = read().await.unwrap();
    assert_eq!(library.target, "local");
    assert_eq!(library.rows[0].skill.id, "local-only");
    use skillport_desktop::models::detail::{load_detail, SkillKey};
    let skill = SkillKey::central("local-only");
    std::fs::write(dir.path().join("SKILL.md"), "---\nname: demo\n---\n# Local").unwrap();
    let detail = load_detail(&core, &skill).await.unwrap();
    assert_eq!(detail.document.markdown, "# Local");
    assert!(detail
        .files
        .unwrap()
        .iter()
        .any(|entry| entry.name == "SKILL.md"));
    db::set_setting(local, "active_target_id_v1", "wsl-test")
        .await
        .unwrap();
    let library = read().await.unwrap();
    assert_eq!(library.target, "wsl-test");
    assert!(
        library.rows.is_empty(),
        "a fresh WSL cache has no local skills"
    );
    assert!(load_detail(&core, &skill).await.is_err());
}
