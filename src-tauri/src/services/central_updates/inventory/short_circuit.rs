use std::collections::{HashMap, HashSet};

use crate::db::{
    SkillRepository, SkillRepositoryMember, SkillRepositoryPendingAddition, SkillRepositorySyncSkip,
};
use crate::services::github_import::GitHubRepoRef;

use super::super::fs::{normalize_repo_path, EMPTY_MANIFEST_HASH};
use super::super::snapshots::{repo_cache_key, UpdateCenterRepoPlan};
use super::super::types::{PreparedSkillUpdate, SkillUpdateStatus};
use super::{additions, prepared_repo_ref};

pub(super) struct UpdateCenterRepoPlanBundle {
    pub(super) repo_plans: HashMap<String, UpdateCenterRepoPlan>,
    pub(super) skipped_paths_by_repo: HashMap<String, HashSet<String>>,
    pub(super) member_paths_by_repo: HashMap<String, HashSet<String>>,
    pub(super) pending_by_repo: HashMap<String, Vec<SkillRepositoryPendingAddition>>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_update_center_repo_plans(
    snapshot_repos: &[GitHubRepoRef],
    repository_id_by_snapshot_key: &HashMap<String, String>,
    repository_ids: &[String],
    valid_repositories: &[(SkillRepository, GitHubRepoRef)],
    prepared: &[PreparedSkillUpdate],
    provenance_by_skill_id: &HashMap<String, (Option<String>, Option<String>)>,
    sync_skips: &[SkillRepositorySyncSkip],
    existing_pending_additions: Vec<SkillRepositoryPendingAddition>,
    central_repo_members: &[SkillRepositoryMember],
    include_sync_buckets: bool,
) -> UpdateCenterRepoPlanBundle {
    let mut skipped_paths_by_repo = HashMap::<String, HashSet<String>>::new();
    for skip in sync_skips {
        if let Ok(path) = normalize_repo_path(&skip.source_path) {
            skipped_paths_by_repo
                .entry(skip.repository_id.clone())
                .or_default()
                .insert(path);
        }
    }
    let mut member_paths_by_repo = HashMap::<String, HashSet<String>>::new();
    let mut member_skill_ids_by_repo = HashMap::<String, HashSet<String>>::new();
    for member in central_repo_members {
        member_skill_ids_by_repo
            .entry(member.repository.id.clone())
            .or_default()
            .insert(member.skill_id.clone());
        if let Some(source_path) = member.source_path.as_deref() {
            if let Ok(path) = normalize_repo_path(source_path) {
                member_paths_by_repo
                    .entry(member.repository.id.clone())
                    .or_default()
                    .insert(path);
            }
        }
    }
    let mut pending_by_repo = HashMap::<String, Vec<SkillRepositoryPendingAddition>>::new();
    for row in existing_pending_additions {
        pending_by_repo
            .entry(row.repository_id.clone())
            .or_default()
            .push(row);
    }

    let repository_ids_set = repository_ids.iter().cloned().collect::<HashSet<_>>();
    let valid_repo_by_id = valid_repositories
        .iter()
        .map(|(repository, _)| (repository.id.clone(), repository))
        .collect::<HashMap<_, _>>();
    let mut prepared_by_repo_key = HashMap::<String, Vec<&PreparedSkillUpdate>>::new();
    for prepared_skill in prepared {
        if let Some(repo) = prepared_repo_ref(prepared_skill) {
            prepared_by_repo_key
                .entry(repo_cache_key(&repo))
                .or_default()
                .push(prepared_skill);
        }
    }

    let mut repo_plans = HashMap::<String, UpdateCenterRepoPlan>::new();
    for repo in snapshot_repos {
        let key = repo_cache_key(repo);
        if repo_plans.contains_key(&key) {
            continue;
        }
        let Some(repository_id) = repository_id_by_snapshot_key.get(&key) else {
            continue;
        };
        let repo_sync_active =
            include_sync_buckets && repository_ids_set.contains(repository_id.as_str());
        let repo_prepared = prepared_by_repo_key
            .get(&key)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let mut tracked_source_paths = HashSet::new();
        let mut tracked_skill_ids = HashSet::new();
        for item in repo_prepared {
            tracked_skill_ids.insert(item.skill.id.clone());
            if let Some(source) = &item.source {
                tracked_source_paths.insert(source.source_path.clone());
            }
        }
        if repo_sync_active {
            if let Some(paths) = member_paths_by_repo.get(repository_id) {
                tracked_source_paths.extend(paths.iter().cloned());
            }
            if let Some(ids) = member_skill_ids_by_repo.get(repository_id) {
                tracked_skill_ids.extend(ids.iter().cloned());
            }
        }
        let skipped_source_paths = if repo_sync_active {
            skipped_paths_by_repo
                .get(repository_id)
                .cloned()
                .unwrap_or_default()
        } else {
            HashSet::new()
        };

        let short_circuit_commit_sha = if repo_sync_active {
            sync_mode_short_circuit_sha(
                valid_repo_by_id.get(repository_id).copied(),
                repo_prepared,
                provenance_by_skill_id,
                pending_by_repo
                    .get(repository_id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
            )
        } else {
            regular_mode_short_circuit_sha(repo_prepared, provenance_by_skill_id)
        };

        repo_plans.insert(
            key,
            UpdateCenterRepoPlan {
                short_circuit_commit_sha,
                tracked_source_paths,
                tracked_skill_ids,
                skipped_source_paths,
                include_sync_buckets: repo_sync_active,
            },
        );
    }

    UpdateCenterRepoPlanBundle {
        repo_plans,
        skipped_paths_by_repo,
        member_paths_by_repo,
        pending_by_repo,
    }
}

pub(super) fn is_skill_local_undrifted(
    prepared: &PreparedSkillUpdate,
    provenance_digest: Option<&str>,
) -> bool {
    let Some(local_hash) = prepared.local_hash.as_deref() else {
        return false;
    };
    if local_hash == EMPTY_MANIFEST_HASH {
        return false;
    }
    if let Some(expected_digest) = provenance_digest {
        prepared.local_content_digest.as_deref() == Some(expected_digest)
    } else {
        prepared.previous_state.as_ref().is_some_and(|prev| {
            prev.status == SkillUpdateStatus::UpToDate
                && prev.last_remote_hash.is_some()
                && prev.last_remote_hash == prev.latest_remote_hash
                && prev.last_remote_hash.as_deref() == Some(local_hash)
        })
    }
}

pub(super) fn regular_mode_short_circuit_sha(
    repo_prepared: &[&PreparedSkillUpdate],
    provenance_by_skill_id: &HashMap<String, (Option<String>, Option<String>)>,
) -> Option<String> {
    if repo_prepared.is_empty() {
        return None;
    }
    let mut common_sha: Option<&str> = None;
    for prepared in repo_prepared {
        let (member_sha, member_digest) = provenance_by_skill_id.get(&prepared.skill.id)?;
        let sha = member_sha.as_deref()?;
        if crate::services::github_import::validate_commit_sha(sha).is_err() {
            return None;
        }
        if let Some(expected) = common_sha {
            if expected != sha {
                return None;
            }
        } else {
            common_sha = Some(sha);
        }
        if !is_skill_local_undrifted(prepared, member_digest.as_deref()) {
            return None;
        }
    }
    common_sha.map(str::to_string)
}

pub(super) fn sync_mode_short_circuit_sha(
    repository: Option<&SkillRepository>,
    repo_prepared: &[&PreparedSkillUpdate],
    provenance_by_skill_id: &HashMap<String, (Option<String>, Option<String>)>,
    pending_rows: &[SkillRepositoryPendingAddition],
) -> Option<String> {
    let expected_sha = repository?.last_synced_commit_sha.as_deref()?;
    if crate::services::github_import::validate_commit_sha(expected_sha).is_err() {
        return None;
    }
    for prepared in repo_prepared {
        let (member_sha, member_digest) = provenance_by_skill_id.get(&prepared.skill.id)?;
        if member_sha.as_deref() != Some(expected_sha) {
            return None;
        }
        if !is_skill_local_undrifted(prepared, member_digest.as_deref()) {
            return None;
        }
    }
    let mut shared_digest: Option<&str> = None;
    for row in pending_rows {
        if row.resolved_commit_sha.as_deref() != Some(expected_sha) {
            return None;
        }
        let digest = row.snapshot_digest.as_deref()?;
        if !additions::is_snapshot_digest(digest) {
            return None;
        }
        if let Some(current) = shared_digest {
            if current != digest {
                return None;
            }
        } else {
            shared_digest = Some(digest);
        }
    }
    Some(expected_sha.to_string())
}
