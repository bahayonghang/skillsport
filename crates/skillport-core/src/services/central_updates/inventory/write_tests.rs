use super::*;

const OLD: &[u8] = b"---\nname: Old\n---\nold";
const NEW: &[u8] = b"---\nname: New\n---\nnew";

async fn fixture(home: &Path, ids: &[&str]) -> (DbPool, CentralUpdateSnapshotCache) {
    let pool = setup_test_db_with_home(home).await;
    let mut files = HashMap::new();
    for id in ids {
        let dir = home.join(".skillsmanage/skills").join(id);
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(dir.join("SKILL.md"), OLD).unwrap();
        db::upsert_skill(&pool, &make_central_skill(id, &dir))
            .await
            .unwrap();
        assign_test_repo(&pool, id, &format!("skills/{id}")).await;
        files.insert(format!("skills/{id}/SKILL.md"), NEW.to_vec());
    }
    let cache = snapshots_cache_with(vec![(test_repo(), GitHubRepoSnapshot { files })]);
    let inventory = refresh_skill_update_inventory_impl(
        &pool,
        &CentralFs::Local,
        None,
        &http_client(),
        &cache,
        scope_skills(ids.to_vec()),
    )
    .await
    .unwrap();
    assert_eq!(inventory.updatable.len(), ids.len());
    (pool, cache)
}

#[tokio::test]
async fn known_additions_share_one_failure_reason_but_settle_individually() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["owner"]).await;
    let repo = db::get_skill_repository_assignment(&pool, "owner")
        .await
        .unwrap()
        .repository
        .id;
    let progress = Arc::new(Mutex::new(Vec::new()));
    let events = progress.clone();
    let selections =
        ["one", "two", "two", "skip"].map(|id| github_import::GitHubSkillImportSelection {
            source_path: format!("skills/{id}"),
            resolution: if id == "skip" {
                github_import::DuplicateResolution::Skip
            } else {
                github_import::DuplicateResolution::Overwrite
            },
            renamed_skill_id: None,
        });
    let result = apply_skill_update_decisions_with_progress(
        None,
        "add",
        &pool,
        &ActiveTarget::Local,
        &CentralFs::Local,
        &AtomicBool::new(false),
        None,
        &http_client(),
        &cache,
        SkillUpdateDecisions {
            import_additions: vec![central_updates::CentralRepositoryAddedSkillSelection {
                repository_id: repo,
                selections: selections.into(),
            }],
            ..Default::default()
        },
        Some(Arc::new(move |event| events.lock().unwrap().push(event))),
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
    assert!(result
        .failures
        .iter()
        .all(|failure| failure.error_code.as_deref()
            == Some("central_updates.inventory_refresh_required")
            && failure.reference.is_none()));
    let terminal = progress.lock().unwrap().pop().unwrap();
    assert_eq!(terminal.status, UpdateCenterJobStatus::Partial);
    assert_eq!(
        (
            terminal.succeeded,
            terminal.failed,
            terminal.skipped,
            terminal.completed,
            terminal.total
        ),
        (0, 2, 1, 3, 3)
    );
}

use central_updates::write_fault::{Fault, INJECT};

async fn apply(
    pool: &DbPool,
    cache: &CentralUpdateSnapshotCache,
    ids: Vec<String>,
) -> SkillUpdateApplyResult {
    WriteReference::for_target_epoch(
        73,
        apply_skill_update_decisions_impl(
            None,
            "opaque",
            pool,
            &ActiveTarget::Local,
            &CentralFs::Local,
            &AtomicBool::new(false),
            None,
            &http_client(),
            cache,
            SkillUpdateDecisions {
                updates: ids,
                ..Default::default()
            },
        ),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn precommit_faults_keep_original_step_and_in_memory_authority() {
    for (fault, phase, action) in [
        (Fault::Fetch, "source_fetch", RecoveryAction::Recheck),
        (Fault::Stage, "stage", RecoveryAction::Retry),
        (Fault::Fingerprint, "fingerprint", RecoveryAction::Recheck),
        (Fault::Backup, "backup_rename", RecoveryAction::Retry),
        (Fault::Install, "install_new", RecoveryAction::Retry),
        (Fault::Restore, "restore_backup", RecoveryAction::Recover),
    ] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample"]).await;
        let id = db::get_skill_by_id(&pool, "sample")
            .await
            .unwrap()
            .unwrap()
            .uid;
        let result = INJECT
            .scope(fault, apply(&pool, &cache, vec!["sample".into()]))
            .await;
        assert_eq!(result.summary().status(), UpdateCenterJobStatus::Failed);
        let failure = &result.failures[0];
        assert_eq!(failure.phase.as_deref(), Some(phase));
        assert_ne!(
            failure.error_code.as_deref(),
            Some("central_updates.update_failed")
        );
        assert!(failure.error_category.is_some());
        assert_eq!(failure.commit, Some(CommitState::NotCommitted));
        let reference = failure.reference.as_ref().unwrap();
        assert_eq!(reference.action(), action);
        assert_eq!(reference.uid(), id);
        assert!(reference.is_current("local", 73));
        assert!(!reference.is_current("local", 74));
        assert_eq!(reference.source_path(), Some("skills/sample"));
        let path = home.path().join(".skillsmanage/skills/sample/SKILL.md");
        if fault == Fault::Restore {
            assert_eq!(failure.original_phase.as_deref(), Some("install_new"));
            assert!(!failure.old_version_verified);
            assert!(!path.exists());
        } else {
            assert_eq!(std::fs::read(&path).unwrap(), OLD);
        }
        let encoded = serde_json::to_string(failure).unwrap();
        assert!(!encoded.contains("redaction-test"));
        assert!(!encoded.contains(&reference.request().to_string()));
        assert!(!encoded.contains("skills/sample"));
        if fault == Fault::Fetch {
            assert_eq!(reference.journal(), &JournalBinding::NotCreated);
            assert!(reference.version().is_none());
        } else {
            let JournalBinding::Bound(operation) = reference.journal() else {
                panic!("missing operation")
            };
            assert!(!encoded.contains(operation));
            let row = db::get_fs_db_operation(&pool, operation)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                reference.version(),
                Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            );
            assert_eq!(reference.old_fingerprint(), row.old_fingerprint.as_deref());
            assert_eq!(reference.new_fingerprint(), row.new_fingerprint.as_deref());
        }
        reference.revoke();
        assert_eq!(reference.action(), RecoveryAction::Recheck);
        assert!(!reference.is_current("local", 73));
    }
}

#[tokio::test]
async fn commit_unknown_copy_pending_and_cleanup_record_exact_completion() {
    for (fault, phase, commit, flags, action) in [
        (
            Some(Fault::CommitUnknown),
            "commit_unknown",
            CommitState::Unknown,
            [false, false],
            RecoveryAction::Recover,
        ),
        (
            None,
            "copy_refresh",
            CommitState::Committed,
            [true, false],
            RecoveryAction::ResumeCopies,
        ),
        (
            Some(Fault::Cleanup),
            "result_finalization",
            CommitState::Committed,
            [true, true],
            RecoveryAction::FinishCleanup,
        ),
    ] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample"]).await;
        for agent in ["cursor", "codex"] {
            let parent = home.path().join(format!(".{agent}/skills"));
            let dir = parent.join("sample");
            if agent == "codex" && fault.is_none() {
                std::fs::create_dir_all(parent.parent().unwrap()).unwrap();
                std::fs::write(&parent, b"blocked").unwrap();
            } else {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("SKILL.md"), OLD).unwrap();
            }
            db::upsert_skill_installation(&pool, &copy_installation("sample", agent, &dir))
                .await
                .unwrap();
        }
        sqlx::query("CREATE TABLE writes (id TEXT)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE TRIGGER track_commit AFTER UPDATE OF phase ON fs_db_operations WHEN NEW.phase='db_committed' BEGIN INSERT INTO writes VALUES (NEW.id); END").execute(&pool).await.unwrap();
        let write = apply(&pool, &cache, vec!["sample".into()]);
        let result = match fault {
            Some(f) => INJECT.scope(f, write).await,
            None => write.await,
        };
        assert_eq!(
            result.summary(),
            WriteSummary {
                failed: 1,
                ..Default::default()
            }
        );
        let failure = &result.failures[0];
        assert_eq!(failure.phase.as_deref(), Some(phase));
        assert_eq!(failure.commit, Some(commit));
        let reference = failure.reference.as_ref().unwrap();
        assert_eq!(reference.action(), action);
        let JournalBinding::Bound(id) = reference.journal() else {
            panic!("missing operation")
        };
        let row = db::get_fs_db_operation(&pool, id).await.unwrap().unwrap();
        assert_eq!(
            row.phase,
            if commit == CommitState::Unknown {
                "db_committed"
            } else {
                "copies_pending"
            }
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM writes")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            std::fs::read(home.path().join(".skillsmanage/skills/sample/SKILL.md")).unwrap(),
            NEW
        );
        let crate::services::central_operation::OperationManifest::Update(manifest) =
            serde_json::from_str(&row.manifest_json).unwrap()
        else {
            panic!("not update")
        };
        assert_eq!(manifest.copies.len(), 2);
        for (agent, done) in ["cursor", "codex"].into_iter().zip(flags) {
            let path = home.path().join(format!(".{agent}/skills/sample"));
            let projection = manifest
                .copies
                .iter()
                .find(|p| Path::new(&p.target) == path)
                .unwrap();
            assert_eq!(projection.completed, done);
            if done {
                assert_eq!(std::fs::read(path.join("SKILL.md")).unwrap(), NEW);
            }
        }
        let cursor = home.path().join(".cursor/skills/sample");
        let untouched = cursor.join("keep-empty");
        if flags[0] {
            std::fs::create_dir(&untouched).unwrap();
        }
        if fault.is_none() {
            std::fs::remove_file(home.path().join(".codex/skills")).unwrap();
        }
        let result = retry_write::retry(
            &pool,
            &CentralUpdateSnapshotCache::default(),
            RetryWrites::Apply(vec![reference.clone()]),
        )
        .await;
        assert_eq!(result.summary().succeeded, 1, "{result:?}");
        assert!(!result.overwritten[0].bytes_changed);
        if flags[0] {
            assert!(untouched.is_dir());
        }
        for agent in ["cursor", "codex"] {
            assert_eq!(
                std::fs::read(home.path().join(format!(".{agent}/skills/sample/SKILL.md")))
                    .unwrap(),
                NEW
            );
        }
        let row = db::get_fs_db_operation(&pool, id).await.unwrap().unwrap();
        assert_eq!(row.phase, "completed");
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM writes")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM fs_db_operations")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            db::get_skill_installations(&pool, "sample")
                .await
                .unwrap()
                .len(),
            2
        );
        assert!(get_skill_update_inventory_impl_scoped(
            &pool,
            Some(scope_skills(vec!["sample"])),
            false
        )
        .await
        .unwrap()
        .updatable
        .is_empty());
    }
}

#[tokio::test]
async fn cancellation_after_staging_preserves_two_settled_items() {
    let home = TempDir::new().unwrap();
    let ids = ["a1", "b2", "c3"];
    let (pool, cache) = fixture(home.path(), &ids).await;
    let events = Arc::new(Mutex::new(Vec::new()));
    let copy = events.clone();
    let result = INJECT
        .scope(
            Fault::CancelAfterSecond,
            apply_skill_update_decisions_with_progress(
                None,
                "cancel",
                &pool,
                &ActiveTarget::Local,
                &CentralFs::Local,
                &AtomicBool::new(false),
                None,
                &http_client(),
                &cache,
                SkillUpdateDecisions {
                    updates: ids.map(String::from).into(),
                    ..Default::default()
                },
                Some(Arc::new(move |p| copy.lock().unwrap().push(p))),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        result.summary(),
        WriteSummary {
            succeeded: 2,
            unstarted: 1,
            cancelled: true,
            ..Default::default()
        }
    );
    let terminal = events.lock().unwrap().pop().unwrap();
    assert_eq!(terminal.status, UpdateCenterJobStatus::Cancelled);
    assert_eq!(
        (
            terminal.succeeded,
            terminal.failed,
            terminal.skipped,
            terminal.unstarted
        ),
        (2, 0, 0, 1)
    );
    for id in ids {
        assert_eq!(
            std::fs::read(
                home.path()
                    .join(format!(".skillsmanage/skills/{id}/SKILL.md"))
            )
            .unwrap(),
            if id == "c3" { OLD } else { NEW }
        );
    }
}

#[tokio::test]
async fn common_fetch_keeps_every_affected_item_and_each_reference_even_after_truncation() {
    for count in [3, 51] {
        let home = TempDir::new().unwrap();
        let ids = (0..count)
            .rev()
            .map(|i| format!("skill-{i:02}"))
            .collect::<Vec<_>>();
        let (pool, cache) = fixture(
            home.path(),
            &ids.iter().map(String::as_str).collect::<Vec<_>>(),
        )
        .await;
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let result = INJECT
            .scope(
                Fault::Fetch,
                apply_skill_update_decisions_with_progress(
                    None,
                    "many",
                    &pool,
                    &ActiveTarget::Local,
                    &CentralFs::Local,
                    &AtomicBool::new(false),
                    None,
                    &http_client(),
                    &cache,
                    SkillUpdateDecisions {
                        updates: ids.clone(),
                        ..Default::default()
                    },
                    Some(Arc::new(move |p| sink.lock().unwrap().push(p))),
                ),
            )
            .await
            .unwrap();
        assert_eq!(
            result.summary(),
            WriteSummary {
                failed: count,
                ..Default::default()
            }
        );
        let terminal = events.lock().unwrap().pop().unwrap();
        assert_eq!(terminal.status, UpdateCenterJobStatus::Failed);
        assert_eq!(
            (terminal.failed, terminal.completed, terminal.total),
            (count, count, count)
        );
        for (i, f) in result.failures.iter().enumerate() {
            let r = f.reference.as_ref().unwrap();
            assert_eq!(
                (r.index(), r.skill(), f.phase.as_deref()),
                (i, ids[i].as_str(), Some("source_fetch"))
            );
            assert_eq!(r.action(), RecoveryAction::Recheck);
            assert_eq!(f.error_code, result.failures[0].error_code);
        }
    }
}

#[tokio::test]
async fn equal_display_labels_cannot_authorize_each_other_or_a_new_request() {
    let home = TempDir::new().unwrap();
    let ids = ["sk-privateskillone", "sk-privateskilltwo"];
    let (pool, cache) = fixture(home.path(), &ids).await;
    let result = INJECT
        .scope(
            Fault::Stage,
            apply(&pool, &cache, ids.map(String::from).into()),
        )
        .await;
    assert_eq!(result.failures.len(), 2);
    assert!(result.failures.iter().all(|f| f.identifier == "batch"));
    let a = result.failures[0].reference.as_ref().unwrap();
    let b = result.failures[1].reference.as_ref().unwrap();
    assert_ne!(a.uid(), b.uid());
    assert_ne!(a.journal(), b.journal());
    assert_eq!(a.request(), b.request());
    a.revoke();
    assert!(b.is_current("local", 73));
    assert_eq!(b.action(), RecoveryAction::Retry);
    let old = b.old_fingerprint().unwrap().to_owned();
    let encoded = serde_json::to_string(&result).unwrap();
    let roundtrip: SkillUpdateApplyResult = serde_json::from_str(&encoded).unwrap();
    assert!(roundtrip.failures.iter().all(|f| f.reference.is_none()));
    let new = apply(&pool, &cache, ids.map(String::from).into()).await;
    assert_eq!(new.updated_skill_ids, ids);
    let JournalBinding::Bound(id) = b.journal() else {
        panic!()
    };
    assert_eq!(
        db::get_fs_db_operation(&pool, id)
            .await
            .unwrap()
            .unwrap()
            .phase,
        "rolled_back"
    );
    assert_eq!(b.old_fingerprint(), Some(old.as_str()));
    assert_ne!(b.new_fingerprint(), b.old_fingerprint());
}

#[tokio::test]
async fn failed_pruning_does_not_rewrite_success_or_grant_an_item_retry() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["sample"]).await;
    sqlx::query("CREATE TRIGGER stop_prune BEFORE DELETE ON skill_update_inventory_entries BEGIN SELECT RAISE(ABORT,'private'); END").execute(&pool).await.unwrap();
    let result = apply(&pool, &cache, vec!["sample".into()]).await;
    assert_eq!(
        result.summary(),
        WriteSummary {
            succeeded: 1,
            batch_failed: true,
            ..Default::default()
        }
    );
    assert_eq!(result.summary().status(), UpdateCenterJobStatus::Partial);
    let reason = &result.remainder.batch_failures[0];
    assert!(reason.reference.is_none() && reason.identifier.is_empty());
    assert_eq!(reason.phase.as_deref(), Some("result_finalization"));
    assert!(!serde_json::to_string(&result).unwrap().contains("private"));
    assert_eq!(
        std::fs::read(home.path().join(".skillsmanage/skills/sample/SKILL.md")).unwrap(),
        NEW
    );
}

#[tokio::test]
async fn journal_insert_failure_cannot_grant_retry() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["sample"]).await;
    sqlx::query("CREATE TRIGGER stop_journal BEFORE INSERT ON fs_db_operations BEGIN SELECT RAISE(ABORT,'private'); END").execute(&pool).await.unwrap();
    let result = apply(&pool, &cache, vec!["sample".into()]).await;
    let r = result.failures[0].reference.as_ref().unwrap();
    assert_eq!(r.journal(), &JournalBinding::Unknown);
    assert_eq!(r.action(), RecoveryAction::Recheck);
    assert!(!serde_json::to_string(&result).unwrap().contains("private"));
}

#[tokio::test]
async fn mirror_partial_import_keeps_skips_and_failed_overwrites_keep_preview_authority() {
    for fault in [Fault::Backup, Fault::MirrorImports] {
        let home = TempDir::new().unwrap();
        let (pool, _) = fixture(home.path(), &["sample"]).await;
        let repo = db::get_skill_repository_assignment(&pool, "sample")
            .await
            .unwrap()
            .repository
            .id;
        let cache = snapshots_cache_with(vec![(
            test_repo(),
            skill_snapshot(vec![
                ("skills/sample/SKILL.md", NEW),
                (
                    "skills/kept-new/SKILL.md",
                    b"---\nname: Added Kept\n---\nkept",
                ),
                (
                    "skills/rejected/SKILL.md",
                    b"---\nname: Added Rejected\n---\nrejected",
                ),
            ]),
        )]);
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let result = INJECT
            .scope(
                fault,
                force_mirror_central_repositories_with_progress(
                    None,
                    &pool,
                    &ActiveTarget::Local,
                    &CentralFs::Local,
                    "mirror",
                    &AtomicBool::new(false),
                    None,
                    &http_client(),
                    &cache,
                    SnapshotCachePolicy::UseFresh,
                    ForceRepositoryMirrorRequest {
                        repository_ids: vec![repo],
                        delete_missing: false,
                        import_added: fault == Fault::MirrorImports,
                        overwrite_tracked: true,
                        remove_copy_installations_for_deleted: false,
                    },
                    Some(Arc::new(move |p| sink.lock().unwrap().push(p))),
                    MirrorMode::Legacy,
                ),
            )
            .await
            .unwrap()
            .applied()
            .unwrap();
        let terminal = events.lock().unwrap().pop().unwrap();
        let f = &result.failed_items[0].diagnostic;
        if fault == Fault::Backup {
            assert_eq!(f.step, "mirror");
            assert_eq!(f.phase.as_deref(), Some("backup_rename"));
            assert_eq!(
                f.reference.as_ref().unwrap().action(),
                RecoveryAction::Preview
            );
            assert_eq!(terminal.status, UpdateCenterJobStatus::Failed);
        } else {
            assert_eq!(f.identifier, "rejected", "{result:?}");
            assert_eq!(
                result.summary(),
                WriteSummary {
                    succeeded: 1,
                    skipped: 1,
                    failed: 1,
                    ..Default::default()
                }
            );
            assert_eq!(f.step, "import_addition");
            assert_eq!(terminal.status, UpdateCenterJobStatus::Partial);
            assert_eq!(
                (terminal.succeeded, terminal.failed, terminal.skipped),
                (1, 1, 1)
            );
        }
    }
}

#[tokio::test]
async fn operation_keeps_only_safe_item_evidence_after_recovery() {
    use crate::events::{CoreEvent, RecordingEventSink};
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["sample"]).await;
    let mut state = crate::test_support::app_state(pool.clone());
    state.central_update_snapshots = cache;
    let events = Arc::new(RecordingEventSink::default());
    let result = WriteReference::for_target_epoch(
        5,
        INJECT.scope(
            Fault::Backup,
            crate::operations::skill_update_inventory::apply_skill_update_decisions(
                events.clone(),
                &state,
                "session-write".into(),
                SkillUpdateDecisions {
                    updates: vec!["sample".into()],
                    ..Default::default()
                },
            ),
        ),
    )
    .await
    .unwrap();
    let reference = result.failures[0].reference.as_ref().unwrap();
    assert!(reference.is_current("local", 5));
    let JournalBinding::Bound(id) = reference.journal() else {
        panic!("no journal")
    };
    let events = events.events();
    let Some(CoreEvent::UpdateCenterJobProgress(terminal)) = events.last() else {
        panic!("no terminal progress")
    };
    assert_eq!(terminal.status, UpdateCenterJobStatus::Failed);
    assert_eq!(
        (terminal.failed, terminal.skipped, terminal.succeeded),
        (1, 0, 0)
    );
    let retry = apply(
        &pool,
        &state.central_update_snapshots,
        vec!["sample".into()],
    )
    .await;
    assert_eq!(retry.updated_skill_ids, ["sample"]);
    assert_eq!(
        db::get_fs_db_operation(&pool, id)
            .await
            .unwrap()
            .unwrap()
            .phase,
        "rolled_back"
    );
    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let raw = page.entries[0].details_json.as_deref().unwrap();
    let details: serde_json::Value = serde_json::from_str(raw).unwrap();
    assert_eq!(details["failureItems"][0]["phase"], "backup_rename");
    for sensitive in [
        id.as_str(),
        reference.uid(),
        reference.old_fingerprint().unwrap(),
        reference.new_fingerprint().unwrap(),
        &reference.request().to_string(),
        "skills/sample",
        "manifest_json",
        "session-write",
    ] {
        assert!(!raw.contains(sensitive));
    }
}

#[tokio::test]
async fn confirmed_mirror_fetch_failure_counts_the_preview_without_executing_it() {
    let home = TempDir::new().unwrap();
    let (pool, _) = fixture(home.path(), &["sample", "gone"]).await;
    let repo = db::get_skill_repository_assignment(&pool, "sample")
        .await
        .unwrap()
        .repository
        .id;
    let request = ForceRepositoryMirrorRequest {
        repository_ids: vec![repo],
        delete_missing: true,
        import_added: true,
        overwrite_tracked: true,
        remove_copy_installations_for_deleted: true,
    };
    let cache = snapshots_cache_with(vec![(
        test_repo(),
        skill_snapshot(vec![
            ("skills/sample/SKILL.md", NEW),
            ("skills/added/SKILL.md", b"---\nname: Fresh\n---\nadded"),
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
    let MirrorOutcome::Preview(plan) = run(MirrorMode::Preview).await.unwrap() else {
        panic!()
    };
    let result = INJECT
        .scope(Fault::Fetch, run(MirrorMode::Confirm(plan.clone())))
        .await
        .unwrap()
        .applied()
        .unwrap();
    assert_eq!(
        result.summary(),
        WriteSummary {
            failed: 3,
            ..Default::default()
        }
    );
    assert_eq!(
        result
            .failed_items
            .iter()
            .map(|f| (f.skill_id.as_str(), f.diagnostic.step.as_str()))
            .collect::<Vec<_>>(),
        [
            ("sample", "mirror"),
            ("added", "import_addition"),
            ("gone", "delete_missing")
        ]
    );
    assert!(result
        .failed_items
        .iter()
        .all(|f| f.diagnostic.phase.as_deref() == Some("source_fetch")
            && f.diagnostic.reference.is_none()));
    let root = home.path().join(".skillsmanage/skills");
    assert_eq!(std::fs::read(root.join("sample/SKILL.md")).unwrap(), OLD);
    assert!(root.join("gone").exists() && !root.join("added").exists());
    cancel.store(true, Ordering::SeqCst);
    let stopped = run(MirrorMode::Confirm(plan))
        .await
        .unwrap()
        .applied()
        .unwrap();
    assert_eq!(
        stopped.summary(),
        WriteSummary {
            unstarted: 3,
            cancelled: true,
            ..Default::default()
        }
    );
}

#[tokio::test]
async fn rollback_preflights_backup_before_removing_new_target() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["sample"]).await;
    let failed = INJECT
        .scope(Fault::Backup, apply(&pool, &cache, vec!["sample".into()]))
        .await;
    let JournalBinding::Bound(id) = failed.failures[0].reference.as_ref().unwrap().journal() else {
        panic!()
    };
    let row = db::get_fs_db_operation(&pool, id).await.unwrap().unwrap();
    let crate::services::central_operation::OperationManifest::Update(m) =
        serde_json::from_str(&row.manifest_json).unwrap()
    else {
        panic!()
    };
    std::fs::rename(&m.target, &m.backup).unwrap();
    std::fs::rename(&m.staging, &m.target).unwrap();
    std::fs::write(Path::new(&m.backup).join("SKILL.md"), b"edited").unwrap();
    assert!(CentralFs::Local
        .rollback_operation_update(
            &m,
            crate::services::central_operation::OperationPhase::FsStaged
        )
        .await
        .is_err());
    assert_eq!(
        std::fs::read(Path::new(&m.target).join("SKILL.md")).unwrap(),
        NEW
    );
    assert_eq!(
        std::fs::read(Path::new(&m.backup).join("SKILL.md")).unwrap(),
        b"edited"
    );
    assert_eq!(std::fs::read_to_string(m.marker).unwrap(), *id);
}
#[path = "retry_write_tests.rs"]
mod retry_write;
#[cfg(windows)]
#[path = "write_windows_tests.rs"]
mod windows;
