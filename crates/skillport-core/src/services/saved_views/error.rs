//! Typed errors for the Saved Views domain. Display texts keep the 1.x
//! wording: the IPC boundary stringifies them and the legacy mapper
//! classifies the validation and not-found sentences.

#[derive(Debug, thiserror::Error)]
pub enum SavedViewsError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),

    #[error("Saved view name cannot be empty")]
    NameEmpty,

    #[error("Saved view query cannot be empty")]
    QueryEmpty,

    #[error("Saved view '{0}' not found")]
    NotFound(String),
}
