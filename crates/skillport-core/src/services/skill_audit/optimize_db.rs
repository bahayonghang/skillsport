//! Database synchronization actions applied under `CentralMutationLock`
//! after filesystem mutations complete, strictly routed through
//! `crate::db::repos::*_repo`.

use std::path::{Path, PathBuf};

use crate::db::repos::{installations_repo, observations_repo, skills_repo};
use crate::db::{DbPool, Skill, SkillInstallation};
use crate::fs_util::run_blocking_fs_with;
use crate::paths::{paths_equivalent, slot_paths_equivalent};
use crate::services::installation::centralize::ensure_centralized;
use crate::services::scanner::parse_skill_md;

use super::types::SkillAuditError;

#[derive(Debug)]
pub(super) enum DbSyncAction {
    CleanupRemovedMount {
        entry_path: PathBuf,
        slug: String,
        central_skill_id: Option<String>,
        affected_agents: Vec<String>,
        observation_row_ids: Vec<(String, String)>,
    },
    UpdateLinkedInstallation {
        skill_id: String,
        affected_agents: Vec<String>,
        installed_path: PathBuf,
        target_dir: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub(super) enum CentralizeDbRollback {
    DeleteSeed(String),
    KeepCommittedCentral,
}

impl CentralizeDbRollback {
    pub(super) fn can_remove_central_dir_on_link_fault(&self) -> bool {
        matches!(self, Self::DeleteSeed(_))
    }
}

/// Centralize a local physical skill copy through the shared `ensure_centralized`
/// path while holding `CentralMutationGuard`, preserving any persisted `uid` and
/// parsed `SKILL.md` metadata. Cleans up any temporary DB seed row on error.
pub(super) async fn centralize_via_ensure_centralized(
    pool: &DbPool,
    slug: &str,
    fallback_name: &str,
    entry_path: &Path,
    target_dir: &Path,
) -> Result<(String, CentralizeDbRollback), (&'static str, &'static str)> {
    let manifest_path = entry_path.join("SKILL.md");
    let manifest_for_read = manifest_path.clone();
    let parsed = run_blocking_fs_with(
        "skill audit parse SKILL.md for centralize",
        move || {
            let info = parse_skill_md(&manifest_for_read);
            let content = std::fs::read_to_string(&manifest_for_read).ok();
            Ok::<_, std::io::Error>((info, content))
        },
        |_, msg| std::io::Error::other(msg),
    )
    .await
    .unwrap_or((None, None));
    let (info, raw_content) = parsed;
    let parsed_name = info
        .as_ref()
        .map(|i| i.name.clone())
        .unwrap_or_else(|| fallback_name.to_string());
    let parsed_desc = info.and_then(|i| i.description);
    let now_rfc3339 = chrono::Utc::now().to_rfc3339();

    let existing = match skills_repo::get_skill_by_id(pool, slug).await {
        Ok(row) => row,
        Err(err) => {
            tracing::warn!(slug, %err, "Failed to query existing skill row before ensure_centralized");
            return Err((
                "centralize_db_failed",
                "Failed to read skill catalog metadata before centralization",
            ));
        }
    };

    let rollback = if let Some(prev) = existing {
        let mut prepared = prev.clone();
        let needs_prepare = prepared.is_central
            || !paths_equivalent(Path::new(&prepared.file_path), &manifest_path);
        if needs_prepare {
            prepared.file_path = manifest_path.to_string_lossy().into_owned();
            prepared.is_central = false;
            if prepared.description.is_none() {
                prepared.description = parsed_desc;
            }
            if prepared.content.is_none() {
                prepared.content = raw_content;
            }
            prepared.scanned_at = now_rfc3339;
            if let Err(err) = skills_repo::upsert_skill(pool, &prepared).await {
                tracing::warn!(slug, %err, "Failed to prepare skill row for ensure_centralized");
                return Err((
                    "centralize_db_failed",
                    "Failed to update skill catalog metadata before centralization",
                ));
            }
        }
        CentralizeDbRollback::KeepCommittedCentral
    } else {
        let seed = Skill {
            id: slug.to_string(),
            uid: uuid::Uuid::new_v4().to_string(),
            name: parsed_name,
            description: parsed_desc,
            file_path: manifest_path.to_string_lossy().into_owned(),
            canonical_path: None,
            is_central: false,
            source: Some("local".to_string()),
            content: raw_content,
            scanned_at: now_rfc3339,
            fs_created_at: None,
            fs_updated_at: None,
        };
        if let Err(err) = skills_repo::upsert_skill(pool, &seed).await {
            tracing::warn!(slug, %err, "Failed to seed local skill row before ensure_centralized");
            return Err((
                "centralize_db_failed",
                "Failed to seed skill catalog metadata before centralization",
            ));
        }
        CentralizeDbRollback::DeleteSeed(slug.to_string())
    };

    if let Err(err) = ensure_centralized(pool, slug, target_dir).await {
        tracing::warn!(slug, %err, "ensure_centralized failed during skill audit deduplication");
        rollback_centralize_db(pool, &rollback).await;
        return Err((
            "centralize_copy_failed",
            "Failed to centralize skill into Central store",
        ));
    }

    let persisted_uid = match skills_repo::get_skill_by_id(pool, slug).await {
        Ok(Some(row)) => row.uid,
        Ok(None) => slug.to_string(),
        Err(err) => {
            tracing::warn!(slug, %err, "Failed to read centralized skill row after ensure_centralized");
            slug.to_string()
        }
    };
    Ok((persisted_uid, rollback))
}

pub(super) async fn rollback_centralize_db(pool: &DbPool, rollback: &CentralizeDbRollback) {
    match rollback {
        CentralizeDbRollback::DeleteSeed(skill_id) => {
            if let Err(err) = skills_repo::delete_skill(pool, skill_id).await {
                tracing::warn!(skill_id, %err, "Failed to delete seeded skill row during rollback");
            }
        }
        CentralizeDbRollback::KeepCommittedCentral => {
            // `skills_repo::upsert_skill` enforces monotonic `is_central = true` for
            // pre-existing rows; keep both the committed Central copy and DB row intact.
        }
    }
}

pub(super) async fn apply_db_sync_actions(
    pool: &DbPool,
    actions: Vec<DbSyncAction>,
) -> Result<(), SkillAuditError> {
    for action in actions {
        match action {
            DbSyncAction::CleanupRemovedMount {
                entry_path,
                slug,
                central_skill_id,
                affected_agents,
                observation_row_ids,
            } => {
                let mut skill_ids: Vec<String> = central_skill_id.into_iter().collect();
                if !skill_ids.contains(&slug) {
                    skill_ids.push(slug);
                }
                for agent_id in &affected_agents {
                    let mut row_ids: Vec<String> = observation_row_ids
                        .iter()
                        .filter(|(ag, _)| ag == agent_id)
                        .map(|(_, rid)| rid.clone())
                        .collect();
                    let live_obs =
                        observations_repo::get_agent_skill_observations(pool, agent_id).await?;
                    for obs in live_obs {
                        if slot_paths_equivalent(Path::new(&obs.dir_path), &entry_path)
                            && !row_ids.contains(&obs.row_id)
                        {
                            row_ids.push(obs.row_id);
                        }
                    }
                    for skill_id in &skill_ids {
                        installations_repo::delete_skill_installation_with_observations(
                            pool, skill_id, agent_id, &row_ids,
                        )
                        .await?;
                    }
                    for row_id in &row_ids {
                        observations_repo::delete_agent_skill_observation(pool, row_id).await?;
                    }
                }
            }
            DbSyncAction::UpdateLinkedInstallation {
                skill_id,
                affected_agents,
                installed_path,
                target_dir,
            } => {
                let existing = installations_repo::get_skill_installations(pool, &skill_id).await?;
                for agent_id in &affected_agents {
                    if let Some(prev) = existing.iter().find(|i| &i.agent_id == agent_id) {
                        let updated = SkillInstallation {
                            skill_id: skill_id.clone(),
                            agent_id: agent_id.clone(),
                            installed_path: installed_path.to_string_lossy().into_owned(),
                            link_type: "symlink".to_string(),
                            symlink_target: Some(target_dir.to_string_lossy().into_owned()),
                            created_at: prev.created_at.clone(),
                        };
                        installations_repo::upsert_skill_installation(pool, &updated).await?;
                    }
                }
            }
        }
    }
    Ok(())
}
