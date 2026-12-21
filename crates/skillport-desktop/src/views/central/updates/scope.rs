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

impl Opener {
    pub fn from_input(input: &CheckScopeInput<'_>) -> Self {
        let selected = !input.selected_skills.is_empty();
        let repo_filter = input.selected_repo.filter(|r| *r != "all");
        let filtered = input.has_non_repo_filter || repo_filter.is_some();
        let mut opener = Self {
            selected,
            filtered,
            ..Default::default()
        };
        for repo in input.repositories {
            if repo.syncable {
                opener.syncable.push(repo.id.clone());
            }
            if !selected && !input.has_non_repo_filter && repo_filter == Some(repo.id.as_str()) {
                opener.selected_repo = Some(repo.clone());
                if repo.syncable {
                    opener.repositories.push(repo.id.clone());
                }
            }
        }
        opener.skills = if selected {
            input.selected_skills.to_vec()
        } else {
            input.matched_skills.to_vec()
        };
        opener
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
        if self.selected {
            CheckScopeLabel::SelectedSkills(self.skills.len())
        } else if let Some(repo) = &self.selected_repo {
            CheckScopeLabel::RepositorySkills {
                repo: repo.display_name().to_owned(),
                count: self.skills.len(),
            }
        } else if self.filtered {
            CheckScopeLabel::CurrentResults(self.skills.len())
        } else {
            CheckScopeLabel::AllSkills(self.skills.len())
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

    pub fn check(&self, mode: SkillRefreshMode) -> SkillRefreshScope {
        if mode == Sync && !self.syncable.is_empty() {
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
    let empty_filtered_scope =
        opener.filtered && opener.skills.is_empty() && opener.repositories.is_empty();
    let effective_mode = if empty_filtered_scope {
        Regular
    } else {
        input.default_mode
    };
    let scope = opener.check(effective_mode);
    let label = opener.describe(&scope, |id| {
        input
            .repositories
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.display_name().to_owned())
            .unwrap_or_else(|| id.to_owned())
    });
    let busy = input.mutating || input.projecting || input.target_switching;
    let center_disabled = busy;
    let check_disabled = busy || (opener.agents.is_empty() && label.count() == 0);
    ResolvedCheckScope {
        opener,
        scope,
        label,
        check_disabled,
        center_disabled,
    }
}
