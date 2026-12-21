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

impl Group {
    /// Strip a matching `owner/` prefix from a GitHub repository display name
    /// when rendering child rows under an owner group.
    ///
    /// Non-matching prefixes, bare names, `Title::NoOwner`, and `Title::Local`
    /// are returned untouched.
    pub fn short_repo_name<'a>(&self, repo_name: &'a str) -> &'a str {
        match &self.title {
            Title::Name(owner) => strip_owner_prefix(repo_name, owner),
            _ => repo_name,
        }
    }

    /// Sum the currently visible child repository counts from the active filter
    /// projection so owner headers always stay aligned with their child rows.
    pub fn filtered_count(
        &self,
        repos: &[SkillRepositoryWithStats],
        counts: &HashMap<String, usize>,
        include_unknown: bool,
    ) -> usize {
        self.indices
            .iter()
            .filter_map(|&index| {
                let repo = &repos[index].repository;
                if repo.is_unknown && !include_unknown {
                    return None;
                }
                Some(counts.get(&repo.id).copied().unwrap_or_default())
            })
            .sum()
    }
}

/// Strip a single leading `<owner>/` prefix from `repo_name` when it matches
/// `owner` (ASCII case-insensitive) and leaves a non-empty repository name.
pub fn strip_owner_prefix<'a>(repo_name: &'a str, owner: &str) -> &'a str {
    let owner = owner.trim();
    if owner.is_empty() {
        return repo_name;
    }
    let Some((head, tail)) = repo_name.split_once('/') else {
        return repo_name;
    };
    if head.eq_ignore_ascii_case(owner) && !tail.trim().is_empty() {
        tail
    } else {
        repo_name
    }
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

#[cfg(test)]
mod tests {
    use super::{strip_owner_prefix, Group, Title};

    #[test]
    fn strips_only_matching_owner_prefix_with_non_empty_remainder() {
        assert_eq!(
            strip_owner_prefix("anthropics/skills", "anthropics"),
            "skills"
        );
        assert_eq!(
            strip_owner_prefix("Anthropics/Claude-Tools", "anthropics"),
            "Claude-Tools"
        );
        assert_eq!(
            strip_owner_prefix("anthropics/nested/repo", "anthropics"),
            "nested/repo"
        );
        // Non-matching owner or partial owner prefix stays intact.
        assert_eq!(
            strip_owner_prefix("other/skills", "anthropics"),
            "other/skills"
        );
        assert_eq!(
            strip_owner_prefix("anthropics-extra/skills", "anthropics"),
            "anthropics-extra/skills"
        );
        // Bare names, empty owner, or empty remainder after slash stay intact.
        assert_eq!(strip_owner_prefix("skills", "anthropics"), "skills");
        assert_eq!(
            strip_owner_prefix("anthropics/skills", ""),
            "anthropics/skills"
        );
        assert_eq!(
            strip_owner_prefix("anthropics/skills", "   "),
            "anthropics/skills"
        );
        assert_eq!(
            strip_owner_prefix("anthropics/", "anthropics"),
            "anthropics/"
        );
        assert_eq!(
            strip_owner_prefix("anthropics/   ", "anthropics"),
            "anthropics/   "
        );
    }

    #[test]
    fn group_short_repo_name_only_strips_under_named_owner_groups() {
        let named = Group {
            key: "gh:acme".into(),
            title: Title::Name("acme".into()),
            indices: vec![],
            total: 0,
        };
        let local = Group {
            key: "local".into(),
            title: Title::Local,
            indices: vec![],
            total: 0,
        };
        let no_owner = Group {
            key: "github-no-owner".into(),
            title: Title::NoOwner,
            indices: vec![],
            total: 0,
        };
        assert_eq!(named.short_repo_name("acme/prompts"), "prompts");
        assert_eq!(named.short_repo_name("other/prompts"), "other/prompts");
        assert_eq!(local.short_repo_name("local/prompts"), "local/prompts");
        assert_eq!(no_owner.short_repo_name("acme/prompts"), "acme/prompts");
    }

    #[test]
    fn group_filtered_count_sums_visible_child_repository_counts() {
        use skillport_core::db::{SkillRepository, SkillRepositoryWithStats};
        use std::collections::HashMap;

        let make = |id: &str, is_unknown: bool, skill_count: i64| SkillRepositoryWithStats {
            repository: SkillRepository {
                id: id.into(),
                name: id.into(),
                source_type: "github".into(),
                owner: Some("acme".into()),
                repo: Some(id.into()),
                branch: Some("main".into()),
                url: None,
                pinned: false,
                is_unknown,
                created_at: String::new(),
                updated_at: String::new(),
                last_synced_at: None,
                last_synced_commit_sha: None,
            },
            skill_count,
            unknown_skill_count: 0,
        };
        let repos = vec![
            make("r1", false, 5),
            make("r2", false, 3),
            make("r3", true, 2),
        ];
        let group = Group {
            key: "gh:acme".into(),
            title: Title::Name("acme".into()),
            indices: vec![0, 1, 2],
            total: 10,
        };
        let counts = HashMap::from([
            ("r1".to_string(), 2usize),
            ("r2".to_string(), 1usize),
            ("r3".to_string(), 2usize),
        ]);
        assert_eq!(group.filtered_count(&repos, &counts, false), 3);
        assert_eq!(group.filtered_count(&repos, &counts, true), 5);
    }
}
