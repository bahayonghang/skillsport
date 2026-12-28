//! Scope and decisions shared by the check, inventory and repository dialogs.
mod failure;
pub(crate) use failure::match_failures;
pub use failure::{failure_action, failure_message};
mod meta;
mod scope;
mod selection;
#[cfg(test)]
mod tests;
mod time;
use super::actions::Delete;
use crate::i18n::{keys::central as c, Key};
pub use meta::{
    chips_for_row, chips_for_row_in, format_hash_pair, resolve_repository_label_in, source_url,
    MetaChip, MetaChipKind,
};
pub(crate) use scope::CheckPreview;
pub use scope::{
    resolve_check_scope, CheckRepo, CheckScopeInput, CheckScopeLabel, CheckScopeUnit, Opener,
    ResolvedCheckScope,
};
pub use selection::{decision_count, selection_summary};
use skillport_core::services::central_updates::inventory::*;
use skillport_core::services::{
    central_skills::DeleteCentralSkillPreview,
    central_updates::{
        CentralRepositoryAddedSkillSelection, CentralRepositoryAdditionSkipRequest,
        CentralRepositoryAdditionUnskipRequest,
    },
    github_import::{DuplicateResolution, GitHubSkillImportSelection},
};
use std::collections::HashMap;
use std::collections::HashSet;
pub use time::format_last_refreshed;
use SkillRefreshMode::Sync;
use SkillRefreshScopeKind::Repositories;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tab {
    Updates,
    Added,
    Skipped,
    Missing,
    Failed,
    Duplicates,
    Leftovers,
    Orphans,
    Unsupported,
}

impl Tab {
    pub const ALL: [Tab; 9] = [
        Self::Updates,
        Self::Added,
        Self::Skipped,
        Self::Missing,
        Self::Failed,
        Self::Duplicates,
        Self::Leftovers,
        Self::Orphans,
        Self::Unsupported,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Pending,
    Import,
    Skip,
    Rename(String),
    DeleteConflict,
    Reshow,
}
impl Choice {
    pub fn default_for(item: &RemoteAddedSkill) -> Self {
        if item.conflict_existing_skill_id.is_some() {
            Self::Skip
        } else {
            Self::Import
        }
    }
}

pub struct Review {
    pub preview_error: Option<skillport_core::ipc_error::IpcError>,
    pub data: SkillUpdateInventory,
    pub skipped: Vec<RemoteAddedSkill>,
    pub repository: bool,
    pub previews: HashMap<String, DeleteCentralSkillPreview>,
}
pub struct CleanupGroup<'a> {
    pub agent: &'a String,
    pub skill: &'a str,
    pub paths: &'a [String],
    pub plugins: &'a [String],
}
impl Review {
    pub fn cleanup_group(&self, tab: Tab, i: usize) -> CleanupGroup<'_> {
        match tab {
            Tab::Leftovers => {
                let g = &self.data.deleted_platform_copies[i];
                CleanupGroup {
                    agent: &g.agent_id,
                    skill: &g.skill_name,
                    paths: &g.writable_paths,
                    plugins: &[],
                }
            }
            Tab::Duplicates => {
                let g = &self.data.platform_duplicates[i];
                CleanupGroup {
                    agent: &g.agent_id,
                    skill: &g.skill_name,
                    paths: &g.writable_paths,
                    plugins: &g.plugin_paths,
                }
            }
            _ => unreachable!("cleanup rows are only rendered on the two platform tabs"),
        }
    }
    pub fn from_sync(
        preview: skillport_core::services::central_updates::CentralRepositorySyncPreview,
    ) -> Self {
        use skillport_core::services::central_updates::CentralRemoteAddedSkill;
        let convert = |item: CentralRemoteAddedSkill| RemoteAddedSkill {
            repository_id: item.repository_id,
            source_path: item.preview.source_path,
            skill_id: item.preview.skill_id,
            skill_name: item.preview.skill_name,
            conflict_existing_skill_id: item.preview.conflict.map(|c| c.existing_skill_id),
        };
        let mut review = Self::empty();
        review.repository = true;
        review.data.updatable = preview
            .states
            .into_iter()
            .filter(|s| s.status == skillport_core::db::SkillUpdateStatus::UpdateAvailable)
            .map(|state| UpdatableSkill {
                state,
                repository_id: None,
                diagnostics: None,
            })
            .collect();
        review.data.remote_added = preview.remote_added.into_iter().map(convert).collect();
        review.skipped = preview
            .skipped_remote_added
            .into_iter()
            .map(convert)
            .collect();
        review.data.remote_missing = preview
            .remote_missing
            .into_iter()
            .map(|m| RemoteMissingSkill {
                state: m.state,
                repository_id: m.repository_id,
                diagnostics: None,
            })
            .collect();
        review.data.failed_repositories = preview
            .failed_repositories
            .into_iter()
            .map(|f| FailedRepository {
                repository_id: f.repository_id,
                error: String::new(),
                error_code: None,
                diagnostic_category: None,
                retry: FailedRepositoryRetry::Unknown,
                diagnostics: None,
            })
            .collect();
        review
    }
    pub fn take_update_queue(&mut self) -> Vec<String> {
        std::mem::take(&mut self.data.updatable)
            .into_iter()
            .map(|r| r.state.skill_id)
            .collect()
    }
    pub fn empty() -> Self {
        Self::new(SkillUpdateInventory {
            updatable: Vec::new(),
            remote_added: Vec::new(),
            remote_missing: Vec::new(),
            unsupported: Vec::new(),
            platform_duplicates: Vec::new(),
            deleted_platform_copies: Vec::new(),
            orphans: Vec::new(),
            failed_repositories: Vec::new(),
            snapshot_retry_attempted: None,
            snapshot_retry_recovered: None,
            generated_at: String::new(),
        })
    }
    pub fn retry(&self, row: Option<usize>) -> Option<(Vec<String>, Option<SkillRefreshMode>)> {
        use FailedRepositoryRetry::*;
        let failures = &self.data.failed_repositories;
        if let Some(index) = row {
            let failed = failures.get(index)?;
            let mode = match failed.retry {
                Retryable => None,
                DecisionRequired => Some(Sync),
                Unknown => return None,
            };
            return Some((vec![failed.repository_id.clone()], mode));
        }
        let ids: Vec<_> = failures
            .iter()
            .filter(|r| r.retry == Retryable)
            .map(|r| r.repository_id.clone())
            .collect();
        (!ids.is_empty()).then_some((ids, None))
    }
    pub fn new(data: SkillUpdateInventory) -> Self {
        Self {
            data,
            skipped: Vec::new(),
            repository: false,
            previews: HashMap::new(),
            preview_error: None,
        }
    }
    pub fn tabs(&self) -> &'static [Tab] {
        use Tab::*;
        if self.repository {
            &[Added, Skipped, Missing, Failed]
        } else {
            &[
                Updates,
                Added,
                Missing,
                Failed,
                Duplicates,
                Leftovers,
                Orphans,
                Unsupported,
            ]
        }
    }
    pub fn count(&self, t: Tab) -> usize {
        use Tab::*;
        match t {
            Updates => self.data.updatable.len(),
            Added => self.data.remote_added.len(),
            Skipped => self.skipped.len(),
            Missing => self.data.remote_missing.len(),
            Failed => self.data.failed_repositories.len(),
            Duplicates => self.data.platform_duplicates.len(),
            Leftovers => self.data.deleted_platform_copies.len(),
            Orphans => self.data.orphans.len(),
            Unsupported => self.data.unsupported.len(),
        }
    }
    pub(crate) fn first_nonempty(&self) -> Option<Tab> {
        self.tabs().iter().copied().find(|&t| self.count(t) > 0)
    }
    /// 写后回读只保留仍可见且有内容的标签，其他情况按入口顺序定位。
    pub(crate) fn opening_tab(&self, retained: Option<Tab>) -> Tab {
        retained
            .filter(|&tab| self.tabs().contains(&tab) && self.count(tab) > 0)
            .or_else(|| self.first_nonempty())
            .unwrap_or(self.tabs()[0])
    }
}

pub struct Draft {
    pub updates: HashSet<String>,
    pub added: Vec<Choice>,
    pub skipped: Vec<Choice>,
    pub delete: HashSet<String>,
    pub copies: HashMap<String, Delete>,
    pub local: bool,
    allowed: Option<Vec<String>>,
    cleanup: HashMap<(Tab, usize), HashSet<String>>,
}
impl Draft {
    pub fn new(review: &Review, allowed: Option<&[String]>, local: bool) -> Self {
        let data = &review.data;
        let mut draft = Self {
            updates: data
                .updatable
                .iter()
                .filter(|r| {
                    r.state.status == skillport_core::db::SkillUpdateStatus::UpdateAvailable
                })
                .map(|r| r.state.skill_id.clone())
                .collect(),
            added: data.remote_added.iter().map(Choice::default_for).collect(),
            skipped: vec![Choice::Skip; review.skipped.len()],
            delete: HashSet::new(),
            copies: HashMap::new(),
            local,
            allowed: allowed.map(<[_]>::to_vec),
            cleanup: HashMap::new(),
        };
        if allowed.is_some() {
            draft.select_cleanup(review, Tab::Duplicates, true);
            draft.select_cleanup(review, Tab::Leftovers, true);
        }
        draft
    }
    /// Carry the choices of `before` over to the inventory read after a write.
    /// Items that were not on screen before keep their defaults.
    pub fn keep_choices(&mut self, review: &Review, before: &Review, old: Self) {
        let offered: HashSet<&str> = before
            .data
            .updatable
            .iter()
            .map(|r| r.state.skill_id.as_str())
            .collect();
        self.updates
            .retain(|id| !offered.contains(id.as_str()) || old.updates.contains(id));
        carry_additions(
            (&review.data.remote_added, &mut self.added),
            (&before.data.remote_added, old.added),
        );
        carry_additions(
            (&review.skipped, &mut self.skipped),
            (&before.skipped, old.skipped),
        );
        self.delete = old.delete;
        self.delete.retain(|id| {
            let missing = &review.data.remote_missing;
            review.previews.contains_key(id) && missing.iter().any(|m| m.state.skill_id == *id)
        });
        self.copies = old.copies;
        for tab in [Tab::Duplicates, Tab::Leftovers] {
            // Agents can share a path, so a path alone does not identify a choice.
            let mut choices = HashMap::new();
            for i in 0..before.count(tab) {
                let group = before.cleanup_group(tab, i);
                let chosen = old.cleanup.get(&(tab, i));
                for path in group.paths {
                    let selected = chosen.is_some_and(|set| set.contains(path));
                    choices.insert((group.agent, path), selected);
                }
            }
            for i in 0..review.count(tab) {
                let group = review.cleanup_group(tab, i);
                for path in group.paths {
                    let selected = self
                        .cleanup_selection(tab, i)
                        .is_some_and(|set| set.contains(path));
                    if choices.get(&(group.agent, path)) == Some(&!selected) {
                        self.toggle_cleanup(review, tab, i, path);
                    }
                }
            }
        }
    }
    pub fn cleanup_selection(&self, tab: Tab, i: usize) -> Option<&HashSet<String>> {
        self.cleanup.get(&(tab, i))
    }
    pub fn cleanup_enabled(&self, tab: Tab, agent: &String) -> bool {
        self.permits(agent) && (tab != Tab::Duplicates || self.local)
    }
    pub fn toggle_cleanup(&mut self, r: &Review, tab: Tab, i: usize, path: &str) {
        let group = r.cleanup_group(tab, i);
        if !self.cleanup_enabled(tab, group.agent)
            || !group.paths.iter().any(|p| p == path)
            || group.plugins.iter().any(|p| p == path)
        {
            return;
        }
        let set = self.cleanup.entry((tab, i)).or_default();
        if !set.remove(path) {
            set.insert(path.into());
        }
    }
    pub fn select_cleanup(&mut self, r: &Review, tab: Tab, select: bool) {
        self.cleanup.retain(|(key, _), _| *key != tab);
        if !select {
            return;
        }
        for i in 0..r.count(tab) {
            let g = r.cleanup_group(tab, i);
            if self.cleanup_enabled(tab, g.agent) {
                self.cleanup.insert(
                    (tab, i),
                    g.paths
                        .iter()
                        .filter(|p| !g.plugins.contains(*p))
                        .cloned()
                        .collect(),
                );
            }
        }
    }
    pub fn permits(&self, agent: &String) -> bool {
        self.allowed.as_ref().is_none_or(|ids| ids.contains(agent))
    }
    pub fn select_missing(&mut self, review: &Review, delete: bool) {
        self.delete.clear();
        if delete {
            self.delete.extend(
                review
                    .data
                    .remote_missing
                    .iter()
                    .map(|m| &m.state.skill_id)
                    .filter(|id| review.previews.contains_key(*id))
                    .cloned(),
            );
        }
    }
    fn selected_updates(&self, review: &Review) -> Vec<String> {
        review
            .data
            .updatable
            .iter()
            .filter(|r| self.updates.contains(&r.state.skill_id))
            .map(|r| r.state.skill_id.clone())
            .collect()
    }
    pub fn force(&self, review: &Review) -> Option<ForceSkillUpdateRequest> {
        let skill_ids = self.selected_updates(review);
        (!skill_ids.is_empty()).then_some(ForceSkillUpdateRequest {
            skill_ids,
            refresh_copy_installations: true,
        })
    }
    pub fn decisions(
        &self,
        review: &Review,
        cleanup_only: bool,
    ) -> Result<SkillUpdateDecisions, Key> {
        let mut out = SkillUpdateDecisions {
            allowed_agent_ids: self.allowed.clone(),
            ..Default::default()
        };
        let data = &review.data;
        for (i, g) in data.deleted_platform_copies.iter().enumerate() {
            let paths = chosen(&g.writable_paths, |p| {
                cleanup_only
                    || self
                        .cleanup_selection(Tab::Leftovers, i)
                        .is_some_and(|s| s.contains(p))
            });
            if self.permits(&g.agent_id) && !paths.is_empty() {
                out.remove_deleted_platform_copies
                    .push(DeletedPlatformCopyRemoval {
                        agent_id: g.agent_id.clone(),
                        skill_id: g.skill_id.clone(),
                        paths,
                    });
            }
        }
        if cleanup_only {
            return Ok(out);
        }
        out.updates = self.selected_updates(review);
        // Duplicate uninstall in core currently only has a Local transport.
        for (i, g) in data.platform_duplicates.iter().enumerate() {
            let paths = chosen(&g.writable_paths, |p| {
                self.cleanup_selection(Tab::Duplicates, i)
                    .is_some_and(|s| s.contains(p))
                    && !g.plugin_paths.contains(p)
            });
            if self.local && self.permits(&g.agent_id) && !paths.is_empty() {
                out.remove_platform_duplicates
                    .push(PlatformDuplicateRemoval {
                        agent_id: g.agent_id.clone(),
                        skill_id: g.skill_id.clone(),
                        paths,
                    });
            }
        }
        let mut deleting = HashSet::new();
        let mut remove = |id: &String| {
            if !deleting.insert(id.clone()) {
                return;
            }
            if let Some(preview) = review.previews.get(id) {
                out.delete_missing.extend(
                    self.copies
                        .get(id)
                        .unwrap_or(&Delete::default())
                        .requests(std::slice::from_ref(preview), false),
                );
            }
        };
        for row in &data.remote_missing {
            let id = &row.state.skill_id;
            if self.delete.contains(id) {
                remove(id)
            } else {
                out.keep_missing.push(id.clone())
            }
        }
        let mut groups = std::collections::BTreeMap::new();
        for (item, choice) in data
            .remote_added
            .iter()
            .zip(&self.added)
            .chain(review.skipped.iter().zip(&self.skipped))
        {
            let repository_id = item.repository_id.clone();
            let source_path = item.source_path.clone();
            match choice {
                Choice::Pending => {}
                Choice::DeleteConflict => {
                    if let Some(id) = &item.conflict_existing_skill_id {
                        remove(id)
                    }
                }
                Choice::Skip => out
                    .skip_additions
                    .push(CentralRepositoryAdditionSkipRequest {
                        repository_id,
                        source_path,
                        skill_id: item.skill_id.clone(),
                        skill_name: item.skill_name.clone(),
                    }),
                Choice::Reshow => {
                    out.unskip_additions
                        .push(CentralRepositoryAdditionUnskipRequest {
                            repository_id,
                            source_path,
                        })
                }
                Choice::Import | Choice::Rename(_) => {
                    let (resolution, renamed_skill_id) = if let Choice::Rename(value) = choice {
                        let id = value.trim();
                        if id.is_empty() {
                            return Err(c::repositorySyncRenameRequired);
                        }
                        if !id.split('-').all(|part| {
                            !part.is_empty()
                                && part
                                    .bytes()
                                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                        }) {
                            return Err(c::repositorySyncRenameInvalid);
                        }
                        (DuplicateResolution::Rename, Some(id.to_string()))
                    } else {
                        (DuplicateResolution::Overwrite, None)
                    };
                    groups.entry(repository_id).or_insert_with(Vec::new).push(
                        GitHubSkillImportSelection {
                            source_path,
                            resolution,
                            renamed_skill_id,
                        },
                    );
                }
            }
        }
        out.import_additions = groups
            .into_iter()
            .map(
                |(repository_id, selections)| CentralRepositoryAddedSkillSelection {
                    repository_id,
                    selections,
                },
            )
            .collect();
        Ok(out)
    }
}

/// An addition whose conflict changed needs a new decision, so it is not carried.
fn carry_additions(
    (items, choices): (&[RemoteAddedSkill], &mut Vec<Choice>),
    (old_items, old_choices): (&[RemoteAddedSkill], Vec<Choice>),
) {
    let key = |item: &RemoteAddedSkill| {
        (
            item.repository_id.clone(),
            item.source_path.clone(),
            item.conflict_existing_skill_id.clone(),
        )
    };
    let mut old: HashMap<_, _> = old_items.iter().map(key).zip(old_choices).collect();
    for (item, choice) in items.iter().zip(choices) {
        if let Some(previous) = old.remove(&key(item)) {
            *choice = previous;
        }
    }
}

pub fn mirror_request(scope: &SkillRefreshScope) -> Option<ForceRepositoryMirrorRequest> {
    let ids = scope.repository_ids.as_ref()?;
    (scope.kind == Repositories && !ids.is_empty() && ids.iter().all(|id| !id.trim().is_empty()))
        .then(|| ForceRepositoryMirrorRequest {
            repository_ids: ids.clone(),
            delete_missing: true,
            import_added: true,
            overwrite_tracked: true,
            remove_copy_installations_for_deleted: true,
        })
}
fn chosen(paths: &[String], include: impl Fn(&String) -> bool) -> Vec<String> {
    let mut seen = HashSet::new();
    paths
        .iter()
        .filter(|p| include(p) && seen.insert(*p))
        .cloned()
        .collect()
}
