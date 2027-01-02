//! Routes and navigation history (1.x react-router routes, page-inventory
//! "路由"). `Alt+Left` / `Alt+Right` walk the history; selecting the route
//! already shown does not add an entry.

use gpui::SharedString;

/// Every page the shell can show.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Route {
    Dashboard,
    Central,
    /// `skill/:skillId`, including the originating observation for platform skills.
    Skill(crate::models::detail::SkillKey),
    Collections,
    Marketplace,
    SkillsCli,
    Obsidian,
    /// `obsidian/:vaultId`, scoped to the local target.
    Vault(SharedString),
    Rules,
    Usage,
    SkillAudit,
    OperationLogs,
    Settings,
    /// `platform/:agentId` (the Universal group uses `universal-agents`).
    Platform(SharedString),
    /// The projects list (the Projects section title links here).
    Projects,
    /// `projects/:projectId`.
    Project(SharedString),
}

/// Sidebar navigation groups (`DESIGN.md` "Sidebar" 信息架构).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavGroup {
    Library,
    Sources,
    Insights,
}

impl NavGroup {
    pub const ALL: [Self; 3] = [Self::Library, Self::Sources, Self::Insights];

    /// The fixed entries of the group, top to bottom.
    pub fn routes(self) -> &'static [Route] {
        match self {
            Self::Library => &[Route::Dashboard, Route::Central, Route::Collections],
            Self::Sources => &[Route::Marketplace, Route::SkillsCli, Route::Obsidian],
            Self::Insights => &[
                Route::Rules,
                Route::Usage,
                Route::SkillAudit,
                Route::OperationLogs,
            ],
        }
    }
}

impl Route {
    /// The scripted timeline needs Central's list-rendered signal, unless
    /// `--perf-dashboard` targets the Dashboard scroll/idle timeline. A manual
    /// report with no explicit card layout measures ordinary startup.
    /// `--perf-page platform|project` waits here until the shell knows its target.
    pub(crate) fn startup(scenario: Option<crate::perf::Scenario>) -> Self {
        use crate::perf::{PerfPage, ScenarioMode};
        let central = scenario.is_some_and(|s| match s.page {
            Some(page) => page == PerfPage::Central,
            None => !s.dashboard && (s.mode == ScenarioMode::Script || s.cards.is_some()),
        });
        if central {
            Self::Central
        } else {
            Self::Dashboard
        }
    }

    /// Stable kebab-case id for element ids, accessibility ids and logs.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Dashboard => "dashboard",
            Self::Central => "central",
            Self::Skill(_) => "skill",
            Self::Collections => "collections",
            Self::Marketplace => "marketplace",
            Self::SkillsCli => "skills-cli",
            Self::Obsidian | Self::Vault(_) => "obsidian",
            Self::Rules => "rules",
            Self::Usage => "usage",
            Self::SkillAudit => "skill-audit",
            Self::OperationLogs => "logs",
            Self::Settings => "settings",
            Self::Platform(_) => "platform",
            Self::Projects => "projects",
            Self::Project(_) => "project",
        }
    }
}

/// How many steps back the history keeps.
pub const HISTORY_LIMIT: usize = 50;

/// Back / forward stacks around the current route.
#[derive(Debug, Clone)]
pub struct NavHistory {
    back: Vec<Route>,
    current: Route,
    forward: Vec<Route>,
}

impl NavHistory {
    pub fn new(start: Route) -> Self {
        Self {
            back: Vec::new(),
            current: start,
            forward: Vec::new(),
        }
    }

    pub fn current(&self) -> &Route {
        &self.current
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Show `route`. Returns `false` (and records nothing) when it is already
    /// shown. A new route clears the forward stack, like a browser.
    pub fn navigate(&mut self, route: Route) -> bool {
        if route == self.current {
            return false;
        }
        let previous = std::mem::replace(&mut self.current, route);
        self.back.push(previous);
        if self.back.len() > HISTORY_LIMIT {
            self.back.remove(0);
        }
        self.forward.clear();
        true
    }

    pub fn go_back(&mut self) -> bool {
        let Some(route) = self.back.pop() else {
            return false;
        };
        let previous = std::mem::replace(&mut self.current, route);
        self.forward.push(previous);
        true
    }

    pub fn go_forward(&mut self) -> bool {
        let Some(route) = self.forward.pop() else {
            return false;
        };
        let previous = std::mem::replace(&mut self.current, route);
        self.back.push(previous);
        true
    }

    /// Drop history entries that no longer exist (a removed project, a
    /// platform that disappeared after a target switch). The current route
    /// falls back to `fallback` when it is gone.
    pub fn retain(&mut self, keep: impl Fn(&Route) -> bool, fallback: Route) {
        self.back.retain(&keep);
        self.forward.retain(&keep);
        if !keep(&self.current) {
            self.current = fallback;
        }
        self.back.dedup();
        if self.back.last() == Some(&self.current) {
            self.back.pop();
        }
    }
}

#[cfg(test)]
mod tests;
