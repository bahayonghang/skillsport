//! Sidebar platform targets: visibility, the Universal virtual group, counts
//! (port of 1.x `lib/platformRegistry.ts`, `lib/platformVisibility.ts`,
//! `lib/platformTargetGroups.ts` and `Sidebar.platformCount`; contract
//! `.trellis/spec/desktop/platform-grouping.md`).
//!
//! [`UNIVERSAL_REGISTRY`] is the desktop copy of the 1.x registry. Until the
//! renderer is deleted (W3-08) both exist; `tests.rs` parses the TypeScript
//! file and fails when the two drift.

use std::collections::HashMap;

use skillport_core::services::agents::AgentWithStatus;

/// One Universal member: (agent id, member of the global group, install
/// preference with 1 first). Array order is the display order.
pub struct UniversalMember {
    pub id: &'static str,
    pub global_group: bool,
    pub install_preference: Option<u8>,
}

const fn member(id: &'static str, global_group: bool, pref: Option<u8>) -> UniversalMember {
    UniversalMember {
        id,
        global_group,
        install_preference: pref,
    }
}

pub const UNIVERSAL_REGISTRY: &[UniversalMember] = &[
    member("amp", true, Some(6)),
    member("antigravity", true, Some(3)),
    member("cline", true, None),
    member("codex", true, Some(1)),
    member("cursor", true, Some(5)),
    member("deep-agents", true, None),
    member("firebender", true, None),
    member("gemini-cli", false, Some(4)),
    member("copilot", true, None),
    member("kimi-code-cli", true, None),
    member("opencode", true, Some(2)),
    member("warp", true, None),
];

/// Id of the virtual Universal group (1.x `UNIVERSAL_PLATFORM_TARGET_ID`).
pub const UNIVERSAL_TARGET_ID: &str = "universal-agents";
const CENTRAL_ID: &str = "central";
const LOBSTER: &str = "lobster";

/// `platform_category_visibility` (1.x `PlatformCategoryVisibility`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CategoryVisibility {
    pub coding: bool,
    pub lobster: bool,
}

impl Default for CategoryVisibility {
    fn default() -> Self {
        Self {
            coding: true,
            lobster: false,
        }
    }
}

fn is_lobster(agent: &AgentWithStatus) -> bool {
    agent.category == LOBSTER
}

impl CategoryVisibility {
    /// 1.x `derivePlatformCategoryVisibility`: a category is visible when one
    /// of its platforms is enabled.
    pub fn derive(agents: &[AgentWithStatus]) -> Self {
        if agents.is_empty() {
            return Self::default();
        }
        let enabled = |lobster: bool| {
            agents
                .iter()
                .any(|a| a.id != CENTRAL_ID && is_lobster(a) == lobster && a.is_enabled)
        };
        Self {
            coding: enabled(false),
            lobster: enabled(true),
        }
    }

    /// 1.x `resolvePlatformCategoryVisibility`: the stored JSON, missing
    /// fields from the derived value, never both hidden while platforms exist.
    pub fn resolve(raw: Option<&str>, agents: &[AgentWithStatus]) -> Self {
        let fallback = Self::derive(agents);
        let Some(raw) = raw.filter(|raw| !raw.is_empty()) else {
            return fallback;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            return fallback;
        };
        let field = |name: &str, default: bool| {
            value
                .get(name)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(default)
        };
        let resolved = Self {
            coding: field("coding", fallback.coding),
            lobster: field("lobster", fallback.lobster),
        };
        if resolved.coding || resolved.lobster || agents.is_empty() {
            resolved
        } else if fallback.coding || fallback.lobster {
            fallback
        } else {
            Self::default()
        }
    }

    fn shows(self, agent: &AgentWithStatus) -> bool {
        if is_lobster(agent) {
            self.lobster
        } else {
            self.coding
        }
    }
}

/// 1.x `filterVisiblePlatformAgents` (Central excluded).
pub fn visible_agents(
    agents: &[AgentWithStatus],
    visibility: CategoryVisibility,
) -> Vec<&AgentWithStatus> {
    let pick = |visibility: CategoryVisibility| {
        agents
            .iter()
            .filter(|a| a.id != CENTRAL_ID && a.is_enabled && visibility.shows(a))
            .collect::<Vec<_>>()
    };
    let visible = pick(visibility);
    if !visible.is_empty() || visibility.coding || visibility.lobster {
        visible
    } else {
        pick(CategoryVisibility::default())
    }
}

/// One sidebar platform row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformTarget {
    /// Agent id, or [`UNIVERSAL_TARGET_ID`]; the `Route::Platform` key.
    pub id: String,
    /// Display name; `None` for the Universal group (the caller localises it).
    pub name: Option<String>,
    /// Member display names (Universal) for the tooltip.
    pub members: Vec<String>,
    /// Skills on this platform; `None` while unknown.
    pub count: Option<usize>,
}

impl PlatformTarget {
    pub fn is_universal(&self) -> bool {
        self.id == UNIVERSAL_TARGET_ID
    }
}

fn rank(id: &str) -> usize {
    UNIVERSAL_REGISTRY
        .iter()
        .position(|m| m.id == id)
        .unwrap_or(usize::MAX)
}

pub(crate) fn is_global_member(id: &str) -> bool {
    UNIVERSAL_REGISTRY
        .iter()
        .any(|m| m.id == id && m.global_group)
}

/// Whether `candidate` occupies the same platform toggle slot as `slot_id`:
/// exact match, or both belong to the global Universal Agents group.
pub(crate) fn matches_platform_slot(slot_id: &str, candidate: &str) -> bool {
    candidate == slot_id || (is_global_member(slot_id) && is_global_member(candidate))
}

/// The sidebar list (1.x `getPlatformTargetGroups` minus `lobster`, as
/// `Sidebar.codingAgents`): visible members of the global Universal group fold
/// into one row placed first; the rest keep their order. `hide_empty` drops
/// rows whose count is 0 or unknown (`DESIGN.md`: 可隐藏 0 技能平台).
pub fn sidebar_targets(
    agents: &[AgentWithStatus],
    visibility: CategoryVisibility,
    counts: &HashMap<String, usize>,
    hide_empty: bool,
) -> Vec<PlatformTarget> {
    let mut targets = groups(agents, visibility, counts, false);
    if hide_empty {
        targets.retain(|t| t.count.unwrap_or(0) > 0);
    }
    targets
}

/// Dashboard includes all enabled categories, even when the sidebar is
/// configured to hide empty platforms.
pub fn platform_groups(
    agents: &[AgentWithStatus],
    visibility: CategoryVisibility,
    counts: &HashMap<String, usize>,
) -> Vec<PlatformTarget> {
    groups(agents, visibility, counts, true)
}

fn groups(
    agents: &[AgentWithStatus],
    visibility: CategoryVisibility,
    counts: &HashMap<String, usize>,
    include_lobster: bool,
) -> Vec<PlatformTarget> {
    let visible = visible_agents(agents, visibility);
    let mut all_members: Vec<&AgentWithStatus> =
        agents.iter().filter(|a| is_global_member(&a.id)).collect();
    all_members.sort_by(|a, b| {
        rank(&a.id)
            .cmp(&rank(&b.id))
            .then_with(|| compare_names(&a.display_name, &b.display_name))
    });
    let visible_members: Vec<&str> = visible
        .iter()
        .filter(|a| is_global_member(&a.id))
        .map(|a| a.id.as_str())
        .collect();

    let mut targets = Vec::new();
    if !visible_members.is_empty() {
        let install = install_agent(&all_members, &visible_members);
        let count = counts.get(install).copied().or_else(|| {
            all_members
                .iter()
                .filter_map(|m| counts.get(&m.id).copied())
                .max()
        });
        targets.push(PlatformTarget {
            id: UNIVERSAL_TARGET_ID.to_string(),
            name: None,
            members: all_members.iter().map(|m| m.display_name.clone()).collect(),
            count,
        });
    }
    targets.extend(
        visible
            .iter()
            .filter(|a| {
                (include_lobster || !is_lobster(a)) && !visible_members.contains(&a.id.as_str())
            })
            .map(|a| PlatformTarget {
                id: a.id.clone(),
                name: Some(a.display_name.clone()),
                members: Vec::new(),
                count: counts.get(&a.id).copied(),
            }),
    );
    targets
}

/// Available destinations in the detail inspector. The Universal group
/// occupies one slot (localized by the caller). Any installed or locked
/// member blocks a second install into its shared directory.
pub fn install_destinations<'a>(
    agents: &'a [AgentWithStatus],
    visibility: CategoryVisibility,
    blocked: &[&str],
) -> Vec<(&'a str, Option<&'a str>)> {
    let visible = visible_agents(agents, visibility);
    let members = agents
        .iter()
        .filter(|agent| is_global_member(&agent.id))
        .collect::<Vec<_>>();
    let shown = visible
        .iter()
        .filter(|agent| is_global_member(&agent.id))
        .map(|agent| agent.id.as_str())
        .collect::<Vec<_>>();
    let mut destinations = Vec::new();
    if !shown.is_empty() && !blocked.iter().any(|id| is_global_member(id)) {
        destinations.push((install_agent(&members, &shown), None));
    }
    destinations.extend(
        visible
            .into_iter()
            .filter(|agent| !is_global_member(&agent.id) && !blocked.contains(&agent.id.as_str()))
            .map(|agent| (agent.id.as_str(), Some(agent.display_name.as_str()))),
    );
    destinations
}

/// 1.x `selectUniversalInstallAgent`: the best-ranked visible member, else
/// the best-ranked member, else the first visible.
pub(crate) fn install_agent<'a>(all: &[&'a AgentWithStatus], visible: &[&'a str]) -> &'a str {
    let mut preferred: Vec<&UniversalMember> = UNIVERSAL_REGISTRY
        .iter()
        .filter(|m| m.install_preference.is_some())
        .collect();
    preferred.sort_by_key(|m| m.install_preference);
    for m in &preferred {
        if let Some(id) = visible.iter().find(|id| **id == m.id) {
            return id;
        }
        if let Some(agent) = all.iter().find(|a| a.id == m.id) {
            return agent.id.as_str();
        }
    }
    visible
        .first()
        .copied()
        .or_else(|| all.first().map(|a| a.id.as_str()))
        .unwrap_or_default()
}

/// Case-insensitive name order (1.x `localeCompare(.., { sensitivity: "base" })`
/// for the ASCII names platforms and projects use).
pub fn compare_names(left: &str, right: &str) -> std::cmp::Ordering {
    left.to_lowercase().cmp(&right.to_lowercase())
}

/// Up to two letters that identify a platform or project in the rail
/// ("Claude Code" -> "CC", "codex" -> "CO", "my-app" -> "MA").
pub fn monogram(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let letters: String = match words.as_slice() {
        [] => String::new(),
        [one] => one.chars().take(2).collect(),
        [first, second, ..] => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
    };
    letters.to_uppercase()
}

#[cfg(test)]
mod tests;
