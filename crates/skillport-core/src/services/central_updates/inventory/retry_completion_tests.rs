use super::*;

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
