use super::*;

#[tokio::test]
async fn force_mirror_review_binds_the_whole_plan_before_any_write() {
    let temp = TempDir::new().unwrap();
    let home = temp.path();
    let pool = setup_test_db_with_home(home).await;
    let central = home.join(".skillsmanage/skills");
    let old = central.join("old");
    let tracked = central.join("tracked");
    for (id, dir) in [("old", &old), ("tracked", &tracked)] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), b"---\nname: Original\n---").unwrap();
        db::upsert_skill(&pool, &make_central_skill(id, dir))
            .await
            .unwrap();
        assign_test_repo(&pool, id, &format!("skills/{id}")).await;
    }
    let repository = db::get_skill_repository_assignment(&pool, "old")
        .await
        .unwrap()
        .repository
        .id;
    let request = ForceRepositoryMirrorRequest {
        repository_ids: vec![repository],
        delete_missing: true,
        import_added: true,
        overwrite_tracked: true,
        remove_copy_installations_for_deleted: true,
    };
    let cache = snapshots_cache_with(vec![(
        test_repo(),
        skill_snapshot(vec![
            ("skills/tracked/SKILL.md", b"---\nname: Updated\n---"),
            ("skills/new/SKILL.md", b"---\nname: New\n---"),
        ]),
    )]);
    let client = http_client();
    let cancel = AtomicBool::new(false);
    let run = |mode| {
        force_mirror_central_repositories_with_progress(
            None,
            &pool,
            &ActiveTarget::Local,
            &CentralFs::Local,
            "mirror",
            &cancel,
            None,
            &client,
            &cache,
            SnapshotCachePolicy::UseFresh,
            request.clone(),
            None,
            mode,
        )
    };
    let MirrorOutcome::Preview(first) = run(MirrorMode::Preview).await.unwrap() else {
        panic!()
    };
    assert_eq!(first.updates().collect::<Vec<_>>(), ["tracked"]);
    assert_eq!(first.additions().count(), 1);
    assert_eq!(first.deletions().next().unwrap().skill_id, "old");
    // Same counts, different removal. A regular inventory may have shown zero.
    let replace = |path| {
        cache
            .insert(
                repo_cache_key(&test_repo()),
                pinned_snapshot(skill_snapshot(vec![
                    (path, b"---\nname: Updated\n---"),
                    ("skills/new/SKILL.md", b"---\nname: New\n---"),
                ])),
            )
            .unwrap();
    };
    replace("skills/old/SKILL.md");
    assert!(matches!(
        run(MirrorMode::Confirm(first.clone())).await,
        Err(CentralUpdatesError::SnapshotChanged)
    ));
    assert!(tracked.exists() && old.exists() && !central.join("new").exists());
    replace("skills/tracked/SKILL.md");
    let copy = home.join(".cursor/skills/old");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("SKILL.md"), b"copy").unwrap();
    db::upsert_skill_installation(&pool, &copy_installation("old", "cursor", &copy))
        .await
        .unwrap();
    assert!(matches!(
        run(MirrorMode::Confirm(first)).await,
        Err(CentralUpdatesError::SnapshotChanged)
    ));
    assert!(old.exists() && copy.exists());
    assert_eq!(
        std::fs::read(tracked.join("SKILL.md")).unwrap(),
        b"---\nname: Original\n---"
    );
    assert!(!central.join("new").exists());
    let MirrorOutcome::Preview(next) = run(MirrorMode::Preview).await.unwrap() else {
        panic!()
    };
    assert_eq!(
        next.deletions().next().unwrap().copy_installations[0].agent_id,
        "cursor"
    );
    // Keep the agent and count, replace only the destination.
    let moved = home.join(".cursor/skills/moved");
    std::fs::rename(&copy, &moved).unwrap();
    db::upsert_skill_installation(&pool, &copy_installation("old", "cursor", &moved))
        .await
        .unwrap();
    assert!(matches!(
        run(MirrorMode::Confirm(next)).await,
        Err(CentralUpdatesError::SnapshotChanged)
    ));
    assert!(old.exists() && moved.exists() && !central.join("new").exists());
    std::fs::rename(&moved, &copy).unwrap();
    db::upsert_skill_installation(&pool, &copy_installation("old", "cursor", &copy))
        .await
        .unwrap();
    let MirrorOutcome::Preview(final_plan) = run(MirrorMode::Preview).await.unwrap() else {
        panic!()
    };
    let MirrorOutcome::Applied(result) = run(MirrorMode::Confirm(final_plan)).await.unwrap() else {
        panic!()
    };
    assert_eq!(result.deleted.succeeded.len(), 1);
    assert!(!old.exists() && !copy.exists());
    assert!(central.join("new/SKILL.md").exists());
}
