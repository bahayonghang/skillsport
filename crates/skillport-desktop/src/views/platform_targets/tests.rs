use std::collections::HashMap;

use skillport_core::services::agents::AgentWithStatus;

use super::*;

fn agent(id: &str, name: &str, category: &str, enabled: bool) -> AgentWithStatus {
    AgentWithStatus {
        id: id.to_string(),
        display_name: name.to_string(),
        category: category.to_string(),
        global_skills_dir: format!("~/.{id}/skills"),
        project_skills_dir: None,
        icon_name: None,
        is_detected: true,
        is_builtin: true,
        is_enabled: enabled,
    }
}

fn counts(pairs: &[(&str, usize)]) -> HashMap<String, usize> {
    pairs.iter().map(|(id, n)| (id.to_string(), *n)).collect()
}

fn fixture() -> Vec<AgentWithStatus> {
    vec![
        agent("central", "Central", "coding", true),
        agent("claude-code", "Claude Code", "coding", true),
        agent("opencode", "OpenCode", "coding", true),
        agent("codex", "Codex", "coding", true),
        agent("cursor", "Cursor", "coding", false),
        agent("kiro", "Kiro", "coding", true),
        agent("openclaw", "OpenClaw", "lobster", true),
        agent("grok", "Grok", "coding", false),
    ]
}

#[test]
fn detail_install_menu_folds_universal_into_one_preferred_destination() {
    let agents = fixture();
    let destinations = super::install_destinations(&agents, CategoryVisibility::default(), &[]);
    assert_eq!(
        destinations,
        [
            ("codex", None),
            ("claude-code", Some("Claude Code")),
            ("kiro", Some("Kiro"))
        ]
    );
    let blocked = super::install_destinations(
        &agents,
        CategoryVisibility::default(),
        &["cursor", "claude-code"],
    );
    assert_eq!(blocked, [("kiro", Some("Kiro"))]);
}

#[test]
fn universal_members_fold_into_one_first_row() {
    let targets = sidebar_targets(
        &fixture(),
        CategoryVisibility::default(),
        &counts(&[]),
        false,
    );
    let ids: Vec<&str> = targets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["universal-agents", "claude-code", "kiro"]);
    // Every registered member is listed in registry order, visible or not.
    assert_eq!(targets[0].members, ["Codex", "Cursor", "OpenCode"]);
    assert!(targets[0].is_universal());
    assert_eq!(targets[0].name, None);
}

#[test]
fn central_lobster_and_disabled_platforms_are_not_listed() {
    let visibility = CategoryVisibility {
        coding: true,
        lobster: true,
    };
    let ids: Vec<String> = sidebar_targets(&fixture(), visibility, &counts(&[]), false)
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert!(!ids.contains(&"central".to_string()));
    assert!(!ids.contains(&"grok".to_string()), "disabled");
    // The sidebar lists coding platforms only (1.x Sidebar.codingAgents).
    assert!(!ids.contains(&"openclaw".to_string()));
}

#[test]
fn universal_count_uses_the_install_agent_then_the_largest_member() {
    let agents = fixture();
    let vis = CategoryVisibility::default();
    // codex has install preference 1.
    let targets = sidebar_targets(
        &agents,
        vis,
        &counts(&[("codex", 4), ("opencode", 9)]),
        false,
    );
    assert_eq!(targets[0].count, Some(4));
    let targets = sidebar_targets(
        &agents,
        vis,
        &counts(&[("opencode", 9), ("cursor", 2)]),
        false,
    );
    assert_eq!(targets[0].count, Some(9));
    let targets = sidebar_targets(&agents, vis, &counts(&[]), false);
    assert_eq!(targets[0].count, None);
}

#[test]
fn hide_empty_drops_zero_and_unknown_counts() {
    let targets = sidebar_targets(
        &fixture(),
        CategoryVisibility::default(),
        &counts(&[("claude-code", 3), ("kiro", 0)]),
        true,
    );
    let ids: Vec<&str> = targets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["claude-code"]);
}

#[test]
fn no_universal_row_when_no_member_is_visible() {
    let agents = vec![
        agent("claude-code", "Claude Code", "coding", true),
        agent("codex", "Codex", "coding", false),
    ];
    let ids: Vec<String> =
        sidebar_targets(&agents, CategoryVisibility::default(), &counts(&[]), false)
            .into_iter()
            .map(|t| t.id)
            .collect();
    assert_eq!(ids, ["claude-code"]);
}

#[test]
fn category_visibility_resolves_like_1x() {
    let agents = fixture();
    let derived = CategoryVisibility {
        coding: true,
        lobster: true,
    };
    assert_eq!(CategoryVisibility::derive(&agents), derived);
    assert_eq!(
        CategoryVisibility::derive(&[]),
        CategoryVisibility::default()
    );
    assert_eq!(CategoryVisibility::resolve(None, &agents), derived);
    assert_eq!(
        CategoryVisibility::resolve(Some("not json"), &agents),
        derived
    );
    assert_eq!(
        CategoryVisibility::resolve(Some(r#"{"lobster":false}"#), &agents),
        CategoryVisibility {
            coding: true,
            lobster: false
        }
    );
    // Both hidden falls back to the derived value.
    assert_eq!(
        CategoryVisibility::resolve(Some(r#"{"coding":false,"lobster":false}"#), &agents),
        derived
    );
}

#[test]
fn both_categories_hidden_shows_the_default_visible_set() {
    let hidden = CategoryVisibility {
        coding: false,
        lobster: false,
    };
    let agents = fixture();
    let ids: Vec<&str> = visible_agents(&agents, hidden)
        .into_iter()
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(ids, ["claude-code", "opencode", "codex", "kiro"]);
}

#[test]
fn monograms() {
    assert_eq!(monogram("Claude Code"), "CC");
    assert_eq!(monogram("codex"), "CO");
    assert_eq!(monogram("my-app"), "MA");
    assert_eq!(monogram("  "), "");
    assert_eq!(monogram("项目"), "项目");
}

#[test]
fn universal_registry_entries_are_unique_and_non_empty() {
    assert!(!UNIVERSAL_REGISTRY.is_empty());
    let mut seen = std::collections::HashSet::new();
    for entry in UNIVERSAL_REGISTRY {
        assert!(!entry.id.is_empty());
        assert!(seen.insert(entry.id), "duplicate registry id {}", entry.id);
    }
}

#[test]
fn collections_default_to_visible_targets_including_undetected_and_lock_the_shared_directory() {
    use crate::views::collections::{batch_targets, Picks};
    let mut agents = fixture();
    agents[1].is_detected = false;
    let targets = batch_targets(&agents, CategoryVisibility::default());
    let mut picks = Picks::default();
    picks.select_all(&targets, &[0, 1, 2]);
    assert_eq!(
        picks.platform_ids(&targets),
        ["codex", "claude-code", "kiro"]
    );
    picks.toggle(&targets[0]);
    picks.toggle(&targets[1]);
    picks.toggle(&targets[2]);
    assert_eq!(picks.platform_ids(&targets), ["codex"]);
    assert!(picks.platform_ids(&[]).is_empty());
}
