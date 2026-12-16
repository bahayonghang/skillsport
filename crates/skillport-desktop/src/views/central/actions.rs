//! Pure Central selection and confirmation rules. Requests use the skill
//! ID accepted by core, never a display name or the persisted UID.
use std::collections::{BTreeMap, HashSet};

use skillport_core::services::central_skills::SkillWithLinks;
use skillport_core::services::installation::BatchUninstallSkillRequest;

#[derive(Default, Clone)]
pub struct Uninstall {
    pub groups: BTreeMap<String, Vec<BatchUninstallSkillRequest>>,
    pub shared: Vec<(String, String)>,
    pub only_shared: Vec<String>,
    pub no_installs: Vec<String>,
}

impl Uninstall {
    pub fn new<'a>(skills: impl IntoIterator<Item = &'a SkillWithLinks>) -> Self {
        let mut plan = Self::default();
        let mut seen = HashSet::new();
        for skill in skills {
            if !seen.insert(&skill.id) {
                continue;
            }
            let mut agents = HashSet::new();
            let mut removable = false;
            let shared = plan.shared.len();
            for id in &skill.linked_agents {
                if id.is_empty() || id == "central" || !agents.insert(id) {
                    continue;
                }
                if skill.shared_root_agents.contains(id) {
                    plan.shared.push((skill.id.clone(), id.clone()));
                    continue;
                }
                removable = true;
                plan.groups
                    .entry(id.clone())
                    .or_default()
                    .push(BatchUninstallSkillRequest {
                        skill_id: skill.id.clone(),
                        row_id: None,
                    });
            }
            if !removable {
                if plan.shared.len() > shared {
                    plan.only_shared.push(skill.id.clone());
                } else {
                    plan.no_installs.push(skill.id.clone());
                }
            }
        }
        plan
    }

    pub fn count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }
}

use crate::views::platform_targets::{
    install_destinations, is_global_member, CategoryVisibility, UNIVERSAL_REGISTRY,
};
use skillport_core::services::agents::AgentWithStatus;
use skillport_core::targets::{TargetKind, TargetSummary};

pub struct Destination {
    pub id: String,
    pub label: Option<String>,
    pub linked: bool,
    pub shared: bool,
    pub project: bool,
    pub detected: bool,
}

impl Destination {
    pub fn enabled(&self, project: bool) -> bool {
        if project {
            self.project
        } else {
            !self.shared
        }
    }
}

pub struct Install {
    pub remote: bool,
    pub allow_link: bool,
    pub symlink: bool,
    pub project: bool,
    pub destinations: Vec<Destination>,
    pub excluded: HashSet<String>,
}

pub struct InstallRequest {
    pub agents: Vec<String>,
    pub symlink: bool,
    pub project: Option<String>,
}

impl Install {
    pub fn new(target: &TargetSummary) -> Self {
        let remote = target.kind != TargetKind::Local;
        let allow_link = !remote || target.symlink_enabled == Some(true);
        Self {
            remote,
            allow_link,
            symlink: allow_link,
            project: false,
            destinations: vec![],
            excluded: HashSet::new(),
        }
    }

    pub fn refresh(
        &mut self,
        agents: &[AgentWithStatus],
        visibility: CategoryVisibility,
        single: Option<&SkillWithLinks>,
    ) {
        self.destinations = install_destinations(agents, visibility, &[])
            .into_iter()
            .filter_map(|(id, label)| {
                let agent = agents.iter().find(|a| a.id == id)?;
                let matches = |ids: &[String]| {
                    ids.iter()
                        .any(|other| other == id || (label.is_none() && is_global_member(other)))
                };
                Some(Destination {
                    id: id.to_owned(),
                    label: label.map(str::to_owned),
                    linked: single.is_some_and(|s| matches(&s.linked_agents)),
                    shared: single.is_some_and(|s| matches(&s.shared_root_agents)),
                    project: has_project_pattern(agent),
                    detected: agent.is_detected,
                })
            })
            .collect();
    }

    pub fn exclude_source(&mut self, agent: &str) {
        for d in &self.destinations {
            if d.id == agent || (d.label.is_none() && is_global_member(agent)) {
                self.excluded.insert(d.id.clone());
            }
        }
    }

    pub fn selected(&self) -> impl Iterator<Item = &Destination> {
        self.destinations
            .iter()
            .filter(|d| d.enabled(self.project) && !self.excluded.contains(&d.id))
    }

    pub fn request(&self, path: &str) -> Option<InstallRequest> {
        let agents: Vec<_> = self.selected().map(|d| d.id.clone()).collect();
        let path = path.trim();
        if agents.is_empty()
            || (self.project
                && (path.is_empty()
                    || (self.remote && (!path.starts_with('/') || path.contains('\\')))))
        {
            return None;
        }
        Some(InstallRequest {
            agents,
            symlink: self.allow_link && self.symlink,
            project: self.project.then(|| path.to_owned()),
        })
    }
}

// 1.x hasProjectSkillPattern includes agents whose global path implies
// a project path even when no explicit project_skills_dir was persisted.
pub(crate) fn has_project_pattern(agent: &AgentWithStatus) -> bool {
    let path = agent.global_skills_dir.replace('\\', "/");
    UNIVERSAL_REGISTRY.iter().any(|m| m.id == agent.id)
        || agent
            .project_skills_dir
            .as_deref()
            .is_some_and(|v| !v.trim().is_empty())
        || path.starts_with("~/")
        || path
            .trim_end_matches('/')
            .strip_suffix("/skills")
            .and_then(|parent| parent.rsplit_once('/'))
            .is_some_and(|(_, folder)| folder.starts_with('.') && folder.len() > 1)
}

use skillport_core::services::central_skills::{
    BatchDeleteCentralSkillRequest, DeleteCentralSkillPreview,
};

#[derive(Default)]
pub struct Delete {
    pub copies: HashSet<String>,
    pub armed: bool,
}

impl Delete {
    pub fn requests(
        &self,
        previews: &[DeleteCentralSkillPreview],
        force: bool,
    ) -> Vec<BatchDeleteCentralSkillRequest> {
        previews
            .iter()
            .map(|item| {
                let mut remove_agent_ids = Vec::new();
                for copy in &item.copy_installations {
                    if self.copies.contains(&copy.agent_id)
                        && !remove_agent_ids.contains(&copy.agent_id)
                    {
                        remove_agent_ids.push(copy.agent_id.clone());
                    }
                }
                BatchDeleteCentralSkillRequest {
                    skill_id: item.skill_id.clone(),
                    remove_agent_ids,
                    force: force
                        && self.armed
                        && item
                            .pending_recovery
                            .as_ref()
                            .is_some_and(|p| p.force_delete_eligible),
                }
            })
            .collect()
    }
}

use skillport_core::services::central_skills::{
    ClearCentralPathItem, ClearCentralPreview, ClearCentralRequest, CLEAR_ALL_WILDCARD_KEY,
};

pub struct Clear {
    pub copies: HashSet<String>,
    /// Projects, orphan links, unregistered Central entries.
    pub include: [bool; 3],
}

impl Default for Clear {
    fn default() -> Self {
        Self {
            copies: HashSet::new(),
            include: [true; 3],
        }
    }
}

impl Clear {
    pub fn counts(p: &ClearCentralPreview) -> [usize; 3] {
        [
            p.project_link_count,
            p.orphan_link_count,
            p.untracked_central_entry_count,
        ]
    }

    pub fn residue(&self, p: &ClearCentralPreview) -> usize {
        self.include
            .into_iter()
            .zip(Self::counts(p))
            .filter_map(|(on, count)| on.then_some(count))
            .sum()
    }

    pub fn has_work(&self, p: &ClearCentralPreview) -> bool {
        !p.skill_ids.is_empty() || p.pending_recovery_count > 0 || self.residue(p) > 0
    }

    pub fn can_confirm(&self, p: &ClearCentralPreview, input: &str, phrase: &str) -> bool {
        self.has_work(p)
            && !phrase.trim().is_empty()
            && input.trim().to_lowercase() == phrase.trim().to_lowercase()
    }

    pub fn request(
        &self,
        p: &ClearCentralPreview,
        input: &str,
        phrase: &str,
    ) -> Option<ClearCentralRequest> {
        if !self.can_confirm(p, input, phrase) {
            return None;
        }
        let keys = |index: usize, paths: &[ClearCentralPathItem]| {
            let count = Self::counts(p)[index];
            if !self.include[index] || count == 0 {
                vec![]
            } else if p.truncated && paths.len() < count {
                vec![CLEAR_ALL_WILDCARD_KEY.to_owned()]
            } else {
                paths.iter().map(|path| path.key.clone()).collect()
            }
        };
        Some(ClearCentralRequest {
            preview_id: p.preview_id.clone(),
            skill_ids: p.skill_ids.clone(),
            remove_copy_agent_ids: p
                .agent_summaries
                .iter()
                .filter(|a| a.copy_count > 0 && self.copies.contains(&a.agent_id))
                .map(|a| a.agent_id.clone())
                .collect(),
            project_link_keys: keys(0, &p.project_links),
            orphan_link_keys: keys(1, &p.orphan_links),
            untracked_entry_keys: keys(2, &p.untracked_central_entries),
        })
    }
}
