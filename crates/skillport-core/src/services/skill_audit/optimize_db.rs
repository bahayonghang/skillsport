//! Database synchronization actions applied under `CentralMutationLock`
//! after filesystem mutations complete, strictly routed through
//! `crate::db::repos::*_repo`.

use std::path::{Path, PathBuf};

use crate::db::repos::{installations_repo, observations_repo, skills_repo};
use crate::db::{DbPool, Skill, SkillInstallation};
use crate::paths::slot_paths_equivalent;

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
    UpsertCentralizedSkill {
        slug: String,
        skill_name: String,
        central_dir: PathBuf,
    },
    UpdateLinkedInstallation {
        skill_id: String,
        affected_agents: Vec<String>,
        installed_path: PathBuf,
        target_dir: PathBuf,
    },
}

pub(super) async fn apply_db_sync_actions(
    pool: &DbPool,
    actions: Vec<DbSyncAction>,
) -> Result<(), SkillAuditError> {
    let now_rfc3339 = chrono::Utc::now().to_rfc3339();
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
            DbSyncAction::UpsertCentralizedSkill {
                slug,
                skill_name,
                central_dir,
            } => {
                let existing = skills_repo::get_skill_by_id(pool, &slug).await?;
                let skill = if let Some(mut row) = existing {
                    row.canonical_path = Some(central_dir.to_string_lossy().into_owned());
                    row.file_path = central_dir.join("SKILL.md").to_string_lossy().into_owned();
                    row.is_central = true;
                    row.scanned_at = now_rfc3339.clone();
                    row
                } else {
                    Skill {
                        id: slug.clone(),
                        uid: slug,
                        name: skill_name,
                        description: None,
                        file_path: central_dir.join("SKILL.md").to_string_lossy().into_owned(),
                        canonical_path: Some(central_dir.to_string_lossy().into_owned()),
                        is_central: true,
                        source: Some("local".to_string()),
                        content: None,
                        scanned_at: now_rfc3339.clone(),
                        fs_created_at: None,
                        fs_updated_at: None,
                    }
                };
                skills_repo::upsert_skill(pool, &skill).await?;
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
