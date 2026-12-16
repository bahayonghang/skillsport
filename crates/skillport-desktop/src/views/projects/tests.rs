use super::*;
use crate::views::platform_targets::CategoryVisibility;
use skillport_core::services::{agents::AgentWithStatus, projects::ProjectSkillDto};

fn agent(id: &str) -> AgentWithStatus {
    AgentWithStatus {
        id: id.into(),
        display_name: id.into(),
        category: "coding".into(),
        global_skills_dir: format!("~/.{id}/skills"),
        project_skills_dir: None,
        icon_name: None,
        is_detected: true,
        is_builtin: true,
        is_enabled: true,
    }
}
fn skill(agent: &str, name: &str) -> ProjectSkillDto {
    ProjectSkillDto {
        project_id: "garden".into(),
        skill_id: name.into(),
        name: name.into(),
        description: None,
        file_path: String::new(),
        source_origin: "central".into(),
        agent_id: agent.into(),
        agent_display_name: agent.into(),
        installed_path: String::new(),
        link_type: "copy".into(),
        symlink_target: None,
    }
}

// 1.x projectSkillPlatformGroups.test.ts and ProjectsShell.test.tsx.
#[test]
fn project_targets_keep_sidebar_order_zero_counts_and_raw_universal_members() {
    let agents = [
        "kiro",
        "opencode",
        "codex",
        "claude-code",
        "cursor",
        "antigravity",
        "gemini-cli",
        "central",
    ]
    .map(agent);
    let rows = [
        skill("unknown", "old"),
        skill("opencode", "legacy"),
        skill("codex", "canonical"),
        skill("antigravity", "demo"),
        skill("cursor", "cursor"),
        skill("gemini-cli", "gemini"),
        skill("kiro", "grow"),
    ];
    let groups = groups(&agents, CategoryVisibility::default(), &rows);
    assert_eq!(
        groups
            .iter()
            .map(|g| (g.id.as_str(), g.rows.len()))
            .collect::<Vec<_>>(),
        [
            ("universal-agents", 5),
            ("kiro", 1),
            ("claude-code", 0),
            ("project-skill-hidden-platforms", 1)
        ]
    );
    assert_eq!(groups[0].install.as_deref(), Some("codex"));
    assert_eq!(
        groups[0]
            .rows
            .iter()
            .map(|&i| rows[i].agent_id.as_str())
            .collect::<Vec<_>>(),
        ["codex", "cursor", "antigravity", "gemini-cli", "opencode"]
    );
    assert_eq!(groups[3].install, None);
    assert_eq!(groups[3].rows, [0]);
}
