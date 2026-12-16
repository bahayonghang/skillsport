//! Project-scope targets use the full Universal registry, including Gemini CLI.
//! Rows always identify the original installation, even in a merged group.
use super::{
    central::actions::has_project_pattern,
    platform_targets::{
        compare_names, install_agent, visible_agents, CategoryVisibility, UNIVERSAL_REGISTRY,
        UNIVERSAL_TARGET_ID,
    },
};
use skillport_core::services::{agents::AgentWithStatus, projects::ProjectSkillDto};

pub const OTHER: &str = "project-skill-hidden-platforms";
pub struct Group {
    pub id: String,
    pub name: Option<String>,
    pub install: Option<String>,
    pub rows: Vec<usize>,
}

fn universal(id: &str) -> bool {
    UNIVERSAL_REGISTRY.iter().any(|a| a.id == id)
}

pub fn groups(
    agents: &[AgentWithStatus],
    visibility: CategoryVisibility,
    rows: &[ProjectSkillDto],
) -> Vec<Group> {
    let visible = visible_agents(agents, visibility);
    let members: Vec<_> = agents.iter().filter(|a| universal(&a.id)).collect();
    let shown: Vec<_> = visible
        .iter()
        .filter(|a| universal(&a.id))
        .map(|a| a.id.as_str())
        .collect();
    let mut groups = Vec::new();
    if !shown.is_empty() {
        // A disabled preferred representative cannot accept project writes.
        let enabled: Vec<_> = members.into_iter().filter(|a| a.is_enabled).collect();
        groups.push(Group {
            id: UNIVERSAL_TARGET_ID.into(),
            name: None,
            install: Some(install_agent(&enabled, &shown).into()),
            rows: vec![],
        });
    }
    for a in visible
        .into_iter()
        .filter(|a| !universal(&a.id) && has_project_pattern(a))
    {
        groups.push(Group {
            id: a.id.clone(),
            name: Some(a.display_name.clone()),
            install: Some(a.id.clone()),
            rows: vec![],
        });
    }
    groups.push(Group {
        id: OTHER.into(),
        name: None,
        install: None,
        rows: vec![],
    });
    for (i, row) in rows.iter().enumerate() {
        let id = if universal(&row.agent_id) {
            UNIVERSAL_TARGET_ID
        } else {
            &row.agent_id
        };
        let index = groups
            .iter()
            .position(|g| g.id == id)
            .unwrap_or(groups.len() - 1);
        groups[index].rows.push(i);
    }
    groups.retain(|g| g.install.is_some() || !g.rows.is_empty());
    for group in &mut groups {
        group.rows.sort_by(|&left, &right| {
            let (a, b) = (&rows[left], &rows[right]);
            compare_names(&a.name, &b.name)
                .then_with(|| a.source_origin.cmp(&b.source_origin))
                .then_with(|| compare_names(&a.agent_display_name, &b.agent_display_name))
        });
    }
    groups
}

#[cfg(test)]
mod tests;
