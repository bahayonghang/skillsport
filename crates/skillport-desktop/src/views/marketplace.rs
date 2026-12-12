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

mod review;
pub use review::*;
