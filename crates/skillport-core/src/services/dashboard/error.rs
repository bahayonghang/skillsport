//! Typed errors for the dashboard / bootstrap read models.

#[derive(Debug, thiserror::Error)]
pub enum DashboardError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}
