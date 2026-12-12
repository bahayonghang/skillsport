//! Shared catalog and pure Marketplace projections.
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub struct Catalog {
    recommended: Vec<Recommended>,
    publishers: Vec<Publisher>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommended {
    pub name: String,
    pub description: String,
    pub publisher: String,
    pub repo_full_name: String,
    pub tags: Vec<String>,
}

#[derive(Deserialize)]
pub struct Publisher {
    pub name: String,
    pub slug: String,
    pub repos: Vec<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub full_name: String,
    pub url: String,
    pub skill_count: usize,
}

pub fn catalog() -> &'static Catalog {
    static DATA: LazyLock<Catalog> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../../../src/data/marketplace.json"))
            .expect("bundled Marketplace data")
    });
    &DATA
}

impl Catalog {
    pub fn recommended(&self, query: &str, tag: Option<&str>) -> Vec<&Recommended> {
        let query = query.trim().to_lowercase();
        self.recommended
            .iter()
            .filter(|s| {
                tag.is_none_or(|tag| s.tags.iter().any(|value| value == tag))
                    && [&s.name, &s.description, &s.publisher]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&query))
            })
            .collect()
    }

    pub fn publishers(&self, query: &str) -> Vec<&Publisher> {
        let query = query.trim().to_lowercase();
        self.publishers
            .iter()
            .filter(|p| {
                [&p.name, &p.slug]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query))
            })
            .collect()
    }
}

mod manifest;
pub use manifest::{FileRow, Manifest};

/// Source-specific identities, never guessed from a skill name or ID prefix.
#[derive(Clone)]
pub enum Origin {
    Recommended,
    Community { installs: u32, stars: Option<u32> },
    GitHub(String),
    Registry(String),
}

#[derive(Clone)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub repo: String,
    pub publisher: String,
    pub tags: Vec<String>,
    pub installed: bool,
    pub origin: Origin,
}
impl Entry {
    pub fn candidate(
        &self,
        snapshot: &skillport_core::services::github_import::GitHubRepoPreview,
    ) -> Option<usize> {
        if !format!("{}/{}", snapshot.repo.owner, snapshot.repo.repo)
            .eq_ignore_ascii_case(&self.repo)
        {
            return None;
        }
        let mut matches =
            snapshot
                .skills
                .iter()
                .enumerate()
                .filter(|(_, skill)| match &self.origin {
                    Origin::Community { .. } => false,
                    Origin::GitHub(path) => skill.source_path == *path,
                    Origin::Registry(_) => skill.skill_id == self.id,
                    Origin::Recommended => {
                        skill.skill_id == self.id || skill.skill_name == self.name
                    }
                });
        let (index, _) = matches.next()?;
        matches.next().is_none().then_some(index)
    }
    pub fn key(&self) -> String {
        match &self.origin {
            Origin::Recommended => format!("recommended:{}", self.id),
            Origin::Community { .. } => format!("skills.sh:{}:{}", self.repo, self.id),
            Origin::GitHub(path) => format!("github:{}:{path}", self.repo),
            Origin::Registry(key) => format!("registry:{key}"),
        }
    }
}
impl From<skillport_core::operations::marketplace::SkillsShSkill> for Entry {
    fn from(s: skillport_core::operations::marketplace::SkillsShSkill) -> Self {
        Self {
            origin: Origin::Community {
                installs: s.installs,
                stars: s.stars,
            },
            description: format!("{}/{}", s.source, s.skill_id),
            publisher: s.source.clone(),
            id: s.skill_id,
            name: s.name,
            repo: s.source,
            tags: vec![],
            installed: false,
        }
    }
}
impl From<&Recommended> for Entry {
    fn from(s: &Recommended) -> Self {
        Self {
            id: s.name.clone(),
            name: s.name.clone(),
            repo: s.repo_full_name.clone(),
            publisher: s.publisher.clone(),
            description: s.description.clone(),
            tags: s.tags.clone(),
            installed: false,
            origin: Origin::Recommended,
        }
    }
}

pub fn registry_repo(raw: &str) -> Option<String> {
    let canonical = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    let raw = canonical.as_str();
    let raw = raw.strip_suffix(".git").unwrap_or(raw);
    let repo = raw.strip_prefix("https://github.com/").unwrap_or(raw);
    let (owner, name) = repo.split_once('/')?;
    (!owner.is_empty()
        && !name.is_empty()
        && repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._/".contains(&b))
        && !name.contains('/'))
    .then(|| repo.to_owned())
}

mod review;
pub use review::*;
