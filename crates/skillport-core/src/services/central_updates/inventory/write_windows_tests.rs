use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::fs::OpenOptionsExt,
    process::{Command, Stdio},
};

#[test]
#[ignore = "仅供隔离子进程持有测试目录"]
fn hold_child_directory() {
    let path = std::env::var_os("SKILLPORT_TEST_OPEN_CHILD").unwrap();
    // FILE_FLAG_BACKUP_SEMANTICS；共享读、写和删除，只打开空子目录。
    let handle = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(0x02000000)
        .share_mode(7)
        .open(path)
        .unwrap();
    println!("DIRECTORY_READY");
    std::io::stdout().flush().unwrap();
    std::io::stdin().read_exact(&mut [0]).unwrap();
    drop(handle);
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
        .env("SKILLPORT_TEST_OPEN_CHILD", root.join("held/scripts"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while !line.contains("DIRECTORY_READY") {
        assert_ne!(output.read_line(&mut line).unwrap(), 0, "{line}");
    }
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
async fn normal_held_child_blocks_only_its_parent() {
    blocked_write(false).await;
}
#[tokio::test]
async fn force_held_child_blocks_only_its_parent() {
    blocked_write(true).await;
}
