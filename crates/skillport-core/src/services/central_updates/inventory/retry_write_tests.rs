use super::*;
use crate::services::central_operation::{
    DeleteManifest, ManagedPath, OperationManifest, UpdateManifest, MANIFEST_VERSION,
};

#[path = "retry_late_tests.rs"]
mod late;

async fn failed(pool: &DbPool, cache: &CentralUpdateSnapshotCache, fault: Fault) -> WriteReference {
    let result = INJECT
        .scope(fault, apply(pool, cache, vec!["sample".into()]))
        .await;
    result.failures[0].reference.clone().unwrap()
}

async fn evidence(
    pool: &DbPool,
    reference: &WriteReference,
) -> (db::FsDbOperationRow, UpdateManifest) {
    let JournalBinding::Bound(id) = reference.journal() else {
        panic!()
    };
    let row = db::get_fs_db_operation(pool, id).await.unwrap().unwrap();
    let OperationManifest::Update(m) = serde_json::from_str(&row.manifest_json).unwrap() else {
        panic!()
    };
    (row, m)
}

fn disk(m: &UpdateManifest) -> Vec<Option<Vec<u8>>> {
    let mut items = [&m.target, &m.backup, &m.staging]
        .into_iter()
        .chain(m.copies.iter().map(|c| &c.target))
        .map(|p| std::fs::read(Path::new(p).join("SKILL.md")).ok())
        .collect::<Vec<_>>();
    items.push(std::fs::read(&m.marker).ok());
    items
}

#[tokio::test]
async fn conflicting_evidence_blocks_recovery_before_any_mutation() {
    for change in [
        "backup",
        "staging",
        "missing-staging",
        "copy-root",
        "marker",
        "missing-marker",
        "modified",
        "uid",
        "path",
        "repo",
        "upstream",
        "source",
        "gone",
        "unknown",
        "copy",
        "canonical",
        "outside",
        "new-owner",
    ] {
        let home = TempDir::new().unwrap();
        let (pool, mut cache) = fixture(home.path(), &["sample"]).await;
        let copy = home.path().join(".cursor/skills/sample");
        sqlx::query("UPDATE agents SET global_skills_dir = ? WHERE id = 'cursor'")
            .bind(copy.parent().unwrap().to_string_lossy().as_ref())
            .execute(&pool)
            .await
            .unwrap();
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join("SKILL.md"), OLD).unwrap();
        db::upsert_skill_installation(&pool, &copy_installation("sample", "cursor", &copy))
            .await
            .unwrap();
        let fault = if matches!(change, "canonical" | "copy") {
            Fault::CommitUnknown
        } else {
            Fault::Backup
        };
        let reference = failed(&pool, &cache, fault).await;
        let (row, m) = evidence(&pool, &reference).await;
        match change {
            "backup" => {
                std::fs::rename(&m.target, &m.backup).unwrap();
                std::fs::rename(&m.staging, &m.target).unwrap();
                std::fs::write(Path::new(&m.backup).join("SKILL.md"), b"edited").unwrap();
            }
            "staging" => std::fs::write(Path::new(&m.staging).join("SKILL.md"), b"edited").unwrap(),
            "missing-staging" => {
                std::fs::rename(&m.staging, home.path().join("unrelated")).unwrap()
            }
            "copy-root" => {
                sqlx::query(
                    "UPDATE agents SET global_skills_dir = 'unrelated' WHERE id = 'cursor'",
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            "marker" => std::fs::write(&m.marker, b"another").unwrap(),
            "missing-marker" => std::fs::remove_file(&m.marker).unwrap(),
            "modified" | "canonical" => {
                std::fs::write(Path::new(&m.target).join("SKILL.md"), b"edited").unwrap()
            }
            "copy" => std::fs::write(copy.join("SKILL.md"), b"edited").unwrap(),
            "uid" => {
                sqlx::query("UPDATE skills SET uid='replacement' WHERE id='sample'")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            "path" => assign_test_repo(&pool, "sample", "skills/other").await,
            "repo" => assign_alt_repo(&pool, "sample", "skills/sample").await,
            "new-owner" => {
                db::delete_skill_installation(&pool, "sample", "cursor")
                    .await
                    .unwrap();
            }
            "upstream" => {
                let mut snapshot =
                    pinned_snapshot(skill_snapshot(vec![("skills/sample/SKILL.md", NEW)]));
                snapshot.resolved_commit_sha = "c".repeat(40);
                cache
                    .insert(repo_cache_key(&test_repo()), snapshot)
                    .unwrap();
            }
            "source" => {
                cache = snapshots_cache_with(vec![(
                    test_repo(),
                    skill_snapshot(vec![("skills/sample/SKILL.md", OLD)]),
                )])
            }
            "gone" => {
                sqlx::query("DELETE FROM fs_db_operations")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            "unknown" => {
                sqlx::query("UPDATE fs_db_operations SET manifest_version=3")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            "outside" => {
                let mut other = m.clone();
                other.staging = home.path().join("other").to_string_lossy().into();
                sqlx::query("UPDATE fs_db_operations SET manifest_json=?")
                    .bind(serde_json::to_string(&OperationManifest::Update(other)).unwrap())
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            _ => unreachable!(),
        }
        let before = db::get_fs_db_operation(&pool, &row.id).await.unwrap();
        let files = disk(&m);
        let result = retry(&pool, &cache, RetryWrites::Apply(vec![reference])).await;
        assert_eq!(result.summary().failed, 1, "{change}");
        assert!(!result.failed[0]
            .diagnostic
            .reference
            .as_ref()
            .is_some_and(|r| r.can_inspect_holders(73)));
        assert_eq!(disk(&m), files, "{change}");
        assert_eq!(
            db::get_fs_db_operation(&pool, &row.id).await.unwrap(),
            before,
            "{change}"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM fs_db_operations")
                .fetch_one(&pool)
                .await
                .unwrap(),
            i64::from(before.is_some()),
            "{change}"
        );
    }
}

#[tokio::test]
async fn before_journal_requires_the_same_epoch_kind_and_an_uncontested_target() {
    for conflict in [false, true] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample"]).await;
        let original = failed(&pool, &cache, Fault::BeforeJournal).await;
        assert_eq!(original.journal(), &JournalBinding::NotCreated);
        assert!(original.can_retry());
        for (epoch, request) in [
            (74, RetryWrites::Apply(vec![original.clone()])),
            (73, RetryWrites::ConfirmOverwrite(original.clone())),
        ] {
            let result = WriteReference::for_target_epoch(
                epoch,
                retry_writes(
                    &pool,
                    &CentralFs::Local,
                    "stale",
                    &AtomicBool::new(false),
                    None,
                    &http_client(),
                    &cache,
                    SnapshotCachePolicy::UseFresh,
                    request,
                    None,
                ),
            )
            .await;
            assert!(matches!(
                result,
                Err(CentralUpdatesError::InventoryRefreshRequired)
            ));
        }
        assert!(db::list_pending_fs_db_operations(&pool, "local")
            .await
            .unwrap()
            .is_empty());
        let before = if conflict {
            let competing = failed(&pool, &cache, Fault::Backup).await;
            let (row, m) = evidence(&pool, &competing).await;
            Some((row, disk(&m), m))
        } else {
            None
        };
        let result = retry(&pool, &cache, RetryWrites::Apply(vec![original])).await;
        let current =
            std::fs::read(home.path().join(".skillsmanage/skills/sample/SKILL.md")).unwrap();
        if let Some((row, files, m)) = before {
            assert_eq!(result.summary().failed, 1);
            assert_eq!(current, OLD);
            assert_eq!(
                db::get_fs_db_operation(&pool, &row.id)
                    .await
                    .unwrap()
                    .unwrap(),
                row
            );
            assert_eq!(disk(&m), files);
        } else {
            assert_eq!(result.summary().succeeded, 1, "{result:?}");
            assert_eq!(current, NEW);
        }
    }
}

#[tokio::test]
async fn revoked_during_acquisition_cannot_restore_or_write() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["sample"]).await;
    let original = failed(&pool, &cache, Fault::Backup).await;
    let (row, manifest) = evidence(&pool, &original).await;
    let files = disk(&manifest);
    let expired = original.clone();
    let result = WriteReference::for_target_epoch(
        73,
        retry_writes(
            &pool,
            &CentralFs::Local,
            "late",
            &AtomicBool::new(false),
            None,
            &http_client(),
            &cache,
            SnapshotCachePolicy::UseFresh,
            RetryWrites::Apply(vec![original]),
            Some(Arc::new(move |event| {
                if event.phase == UpdateCenterJobPhase::UpdatingSkills {
                    expired.revoke();
                }
            })),
        ),
    )
    .await
    .unwrap();
    assert_eq!(result.summary().failed, 1);
    assert!(!result.failed[0]
        .diagnostic
        .reference
        .as_ref()
        .unwrap()
        .can_retry());
    assert_eq!(
        db::get_fs_db_operation(&pool, &row.id)
            .await
            .unwrap()
            .unwrap(),
        row
    );
    assert_eq!(disk(&manifest), files);
}
#[tokio::test]
async fn old_request_never_resolves_another_update_or_delete() {
    for delete in [false, true] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample"]).await;
        let first = failed(&pool, &cache, Fault::Stage).await;
        assert_eq!(evidence(&pool, &first).await.0.phase, "rolled_back");
        let second = if delete {
            let file = |name| home.path().join(name).to_string_lossy().into_owned();
            let manifest = OperationManifest::Delete(DeleteManifest {
                version: MANIFEST_VERSION,
                operation_id: "another".into(),
                paths: vec![ManagedPath {
                    original: file("missing"),
                    backup: file("backup"),
                    marker: file("marker"),
                    expected_present: false,
                    fingerprint: None,
                }],
            });
            db::insert_fs_db_operation(
                &pool,
                db::NewFsDbOperation {
                    id: "another",
                    batch_id: None,
                    target_id: "local",
                    target_kind: "local",
                    operation_kind: "central_delete",
                    skill_id: "sample",
                    manifest_version: MANIFEST_VERSION,
                    manifest_json: &serde_json::to_string(&manifest).unwrap(),
                    old_fingerprint: None,
                    new_fingerprint: None,
                },
            )
            .await
            .unwrap()
        } else {
            let other = failed(&pool, &cache, Fault::Backup).await;
            evidence(&pool, &other).await.0
        };
        let files = std::fs::read_dir(home.path().join(".skillsmanage/skills"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        let result = retry(&pool, &cache, RetryWrites::Apply(vec![first])).await;
        assert_eq!(result.summary().failed, 1);
        assert_eq!(
            db::get_fs_db_operation(&pool, &second.id)
                .await
                .unwrap()
                .unwrap(),
            second
        );
        assert!(files.iter().all(|p| p.exists()));
    }
}

#[tokio::test]
async fn retry_restores_before_install_and_never_replays_completed_rows() {
    for fault in [
        Fault::Stage,
        Fault::Backup,
        Fault::Install,
        Fault::Restore,
        Fault::Cleanup,
    ] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample"]).await;
        let reference = failed(&pool, &cache, fault).await;
        let (row, m) = evidence(&pool, &reference).await;
        if fault == Fault::Cleanup {
            central_updates::recover_pending_update_operation(&pool, &CentralFs::Local, &row)
                .await
                .unwrap();
        }
        let result = retry(&pool, &cache, RetryWrites::Apply(vec![reference.clone()])).await;
        assert_eq!(result.summary().succeeded, 1, "{fault:?} {result:?}");
        if fault == Fault::Cleanup {
            assert_eq!(result.completed, ["sample"]);
            assert!(result.overwritten.is_empty());
        } else {
            assert!(result.completed.is_empty());
            assert_eq!(result.overwritten[0].skill_id, "sample");
        }
        assert_eq!(
            std::fs::read(Path::new(&m.target).join("SKILL.md")).unwrap(),
            NEW
        );
        assert_eq!(
            db::get_skill_by_id(&pool, "sample")
                .await
                .unwrap()
                .unwrap()
                .uid,
            reference.uid()
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM fs_db_operations")
                .fetch_one(&pool)
                .await
                .unwrap(),
            if fault == Fault::Cleanup { 1 } else { 2 }
        );
        assert!(db::list_pending_fs_db_operations(&pool, "local")
            .await
            .unwrap()
            .is_empty());
        assert!(!reference.is_current("local", 73));
    }
}

#[tokio::test]
async fn explicit_selection_only_obeys_plan_order_and_ignores_other_pending_rows() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["z", "a", "ignored", "never"]).await;
    let first = INJECT
        .scope(
            Fault::Backup,
            apply(
                &pool,
                &cache,
                vec!["z".into(), "a".into(), "ignored".into()],
            ),
        )
        .await;
    let item = |i: usize| first.failures[i].reference.clone().unwrap();
    let (row, m) = evidence(&pool, &item(2)).await;
    let before = disk(&m);
    // 第二项先单独重试且仍失败，再将新引用与未处理的第一项合选。
    let again = INJECT
        .scope(
            Fault::Backup,
            retry(&pool, &cache, RetryWrites::Apply(vec![item(1)])),
        )
        .await;
    let newer = again.failed[0].diagnostic.reference.clone().unwrap();
    assert_ne!(newer.request(), item(0).request());
    let result = retry(
        &pool,
        &cache,
        RetryWrites::Apply(vec![newer.clone(), item(0), newer]),
    )
    .await;
    assert_eq!(
        result
            .overwritten
            .iter()
            .map(|o| o.skill_id.as_str())
            .collect::<Vec<_>>(),
        ["z", "a"]
    );
    assert_eq!(
        db::get_fs_db_operation(&pool, &row.id)
            .await
            .unwrap()
            .unwrap(),
        row
    );
    assert_eq!(disk(&m), before);
    assert_eq!(
        std::fs::read(home.path().join(".skillsmanage/skills/never/SKILL.md")).unwrap(),
        OLD
    );
    assert!(item(2).is_current("local", 73));
}

pub(super) async fn retry(
    pool: &DbPool,
    cache: &CentralUpdateSnapshotCache,
    request: RetryWrites,
) -> ForceSkillUpdateResult {
    WriteReference::for_target_epoch(
        73,
        retry_writes(
            pool,
            &CentralFs::Local,
            "retry",
            &AtomicBool::new(false),
            None,
            &http_client(),
            cache,
            SnapshotCachePolicy::UseFresh,
            request,
            None,
        ),
    )
    .await
    .unwrap()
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
            sqlx::query("UPDATE agents SET global_skills_dir = ? WHERE id = ?")
                .bind(parent.to_string_lossy().as_ref())
                .bind(agent)
                .execute(&pool)
                .await
                .unwrap();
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
        let next = if fault.is_none() {
            std::fs::remove_file(home.path().join(".codex/skills")).unwrap();
            reference.clone()
        } else {
            let attempt = retry(&pool, &cache, RetryWrites::Apply(vec![reference.clone()]));
            let (again, phase, action) = if fault == Some(Fault::Cleanup) {
                (INJECT.scope(Fault::Cleanup, attempt).await, phase, action)
            } else {
                sqlx::query("CREATE TRIGGER block_copies BEFORE UPDATE OF phase ON fs_db_operations WHEN NEW.phase='copies_pending' BEGIN SELECT RAISE(ABORT, 'copy plan blocked'); END")
                    .execute(&pool).await.unwrap();
                let again = attempt.await;
                sqlx::query("DROP TRIGGER block_copies")
                    .execute(&pool)
                    .await
                    .unwrap();
                (again, "copy_refresh", RecoveryAction::ResumeCopies)
            };
            assert_eq!(again.summary().failed, 1);
            let diagnostic = &again.failed[0].diagnostic;
            assert_eq!(diagnostic.phase.as_deref(), Some(phase));
            assert_eq!(diagnostic.commit, Some(CommitState::Committed));
            let next = diagnostic.reference.clone().unwrap();
            assert_eq!(next.action(), action);
            assert_eq!(next.journal(), reference.journal());
            assert_ne!(next.request(), reference.request());
            assert!(!reference.is_current("local", 73));
            next
        };
        let result = retry(
            &pool,
            &CentralUpdateSnapshotCache::default(),
            RetryWrites::Apply(vec![next]),
        )
        .await;
        assert_eq!(result.summary().succeeded, 1, "{result:?}");
        assert!(result.overwritten.is_empty());
        assert_eq!(result.completed, ["sample"]);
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
async fn cleanup_advances_the_installed_baseline_and_keeps_later_checks_actionable() {
    for later_check in [false, true] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample"]).await;
        let scope = || scope_skills(vec!["sample"]);
        let mut previous = get_skill_update_inventory_impl_scoped(&pool, Some(scope()), false)
            .await
            .unwrap()
            .updatable
            .remove(0)
            .state;
        previous
            .latest_remote_hash
            .clone_from(&previous.last_remote_hash);
        previous.status = SkillUpdateStatus::UpToDate;
        db::upsert_skill_update_state(&pool, &previous)
            .await
            .unwrap();
        let reference = failed(&pool, &cache, Fault::Cleanup).await;
        assert_eq!(
            previous.last_remote_hash.as_deref(),
            reference.old_fingerprint()
        );
        let changed = snapshots_cache_with(vec![(
            test_repo(),
            skill_snapshot(vec![(
                "skills/sample/SKILL.md",
                b"---\nname: Later\n---\nlater",
            )]),
        )]);
        if later_check {
            let next = refresh_skill_update_inventory_impl(
                &pool,
                &CentralFs::Local,
                None,
                &http_client(),
                &changed,
                scope(),
            )
            .await
            .unwrap();
            let checked = &next.updatable[0].state;
            previous
                .latest_remote_hash
                .clone_from(&checked.latest_remote_hash);
            previous
                .last_checked_at
                .clone_from(&checked.last_checked_at);
            previous.status = SkillUpdateStatus::UpdateAvailable;
            db::upsert_skill_update_state(&pool, &previous)
                .await
                .unwrap();
        }
        let result = retry(&pool, &changed, RetryWrites::Apply(vec![reference.clone()])).await;
        assert_eq!(result.completed, ["sample"]);
        let installed = db::get_skill_update_states(&pool).await.unwrap().remove(0);
        assert_eq!(
            installed.last_remote_hash.as_deref(),
            reference.new_fingerprint()
        );
        if later_check {
            assert_eq!(installed.latest_remote_hash, previous.latest_remote_hash);
            assert_eq!(installed.last_checked_at, previous.last_checked_at);
            assert_eq!(installed.status, SkillUpdateStatus::UpdateAvailable);
        } else {
            assert_eq!(installed.latest_remote_hash, installed.last_remote_hash);
            assert_eq!(installed.status, SkillUpdateStatus::UpToDate);
        }
        let next = refresh_skill_update_inventory_impl(
            &pool,
            &CentralFs::Local,
            None,
            &http_client(),
            &changed,
            scope(),
        )
        .await
        .unwrap();
        let state = &next.updatable[0].state;
        assert_eq!(state.last_remote_hash, installed.last_remote_hash);
        assert_ne!(state.latest_remote_hash, installed.last_remote_hash);
    }
}

#[tokio::test]
async fn only_finish_the_committed_operation_even_when_upstream_has_changed() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["sample"]).await;
    let failed = INJECT
        .scope(Fault::Cleanup, apply(&pool, &cache, vec!["sample".into()]))
        .await;
    let reference = failed.failures[0].reference.clone().unwrap();
    let JournalBinding::Bound(id) = reference.journal() else {
        panic!()
    };
    let changed = snapshots_cache_with(vec![(
        test_repo(),
        skill_snapshot(vec![(
            "skills/sample/SKILL.md",
            b"---\nname: Later\n---\nlater",
        )]),
    )]);
    let next = refresh_skill_update_inventory_impl(
        &pool,
        &CentralFs::Local,
        None,
        &http_client(),
        &changed,
        scope_skills(vec!["sample"]),
    )
    .await
    .unwrap();
    assert_eq!(next.updatable.len(), 1);
    let result = retry(&pool, &changed, RetryWrites::Apply(vec![reference.clone()])).await;
    assert_eq!(result.summary().succeeded, 1);
    assert_eq!(
        db::get_fs_db_operation(&pool, id)
            .await
            .unwrap()
            .unwrap()
            .phase,
        "completed"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM fs_db_operations")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        std::fs::read(home.path().join(".skillsmanage/skills/sample/SKILL.md")).unwrap(),
        NEW
    );
    assert_eq!(
        get_skill_update_inventory_impl_scoped(&pool, Some(scope_skills(vec!["sample"])), false)
            .await
            .unwrap()
            .updatable[0]
            .state
            .latest_remote_hash,
        next.updatable[0].state.latest_remote_hash
    );
}
