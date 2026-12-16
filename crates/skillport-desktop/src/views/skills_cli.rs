//! Lock-owned inventory projection. No GPUI or filesystem access.
use skillport_core::services::skills_cli::{
    SkillsCliGlobalSkill as Skill, SkillsCliInstallTarget as Target,
    SkillsCliPlacementState as State,
};

#[cfg(test)]
mod tests;
mod updates;
pub use updates::*;
mod batch;
pub use batch::*;
mod install;
pub use install::*;

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    None,
    Repository,
    Platform,
    Status,
}
#[derive(Clone, Default)]
pub struct Filter {
    pub query: String,
    pub agent: Option<String>,
    pub unlinked: bool,
    pub group: Group,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Census {
    pub installed: usize,
    pub linked: usize,
    pub unlinked: usize,
    pub repositories: usize,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Heading {
    Named(String),
    Unknown,
    Linked,
    Missing,
    CopyOrConflict,
}

pub struct Bucket {
    pub title: Heading,
    pub rows: Vec<usize>,
    pub links: usize,
}
pub struct Projection {
    pub census: Census,
    pub visible: Vec<usize>,
    pub groups: Vec<Bucket>,
}

fn associated(state: State) -> bool {
    matches!(state, State::ManagedLink | State::DirectCopy)
}

pub fn project(skills: &[Skill], targets: &[Target], filter: &Filter) -> Projection {
    let query = filter.query.trim().to_lowercase();
    let enabled = targets
        .iter()
        .filter(|t| t.is_enabled)
        .map(|t| t.id.as_str())
        .collect::<HashSet<_>>();
    let mut census = Census {
        installed: skills.len(),
        ..Default::default()
    };
    let mut sources = HashSet::new();
    let mut order = Vec::new();
    let mut members: HashMap<&str, Vec<usize>> = HashMap::new();
    let (mut linked, mut missing, mut blocked, mut unknown, mut visible) =
        (vec![], vec![], vec![], vec![], vec![]);
    for (i, skill) in skills.iter().enumerate() {
        let source = skill.source.as_deref().unwrap_or("").trim();
        if !source.is_empty() {
            sources.insert(source);
        }
        let placements = &skill.placements;
        let has_link = placements.iter().any(|p| p.state == State::ManagedLink);
        let has_gap = placements
            .iter()
            .any(|p| p.state == State::Missing && enabled.contains(p.agent_id.as_str()));
        census.linked += usize::from(has_link);
        census.unlinked += usize::from(has_gap);
        if filter.unlinked && !has_gap {
            continue;
        }
        if filter.agent.as_ref().is_some_and(|a| {
            !placements
                .iter()
                .any(|p| p.agent_id == *a && associated(p.state))
        }) {
            continue;
        }
        if !query.is_empty()
            && ![
                Some(&skill.name),
                skill.source.as_ref(),
                skill.canonical_path.as_ref().or(skill.path.as_ref()),
            ]
            .into_iter()
            .flatten()
            .any(|s| s.to_lowercase().contains(&query))
        {
            continue;
        }
        visible.push(i);
        if has_gap {
            missing.push(i);
        }
        match filter.group {
            Group::Repository if source.is_empty() => unknown.push(i),
            Group::Repository => {
                members
                    .entry(source)
                    .or_insert_with(|| {
                        order.push(source);
                        vec![]
                    })
                    .push(i);
            }
            Group::Platform => {
                for p in placements.iter().filter(|p| associated(p.state)) {
                    members.entry(&p.agent_id).or_default().push(i);
                }
            }
            Group::Status => {
                if has_link {
                    linked.push(i);
                }
                if placements
                    .iter()
                    .any(|p| matches!(p.state, State::DirectCopy | State::Conflict))
                {
                    blocked.push(i);
                }
            }
            Group::None => {}
        }
    }
    census.repositories = sources.len();
    let mut groups = Vec::new();
    let mut push = |title, rows: Vec<usize>| {
        if !rows.is_empty() {
            let links = rows
                .iter()
                .map(|&i| {
                    skills[i]
                        .placements
                        .iter()
                        .filter(|p| p.state == State::ManagedLink)
                        .count()
                })
                .sum();
            groups.push(Bucket { title, rows, links });
        }
    };
    match filter.group {
        Group::Repository => {
            for source in order {
                push(
                    Heading::Named(source.to_owned()),
                    members.remove(source).unwrap_or_default(),
                );
            }
            push(Heading::Unknown, unknown);
        }
        Group::Platform => {
            for t in targets {
                push(
                    Heading::Named(t.display_name.clone()),
                    members.remove(t.id.as_str()).unwrap_or_default(),
                );
            }
            push(Heading::Missing, missing);
        }
        Group::Status => {
            push(Heading::Linked, linked);
            push(Heading::Missing, missing);
            push(Heading::CopyOrConflict, blocked);
        }
        Group::None => {}
    }
    Projection {
        census,
        visible,
        groups,
    }
}
