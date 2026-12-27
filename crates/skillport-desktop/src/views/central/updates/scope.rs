//! Pure Central update-check scope resolution shared between the top-right
//! Check updates CTA and Update Center's opener / check dialog.

use gpui::SharedString;
use skillport_core::services::central_updates::inventory::{
    SkillRefreshCachePolicy, SkillRefreshMode, SkillRefreshScope, SkillRefreshScopeKind,
};
use SkillRefreshMode::{Regular, Sync};
use SkillRefreshScopeKind::{All, Platform, Repositories, Skills};

use crate::i18n::{keys::central as c, t, t_with};

/// Repository metadata needed to resolve Central update-check scopes and labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRepo {
    pub id: String,
    pub name: String,
    pub syncable: bool,
}

impl CheckRepo {
    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }
}

/// Pure inputs shared by the Central header Check updates CTA and Update Center.
pub struct CheckScopeInput<'a> {
    pub default_mode: SkillRefreshMode,
    pub selected_skills: &'a [String],
    pub matched_skills: &'a [String],
    pub has_non_repo_filter: bool,
    pub selected_repo: Option<&'a str>,
    pub repositories: &'a [CheckRepo],
    pub mutating: bool,
    pub projecting: bool,
    pub target_switching: bool,
}

/// Count unit communicated by a check-updates scope label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckScopeUnit {
    Skills,
    Repositories,
}

/// Pure semantic scope description rendered identically by the header button
/// and Update Center's check dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckScopeLabel {
    Platform(String),
    AllSkills(usize),
    SelectedSkills(usize),
    CurrentResults(usize),
    RepositorySkills { repo: String, count: usize },
    RepositorySync { repo: String, count: usize },
    AllRepositories(usize),
}

impl CheckScopeLabel {
    pub fn unit(&self) -> CheckScopeUnit {
        match self {
            Self::RepositorySync { .. } | Self::AllRepositories(_) => CheckScopeUnit::Repositories,
            Self::Platform(_)
            | Self::AllSkills(_)
            | Self::SelectedSkills(_)
            | Self::CurrentResults(_)
            | Self::RepositorySkills { .. } => CheckScopeUnit::Skills,
        }
    }

    pub fn count(&self) -> usize {
        match self {
            Self::Platform(_) => 0,
            Self::AllSkills(n)
            | Self::SelectedSkills(n)
            | Self::CurrentResults(n)
            | Self::RepositorySkills { count: n, .. }
            | Self::RepositorySync { count: n, .. }
            | Self::AllRepositories(n) => *n,
        }
    }

    /// Full localized scope text (used in wide header CTA, tooltips, and Update Center).
    pub fn full_text(&self) -> SharedString {
        match self {
            Self::Platform(agent) => agent.clone().into(),
            Self::AllSkills(n) => t_with(c::checkUpdatesAll, &[("count", &n.to_string())]),
            Self::SelectedSkills(n) => {
                t_with(c::checkUpdatesSelected, &[("count", &n.to_string())])
            }
            Self::CurrentResults(n) => {
                t_with(c::checkUpdatesCurrentResults, &[("count", &n.to_string())])
            }
            Self::RepositorySkills { repo, count } => t_with(
                c::checkUpdatesRepository,
                &[("repo", repo.as_str()), ("count", &count.to_string())],
            ),
            Self::RepositorySync { repo, count } => t_with(
                c::checkUpdatesRepositorySync,
                &[("repo", repo.as_str()), ("count", &count.to_string())],
            ),
            Self::AllRepositories(n) => {
                t_with(c::checkUpdatesAllRepositories, &[("count", &n.to_string())])
            }
        }
    }

    /// Compact localized CTA text preserving the count and unit (skills vs repos).
    pub fn short_text(&self) -> SharedString {
        match self {
            Self::Platform(agent) => agent.clone().into(),
            Self::RepositorySync { count: 1, .. } | Self::AllRepositories(1) => {
                t(c::actions::checkUpdatesSingleRepo)
            }
            Self::RepositorySync { count, .. } | Self::AllRepositories(count) => t_with(
                c::actions::checkUpdatesReposCount,
                &[("count", &count.to_string())],
            ),
            Self::AllSkills(n)
            | Self::SelectedSkills(n)
            | Self::CurrentResults(n)
            | Self::RepositorySkills { count: n, .. } => {
                t_with(c::actions::checkUpdatesCount, &[("count", &n.to_string())])
            }
        }
    }
}

/// Complete resolved check-updates state shared between the header CTA and Update Center.
#[derive(Clone, Debug)]
pub struct ResolvedCheckScope {
    pub opener: Opener,
    pub scope: SkillRefreshScope,
    pub label: CheckScopeLabel,
    pub check_disabled: bool,
    pub center_disabled: bool,
}

#[derive(Default, Clone, Debug)]
pub struct Opener {
    pub selected: bool,
    pub filtered: bool,
    pub skills: Vec<String>,
    pub repositories: Vec<String>,
    pub syncable: Vec<String>,
    pub agents: Vec<String>,
    /// Unmixed concrete repository selected in the Central facet tree (GitHub or Local).
    pub selected_repo: Option<CheckRepo>,
}

/// The header needs counts and guard state, not an owned refresh request.
pub(crate) struct CheckPreview {
    pub label: CheckScopeLabel,
    pub check_disabled: bool,
    pub center_disabled: bool,
    mode: SkillRefreshMode,
}

impl Opener {
    pub fn from_input(input: &CheckScopeInput<'_>) -> Self {
        let mut opener = Self::for_view(
            !input.selected_skills.is_empty(),
            input.has_non_repo_filter,
            input.selected_repo,
            input
                .repositories
                .iter()
                .map(|r| (r.id.as_str(), r.name.as_str(), r.syncable)),
        );
        opener.skills = if opener.selected {
            input.selected_skills.to_vec()
        } else {
            input.matched_skills.to_vec()
        };
        opener
    }

    /// Resolve repository priority without walking the projected skills. Fill
    /// `skills` in list order only when the user actually opens the dialog.
    pub(crate) fn for_view<'a>(
        selected: bool,
        has_non_repo_filter: bool,
        selected_repo: Option<&str>,
        repositories: impl Iterator<Item = (&'a str, &'a str, bool)>,
    ) -> Self {
        let repo_filter = selected_repo.filter(|r| *r != "all");
        let mut opener = Self {
            selected,
            filtered: has_non_repo_filter || repo_filter.is_some(),
            ..Default::default()
        };
        for (id, name, syncable) in repositories {
            if syncable {
                opener.syncable.push(id.to_owned());
            }
            if !selected && !has_non_repo_filter && repo_filter == Some(id) {
                opener.selected_repo = Some(CheckRepo {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    syncable,
                });
                if syncable {
                    opener.repositories.push(id.to_owned());
                }
            }
        }
        opener
    }

    pub(crate) fn preview(
        &self,
        default_mode: SkillRefreshMode,
        count: usize,
        busy: bool,
    ) -> CheckPreview {
        let empty_filter = self.filtered && count == 0 && self.repositories.is_empty();
        let mode = if empty_filter { Regular } else { default_mode };
        let label = if self.syncs_repositories(mode) {
            self.describe(&self.check(mode), |id| {
                self.selected_repo
                    .as_ref()
                    .map_or(id, CheckRepo::display_name)
                    .to_owned()
            })
        } else {
            self.skill_label(count)
        };
        CheckPreview {
            check_disabled: busy || label.count() == 0,
            center_disabled: busy,
            label,
            mode,
        }
    }

    pub fn describe(
        &self,
        scope: &SkillRefreshScope,
        repo_name: impl Fn(&str) -> String,
    ) -> CheckScopeLabel {
        if let Some(agent) = self.agents.first() {
            return CheckScopeLabel::Platform(agent.clone());
        }
        if let Some(id) = scope.repository_ids.as_ref().and_then(|ids| ids.first()) {
            return CheckScopeLabel::RepositorySync {
                repo: repo_name(id),
                count: 1,
            };
        }
        if scope.mode == Some(Sync) {
            let count = scope
                .repository_ids
                .as_ref()
                .unwrap_or(&self.syncable)
                .len();
            return CheckScopeLabel::AllRepositories(count);
        }
        self.skill_label(self.skills.len())
    }

    fn skill_label(&self, count: usize) -> CheckScopeLabel {
        if self.selected {
            CheckScopeLabel::SelectedSkills(count)
        } else if let Some(repo) = &self.selected_repo {
            CheckScopeLabel::RepositorySkills {
                repo: repo.display_name().to_owned(),
                count,
            }
        } else if self.filtered {
            CheckScopeLabel::CurrentResults(count)
        } else {
            CheckScopeLabel::AllSkills(count)
        }
    }

    pub fn preferred(&self) -> SkillRefreshScopeKind {
        [Platform, Repositories, Skills, All]
            .into_iter()
            .find(|k| self.available(*k))
            .unwrap_or(All)
    }

    pub fn available(&self, kind: SkillRefreshScopeKind) -> bool {
        match kind {
            All => true,
            Platform => !self.agents.is_empty(),
            Repositories => !self.repositories.is_empty(),
            Skills => !self.skills.is_empty(),
        }
    }

    pub fn request(
        &self,
        kind: SkillRefreshScopeKind,
        mode: SkillRefreshMode,
    ) -> SkillRefreshScope {
        let kind = if self.available(kind) { kind } else { All };
        SkillRefreshScope {
            kind,
            mode: Some(mode),
            cache_policy: Some(SkillRefreshCachePolicy::Bypass),
            skill_ids: (kind == Skills).then(|| self.skills.clone()),
            repository_ids: (kind == Repositories).then(|| self.repositories.clone()),
            agent_ids: (kind == Platform).then(|| self.agents.clone()),
        }
    }

    fn syncs_repositories(&self, mode: SkillRefreshMode) -> bool {
        mode == Sync && !self.syncable.is_empty()
    }

    pub fn check(&self, mode: SkillRefreshMode) -> SkillRefreshScope {
        if self.syncs_repositories(mode) {
            self.request(
                if self.repositories.len() == 1 {
                    Repositories
                } else {
                    All
                },
                Sync,
            )
        } else {
            self.request(Skills, Regular)
        }
    }
}

/// Resolve the Central check-updates scope, localized label, and disabled flags
/// from a single shared pure pipeline.
pub fn resolve_check_scope(input: &CheckScopeInput<'_>) -> ResolvedCheckScope {
    let opener = Opener::from_input(input);
    let preview = opener.preview(
        input.default_mode,
        opener.skills.len(),
        input.mutating || input.projecting || input.target_switching,
    );
    ResolvedCheckScope {
        scope: opener.check(preview.mode),
        opener,
        label: preview.label,
        check_disabled: preview.check_disabled,
        center_disabled: preview.center_disabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_counts_without_ids_match_the_eventual_dialog_scope() {
        let repos = [("origin", "Owner/Skills", true), ("local", "Local", false)];
        for (selection, filter, repo, count, mode, expected) in [
            (
                false,
                false,
                None,
                5000,
                Regular,
                CheckScopeLabel::AllSkills(5000),
            ),
            (
                true,
                true,
                Some("origin"),
                2,
                Regular,
                CheckScopeLabel::SelectedSkills(2),
            ),
            (
                false,
                true,
                Some("origin"),
                0,
                Sync,
                CheckScopeLabel::CurrentResults(0),
            ),
            (
                false,
                false,
                Some("origin"),
                0,
                Sync,
                CheckScopeLabel::RepositorySync {
                    repo: "Owner/Skills".into(),
                    count: 1,
                },
            ),
            (
                false,
                false,
                Some("local"),
                3,
                Sync,
                CheckScopeLabel::AllRepositories(1),
            ),
        ] {
            let mut opener = Opener::for_view(selection, filter, repo, repos.into_iter());
            let preview = opener.preview(mode, count, false);
            assert_eq!(preview.label, expected);
            assert_eq!(preview.check_disabled, expected.count() == 0);
            assert!(!preview.center_disabled);
            let pending = opener.preview(mode, count, true);
            assert!(pending.check_disabled && pending.center_disabled);

            opener.skills = (0..count).map(|i| format!("skill-{i}")).collect();
            let scope = opener.check(preview.mode);
            assert_eq!(opener.describe(&scope, |_| "Owner/Skills".into()), expected);
            if scope.kind == Skills {
                assert_eq!(scope.skill_ids.as_ref(), Some(&opener.skills));
            }
        }
    }
}
