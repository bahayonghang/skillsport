//! Central metadata service: source repositories, manual tags and AI tag
//! review decisions. Shells resolve the target pool and audit the call; the
//! defaults (manual source type, manual tag source) live here.

mod error;
pub use error::CentralMetadataError;

use crate::db::repos::{repositories_repo, tags_repo};
use crate::db::{
    CentralTopTag, DbPool, SkillAiTagReview, SkillRepository, SkillRepositoryWithStats, SkillTag,
};

/// Fields of a source repository create/update request.
#[derive(Debug, Clone, Default)]
pub struct SkillRepositoryInput {
    /// Existing repository id to update; `None` creates a new repository.
    pub id: Option<String>,
    pub name: String,
    /// Defaults to `manual`.
    pub source_type: Option<String>,
    pub owner: Option<String>,
    pub repo: Option<String>,
    pub branch: Option<String>,
    pub url: Option<String>,
    pub is_unknown: Option<bool>,
}

pub async fn list_repositories(
    pool: &DbPool,
) -> Result<Vec<SkillRepositoryWithStats>, CentralMetadataError> {
    repositories_repo::get_skill_repositories_with_stats(pool)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn save_repository(
    pool: &DbPool,
    input: &SkillRepositoryInput,
) -> Result<SkillRepository, CentralMetadataError> {
    repositories_repo::create_or_update_skill_repository(
        pool,
        input.id.as_deref(),
        &input.name,
        input.source_type.as_deref().unwrap_or("manual"),
        input.owner.as_deref(),
        input.repo.as_deref(),
        input.branch.as_deref(),
        input.url.as_deref(),
        input.is_unknown.unwrap_or(false),
    )
    .await
    .map_err(CentralMetadataError::from)
}

pub async fn assign_skills_to_repository(
    pool: &DbPool,
    repository_id: &str,
    skill_ids: &[String],
) -> Result<(), CentralMetadataError> {
    repositories_repo::assign_skills_to_repository(pool, repository_id, skill_ids, None)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn set_repository_pinned(
    pool: &DbPool,
    repository_id: &str,
    pinned: bool,
) -> Result<SkillRepository, CentralMetadataError> {
    repositories_repo::set_skill_repository_pinned(pool, repository_id, pinned)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn list_tags(pool: &DbPool) -> Result<Vec<SkillTag>, CentralMetadataError> {
    tags_repo::get_skill_tags(pool)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn list_top_tags(
    pool: &DbPool,
    limit: u32,
) -> Result<Vec<CentralTopTag>, CentralMetadataError> {
    tags_repo::list_central_top_tags(pool, limit)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn create_tag(
    pool: &DbPool,
    name: &str,
    description: Option<&str>,
    color: Option<&str>,
) -> Result<SkillTag, CentralMetadataError> {
    tags_repo::create_skill_tag(pool, name, description, color)
        .await
        .map_err(CentralMetadataError::from)
}

/// Assign tags to skills as a manual (user) decision.
pub async fn assign_tags_manually(
    pool: &DbPool,
    skill_ids: &[String],
    tag_ids: &[String],
) -> Result<(), CentralMetadataError> {
    tags_repo::assign_skill_tags(pool, skill_ids, tag_ids, "manual", None, None)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn unassign_tags(
    pool: &DbPool,
    skill_id: &str,
    tag_ids: &[String],
) -> Result<(), CentralMetadataError> {
    tags_repo::unassign_skill_tags(pool, skill_id, tag_ids)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn list_pending_ai_reviews(
    pool: &DbPool,
) -> Result<Vec<SkillAiTagReview>, CentralMetadataError> {
    tags_repo::get_pending_ai_tag_reviews(pool)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn accept_ai_review(
    pool: &DbPool,
    skill_id: &str,
    tag_ids: &[String],
) -> Result<(), CentralMetadataError> {
    tags_repo::accept_ai_tag_reviews(pool, skill_id, tag_ids)
        .await
        .map_err(CentralMetadataError::from)
}

pub async fn skip_ai_review(pool: &DbPool, skill_id: &str) -> Result<(), CentralMetadataError> {
    tags_repo::skip_ai_tag_reviews(pool, skill_id)
        .await
        .map_err(CentralMetadataError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn repository_save_defaults_to_manual_known_source_and_lists_it() {
        let pool = crate::test_support::mem_pool().await;
        let saved = save_repository(
            &pool,
            &SkillRepositoryInput {
                name: "Team skills".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(saved.source_type, "manual");
        assert!(!saved.is_unknown);

        let pinned = set_repository_pinned(&pool, &saved.id, true).await.unwrap();
        assert!(pinned.pinned);
        assert!(list_repositories(&pool)
            .await
            .unwrap()
            .iter()
            .any(|repository| repository.repository.id == saved.id));
    }

    #[tokio::test]
    async fn created_tag_is_listed() {
        let pool = crate::test_support::mem_pool().await;
        let tag = create_tag(&pool, "review-me", None, Some("#336699"))
            .await
            .unwrap();
        assert!(list_tags(&pool)
            .await
            .unwrap()
            .iter()
            .any(|listed| listed.id == tag.id));
    }
}
