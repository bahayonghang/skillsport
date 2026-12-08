use super::*;
use crate::db;

async fn setup_db() -> DbPool {
    let pool = db::create_memory_pool().await.unwrap();
    crate::db::migrations::initialize_pool(&pool, Vec::new())
        .await
        .unwrap();
    pool
}

fn make_skill(id: &str) -> Skill {
    Skill {
        id: id.to_string(),
        uid: format!("uid-{id}"),
        name: id.to_string(),
        description: None,
        file_path: format!("/central/{id}/SKILL.md"),
        canonical_path: Some(format!("/central/{id}")),
        is_central: true,
        source: Some("github".to_string()),
        content: None,
        scanned_at: "2026-01-01T00:00:00Z".to_string(),
        fs_created_at: None,
        fs_updated_at: None,
    }
}

#[tokio::test]
async fn record_repository_sync_success_updates_timestamp_and_optional_commit_sha() {
    let pool = setup_db().await;
    let repo = create_or_update_skill_repository(
        &pool,
        Some("github:owner-repo-main"),
        "owner/repo",
        "github",
        Some("owner"),
        Some("repo"),
        Some("main"),
        Some("https://github.com/owner/repo"),
        false,
    )
    .await
    .unwrap();
    assert_eq!(repo.last_synced_at, None);
    assert_eq!(repo.last_synced_commit_sha, None);

    let sha_v1 = "a".repeat(40);
    record_repository_sync_success(&pool, &repo.id, "2026-01-01T00:00:00Z", Some(&sha_v1))
        .await
        .unwrap();
    let after_sha = get_skill_repository_by_id(&pool, &repo.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        after_sha.last_synced_at.as_deref(),
        Some("2026-01-01T00:00:00Z")
    );
    assert_eq!(
        after_sha.last_synced_commit_sha.as_deref(),
        Some(sha_v1.as_str())
    );

    // Passing None preserves existing last_synced_commit_sha while updating last_synced_at.
    record_repository_sync_success(&pool, &repo.id, "2026-01-02T00:00:00Z", None)
        .await
        .unwrap();
    let after_ts_only = get_skill_repository_by_id(&pool, &repo.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        after_ts_only.last_synced_at.as_deref(),
        Some("2026-01-02T00:00:00Z")
    );
    assert_eq!(
        after_ts_only.last_synced_commit_sha.as_deref(),
        Some(sha_v1.as_str())
    );

    // Verify all multi-column SELECT helpers expose last_synced_commit_sha.
    let with_stats = get_skill_repositories_with_stats(&pool).await.unwrap();
    let matched = with_stats
        .iter()
        .find(|item| item.repository.id == repo.id)
        .unwrap();
    assert_eq!(
        matched.repository.last_synced_commit_sha.as_deref(),
        Some(sha_v1.as_str())
    );
}

#[tokio::test]
async fn get_skill_repository_provenance_for_skills_reads_batch_provenance() {
    let pool = setup_db().await;
    let sha = "b".repeat(40);
    let digest = format!("sha256-v1:{}", "c".repeat(64));

    upsert_skill_with_github_repository(
        &pool,
        &make_skill("s-with-prov"),
        "owner",
        "repo",
        "main",
        "https://github.com/owner/repo",
        "skills/with-prov",
        Some(&sha),
        Some(&digest),
    )
    .await
    .unwrap();
    upsert_skill_with_github_repository(
        &pool,
        &make_skill("s-no-prov"),
        "owner",
        "repo",
        "main",
        "https://github.com/owner/repo",
        "skills/no-prov",
        None,
        None,
    )
    .await
    .unwrap();

    let map = get_skill_repository_provenance_for_skills(
        &pool,
        &[
            "s-with-prov".to_string(),
            "s-no-prov".to_string(),
            "s-missing".to_string(),
        ],
    )
    .await
    .unwrap();

    assert_eq!(map.len(), 2);
    assert_eq!(
        map.get("s-with-prov"),
        Some(&(Some(sha.clone()), Some(digest.clone())))
    );
    assert_eq!(map.get("s-no-prov"), Some(&(None, None)));
    assert!(!map.contains_key("s-missing"));
    assert!(get_skill_repository_provenance_for_skills(&pool, &[])
        .await
        .unwrap()
        .is_empty());

    let assignments =
        get_skill_repository_assignments_for_skills(&pool, &["s-with-prov".to_string()])
            .await
            .unwrap();
    let repo_id = assignments["s-with-prov"].repository.id.clone();
    record_repository_sync_success(&pool, &repo_id, "2026-01-03T00:00:00Z", Some(&sha))
        .await
        .unwrap();
    let refreshed_assignments =
        get_skill_repository_assignments_for_skills(&pool, &["s-with-prov".to_string()])
            .await
            .unwrap();
    assert_eq!(
        refreshed_assignments["s-with-prov"]
            .repository
            .last_synced_commit_sha
            .as_deref(),
        Some(sha.as_str())
    );
    let members = get_central_repository_members_by_repositories(&pool, &[repo_id])
        .await
        .unwrap();
    assert_eq!(
        members[0].repository.last_synced_commit_sha.as_deref(),
        Some(sha.as_str())
    );
}

#[tokio::test]
async fn unskip_detach_and_delete_clear_last_synced_commit_sha_preserving_last_synced_at() {
    let pool = setup_db().await;
    let sha = "e".repeat(40);
    let synced_at = "2026-02-01T12:00:00Z";

    for skill_id in ["s-a", "s-b", "s-c", "s-d"] {
        upsert_skill_with_github_repository(
            &pool,
            &make_skill(skill_id),
            "owner",
            "repo",
            "main",
            "https://github.com/owner/repo",
            &format!("skills/{skill_id}"),
            Some(&sha),
            None,
        )
        .await
        .unwrap();
    }
    let repo_id = github_repository_id("owner", "repo", "main");
    record_repository_sync_success(&pool, &repo_id, synced_at, Some(&sha))
        .await
        .unwrap();

    // Deleting a non-existent skip must not clear last_synced_commit_sha.
    assert!(
        !delete_skill_repository_sync_skip(&pool, &repo_id, "skills/never-skipped")
            .await
            .unwrap()
    );
    let after_noop = get_skill_repository_by_id(&pool, &repo_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        after_noop.last_synced_commit_sha.as_deref(),
        Some(sha.as_str())
    );

    // 1. Unskipping an existing skip clears last_synced_commit_sha while preserving last_synced_at.
    upsert_skill_repository_sync_skip(&pool, &repo_id, "skills/skipped", "skipped", "Skipped")
        .await
        .unwrap();
    assert!(
        delete_skill_repository_sync_skip(&pool, &repo_id, "skills/skipped")
            .await
            .unwrap()
    );
    let after_unskip = get_skill_repository_by_id(&pool, &repo_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_unskip.last_synced_commit_sha, None);
    assert_eq!(after_unskip.last_synced_at.as_deref(), Some(synced_at));

    // 2. Detaching a tracked skill clears last_synced_commit_sha on its owning repo.
    record_repository_sync_success(&pool, &repo_id, synced_at, Some(&sha))
        .await
        .unwrap();
    detach_skill_remote_source(&pool, "s-a").await.unwrap();
    let after_detach = get_skill_repository_by_id(&pool, &repo_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_detach.last_synced_commit_sha, None);
    assert_eq!(after_detach.last_synced_at.as_deref(), Some(synced_at));

    // 3. Deleting a tracked skill via skills_repo::delete_skill clears last_synced_commit_sha.
    record_repository_sync_success(&pool, &repo_id, synced_at, Some(&sha))
        .await
        .unwrap();
    db::delete_skill(&pool, "s-b").await.unwrap();
    let after_delete = get_skill_repository_by_id(&pool, &repo_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_delete.last_synced_commit_sha, None);
    assert_eq!(after_delete.last_synced_at.as_deref(), Some(synced_at));

    // 4. Deleting a tracked skill via journaled commit_delete_fs_db_operation clears last_synced_commit_sha.
    record_repository_sync_success(&pool, &repo_id, synced_at, Some(&sha))
        .await
        .unwrap();
    db::insert_fs_db_operation(
        &pool,
        db::NewFsDbOperation {
            id: "op-delete-s-c",
            batch_id: None,
            target_id: "local",
            target_kind: "local",
            operation_kind: "central_delete",
            skill_id: "s-c",
            manifest_version: 1,
            manifest_json: "{}",
            old_fingerprint: None,
            new_fingerprint: None,
        },
    )
    .await
    .unwrap();
    db::transition_fs_db_operation(&pool, "op-delete-s-c", "prepared", "fs_staged")
        .await
        .unwrap();
    db::commit_delete_fs_db_operation(&pool, "op-delete-s-c", "s-c")
        .await
        .unwrap();
    let after_journaled_delete = get_skill_repository_by_id(&pool, &repo_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_journaled_delete.last_synced_commit_sha, None);
    assert_eq!(
        after_journaled_delete.last_synced_at.as_deref(),
        Some(synced_at)
    );
}
