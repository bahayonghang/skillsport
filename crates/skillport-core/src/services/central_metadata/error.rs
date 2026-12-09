//! Typed errors for the Central metadata domain (repositories, manual tags,
//! AI tag reviews). Every failure is a repository error passed through.

#[derive(Debug, thiserror::Error)]
pub enum CentralMetadataError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}
