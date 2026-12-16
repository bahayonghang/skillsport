//! Typed errors for the agent registry domain (1.x Display wording kept).

use crate::paths::AgentPathSpecNotFound;

#[derive(Debug, thiserror::Error)]
pub enum AgentsError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),

    /// An agent id has no platform path spec.
    #[error(transparent)]
    PathSpec(#[from] AgentPathSpecNotFound),

    /// Remote target connection or probe failure (`TargetsError` Display).
    #[error("{0}")]
    Remote(String),

    #[error("Agent ID cannot be empty")]
    IdEmpty,

    #[error("Agent display name cannot be empty")]
    DisplayNameEmpty,

    #[error("Agent global skills directory cannot be empty")]
    GlobalSkillsDirEmpty,

    #[error("Failed to retrieve newly created agent")]
    CreatedAgentMissing,
}
