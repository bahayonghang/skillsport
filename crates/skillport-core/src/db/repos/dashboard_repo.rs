//! Dashboard Central summary counts (single aggregate query).

use sqlx::Row;

use crate::db::DbPool;

/// Raw Central counts shown on the dashboard. Negative SQLite counts cannot
/// occur; they are clamped to zero defensively.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DashboardCentralCounts {
    pub central_skill_count: usize,
    pub updates_available: usize,
    pub ai_review_count: usize,
    pub uncategorized_count: usize,
    pub unassigned_source_count: usize,
}

pub async fn count_dashboard_central_summary(
    pool: &DbPool,
) -> Result<DashboardCentralCounts, sqlx::Error> {
    let row = sqlx::query(
        "SELECT
           (SELECT COUNT(*) FROM skills WHERE is_central = 1) AS central_skill_count,
           (SELECT COUNT(*) FROM skill_update_states WHERE status = 'update_available') AS updates_available,
           (SELECT COUNT(DISTINCT skill_id) FROM skill_ai_tag_reviews WHERE status = 'pending') AS ai_review_count,
           (SELECT COUNT(*)
            FROM skills s
            WHERE s.is_central = 1
              AND (
                NOT EXISTS (
                  SELECT 1 FROM skill_tag_links l WHERE l.skill_id = s.id
                )
                OR EXISTS (
                  SELECT 1 FROM skill_tag_links l
                  WHERE l.skill_id = s.id AND l.tag_id = 'uncategorized'
                )
              )) AS uncategorized_count,
           (SELECT COUNT(*)
            FROM skills s
            LEFT JOIN skill_repository_members m ON s.id = m.skill_id
            LEFT JOIN skill_repositories r ON r.id = m.repository_id
            WHERE s.is_central = 1
              AND (m.skill_id IS NULL OR r.is_unknown = 1)) AS unassigned_source_count",
    )
    .fetch_one(pool)
    .await?;
    let read = |column: &str| -> Result<usize, sqlx::Error> {
        let count: i64 = row.try_get(column)?;
        Ok(count.max(0) as usize)
    };
    Ok(DashboardCentralCounts {
        central_skill_count: read("central_skill_count")?,
        updates_available: read("updates_available")?,
        ai_review_count: read("ai_review_count")?,
        uncategorized_count: read("uncategorized_count")?,
        unassigned_source_count: read("unassigned_source_count")?,
    })
}
