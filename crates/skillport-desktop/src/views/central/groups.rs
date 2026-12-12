//! 1.x Central grouping and repository sidebar. Repeated tag membership
//! stores indices, so there is only one canonical skill and one selected ID.
use std::collections::HashMap;

use skillport_core::db::{SkillRepository, SkillRepositoryWithStats, SkillUpdateStatus};

use super::Row;
use crate::shell::palette::GroupByMode;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Title {
    All,
    Name(String),
    NoOwner,
    Local,
    Unassigned,
    NoSource,
    Updates,
    Current,
    Unknown,
}

#[derive(Debug)]
pub struct Group {
    pub key: String,
    pub title: Title,
    pub indices: Vec<usize>,
    pub total: usize,
}

#[derive(Default)]
struct Groups {
    entries: Vec<Group>,
    positions: HashMap<String, usize>,
}

impl Groups {
    fn add(&mut self, id: String, title: Title, index: usize, count: usize) {
        let pos = *self.positions.entry(id.clone()).or_insert_with(|| {
            self.entries.push(Group {
                key: id,
                title,
                indices: vec![],
                total: 0,
            });
            self.entries.len() - 1
        });
        self.entries[pos].indices.push(index);
        self.entries[pos].total += count;
    }

    fn sorted(mut self) -> Vec<Group> {
        self.entries.sort_by(|a, b| match (&a.title, &b.title) {
            (Title::Name(a), Title::Name(b)) => a.to_lowercase().cmp(&b.to_lowercase()),
            (a, b) => a.cmp(b),
        });
        self.entries
    }
}

fn owner(repo: &SkillRepository, github: bool) -> (String, Title) {
    if !github {
        ("local".into(), Title::Local)
    } else if let Some(owner) = repo
        .owner
        .as_deref()
        .map(str::trim)
        .filter(|o| !o.is_empty())
    {
        (format!("gh:{owner}"), Title::Name(owner.into()))
    } else {
        ("github-no-owner".into(), Title::NoOwner)
    }
}

pub fn group(rows: &[Row], indices: &[usize], mode: GroupByMode) -> Vec<Group> {
    if mode == GroupByMode::None {
        return vec![Group {
            key: "all".into(),
            title: Title::All,
            indices: indices.to_vec(),
            total: indices.len(),
        }];
    }
    let mut groups = Groups::default();
    for &i in indices {
        let row = &rows[i];
        let repo = row.skill.repository.as_ref();
        let (key, title) = match mode {
            GroupByMode::Tag if !row.skill.tags.is_empty() => {
                for tag in &row.skill.tags {
                    groups.add(
                        format!("tag:{}", tag.id),
                        Title::Name(tag.name.clone()),
                        i,
                        1,
                    );
                }
                continue;
            }
            GroupByMode::Status => match row.status {
                Some(SkillUpdateStatus::UpdateAvailable) => ("updates".into(), Title::Updates),
                Some(SkillUpdateStatus::UpToDate) => ("current".into(), Title::Current),
                _ => ("unknown".into(), Title::Unknown),
            },
            GroupByMode::Owner if repo.is_some() => {
                let repo = repo.unwrap();
                owner(repo, repo.source_type == "github")
            }
            GroupByMode::Repository if repo.is_some() => {
                let repo = repo.unwrap();
                let title = if repo.is_unknown {
                    Title::NoSource
                } else {
                    Title::Name(repo.name.clone())
                };
                (format!("repo:{}", repo.id), title)
            }
            _ => ("unassigned".into(), Title::Unassigned),
        };
        groups.add(key, title, i, 1);
    }
    groups.sorted()
}

pub fn repositories(repos: &[SkillRepositoryWithStats], query: &str) -> Vec<Group> {
    let mut groups = Groups::default();
    let query = query.trim().to_lowercase();
    for (index, stats) in repos.iter().enumerate() {
        let repo = &stats.repository;
        let count = if repo.is_unknown {
            stats.unknown_skill_count
        } else {
            stats.skill_count
        };
        if repo.is_unknown && count <= 0 {
            continue;
        }
        let owner_name = repo.owner.as_deref().unwrap_or_default();
        let name = repo.repo.as_deref().unwrap_or_default();
        if !query.is_empty()
            && ![&repo.id, &repo.name, &format!("{owner_name}/{name}")]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
        {
            continue;
        }
        let github = repo.source_type == "github" || !owner_name.is_empty() && !name.is_empty();
        let (key, title) = owner(repo, github);
        groups.add(key, title, index, count.max(0) as usize);
    }
    let mut groups = groups.sorted();
    for group in &mut groups {
        group.indices.sort_by_cached_key(|&index| {
            let repo = &repos[index].repository;
            (!repo.pinned, repo.name.to_lowercase())
        });
    }
    groups
}
