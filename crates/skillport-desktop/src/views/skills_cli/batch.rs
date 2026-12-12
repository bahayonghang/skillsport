use super::{HashSet, Skill, State, Target};
use serde_json::{json, Value};
use skillport_core::services::skills_cli::{
    SkillsCliPlacement as Placement, SkillsCliPlacementBatchItem as Item,
};

pub fn cleanup(skill: &Skill) -> Option<bool> {
    let placements = &skill.placements;
    if placements.is_empty() || placements.iter().any(|p| p.state != State::Unavailable) {
        return None;
    }
    Some(
        placements
            .iter()
            .any(|p| p.reason_code.as_deref() == Some("canonical_missing")),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mutation {
    Link,
    Unlink,
    Force,
}

pub fn available(placement: &Placement) -> Option<Mutation> {
    match placement.state {
        State::Missing => Some(Mutation::Link),
        State::ManagedLink => Some(Mutation::Unlink),
        State::Conflict
            if matches!(
                placement.reason_code.as_deref(),
                Some("wrong_link_target" | "broken_link")
            ) =>
        {
            Some(Mutation::Force)
        }
        _ => None,
    }
}

pub fn partition(
    skills: &[Skill],
    names: &HashSet<String>,
    agent: Option<&str>,
    action: Mutation,
) -> (Vec<Item>, usize) {
    let mut items = Vec::new();
    let mut skipped = 0;
    for skill in skills.iter().filter(|s| names.contains(&s.name)) {
        let mut found = false;
        for p in skill
            .placements
            .iter()
            .filter(|p| agent.is_none_or(|a| a == p.agent_id))
        {
            found = true;
            if available(p) == Some(action) && (action != Mutation::Force || agent.is_some()) {
                items.push(Item {
                    skill_name: skill.name.clone(),
                    skillport_agent_id: p.agent_id.clone(),
                });
            } else {
                skipped += 1;
            }
        }
        if !found {
            skipped += 1;
        }
    }
    (items, skipped)
}

pub fn ordered<'a>(skill: &'a Skill, targets: &[Target]) -> Vec<&'a Placement> {
    let mut entries = skill.placements.iter().collect::<Vec<_>>();
    entries.sort_by_key(|p| {
        targets
            .iter()
            .position(|t| t.id == p.agent_id)
            .unwrap_or(usize::MAX)
    });
    entries
}

// A lock comes from outside the app. Never reflect credential-bearing URLs.
pub fn public_source(source: &str) -> bool {
    !source.contains(['?', '#'])
        && !source.split_once("://").is_some_and(|(_, rest)| {
            rest.split('/')
                .next()
                .is_some_and(|host| host.contains('@'))
        })
}

/// The core v1 writer rejects extra fields (including the 1.x UI's exportedAt).
pub fn export(skills: &[Skill], targets: &[Target], selected: Option<&HashSet<String>>) -> Value {
    let scope = if selected.is_some() {
        "selected"
    } else {
        "all"
    };
    let skills=skills.iter().filter(|s|selected.is_none_or(|names|names.contains(&s.name))).map(|s|{
        let placements=ordered(s,targets).iter().map(|p|json!({
            "agentId":p.agent_id,"displayName":p.display_name,"state":p.state
        })).collect::<Vec<_>>();
        json!({
            "name":s.name,"source":s.source.as_deref().filter(|s|public_source(s)),"sourceType":s.source_type,
            "sourceUrl":s.source_url.as_deref().filter(|s|public_source(s)), "installKind":s.install_kind,
            "canonicalPath":s.canonical_path,"folderHash":s.folder_hash,
            "installedAt":s.installed_at,"updatedAt":s.updated_at,"placements":placements
        })
    }).collect::<Vec<_>>();
    json!({"scope":scope,"schemaVersion":1,"skillCount":skills.len(),"skills":skills})
}
