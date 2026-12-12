//! Visibility includes disabled agents and searches Universal's members
//! individually (1.x settingsViewModel, PlatformVisibilitySettingsSection).
use crate::views::platform_targets::{compare_names, UNIVERSAL_REGISTRY};
use skillport_core::services::agents::AgentWithStatus;

pub struct Group<'a> {
    pub universal: Vec<&'a AgentWithStatus>,
    pub others: Vec<&'a AgentWithStatus>,
}

pub fn group<'a>(agents: &'a [AgentWithStatus], lobster: bool, query: &str) -> Group<'a> {
    let query = query.trim().to_lowercase();
    let rank = |id: &str| {
        UNIVERSAL_REGISTRY
            .iter()
            .position(|u| u.global_group && u.id == id)
    };
    let (mut universal, mut others): (Vec<_>, Vec<_>) = agents
        .iter()
        .filter(|a| a.id != "central" && (a.category == "lobster") == lobster)
        .filter(|a| {
            [a.id.as_str(), &a.display_name, &a.global_skills_dir]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
                || (rank(&a.id).is_some() && "universal".contains(&query))
        })
        .partition(|a| rank(&a.id).is_some());
    universal.sort_by_key(|a| rank(&a.id));
    others.sort_by(|a, b| compare_names(&a.display_name, &b.display_name));
    Group { universal, others }
}

/// The default is only a suggestion. A manually supplied path always wins.
pub fn suggested_path(name: &str) -> String {
    let slug = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    if slug.is_empty() {
        String::new()
    } else {
        format!("~/.{slug}/skills/")
    }
}
