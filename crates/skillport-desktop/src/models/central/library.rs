//! Central metadata and full skill records, read from the same active target.

use std::collections::{HashMap, HashSet};

use skillport_core::db::{SavedView, SkillRepositoryWithStats, SkillTag, TagGroup};
use skillport_core::ipc_error::{IpcError, IpcResult};
use skillport_core::operations::{
    central_metadata, central_updates, logs, saved_views, skills, tag_groups, targets,
};
use skillport_core::services::saved_views::{CreateSavedViewInput, UpdateSavedViewInput};
use skillport_core::services::tag_groups::{CreateTagGroupInput, UpdateTagGroupInput};
use skillport_core::AppState;

use crate::views::central::{InitialList, Row};

pub(super) struct Prefetch {
    marker: i64,
    library: Library,
    initial: InitialList,
}

#[derive(Debug, Default)]
pub struct Library {
    pub target: String,
    pub rows: Vec<Row>,
    pub repositories: Vec<SkillRepositoryWithStats>,
    pub tags: Vec<SkillTag>,
    pub views: Vec<SavedView>,
    pub groups: Vec<TagGroup>,
}

pub(crate) async fn check_target(state: &AppState, expected: &str) -> IpcResult<()> {
    if targets::get_active_target(state).await?.id != expected {
        return Err(IpcError::new("internal.unexpected", "Target changed", true));
    }
    Ok(())
}

impl Library {
    /// The change marker covers the local database only. Leave remote cache
    /// opening and migrations on the normal, post-attachment path.
    pub(super) async fn prefetch(state: &AppState) -> IpcResult<Option<Prefetch>> {
        let target = targets::get_active_target(state).await?.id;
        if target != skillport_core::targets::LOCAL_TARGET_ID {
            return Ok(None);
        }
        let Ok(marker) = logs::get_data_change_marker(state).await else {
            return Ok(None);
        };
        let library = Self::load_target(state, target).await?;
        let initial = InitialList::prepare(&library.rows, &library.tags);
        crate::perf::mark("central-default-ready");
        Ok(Some(Prefetch {
            marker: marker.0,
            library,
            initial,
        }))
    }

    /// A CLI write or target switch may have happened before the shell's
    /// change watcher could establish its baseline. Never publish that snapshot.
    pub(super) async fn attach(
        state: &AppState,
        snapshot: Option<Prefetch>,
    ) -> IpcResult<(Self, Option<InitialList>)> {
        if let Some(Prefetch {
            marker,
            library,
            initial,
        }) = snapshot
        {
            if logs::get_data_change_marker(state)
                .await
                .is_ok_and(|current| current.0 == marker)
                && check_target(state, &library.target).await.is_ok()
            {
                crate::perf::mark("central-prefetch-used");
                return Ok((library, Some(initial)));
            }
        }
        Ok((Self::load(state).await?, None))
    }

    /// The 500-row page API cannot supply global facet counts. Fetch all
    /// records and metadata through the same operations used by 1.x.
    pub async fn load(state: &AppState) -> IpcResult<Self> {
        let target = targets::get_active_target(state).await?.id;
        Self::load_target(state, target).await
    }

    async fn load_target(state: &AppState, target: String) -> IpcResult<Self> {
        crate::perf::mark("central-read-start");
        // The first active_db() on a fresh WSL or SSH cache runs migrations
        // before the pool is published. Let a single operation finish opening
        // it before the metadata readers can race to initialize that file.
        let skills = skills::get_central_skills(state).await?;
        crate::perf::mark("central-skills-ready");
        let (repositories, tags, updates, reviews, views, groups) = tokio::try_join!(
            central_metadata::get_skill_repositories(state),
            central_metadata::get_skill_tags(state),
            central_updates::get_central_skill_update_states(state),
            central_metadata::get_pending_ai_tag_reviews(state),
            saved_views::list_saved_views(state),
            tag_groups::list_tag_groups(state)
        )?;
        check_target(state, &target).await?;
        crate::perf::mark("central-metadata-ready");
        let updates: HashMap<_, _> = updates
            .into_iter()
            .map(|s| (s.skill_id, s.status))
            .collect();
        let reviews: HashSet<_> = reviews.into_iter().map(|r| r.skill_id).collect();
        let rows = skills
            .into_iter()
            .map(|skill| {
                let status = updates.get(&skill.id).copied();
                let review = reviews.contains(&skill.id);
                Row::new(skill, status, review)
            })
            .collect();
        crate::perf::mark("central-rows-ready");
        Ok(Self {
            target,
            rows,
            repositories,
            tags,
            views,
            groups,
        })
    }

    pub fn can_save(&self, query: &str) -> bool {
        !query.is_empty() && !self.views.iter().any(|v| v.query == query)
    }
}

#[derive(Clone, Debug)]
pub enum Edit {
    Save(String, String),
    RenameView(String, String),
    PinView(String, bool),
    DeleteView(String),
    OrderViews(Vec<String>),
    CreateGroup(String),
    RenameGroup(String, String),
    DeleteGroup(String),
    OrderGroups(Vec<String>),
    Assign(String, Option<String>),
    PinRepository(String, bool),
}

impl Edit {
    pub async fn apply(self, state: &AppState, target: &str) -> IpcResult<()> {
        AppState::for_target(target, self.write(state)).await
    }

    async fn write(self, state: &AppState) -> IpcResult<()> {
        match self {
            Self::Save(name, query) => {
                saved_views::create_saved_view(
                    state,
                    CreateSavedViewInput {
                        name,
                        query,
                        icon: None,
                        pinned: false,
                    },
                )
                .await?;
            }
            Self::RenameView(id, name) => {
                saved_views::update_saved_view(
                    state,
                    id,
                    UpdateSavedViewInput {
                        name: Some(name),
                        ..Default::default()
                    },
                )
                .await?;
            }
            Self::PinView(id, pinned) => {
                saved_views::update_saved_view(
                    state,
                    id,
                    UpdateSavedViewInput {
                        pinned: Some(pinned),
                        ..Default::default()
                    },
                )
                .await?;
            }
            Self::DeleteView(id) => saved_views::delete_saved_view(state, id).await?,
            Self::OrderViews(ids) => saved_views::reorder_saved_views(state, ids).await?,
            Self::CreateGroup(name) => {
                tag_groups::create_tag_group(state, CreateTagGroupInput { name, color: None })
                    .await?;
            }
            Self::RenameGroup(id, name) => {
                tag_groups::update_tag_group(
                    state,
                    id,
                    UpdateTagGroupInput {
                        name: Some(name),
                        ..Default::default()
                    },
                )
                .await?;
            }
            Self::DeleteGroup(id) => tag_groups::delete_tag_group(state, id).await?,
            Self::OrderGroups(ids) => tag_groups::reorder_tag_groups(state, ids).await?,
            Self::Assign(tag, group) => tag_groups::set_tag_group(state, tag, group).await?,
            Self::PinRepository(id, pinned) => {
                central_metadata::set_skill_repository_pinned(state, id, pinned).await?;
            }
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_state::CoreState;

    #[tokio::test]
    async fn attaching_after_a_write_does_not_publish_the_pre_window_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let state = CoreState::new(dir.path().join("db.sqlite"))
            .get()
            .await
            .unwrap();
        let snapshot = Library::prefetch(&state).await.unwrap().unwrap();
        assert!(snapshot.library.views.is_empty());
        Edit::Save("new view".into(), "q=changed".into())
            .apply(&state, "local")
            .await
            .unwrap();
        let (current, initial) = Library::attach(&state, Some(snapshot)).await.unwrap();
        assert!(initial.is_none(), "the old row indices must be discarded");
        assert!(current.views.iter().any(|view| view.name == "new view"));
    }

    #[tokio::test]
    async fn edits_survive_reopening_and_never_apply_to_a_mismatched_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db.sqlite");
        let state = CoreState::new(path.clone()).get().await.unwrap();
        let tag = central_metadata::create_skill_tag(&state, "tag-test".into(), None, None)
            .await
            .unwrap();
        let initial = Library::load(&state).await.unwrap();
        assert!(initial.rows.is_empty());
        assert_eq!(initial.target, "local");
        let edit = Edit::Save("first".into(), "q=tag%3Atest".into());
        assert!(edit.clone().apply(&state, "other").await.is_err());
        assert!(Library::load(&state).await.unwrap().views.is_empty());
        for action in [
            edit,
            Edit::Save("second".into(), "q=other".into()),
            Edit::CreateGroup("one".into()),
            Edit::CreateGroup("two".into()),
        ] {
            action.apply(&state, "local").await.unwrap();
        }
        let current = Library::load(&state).await.unwrap();
        let first = current
            .views
            .iter()
            .find(|v| v.name == "first")
            .unwrap()
            .id
            .clone();
        let second = current
            .views
            .iter()
            .find(|v| v.name == "second")
            .unwrap()
            .id
            .clone();
        let one = current
            .groups
            .iter()
            .find(|g| g.name == "one")
            .unwrap()
            .id
            .clone();
        let two = current
            .groups
            .iter()
            .find(|g| g.name == "two")
            .unwrap()
            .id
            .clone();
        for action in [
            Edit::RenameView(first.clone(), "renamed".into()),
            Edit::OrderViews(vec![second.clone(), first.clone()]),
            Edit::RenameGroup(one.clone(), "changed".into()),
            Edit::OrderGroups(vec![two.clone(), one.clone()]),
            Edit::Assign(tag.id.clone(), Some(one.clone())),
        ] {
            action.apply(&state, "local").await.unwrap();
        }
        let state = CoreState::new(path).get().await.unwrap();
        let snapshot = Library::load(&state).await.unwrap();
        assert_eq!(
            snapshot
                .views
                .iter()
                .map(|v| v.name.as_str())
                .collect::<Vec<_>>(),
            ["second", "renamed"]
        );
        assert_eq!(snapshot.views[1].query, "q=tag%3Atest");
        assert_eq!(
            snapshot
                .groups
                .iter()
                .map(|v| v.name.as_str())
                .collect::<Vec<_>>(),
            ["two", "changed"]
        );
        assert_eq!(
            snapshot
                .tags
                .iter()
                .find(|t| t.id == tag.id)
                .unwrap()
                .group_id
                .as_ref(),
            Some(&one)
        );
        Edit::PinView(first.clone(), true)
            .apply(&state, "local")
            .await
            .unwrap();
        assert_eq!(Library::load(&state).await.unwrap().views[0].id, first);
        for action in [Edit::DeleteGroup(one), Edit::DeleteView(first)] {
            action.apply(&state, "local").await.unwrap();
        }
        let snapshot = Library::load(&state).await.unwrap();
        assert_eq!(snapshot.views.len(), 1);
        assert_eq!(snapshot.groups.len(), 1);
        assert!(snapshot
            .tags
            .iter()
            .find(|t| t.id == tag.id)
            .unwrap()
            .group_id
            .is_none());
    }
}
