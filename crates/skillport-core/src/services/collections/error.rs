//! Typed errors for the Collections domain (1.x Display wording preserved;
//! the IPC boundary's legacy mapper classifies the validation and not-found
//! sentences).

#[derive(Debug, thiserror::Error)]
pub enum CollectionsError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),

    #[error("Collection name cannot be empty")]
    NameEmpty,

    #[error("Imported collection name cannot be empty")]
    ImportedNameEmpty,

    #[error("Collection '{0}' not found")]
    NotFound(String),

    #[error("Collection '{0}' not found after update")]
    NotFoundAfterUpdate(String),

    #[error("Invalid collection JSON: {0}")]
    InvalidJson(#[source] serde_json::Error),

    /// Serializing the export document failed.
    #[error(transparent)]
    Export(serde_json::Error),
}
