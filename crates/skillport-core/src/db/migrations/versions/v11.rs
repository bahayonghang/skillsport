use sqlx::{Sqlite, Transaction};

pub(super) const SOURCE: &str = include_str!("v11.rs");

/// Record the last commit SHA successfully synced by Update Center Sync mode on
/// `skill_repositories` so subsequent checks can short-circuit unchanged
/// repositories without re-downloading tarballs.
pub(crate) async fn apply(transaction: &mut Transaction<'_, Sqlite>) -> Result<(), sqlx::Error> {
    sqlx::query("ALTER TABLE skill_repositories ADD COLUMN last_synced_commit_sha TEXT")
        .execute(&mut **transaction)
        .await?;
    Ok(())
}
