use super::*;
use central_updates::fs::{
    fake_remote_update_filesystems, sha256_hex, CentralSkillWrite, RemoteSkillFile,
};
use central_updates::types::{GitHubUpdateSource, PreparedSkillUpdate};

async fn install_copy(pool: &DbPool, home: &Path, agent: &str) -> std::path::PathBuf {
    let parent = home.join(format!(".{agent}/skills"));
    sqlx::query("UPDATE agents SET global_skills_dir = ? WHERE id = ?")
        .bind(parent.to_string_lossy().as_ref())
        .bind(agent)
        .execute(pool)
        .await
        .unwrap();
    let dir = parent.join("sample");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SKILL.md"), OLD).unwrap();
    db::upsert_skill_installation(pool, &copy_installation("sample", agent, &dir))
        .await
        .unwrap();
    dir.join("SKILL.md")
}

fn remote_hash(root: &str, bytes: &[u8]) -> String {
    format!(
        "ROOT\t{root}\n{}\tSKILL.md\nEND\t{root}\n",
        sha256_hex(bytes)
    )
}

#[tokio::test]
async fn ssh_and_wsl_recheck_copy_evidence_on_the_bound_connection() {
    let target = "/home/tester/.skillsmanage/skills/sample";
    let copy = "/home/tester/.cursor/skills/sample";
    for conflict in [true, false] {
        for (runner, fs) in fake_remote_update_filesystems() {
            let home = TempDir::new().unwrap();
            let (pool, cache) = fixture(home.path(), &["sample"]).await;
            let original = failed(&pool, &cache, Fault::CommitUnknown).await;
            let (row, _) = evidence(&pool, &original).await;
            for (agent, path) in [("central", target), ("cursor", copy)] {
                sqlx::query("UPDATE agents SET global_skills_dir = ? WHERE id = ?")
                    .bind(path.rsplit_once('/').unwrap().0)
                    .bind(agent)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            sqlx::query("UPDATE skills SET canonical_path = ? WHERE id = 'sample'")
                .bind(target)
                .execute(&pool)
                .await
                .unwrap();
            db::upsert_skill_installation(
                &pool,
                &copy_installation("sample", "cursor", Path::new(copy)),
            )
            .await
            .unwrap();
            let write = CentralSkillWrite {
                skill_id: "sample".into(),
                target_dir: target.into(),
                files: vec![RemoteSkillFile {
                    repo_path: "skills/sample/SKILL.md".into(),
                    relative_path: "SKILL.md".into(),
                    bytes: NEW.to_vec(),
                }],
            };
            runner.push_success("");
            runner.push_success(&remote_hash(target, OLD));
            let manifest = fs
                .build_operation_update_manifest(&row.id, &write, vec![copy.into()])
                .await
                .unwrap();
            let backup = manifest.backup.clone();
            sqlx::query("UPDATE fs_db_operations SET target_id=?, target_kind=?, phase='copies_pending', manifest_json=? WHERE id=?")
                .bind(fs.target_id())
                .bind(fs.target_kind())
                .bind(serde_json::to_string(&OperationManifest::Update(manifest)).unwrap())
                .bind(&row.id)
                .execute(&pool)
                .await
                .unwrap();
            let prepared = PreparedSkillUpdate {
                skill: db::get_skill_by_id(&pool, "sample").await.unwrap().unwrap(),
                assignment: db::get_skill_repository_assignment(&pool, "sample")
                    .await
                    .unwrap(),
                source: Some(GitHubUpdateSource {
                    repo: test_repo(),
                    source_path: "skills/sample".into(),
                }),
                target_dir: Some(target.into()),
                previous_state: None,
                reuse_previous_local_hash: false,
                local_hash: row.old_fingerprint.clone(),
                local_content_digest: None,
            };
            let mut diagnostic = SkillUpdateApplyFailure::source("update", "sample".into());
            diagnostic.phase = Some("copy_refresh".into());
            diagnostic.commit = Some(CommitState::Committed);
            let reference = WriteReference::for_target_epoch(73, async {
                reference::WriteRequest::new(&fs, UpdateCenterJobKind::Apply, true).bind(
                    0,
                    &prepared,
                    Some(reference::PlannedVersion {
                        old: row.old_fingerprint.unwrap(),
                        fingerprint: row.new_fingerprint.unwrap(),
                        version: original.version().map(str::to_owned),
                        digest: original.content_digest().map(str::to_owned),
                    }),
                    JournalBinding::Bound(row.id),
                    &diagnostic,
                )
            })
            .await;

            let probe = |bytes| {
                runner.push_success("11101");
                runner.push_success(
                    &(remote_hash(target, NEW)
                        + &remote_hash(&backup, OLD)
                        + &remote_hash(copy, bytes)),
                );
            };
            probe(OLD);
            probe(if conflict { b"edited" } else { OLD });
            if !conflict {
                runner.push_success("OK\tsample\n");
                probe(NEW);
                runner.push_success(&remote_hash(target, NEW));
                runner.push_success("");
                runner.push_success(&remote_hash(&backup, OLD));
                runner.push_success("FINALIZED\n");
                runner.push_success("01001");
                runner.push_success(&(remote_hash(target, NEW) + &remote_hash(copy, NEW)));
            }
            let result = WriteReference::for_target_epoch(
                73,
                retry_writes(
                    &pool,
                    &fs,
                    "remote",
                    &AtomicBool::new(false),
                    None,
                    &http_client(),
                    &cache,
                    SnapshotCachePolicy::UseFresh,
                    RetryWrites::Apply(vec![reference.clone()]),
                    None,
                ),
            )
            .await
            .unwrap();
            let (after, m) = evidence(&pool, &reference).await;
            if conflict {
                assert_eq!(result.summary().failed, 1);
                assert_eq!(after.phase, "copies_pending");
                assert!(!m.copies[0].completed);
                assert_eq!(
                    runner.calls().len(),
                    6,
                    "no remote write after evidence drift"
                );
            } else {
                assert_eq!(result.summary().succeeded, 1, "{result:?}");
                assert_eq!(after.phase, "completed");
                assert!(m.copies[0].completed);
                let calls = runner.calls();
                assert!(calls[6].args.join(" ").contains(copy));
            }
        }
    }
}

#[tokio::test]
async fn committed_retry_rechecks_ownership_before_each_copy_and_cleanup() {
    for (copies, completed) in [(2, 0), (2, 1), (1, 1)] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample"]).await;
        for agent in ["cursor", "codex"].into_iter().take(copies) {
            install_copy(&pool, home.path(), agent).await;
        }
        let reference = failed(&pool, &cache, Fault::CommitUnknown).await;
        let (row, manifest) = evidence(&pool, &reference).await;
        sqlx::query(if completed == 0 {
            "CREATE TRIGGER change_copy_owner AFTER UPDATE OF phase ON fs_db_operations
             WHEN NEW.phase = 'copies_pending' BEGIN
                UPDATE agents SET global_skills_dir = 'moved' WHERE id = 'cursor';
             END"
        } else {
            "CREATE TRIGGER change_copy_owner AFTER UPDATE OF manifest_json ON fs_db_operations
             WHEN NEW.phase = 'copies_pending' BEGIN
                UPDATE agents SET global_skills_dir = 'moved' WHERE id = 'cursor';
             END"
        })
        .execute(&pool)
        .await
        .unwrap();
        let result = retry(&pool, &cache, RetryWrites::Apply(vec![reference.clone()])).await;
        assert_eq!(result.summary().failed, 1);
        let (pending, m) = evidence(&pool, &reference).await;
        assert_eq!(pending.phase, "copies_pending");
        assert_eq!(pending.id, row.id);
        assert_eq!(m.marker, manifest.marker);
        assert_eq!(std::fs::read(&m.marker).unwrap(), row.id.as_bytes());
        let content = disk(&m);
        assert_eq!(content[0].as_deref(), Some(NEW));
        assert_eq!(content[1].as_deref(), Some(OLD));
        for (index, projection) in m.copies.iter().enumerate() {
            assert_eq!(projection.completed, index < completed);
            assert_eq!(
                content[index + 3].as_deref(),
                Some(if index < completed { NEW } else { OLD })
            );
        }
    }
}

#[tokio::test]
async fn retry_requires_the_backup_while_a_copy_is_outstanding() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["sample"]).await;
    let copy = install_copy(&pool, home.path(), "cursor").await;
    let reference = failed(&pool, &cache, Fault::CommitUnknown).await;
    let (row, m) = evidence(&pool, &reference).await;
    std::fs::rename(&m.backup, home.path().join("moved")).unwrap();
    let result = retry(&pool, &cache, RetryWrites::Apply(vec![reference.clone()])).await;
    assert_eq!(result.summary().failed, 1);
    assert_eq!(std::fs::read(copy).unwrap(), OLD);
    assert_eq!(std::fs::read(&m.marker).unwrap(), row.id.as_bytes());
    assert_eq!(evidence(&pool, &reference).await.0, row);
}

#[tokio::test]
async fn retry_preserves_external_edit_after_preparation() {
    for phase in [
        UpdateCenterJobPhase::RefreshingCopies,
        UpdateCenterJobPhase::StagingUpdates,
    ] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["sample", "other"]).await;
        let copy = install_copy(&pool, home.path(), "cursor").await;
        let unchanged = install_copy(&pool, home.path(), "codex").await;
        let failed = INJECT
            .scope(
                Fault::BeforeJournal,
                apply(&pool, &cache, vec!["sample".into(), "other".into()]),
            )
            .await;
        let items = failed
            .failures
            .into_iter()
            .map(|f| f.reference.unwrap())
            .collect();
        let edit = copy.clone();
        let once = std::sync::Once::new();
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
                RetryWrites::Apply(items),
                Some(Arc::new(move |event| {
                    if event.phase == phase
                        && (phase == UpdateCenterJobPhase::RefreshingCopies
                            || event.current_item.as_deref() == Some("other"))
                    {
                        once.call_once(|| std::fs::write(&edit, b"external edit").unwrap());
                    }
                })),
            ),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(copy).unwrap(), b"external edit", "{phase:?}");
        assert_eq!(std::fs::read(unchanged).unwrap(), OLD);
        assert_eq!(result.summary().failed, 1);
        assert_eq!(result.summary().succeeded, 1);
        let (row, m) = evidence(
            &pool,
            result.failed[0].diagnostic.reference.as_ref().unwrap(),
        )
        .await;
        assert_eq!(row.skill_id, "sample");
        assert!(m.copies.iter().all(|copy| !copy.completed));
        assert_eq!(std::fs::read(&m.marker).unwrap(), row.id.as_bytes());
        if phase == UpdateCenterJobPhase::RefreshingCopies {
            assert_eq!(row.phase, "copies_pending");
            assert_eq!(disk(&m)[0].as_deref(), Some(NEW));
            assert_eq!(disk(&m)[1].as_deref(), Some(OLD));
        } else {
            assert_eq!(disk(&m)[0].as_deref(), Some(OLD));
            assert_eq!(disk(&m)[2].as_deref(), Some(NEW));
        }
    }
}
