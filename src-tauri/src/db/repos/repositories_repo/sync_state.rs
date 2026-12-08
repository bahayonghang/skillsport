use crate::db::types::{DbPool, SkillRepositorySyncSkip};
use crate::db::util::now_rfc3339;

pub async fn get_skill_repository_sync_skips(
    pool: &DbPool,
    repository_ids: &[String],
) -> Result<Vec<SkillRepositorySyncSkip>, sqlx::Error> {
    if repository_ids.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders = repository_ids
        .iter()
        .map(|_| "?")
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!(
        "SELECT *
         FROM skill_repository_sync_skips
         WHERE repository_id IN ({})
         ORDER BY repository_id, source_path",
        placeholders
    );
    let mut query = sqlx::query_as::<_, SkillRepositorySyncSkip>(sqlx::AssertSqlSafe(sql));
    for repository_id in repository_ids {
        query = query.bind(repository_id);
    }

    query.fetch_all(pool).await
}

pub async fn upsert_skill_repository_sync_skip(
    pool: &DbPool,
    repository_id: &str,
    source_path: &str,
    skill_id: &str,
    skill_name: &str,
) -> Result<SkillRepositorySyncSkip, sqlx::Error> {
    let now = now_rfc3339();
    sqlx::query(
        "INSERT INTO skill_repository_sync_skips
         (repository_id, source_path, skill_id, skill_name, created_at, updated_at, last_seen_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(repository_id, source_path) DO UPDATE SET
           skill_id = excluded.skill_id,
           skill_name = excluded.skill_name,
           updated_at = excluded.updated_at,
           last_seen_at = excluded.last_seen_at",
    )
    .bind(repository_id)
    .bind(source_path)
    .bind(skill_id)
    .bind(skill_name)
    .bind(&now)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    sqlx::query_as::<_, SkillRepositorySyncSkip>(
        "SELECT *
         FROM skill_repository_sync_skips
         WHERE repository_id = ? AND source_path = ?",
    )
    .bind(repository_id)
    .bind(source_path)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        sqlx::Error::InvalidArgument("Failed to retrieve repository sync skip".to_string())
    })
}

pub async fn delete_skill_repository_sync_skip(
    pool: &DbPool,
    repository_id: &str,
    source_path: &str,
) -> Result<bool, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    let result = sqlx::query(
        "DELETE FROM skill_repository_sync_skips
         WHERE repository_id = ? AND source_path = ?",
    )
    .bind(repository_id)
    .bind(source_path)
    .execute(&mut *transaction)
    .await?;

    if result.rows_affected() > 0 {
        sqlx::query(
            "UPDATE skill_repositories
             SET last_synced_commit_sha = NULL
             WHERE id = ?",
        )
        .bind(repository_id)
        .execute(&mut *transaction)
        .await?;
    }

    transaction.commit().await?;
    Ok(result.rows_affected() > 0)
}

pub(crate) async fn clear_repository_last_synced_commit_sha_for_skill_in_transaction(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    skill_id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE skill_repositories
         SET last_synced_commit_sha = NULL
         WHERE id IN (
             SELECT repository_id
             FROM skill_repository_members
             WHERE skill_id = ?
         )",
    )
    .bind(skill_id)
    .execute(&mut **transaction)
    .await
    .map(|_| ())
}

/// 写 `skill_repositories.last_synced_at` —— Phase P2 引入。
///
/// 仅由 inventory refresh 流程调用，所以无需走 upsert / unknown 守卫，直接 UPDATE。
/// 未命中（repo 已被删除）静默忽略。
pub async fn set_repository_last_synced_at(
    pool: &DbPool,
    repository_id: &str,
    timestamp: &str,
) -> Result<(), sqlx::Error> {
    record_repository_sync_success(pool, repository_id, timestamp, None).await
}

/// Record a successful repository sync, always updating `last_synced_at` and
/// optionally updating `last_synced_commit_sha` when a verified commit SHA is
/// provided.
pub async fn record_repository_sync_success(
    pool: &DbPool,
    repository_id: &str,
    timestamp: &str,
    commit_sha: Option<&str>,
) -> Result<(), sqlx::Error> {
    if let Some(commit_sha) = commit_sha {
        sqlx::query(
            "UPDATE skill_repositories
             SET last_synced_at = ?, last_synced_commit_sha = ?
             WHERE id = ?",
        )
        .bind(timestamp)
        .bind(commit_sha)
        .bind(repository_id)
        .execute(pool)
        .await
        .map(|_| ())
    } else {
        sqlx::query("UPDATE skill_repositories SET last_synced_at = ? WHERE id = ?")
            .bind(timestamp)
            .bind(repository_id)
            .execute(pool)
            .await
            .map(|_| ())
    }
}
