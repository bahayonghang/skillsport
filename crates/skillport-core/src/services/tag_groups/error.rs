//! Typed errors for the Tag Groups domain (1.x Display wording preserved).

#[derive(Debug, thiserror::Error)]
pub enum TagGroupsError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),

    #[error("Tag group name cannot be empty")]
    NameEmpty,

    #[error("Tag group '{0}' not found")]
    NotFound(String),
}
