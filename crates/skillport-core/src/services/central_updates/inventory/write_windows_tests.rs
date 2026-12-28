use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::fs::OpenOptionsExt,
    process::{Command, Stdio},
};

#[test]
#[ignore = "仅供隔离子进程持有测试目录"]
fn hold_child_directory() {
    let paths = std::env::var_os("SKILLPORT_TEST_OPEN_CHILD").unwrap();
    // FILE_FLAG_BACKUP_SEMANTICS；共享读、写和删除。
    let handles = std::env::split_paths(&paths)
        .map(|path| {
            std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(0x02000000)
                .share_mode(7)
                .open(path)
                .unwrap()
        })
        .collect::<Vec<_>>();
    println!("DIRECTORY_READY");
    std::io::stdout().flush().unwrap();
    let _ = std::io::stdin().read_exact(&mut [0]);
    drop(handles);
}

fn hold(path: &Path) -> std::process::Child {
    hold_all(&[path])
}

fn hold_all(paths: &[&Path]) -> std::process::Child {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--nocapture",
            "--exact",
            concat!(module_path!(), "::hold_child_directory")
                .split_once("::")
                .unwrap()
                .1,
        ])
        .env(
            "SKILLPORT_TEST_OPEN_CHILD",
            std::env::join_paths(paths).unwrap(),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while !line.contains("DIRECTORY_READY") {
        assert_ne!(output.read_line(&mut line).unwrap(), 0);
    }
    child.stdout = Some(output.into_inner());
    child
}

fn release(mut child: std::process::Child) {
    child.stdin.take().unwrap().write_all(&[1]).unwrap();
    assert!(child.wait().unwrap().success());
}

async fn inspect(pool: &DbPool, reference: &WriteReference) -> HolderObservation {
    observe_holders(
        pool,
        &ActiveTarget::Local,
        73,
        reference,
        Arc::new(AtomicBool::new(false)),
    )
    .await
}
async fn blocked_write(force: bool) {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["held", "free"]).await;
    let root = home.path().join(".skillsmanage/skills");
    let uid = db::get_skill_by_id(&pool, "held")
        .await
        .unwrap()
        .unwrap()
        .uid;
    let mut child = hold(&root.join("held/scripts"));
    let ids = vec!["held".to_string(), "free".to_string()];
    let (phase, encoded, reference) = if force {
        let result = WriteReference::for_target_epoch(
            73,
            force_update_central_skills_impl(
                &pool,
                &CentralFs::Local,
                None,
                &http_client(),
                &cache,
                SnapshotCachePolicy::UseFresh,
                ForceSkillUpdateRequest {
                    skill_ids: ids,
                    refresh_copy_installations: true,
                },
            ),
        )
        .await
        .unwrap();
        assert_eq!(result.overwritten[0].skill_id, "free");
        let encoded = serde_json::to_value(&result.failed[0]).unwrap();
        (
            encoded["phase"].clone(),
            encoded,
            result.failed[0].diagnostic.reference.clone().unwrap(),
        )
    } else {
        let result = WriteReference::for_target_epoch(
            73,
            apply_skill_update_decisions_impl(
                None,
                "isolated",
                &pool,
                &ActiveTarget::Local,
                &CentralFs::Local,
                &AtomicBool::new(false),
                None,
                &http_client(),
                &cache,
                SkillUpdateDecisions {
                    updates: ids,
                    ..Default::default()
                },
            ),
        )
        .await
        .unwrap();
        assert_eq!(result.updated_skill_ids, ["free"]);
        let encoded = serde_json::to_value(&result.failures[0]).unwrap();
        (
            encoded["phase"].clone(),
            encoded,
            result.failures[0].reference.clone().unwrap(),
        )
    };
    assert!(child.try_wait().unwrap().is_none());
    assert_eq!(phase, "backup_rename");
    assert_eq!(encoded["errorCode"], "central_updates.access_denied");
    assert_eq!(encoded["commit"], "not_committed");
    assert_eq!(encoded["oldVersionVerified"], true);
    assert_eq!(std::fs::read(root.join("held/SKILL.md")).unwrap(), OLD);
    assert_eq!(std::fs::read(root.join("free/SKILL.md")).unwrap(), NEW);
    assert_eq!(
        db::get_skill_by_id(&pool, "held")
            .await
            .unwrap()
            .unwrap()
            .uid,
        uid
    );
    let inventory = get_skill_update_inventory_impl_scoped(
        &pool,
        Some(scope_skills(vec!["held", "free"])),
        false,
    )
    .await
    .unwrap();
    assert_eq!(inventory.updatable.len(), 1);
    assert_eq!(inventory.updatable[0].state.skill_id, "held");
    let phase: String =
        sqlx::query_scalar("SELECT phase FROM fs_db_operations WHERE skill_id='held'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(phase, "fs_staged");
    let scan = crate::services::scanner::scan_all_skills_impl(&pool)
        .await
        .unwrap();
    assert_eq!(scan.total_skills, 2);
    assert_eq!(db::get_central_skills(&pool).await.unwrap().len(), 2);
    let select = |r| {
        if force {
            RetryWrites::ConfirmOverwrite(r)
        } else {
            RetryWrites::Apply(vec![r])
        }
    };
    let held = retry_write::retry(&pool, &cache, select(reference.clone())).await;
    assert_eq!(
        held.failed[0].diagnostic.phase.as_deref(),
        Some("backup_rename")
    );
    let next = held.failed[0].diagnostic.reference.clone().unwrap();
    assert_ne!(reference.request(), next.request());
    assert!(!reference.is_current("local", 73));
    assert_ne!(reference.journal(), next.journal());
    assert_eq!(std::fs::read(root.join("held/SKILL.md")).unwrap(), OLD);
    child.stdin.take().unwrap().write_all(&[1]).unwrap();
    assert!(child.wait().unwrap().success());
    let settled = retry_write::retry(&pool, &cache, select(next)).await;
    assert_eq!(settled.summary().succeeded, 1, "{settled:?}");
    assert_eq!(std::fs::read(root.join("held/SKILL.md")).unwrap(), NEW);
    assert_eq!(
        db::get_skill_by_id(&pool, "held")
            .await
            .unwrap()
            .unwrap()
            .uid,
        uid
    );
    assert!(db::list_pending_fs_db_operations(&pool, "local")
        .await
        .unwrap()
        .is_empty());
    assert!(get_skill_update_inventory_impl_scoped(
        &pool,
        Some(scope_skills(vec!["held", "free"])),
        false
    )
    .await
    .unwrap()
    .updatable
    .is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM fs_db_operations WHERE skill_id='free'")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn mixed_case_directory_is_owned_by_the_scanned_id_for_holders_and_retry() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["held"]).await;
    let root = home.path().join(".skillsmanage/skills");
    let dir = root.join("HeLd");
    std::fs::rename(root.join("held"), &dir).unwrap();
    sqlx::query("UPDATE skills SET canonical_path=?, file_path=? WHERE id='held'")
        .bind(dir.to_string_lossy().as_ref())
        .bind(dir.join("SKILL.md").to_string_lossy().as_ref())
        .execute(&pool)
        .await
        .unwrap();
    let child = hold(&dir.join("scripts"));
    let pid = child.id();
    let failure = apply(&pool, &cache, vec!["held".into()])
        .await
        .failures
        .remove(0);
    let reference = failure.reference.unwrap();
    let observation = inspect(&pool, &reference).await;
    release(child);
    assert_eq!(reference.directory(), Some(dir.as_path()));
    let result = retry_write::retry(&pool, &cache, RetryWrites::Apply(vec![reference])).await;
    assert_eq!(
        (observation.status, result.summary().succeeded),
        (HolderStatus::Complete, 1)
    );
    assert!(observation
        .entries
        .iter()
        .any(|e| e.pid == pid && e.location == "scripts"));
    assert_eq!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEW);
}

#[tokio::test]
async fn invalid_owner_path_cannot_authorize_holders_or_retry() {
    for bad in ["elsewhere", "held ", "other/../held", "../skills/held"] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["held"]).await;
        let result = INJECT
            .scope(Fault::Backup, apply(&pool, &cache, vec!["held".into()]))
            .await;
        let reference = result.failures[0].reference.clone().unwrap();
        let root = home.path().join(".skillsmanage/skills");
        sqlx::query("UPDATE skills SET canonical_path=? WHERE id='held'")
            .bind(root.join(bad).to_string_lossy().as_ref())
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            inspect(&pool, &reference).await.status,
            HolderStatus::Expired,
            "{bad}"
        );
        let result = retry_write::retry(&pool, &cache, RetryWrites::Apply(vec![reference])).await;
        assert_eq!(result.summary().failed, 1, "{bad}");
        assert_eq!(std::fs::read(root.join("held/SKILL.md")).unwrap(), OLD);
    }
}

#[tokio::test]
async fn observes_only_the_live_child_handle() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["held"]).await;
    let root = home.path().join(".skillsmanage/skills/held");
    let child = hold(&root.join("scripts"));
    let failure = apply(&pool, &cache, vec!["held".into()])
        .await
        .failures
        .remove(0);
    assert_eq!(failure.phase.as_deref(), Some("backup_rename"));
    let reference = failure.reference.unwrap();
    let observation = inspect(&pool, &reference).await;
    let exe = std::env::current_exe().unwrap();
    let basename = exe.file_name().unwrap().to_str().unwrap();
    assert_eq!(observation.status, HolderStatus::Complete);
    assert!(observation
        .entries
        .iter()
        .any(|entry| entry.pid == child.id()
            && entry.program == basename
            && entry.location == "scripts"));
    assert!(observation
        .entries
        .iter()
        .all(|entry| entry.pid != std::process::id()));
    let file = root.join("SKILL.md");
    let two = hold_all(&[&file, &root.join("scripts")]);
    let one = hold(&file);
    let observation = inspect(&pool, &reference).await;
    for (pid, location) in [
        (child.id(), "scripts"),
        (one.id(), "SKILL.md"),
        (two.id(), "SKILL.md"),
        (two.id(), "scripts"),
    ] {
        assert!(observation.entries.iter().any(|entry| entry.pid == pid
            && entry.program == basename
            && entry.area == HolderArea::Current
            && entry.location == location));
    }
    release(child);
    release(two);
    let single = inspect(&pool, &reference).await;
    assert_eq!(single.entries.len(), 1);
    assert!(single.entries[0].pid == one.id());
    release(one);
    let after = inspect(&pool, &reference).await;
    assert!(after.entries.is_empty());
    assert_eq!(after.status, HolderStatus::Complete);
    assert_eq!(std::fs::read(file).unwrap(), OLD);
    let JournalBinding::Bound(op) = reference.journal() else {
        panic!()
    };
    assert_eq!(
        db::get_fs_db_operation(&pool, op)
            .await
            .unwrap()
            .unwrap()
            .phase,
        "fs_staged"
    );
    reference.revoke();
    assert_eq!(
        inspect(&pool, &reference).await.status,
        HolderStatus::Expired
    );
}

#[tokio::test]
async fn replaced_trees_expire_even_with_the_original_marker_and_uid() {
    for restore_failed in [false, true] {
        let home = TempDir::new().unwrap();
        let (pool, cache) = fixture(home.path(), &["held"]).await;
        let write = apply(&pool, &cache, vec!["held".into()]);
        let (result, original) = if restore_failed {
            (INJECT.scope(Fault::Restore, write).await, "backup")
        } else {
            let blocker = hold(&home.path().join(".skillsmanage/skills/held/scripts"));
            let result = write.await;
            release(blocker);
            assert_eq!(result.failures[0].phase.as_deref(), Some("backup_rename"));
            (result, "target")
        };
        let reference = result.failures[0].reference.as_ref().unwrap();
        let JournalBinding::Bound(id) = reference.journal() else {
            panic!()
        };
        let row = db::get_fs_db_operation(&pool, id).await.unwrap().unwrap();
        assert_eq!(row.phase, "fs_staged");
        let manifest: serde_json::Value = serde_json::from_str(&row.manifest_json).unwrap();
        let path = |role: &str| Path::new(manifest["payload"][role].as_str().unwrap());
        let saved = home.path().join("saved");
        for role in [original, "staging"] {
            let tree = path(role);
            std::fs::rename(tree, &saved).unwrap();
            std::fs::create_dir_all(tree.join("scripts")).unwrap();
            std::fs::write(tree.join("SKILL.md"), b"unrelated").unwrap();
            let child = hold(&tree.join("scripts"));
            let probes = Arc::new(AtomicUsize::new(0));
            let observation = holders::PROBE_COUNT
                .scope(probes.clone(), inspect(&pool, reference))
                .await;
            release(child);
            assert_eq!(probes.load(Ordering::Relaxed), 0, "{role}");
            assert_eq!(std::fs::read(path("marker")).unwrap(), id.as_bytes());
            assert_eq!(observation.status, HolderStatus::Expired, "{role}");
            assert!(observation.entries.is_empty());
            std::fs::remove_dir_all(tree).unwrap();
            std::fs::rename(&saved, tree).unwrap();
            let restored = holders::PROBE_COUNT
                .scope(probes.clone(), inspect(&pool, reference))
                .await;
            assert_eq!(restored.status, HolderStatus::Complete);
            assert!(probes.load(Ordering::Relaxed) > 0);
        }
    }
}

async fn staged() -> (TempDir, DbPool, WriteReference) {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["held"]).await;
    let mut result = INJECT
        .scope(Fault::Backup, apply(&pool, &cache, vec!["held".into()]))
        .await;
    let reference = result.failures.remove(0).reference.unwrap();
    (home, pool, reference)
}

fn capture() -> (Arc<Mutex<Vec<u8>>>, tracing::subscriber::DefaultGuard) {
    struct Buffer(Arc<Mutex<Vec<u8>>>);
    impl Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let sink = bytes.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::NEW)
        .with_writer(move || Buffer(sink.clone()))
        .finish();
    (bytes, crate::test_support::capture_logs(subscriber))
}

#[tokio::test]
async fn current_operation_is_read_only_and_private_even_in_diagnostic_exports() {
    let (home, pool, reference) = staged().await;
    let state = crate::test_support::app_state(pool.clone());
    let dir = home
        .path()
        .join(".skillsmanage/skills/held/private-3a6d125");
    std::fs::create_dir(&dir).unwrap();
    let child = hold(&dir);
    let pending = db::list_pending_fs_db_operations(&pool, "local")
        .await
        .unwrap();
    let (logs, guard) = capture();
    let observation = crate::operations::central_updates::inspect_update_holders(
        &state,
        73,
        &reference,
        Arc::new(AtomicBool::new(false)),
    )
    .await;
    drop(guard);
    let entry = observation
        .entries
        .iter()
        .find(|e| e.pid == child.id())
        .unwrap();
    assert!(entry.location == "private-3a6d125");
    release(child);
    let check = |text: &str| {
        assert!(!text.contains(&entry.program) && !text.contains(&entry.location));
        assert!(!text.contains(&format!("pid={}", entry.pid)));
        assert!(!text.contains(&format!("\"pid\":{}", entry.pid)));
    };
    let logs = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("update holder observation"));
    check(&logs);
    let name = "skillport-2026-06-03.log";
    std::fs::write(home.path().join(name), logs).unwrap();
    check(&crate::logging::export_runtime_log_file_from_dir(home.path(), name).unwrap());
    let history = db::list_operation_logs(&pool, Default::default())
        .await
        .unwrap();
    assert_eq!(history.total, 0);
    check(
        &db::export_operation_logs_json(&pool, Default::default())
            .await
            .unwrap(),
    );
    assert!(
        db::list_pending_fs_db_operations(&pool, "local")
            .await
            .unwrap()
            == pending
    );
}

#[tokio::test]
async fn remote_targets_forged_identity_and_stale_sessions_never_start_the_probe() {
    let (home, pool, reference) = staged().await;
    let ssh = ActiveTarget::Ssh(Box::new(
        serde_json::from_value(serde_json::json!({
            "id":"ssh-lab", "label":"lab", "host":"invalid", "username":"test", "port":22,
            "remoteHome":"/lab", "remoteOs":"Linux", "symlinkEnabled":false
        }))
        .unwrap(),
    ));
    let wsl = ActiveTarget::Wsl(Box::new(
        serde_json::from_value(serde_json::json!({
            "id":"wsl-lab", "label":"lab", "distribution":"lab", "remoteHome":"/lab",
            "remoteOs":"Linux", "symlinkEnabled":false
        }))
        .unwrap(),
    ));
    let (logs, guard) = capture();
    for (target, epoch) in [(ssh, 73), (wsl, 73), (ActiveTarget::Local, 74)] {
        let result = observe_holders(
            &pool,
            &target,
            epoch,
            &reference,
            Arc::new(AtomicBool::new(false)),
        )
        .await;
        assert_eq!(result.status, HolderStatus::Expired);
    }
    let stopped = observe_holders(
        &pool,
        &ActiveTarget::Local,
        73,
        &reference,
        Arc::new(AtomicBool::new(true)),
    )
    .await;
    assert_eq!(stopped.status, HolderStatus::Cancelled);
    let uid = reference.uid();
    sqlx::query("UPDATE skills SET uid='different' WHERE id='held'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        inspect(&pool, &reference).await.status,
        HolderStatus::Expired
    );
    sqlx::query("UPDATE skills SET uid=? WHERE id='held'")
        .bind(uid)
        .execute(&pool)
        .await
        .unwrap();
    crate::test_support::set_agent_dir(&pool, "central", home.path()).await;
    assert_eq!(
        inspect(&pool, &reference).await.status,
        HolderStatus::Expired
    );
    crate::test_support::set_agent_dir(&pool, "central", &home.path().join(".skillsmanage/skills"))
        .await;
    let JournalBinding::Bound(id) = reference.journal() else {
        panic!()
    };
    let row = db::get_fs_db_operation(&pool, id).await.unwrap().unwrap();
    sqlx::query(
        "UPDATE fs_db_operations SET manifest_json=json_set(manifest_json,'$.payload.staging',?)",
    )
    .bind(home.path().to_string_lossy().as_ref())
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        inspect(&pool, &reference).await.status,
        HolderStatus::Expired
    );
    sqlx::query("UPDATE fs_db_operations SET manifest_json=?")
        .bind(&row.manifest_json)
        .execute(&pool)
        .await
        .unwrap();
    db::transition_fs_db_operation(&pool, id, "fs_staged", "rolled_back")
        .await
        .unwrap();
    db::insert_fs_db_operation(
        &pool,
        db::NewFsDbOperation {
            id: "different",
            batch_id: None,
            target_id: "local",
            target_kind: "local",
            operation_kind: "central_delete",
            skill_id: "held",
            manifest_version: 1,
            manifest_json: "{}",
            old_fingerprint: None,
            new_fingerprint: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        inspect(&pool, &reference).await.status,
        HolderStatus::Expired
    );
    drop(guard);
    let text = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert!(!text.contains("update holder observation"));
}

#[tokio::test]
async fn deny_reparse_hops_and_marker_access_without_returning_outside_owners() {
    let (home, pool, reference) = staged().await;
    let root = home.path().join(".skillsmanage/skills");
    let JournalBinding::Bound(id) = reference.journal() else {
        panic!()
    };
    let row = db::get_fs_db_operation(&pool, id).await.unwrap().unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&row.manifest_json).unwrap();
    let marker = manifest["payload"]["marker"].as_str().unwrap();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(marker)
        .unwrap();
    assert_eq!(
        inspect(&pool, &reference).await.status,
        HolderStatus::Restricted
    );
    drop(file);
    let outside = home.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let child = hold(&outside);
    crate::test_support::symlink_dir(&outside, &root.join("held/external"));
    let rejected = inspect(&pool, &reference).await;
    assert!(rejected.entries.is_empty());
    assert_eq!(rejected.status, HolderStatus::Expired);
    release(child);
}

#[tokio::test]
async fn results_are_truncated_instead_of_reporting_an_exhaustive_observation() {
    let (home, pool, reference) = staged().await;
    let paths = (0..36)
        .map(|i| {
            let dir = home
                .path()
                .join(format!(".skillsmanage/skills/held/sub-{i}"));
            std::fs::create_dir(&dir).unwrap();
            dir
        })
        .collect::<Vec<_>>();
    let child = hold_all(&paths.iter().map(|p| p.as_path()).collect::<Vec<_>>());
    let partial = inspect(&pool, &reference).await;
    assert_eq!(partial.status, HolderStatus::Partial);
    assert_eq!(partial.entries.len(), 12);
    assert!(partial.entries.iter().all(|e| e.pid == child.id()));
    release(child);
}
#[tokio::test]
async fn busy_database_times_out_with_no_observation() {
    let (_home, _pool, reference) = staged().await;
    let pool = crate::test_support::mem_pool_single_conn().await;
    let state = crate::test_support::app_state(pool.clone());
    let _held = pool.acquire().await.unwrap();
    tokio::time::pause();
    let result = crate::operations::central_updates::inspect_update_holders(
        &state,
        73,
        &reference,
        Arc::new(AtomicBool::new(false)),
    )
    .await;
    assert_eq!(result.status, HolderStatus::TimedOut);
    assert!(result.entries.is_empty());
}

#[tokio::test]
async fn mixed_apply_retries_only_the_released_item() {
    let home = TempDir::new().unwrap();
    let (pool, cache) = fixture(home.path(), &["done", "skip", "a", "b", "never"]).await;
    let root = home.path().join(".skillsmanage/skills");
    std::fs::write(root.join("skip/SKILL.md"), NEW).unwrap();
    let held = |name: &str| {
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x02000000)
            .share_mode(7)
            .open(root.join(name).join("scripts"))
            .unwrap()
    };
    let a = held("a");
    let _b = held("b");
    let first = apply(
        &pool,
        &cache,
        ["done", "skip", "a", "b"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
    )
    .await;
    assert_eq!(
        first.summary(),
        WriteSummary {
            succeeded: 1,
            skipped: 1,
            failed: 2,
            ..Default::default()
        }
    );
    let b = first.failures[1].reference.as_ref().unwrap();
    let before = db::list_pending_fs_db_operations(&pool, "local")
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.skill_id == "b")
        .unwrap();
    let request = first.failures[0].reference.clone().unwrap();
    drop(a);
    let result = retry_write::retry(&pool, &cache, RetryWrites::Apply(vec![request.clone()])).await;
    assert_eq!(
        result.summary(),
        WriteSummary {
            succeeded: 1,
            ..Default::default()
        }
    );
    assert_eq!(result.overwritten[0].skill_id, "a");
    assert!(!request.is_current("local", 73));
    assert!(b.is_current("local", 73));
    assert_eq!(
        db::list_pending_fs_db_operations(&pool, "local")
            .await
            .unwrap(),
        vec![before]
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM fs_db_operations WHERE skill_id IN ('done','skip','never')"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    for (id, expected) in [
        ("done", NEW),
        ("skip", NEW),
        ("a", NEW),
        ("b", OLD),
        ("never", OLD),
    ] {
        assert_eq!(
            std::fs::read(root.join(id).join("SKILL.md")).unwrap(),
            expected
        );
    }
}
#[tokio::test]
async fn normal_held_child_blocks_only_its_parent() {
    blocked_write(false).await;
}
#[tokio::test]
async fn force_held_child_blocks_only_its_parent() {
    blocked_write(true).await;
}
