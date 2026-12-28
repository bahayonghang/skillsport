use super::*;

async fn import_fixture(home: &Path) -> (DbPool, CentralUpdateSnapshotCache, String) {
    let (pool, cache) = fixture(home, &["owner"]).await;
    let repository_id = db::get_skill_repository_assignment(&pool, "owner")
        .await
        .unwrap()
        .repository
        .id;
    cache
        .insert(
            repo_cache_key(&test_repo()),
            pinned_snapshot(skill_snapshot(vec![
                ("skills/owner/SKILL.md", NEW),
                ("skills/alpha/SKILL.md", b"---\nname: Alpha\n---"),
                ("skills/Beta/SKILL.md", b"---\nname: Beta\n---"),
                ("skills/gamma/SKILL.md", b"---\nname: Gamma\n---"),
                ("skills/omit/SKILL.md", b"---\nname: Omit\n---"),
            ])),
        )
        .unwrap();
    let inventory = refresh_skill_update_inventory_impl(
        &pool,
        &CentralFs::Local,
        None,
        &http_client(),
        &cache,
        scope_repos(vec![&repository_id]),
    )
    .await
    .unwrap();
    assert_eq!(inventory.remote_added.len(), 4);
    // 目标目录已存在但不在数据库中，第二项在实际导入时才会拒绝覆盖。
    std::fs::create_dir(home.join(".skillsmanage/skills/beta")).unwrap();
    (pool, cache, repository_id)
}

#[tokio::test]
async fn shared_addition_fetch_failure_identifies_each_destination_in_the_log() {
    check_shared_addition_failure(
        "source_fetch",
        "github_import.transport_failed",
        "github_import.archive_request",
    )
    .await;
}

#[tokio::test]
async fn corrupt_addition_snapshot_identifies_each_destination_in_the_log() {
    check_shared_addition_failure(
        "fingerprint",
        "central_updates.snapshot_changed",
        "central_updates.snapshot_changed",
    )
    .await;
}

async fn check_shared_addition_failure(phase: &str, code: &str, category: &str) {
    let home = TempDir::new().unwrap();
    let (pool, _, repository_id) = import_fixture(home.path()).await;
    let state = crate::test_support::app_state(pool.clone());
    if phase == "fingerprint" {
        let pending = db::list_pending_additions(&pool)
            .await
            .unwrap()
            .pop()
            .unwrap();
        state
            .central_update_snapshots
            .insert(
                repo_cache_key(&test_repo()),
                CentralUpdateRepositorySnapshot::new(
                    pending.resolved_commit_sha.unwrap(),
                    pending.snapshot_digest.unwrap(),
                    skill_snapshot(vec![("skills/Beta/SKILL.md", OLD)]),
                ),
            )
            .unwrap();
    }
    let selections =
        ["gamma", "omit", "Beta", "gamma"].map(|id| github_import::GitHubSkillImportSelection {
            source_path: format!("skills/{id}"),
            resolution: match id {
                "omit" => github_import::DuplicateResolution::Skip,
                "gamma" => github_import::DuplicateResolution::Rename,
                _ => github_import::DuplicateResolution::Overwrite,
            },
            renamed_skill_id: (id == "gamma").then(|| "renamed-gamma".into()),
        });
    // 缓存未命中时拒绝下载；同身份的缓存内容被改动时应先报指纹冲突。
    let result = INJECT
        .scope(
            Fault::Fetch,
            crate::operations::skill_update_inventory::apply_skill_update_decisions(
                Arc::new(crate::events::NoopEventSink),
                &state,
                "shared-additions".into(),
                SkillUpdateDecisions {
                    import_additions: vec![central_updates::CentralRepositoryAddedSkillSelection {
                        repository_id,
                        selections: selections.into(),
                    }],
                    ..Default::default()
                },
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        result.summary(),
        WriteSummary {
            failed: 2,
            skipped: 1,
            ..Default::default()
        }
    );
    assert!(!home
        .path()
        .join(".skillsmanage/skills/renamed-gamma")
        .exists());
    assert!(!home
        .path()
        .join(".skillsmanage/skills/beta/SKILL.md")
        .exists());
    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let details = page.entries[0].details_json.as_deref().unwrap();
    assert!(!details.contains("skills/"));
    let details: serde_json::Value = serde_json::from_str(details).unwrap();
    assert_eq!(details["failedCount"], 2);
    assert_eq!(details["skippedCount"], 1);
    let items = details["failureItems"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for (index, id) in ["renamed-gamma", "beta"].iter().enumerate() {
        let failure = &result.failures[index];
        assert_eq!(failure.phase.as_deref(), Some(phase));
        assert_eq!(failure.error_code.as_deref(), Some(code));
        assert_eq!(failure.error_category.as_deref(), Some(category));
        assert!(failure.reference.is_none());
        assert_eq!(failure.identifier, *id);
        assert_eq!(items[index]["identifier"], *id);
        assert_eq!(items[index]["errorCode"], code);
        assert_eq!(items[index]["phase"], phase);
    }
}

#[tokio::test]
async fn confirmed_mirror_prunes_only_the_additions_that_actually_committed() {
    let home = TempDir::new().unwrap();
    let (pool, cache, repository_id) = import_fixture(home.path()).await;
    let client = http_client();
    let cancel = AtomicBool::new(false);
    let run = |mode| {
        force_mirror_central_repositories_with_progress(
            None,
            &pool,
            &ActiveTarget::Local,
            &CentralFs::Local,
            "import",
            &cancel,
            None,
            &client,
            &cache,
            SnapshotCachePolicy::UseFresh,
            ForceRepositoryMirrorRequest {
                repository_ids: vec![repository_id.clone()],
                delete_missing: true,
                import_added: true,
                overwrite_tracked: true,
                remove_copy_installations_for_deleted: true,
            },
            None,
            mode,
        )
    };
    let MirrorOutcome::Preview(plan) = run(MirrorMode::Preview).await.unwrap() else {
        panic!()
    };
    let result = run(MirrorMode::Confirm(plan))
        .await
        .unwrap()
        .applied()
        .unwrap();
    assert_eq!(result.failed_items.len(), 1);
    let failed = &result.failed_items[0];
    assert_eq!(failed.source_path.as_deref(), Some("skills/Beta"));
    assert_eq!(
        failed.repository_id.as_deref(),
        Some(repository_id.as_str())
    );
    assert_eq!(failed.skill_id, "beta");
    let diagnostic = &failed.diagnostic;
    assert_eq!(diagnostic.identifier, "beta");
    assert_eq!(diagnostic.step, "import_addition");
    assert_eq!(diagnostic.phase.as_deref(), Some("decision_apply"));
    assert_eq!(
        diagnostic.error_code.as_deref(),
        Some("github_import.target_exists")
    );
    assert_eq!(
        diagnostic.error_category.as_deref(),
        Some("github_import.target_exists")
    );
    assert!(diagnostic.reference.is_none());
    let serialized = serde_json::to_string(failed).unwrap();
    assert!(!serialized.contains("skills/Beta"));
    assert!(!serialized.contains(".skillsmanage"));
    assert!(!diagnostic.error.contains(".skillsmanage"));
    assert_eq!(
        result.summary(),
        WriteSummary {
            succeeded: 4,
            failed: 1,
            ..Default::default()
        }
    );
    let central = home.path().join(".skillsmanage/skills");
    for id in ["alpha", "gamma", "omit"] {
        assert!(central.join(id).join("SKILL.md").is_file());
    }
    assert!(!central.join("beta/SKILL.md").exists());
    let pending = db::list_pending_additions(&pool).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].source_path, "skills/Beta");
}

#[tokio::test]
async fn pinned_import_keeps_commits_and_distinguishes_skips_from_unstarted() {
    let home = TempDir::new().unwrap();
    let (pool, cache, repository_id) = import_fixture(home.path()).await;
    let progress = Arc::new(Mutex::new(Vec::new()));
    let events = progress.clone();
    let selections =
        ["alpha", "Beta", "gamma", "omit"].map(|id| github_import::GitHubSkillImportSelection {
            source_path: format!("skills/{id}"),
            resolution: if id == "omit" {
                github_import::DuplicateResolution::Skip
            } else {
                github_import::DuplicateResolution::Rename
            },
            renamed_skill_id: Some(id.to_string()),
        });
    let result = apply_skill_update_decisions_with_progress(
        None,
        "import",
        &pool,
        &ActiveTarget::Local,
        &CentralFs::Local,
        &AtomicBool::new(false),
        None,
        &http_client(),
        &cache,
        SkillUpdateDecisions {
            import_additions: vec![central_updates::CentralRepositoryAddedSkillSelection {
                repository_id,
                selections: selections.into(),
            }],
            ..Default::default()
        },
        Some(Arc::new(move |event| events.lock().unwrap().push(event))),
    )
    .await
    .unwrap();
    let central = home.path().join(".skillsmanage/skills");
    assert!(central.join("alpha/SKILL.md").is_file());
    assert!(db::get_skill_by_id(&pool, "alpha").await.unwrap().is_some());
    assert!(!central.join("beta/SKILL.md").exists());
    assert!(!central.join("gamma").exists());
    assert!(!central.join("omit").exists());
    assert_eq!(result.imported_skill_ids, ["alpha"]);
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].identifier, "beta");
    assert_eq!(
        result.failures[0].error_code.as_deref(),
        Some("github_import.target_exists")
    );
    assert_eq!(result.failures[0].phase.as_deref(), Some("decision_apply"));
    assert_eq!(
        result.summary(),
        WriteSummary {
            succeeded: 1,
            failed: 1,
            skipped: 1,
            unstarted: 1,
            ..Default::default()
        }
    );
    let pending = db::list_pending_additions(&pool).await.unwrap();
    let mut paths: Vec<_> = pending.iter().map(|row| row.source_path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["skills/Beta", "skills/gamma"]);
    let terminal = progress.lock().unwrap().pop().unwrap();
    assert_eq!(terminal.status, UpdateCenterJobStatus::Partial);
    assert_eq!(
        (
            terminal.succeeded,
            terminal.failed,
            terminal.skipped,
            terminal.unstarted,
            terminal.completed,
            terminal.total
        ),
        (1, 1, 1, 1, 3, 4)
    );
}
