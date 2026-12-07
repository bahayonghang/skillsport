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
