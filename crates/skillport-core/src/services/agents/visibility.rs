//! Which platforms the user sees: enabled platforms in a shown category.
//! One rule for the shells and for core results that report visibility.

use super::AgentWithStatus;

/// Setting that stores [`CategoryVisibility`] as JSON.
pub const CATEGORY_VISIBILITY_KEY: &str = "platform_category_visibility";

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

pub fn is_lobster(agent: &AgentWithStatus) -> bool {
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
