//! 仓库同步预览不写入普通清单。保留原候选，回读时重新核对来源、冲突和跳过状态。
use super::{IpcResult, Review};
use crate::models::central::{library::check_target, Library};
use skillport_core::{
    db::{SkillRepository, SkillUpdateState, SkillUpdateStatus},
    operations::{central_metadata, central_updates, skills},
    services::central_updates::inventory::{RemoteAddedSkill, RemoteMissingSkill},
    AppState,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub struct QueuedSync {
    pub(crate) review: Arc<Review>,
    pub(crate) updates: Vec<String>,
    pub(crate) repositories: Vec<String>,
    pub(crate) library: Arc<Library>,
}

fn same_source(a: &SkillRepository, b: &SkillRepository) -> bool {
    a.id == b.id
        && a.source_type == b.source_type
        && !a.is_unknown
        && !b.is_unknown
        && a.url == b.url
        && a.owner == b.owner
        && a.repo == b.repo
        && a.branch == b.branch
}

fn same_missing(a: &SkillUpdateState, b: &SkillUpdateState) -> bool {
    a.skill_id == b.skill_id
        && a.source_type == b.source_type
        && a.source_url == b.source_url
        && a.ref_name == b.ref_name
        && a.source_path == b.source_path
        && a.last_remote_hash == b.last_remote_hash
        && a.latest_remote_hash == b.latest_remote_hash
        && a.status == SkillUpdateStatus::RemoteMissing
        && b.status == SkillUpdateStatus::RemoteMissing
}

fn same_addition(a: &RemoteAddedSkill, b: &RemoteAddedSkill) -> bool {
    a.repository_id == b.repository_id
        && a.source_path == b.source_path
        && a.skill_id == b.skill_id
        && a.conflict_existing_skill_id == b.conflict_existing_skill_id
}

impl QueuedSync {
    pub(crate) fn matches(&self, fresh: &Review) -> bool {
        let old = &self.review;
        let additions = |a: &[RemoteAddedSkill], b: &[RemoteAddedSkill]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_addition(a, b))
        };
        fresh.repository
            && fresh.data.updatable.is_empty()
            && additions(&old.data.remote_added, &fresh.data.remote_added)
            && additions(&old.skipped, &fresh.skipped)
            && old.data.remote_missing.len() == fresh.data.remote_missing.len()
            && old
                .data
                .remote_missing
                .iter()
                .zip(&fresh.data.remote_missing)
                .all(|(a, b)| {
                    a.repository_id == b.repository_id && same_missing(&a.state, &b.state)
                })
    }

    /// 失效时保留普通清单，不把普通清单当成可继续执行的仓库决策。
    pub(super) async fn reread(&self, state: &AppState, inventory: Review) -> IpcResult<Review> {
        check_target(state, &self.library.target).await?;
        let repositories = central_metadata::get_skill_repositories(state).await?;
        for id in &self.repositories {
            let before = self
                .library
                .repositories
                .iter()
                .find(|r| &r.repository.id == id);
            let now = repositories.iter().find(|r| &r.repository.id == id);
            if !before
                .zip(now)
                .is_some_and(|(a, b)| same_source(&a.repository, &b.repository))
            {
                return Ok(inventory);
            }
        }
        let current = skills::get_central_skills(state).await?;
        let by_id: HashMap<_, _> = current.iter().map(|s| (&s.id, s)).collect();
        let before: HashMap<_, _> = self
            .library
            .rows
            .iter()
            .map(|r| (&r.skill.id, &r.skill))
            .collect();
        let unchanged = |id: &String| {
            before.get(id).zip(by_id.get(id)).is_some_and(|(a, b)| {
                !a.uid.is_empty()
                    && a.uid == b.uid
                    && a.source_path == b.source_path
                    && a.repository
                        .as_ref()
                        .zip(b.repository.as_ref())
                        .is_some_and(|(a, b)| same_source(a, b))
            })
        };
        if !self.updates.iter().all(unchanged) {
            return Ok(inventory);
        }
        let old = &self.review;
        if !old.data.remote_added.is_empty() || !old.skipped.is_empty() {
            let installed: HashSet<_> = current
                .iter()
                .filter_map(|s| Some((&s.repository.as_ref()?.id, s.source_path.as_ref()?)))
                .collect();
            let skips =
                central_updates::get_repository_sync_skips(state, &self.repositories).await?;
            let skips: HashMap<_, _> = skips
                .iter()
                .map(|s| ((&s.repository_id, &s.source_path), &s.skill_id))
                .collect();
            for (items, skipped) in [(&old.data.remote_added, false), (&old.skipped, true)] {
                for item in items {
                    let key = (&item.repository_id, &item.source_path);
                    if !self.repositories.contains(&item.repository_id)
                        || installed.contains(&key)
                        || skips.get(&key).copied() != skipped.then_some(&item.skill_id)
                        || by_id.get(&item.skill_id).map(|s| &s.id)
                            != item.conflict_existing_skill_id.as_ref()
                        || item
                            .conflict_existing_skill_id
                            .as_ref()
                            .is_some_and(|id| !unchanged(id))
                    {
                        return Ok(inventory);
                    }
                }
            }
        }
        let mut fresh = Review::empty();
        fresh.repository = true;
        if !old.data.remote_missing.is_empty() {
            let states = central_updates::get_central_skill_update_states(state).await?;
            let states: HashMap<_, _> = states.iter().map(|s| (&s.skill_id, s)).collect();
            for item in &old.data.remote_missing {
                let id = &item.state.skill_id;
                if !unchanged(id)
                    || !states.get(id).is_some_and(|s| same_missing(&item.state, s))
                    || item.repository_id.as_ref() != by_id[id].repository.as_ref().map(|r| &r.id)
                {
                    return Ok(inventory);
                }
                fresh.data.remote_missing.push(RemoteMissingSkill {
                    state: item.state.clone(),
                    repository_id: item.repository_id.clone(),
                    diagnostics: None,
                });
            }
        }
        check_target(state, &self.library.target).await?;
        fresh.data.remote_added.clone_from(&old.data.remote_added);
        fresh.skipped.clone_from(&old.skipped);
        fresh
            .data
            .failed_repositories
            .clone_from(&old.data.failed_repositories);
        Ok(fresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skillport_core::{db, test_support};

    #[tokio::test]
    async fn reread_requires_the_same_source_and_skip_decision() {
        let state = test_support::app_state(test_support::mem_pool_single_conn().await);
        let repo = |branch| {
            db::create_or_update_skill_repository(
                &state.db,
                Some("repo"),
                "sample",
                "github",
                Some("owner"),
                Some("sample"),
                Some(branch),
                Some("https://github.com/owner/sample"),
                false,
            )
        };
        repo("main").await.unwrap();
        let mut review = Review::empty();
        review.repository = true;
        review.data.remote_added.push(RemoteAddedSkill {
            repository_id: "repo".into(),
            source_path: "skills/add".into(),
            skill_id: "add".into(),
            skill_name: "Add".into(),
            conflict_existing_skill_id: None,
        });
        let queue = QueuedSync {
            library: Arc::new(Library {
                target: "local".into(),
                repositories: central_metadata::get_skill_repositories(&state)
                    .await
                    .unwrap(),
                ..Default::default()
            }),
            repositories: vec!["repo".into()],
            updates: vec![],
            review: Arc::new(review),
        };
        let valid =
            || async { queue.matches(&queue.reread(&state, Review::empty()).await.unwrap()) };
        assert!(valid().await);
        repo("other").await.unwrap();
        assert!(!valid().await);
        repo("main").await.unwrap();
        db::upsert_skill_repository_sync_skip(&state.db, "repo", "skills/add", "add", "Add")
            .await
            .unwrap();
        assert!(!valid().await);
    }
}
