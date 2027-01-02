//! Ordered multi-root agent scan table, project scan roots, and global
//! instruction specs (TKR-09).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::db::{builtin_agents_for_posix_home, is_universal_agent, Agent};
use crate::paths::UNIVERSAL_AGENTS_DIR_NAME;

use super::host_config::{
    discover_claude_plugin_roots, discover_codex_plugin_roots, expand_home_path,
    normalize_identity, normalize_path_key, HostOverrides,
};
use super::types::{AuditSourceKind, AuditWarning, CollisionPolicy};

#[derive(Debug, Clone)]
pub(crate) struct AgentRootSpec {
    pub path: PathBuf,
    pub source_kind: AuditSourceKind,
}

#[derive(Debug, Clone)]
pub(crate) struct AgentScanSpec {
    pub agent_id: String,
    pub display_name: String,
    pub collision_policy: CollisionPolicy,
    pub roots: Vec<AgentRootSpec>,
    pub is_project: bool,
    pub project_name: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct GlobalInstructionSpec {
    pub agent_id: &'static str,
    pub label: &'static str,
    pub path: PathBuf,
}

fn builtin_single_root_for_home(agent_id: &str, home: &Path, template: &Agent) -> PathBuf {
    let rel = template
        .global_skills_dir
        .replace('\\', "/")
        .strip_prefix("/__skillport_audit_home__/")
        .map(str::to_string);
    if let Some(rel_path) = rel {
        return home.join(rel_path);
    }
    let universal = home.join(UNIVERSAL_AGENTS_DIR_NAME).join("skills");
    if is_universal_agent(agent_id) {
        universal
    } else {
        home.join(format!(".{agent_id}")).join("skills")
    }
}

pub(crate) fn build_agent_scan_specs(
    home: &Path,
    db_agents: &[Agent],
    overrides: &HostOverrides,
    warnings: &mut Vec<AuditWarning>,
) -> Vec<AgentScanSpec> {
    let universal = home.join(UNIVERSAL_AGENTS_DIR_NAME).join("skills");
    let builtin_templates: HashMap<String, Agent> =
        builtin_agents_for_posix_home("/__skillport_audit_home__")
            .into_iter()
            .filter(|a| a.category != "central")
            .map(|a| (a.id.clone(), a))
            .collect();

    let mut ordered_agents: Vec<(String, String, bool, bool, Option<PathBuf>)> = Vec::new();
    let mut seen_ids = HashSet::new();

    if db_agents.is_empty() {
        let mut templates: Vec<&Agent> = builtin_templates.values().collect();
        templates.sort_by(|a, b| a.id.cmp(&b.id));
        for a in templates {
            seen_ids.insert(a.id.clone());
            ordered_agents.push((
                a.id.clone(),
                a.display_name.clone(),
                true,
                a.is_enabled,
                None,
            ));
        }
    } else {
        for a in db_agents {
            if a.category == "central" {
                continue;
            }
            seen_ids.insert(a.id.clone());
            let custom_dir = (!a.is_builtin).then(|| expand_home_path(&a.global_skills_dir, home));
            ordered_agents.push((
                a.id.clone(),
                a.display_name.clone(),
                a.is_builtin,
                a.is_enabled || a.is_detected,
                custom_dir,
            ));
        }
        for (id, tmpl) in &builtin_templates {
            if seen_ids.insert(id.clone()) {
                ordered_agents.push((
                    id.clone(),
                    tmpl.display_name.clone(),
                    true,
                    tmpl.is_enabled,
                    None,
                ));
            }
        }
    }

    let mut specs = Vec::new();
    for (agent_id, display_name, is_builtin, enabled_or_detected, custom_dir) in ordered_agents {
        let (collision_policy, roots, own_root_exists) = match agent_id.as_str() {
            "antigravity" => {
                let own = home.join(".gemini").join("config").join("skills");
                let exists = own.exists();
                (
                    CollisionPolicy::FirstWins,
                    vec![
                        AgentRootSpec {
                            path: own,
                            source_kind: AuditSourceKind::User,
                        },
                        AgentRootSpec {
                            path: universal.clone(),
                            source_kind: AuditSourceKind::User,
                        },
                    ],
                    exists,
                )
            }
            "codex" => {
                let own = home.join(".codex").join("skills");
                let mut roots = vec![
                    AgentRootSpec {
                        path: own.clone(),
                        source_kind: AuditSourceKind::User,
                    },
                    AgentRootSpec {
                        path: universal.clone(),
                        source_kind: AuditSourceKind::User,
                    },
                ];
                let plugins = discover_codex_plugin_roots(home, overrides, warnings);
                let exists = own.exists() || !plugins.is_empty();
                for p in plugins {
                    roots.push(AgentRootSpec {
                        path: p,
                        source_kind: AuditSourceKind::Plugin,
                    });
                }
                (CollisionPolicy::KeepAll, roots, exists)
            }
            "claude-code" => {
                let own = home.join(".claude").join("skills");
                let mut roots = vec![AgentRootSpec {
                    path: own.clone(),
                    source_kind: AuditSourceKind::User,
                }];
                let plugins = discover_claude_plugin_roots(home, overrides, warnings);
                let exists = own.exists() || !plugins.is_empty();
                for p in plugins {
                    roots.push(AgentRootSpec {
                        path: p,
                        source_kind: AuditSourceKind::Plugin,
                    });
                }
                (CollisionPolicy::KeepAll, roots, exists)
            }
            "cursor" => {
                let own = home.join(".cursor").join("skills");
                let exists = own.exists();
                (
                    CollisionPolicy::FirstWins,
                    vec![
                        AgentRootSpec {
                            path: own,
                            source_kind: AuditSourceKind::User,
                        },
                        AgentRootSpec {
                            path: universal.clone(),
                            source_kind: AuditSourceKind::User,
                        },
                    ],
                    exists,
                )
            }
            "opencode" => {
                let own = home.join(".config").join("opencode").join("skills");
                let exists = own.exists();
                (
                    CollisionPolicy::LastWins,
                    vec![
                        AgentRootSpec {
                            path: universal.clone(),
                            source_kind: AuditSourceKind::User,
                        },
                        AgentRootSpec {
                            path: own,
                            source_kind: AuditSourceKind::User,
                        },
                    ],
                    exists,
                )
            }
            _ if is_builtin => {
                let Some(tmpl) = builtin_templates.get(&agent_id) else {
                    continue;
                };
                let own = builtin_single_root_for_home(&agent_id, home, tmpl);
                let is_uni = is_universal_agent(&agent_id);
                let own_exists = !is_uni && own.exists();
                let mut roots = vec![AgentRootSpec {
                    path: own.clone(),
                    source_kind: AuditSourceKind::User,
                }];
                if is_uni && normalize_path_key(&own) != normalize_path_key(&universal) {
                    roots.push(AgentRootSpec {
                        path: universal.clone(),
                        source_kind: AuditSourceKind::User,
                    });
                }
                (CollisionPolicy::FirstWins, roots, own_exists)
            }
            _ => {
                let Some(dir) = custom_dir else {
                    continue;
                };
                let exists = dir.exists();
                (
                    CollisionPolicy::FirstWins,
                    vec![AgentRootSpec {
                        path: dir,
                        source_kind: AuditSourceKind::User,
                    }],
                    exists,
                )
            }
        };

        if !enabled_or_detected && !own_root_exists {
            continue;
        }
        specs.push(AgentScanSpec {
            agent_id,
            display_name,
            collision_policy,
            roots,
            is_project: false,
            project_name: None,
        });
    }

    specs
}

pub(crate) fn build_project_scan_specs(projects: &[(String, PathBuf)]) -> Vec<AgentScanSpec> {
    let mut specs = Vec::new();
    for (proj_name, proj_dir) in projects {
        let candidates = [
            (
                "project-universal",
                format!("Project ({proj_name}) {UNIVERSAL_AGENTS_DIR_NAME}/skills"),
                proj_dir.join(UNIVERSAL_AGENTS_DIR_NAME).join("skills"),
            ),
            (
                "project-claude",
                format!("Project ({proj_name}) .claude/skills"),
                proj_dir.join(".claude").join("skills"),
            ),
            (
                "project-cursor",
                format!("Project ({proj_name}) .cursor/skills"),
                proj_dir.join(".cursor").join("skills"),
            ),
            (
                "project-codex",
                format!("Project ({proj_name}) .codex/skills"),
                proj_dir.join(".codex").join("skills"),
            ),
        ];
        for (aid, label, path) in candidates {
            if path.is_dir() {
                specs.push(AgentScanSpec {
                    agent_id: format!("{aid}:{}", normalize_identity(proj_name)),
                    display_name: label,
                    collision_policy: CollisionPolicy::FirstWins,
                    roots: vec![AgentRootSpec {
                        path,
                        source_kind: AuditSourceKind::User,
                    }],
                    is_project: true,
                    project_name: Some(proj_name.clone()),
                });
            }
        }
    }
    specs
}

pub(crate) fn default_global_instruction_specs(home: &Path) -> Vec<GlobalInstructionSpec> {
    vec![
        GlobalInstructionSpec {
            agent_id: "claude-code",
            label: "Claude Global Instructions",
            path: home.join(".claude").join("CLAUDE.md"),
        },
        GlobalInstructionSpec {
            agent_id: "codex",
            label: "Codex Global Instructions",
            path: home.join(".codex").join("AGENTS.md"),
        },
        GlobalInstructionSpec {
            agent_id: "gemini-cli",
            label: "Gemini Global Instructions",
            path: home.join(".gemini").join("GEMINI.md"),
        },
        GlobalInstructionSpec {
            agent_id: "antigravity",
            label: "Antigravity Global Instructions",
            path: home.join(".gemini").join("config").join("GEMINI.md"),
        },
        GlobalInstructionSpec {
            agent_id: "universal-agents",
            label: "Universal Agents Instructions",
            path: home.join(UNIVERSAL_AGENTS_DIR_NAME).join("AGENTS.md"),
        },
    ]
}
