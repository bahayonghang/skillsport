use super::*;
use crate::services::central_operation::{
    DeleteManifest, ManagedPath, OperationManifest, UpdateManifest, MANIFEST_VERSION,
};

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
    let result = retry(
        &pool,
        &cache,
        RetryWrites::Apply(vec![item(1), item(0), item(1)]),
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
