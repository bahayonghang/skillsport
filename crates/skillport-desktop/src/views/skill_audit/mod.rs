//! Pure Skill Audit view projections, filtering, sorting, KPI aggregation,
//! and badge classification. Zero GPUI state, zero I/O.

pub mod export;
pub mod format;
pub mod layout;
pub mod prompt;

#[cfg(test)]
mod tests;

use std::cmp::Ordering;

use skillport_core::services::skill_audit::{
    AuditIssueKind, AuditLinkType, AuditSkillItem, SkillAuditReport, SkillVisibility,
};

pub use crate::views::usage::{by_name, Direction, Order, SortKey};

/// All 6 deterministic diagnostic issue kinds in display order.
pub const ALL_ISSUE_KINDS: [AuditIssueKind; 6] = [
    AuditIssueKind::Stale,
    AuditIssueKind::HeavyCatalog,
    AuditIssueKind::HeavyBody,
    AuditIssueKind::HeavyDisk,
    AuditIssueKind::DuplicateOrShadow,
    AuditIssueKind::BrokenOrLeftover,
];

/// Client-side read-only view filters applied over the current `SkillAuditReport`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuditFilter {
    /// `None` = All Agents, `Some(agent_id)` = single agent scope.
    pub agent_id: Option<String>,
    /// `None` = All skills, `Some(kind)` = only skills carrying `kind`.
    pub issue: Option<AuditIssueKind>,
    /// Case-insensitive substring matched against name, slug, agent, or path.
    pub query: String,
}

impl AuditFilter {
    pub fn is_active(&self) -> bool {
        self.agent_id.is_some() || self.issue.is_some() || !self.query.trim().is_empty()
    }
}

/// Sortable columns of the Skill Audit workbench table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditSort {
    /// Effective always-on catalog static token estimate (default descending).
    Catalog,
    /// Triggered body static token estimate.
    Body,
    /// Directory physical disk bytes.
    Disk,
    /// Elapsed unused days (highest idle days first).
    Unused,
    /// Skill display name (A to Z).
    Name,
}

impl SortKey for AuditSort {
    fn first(self) -> Direction {
        match self {
            Self::Catalog | Self::Body | Self::Disk | Self::Unused => Direction::Descending,
            Self::Name => Direction::Ascending,
        }
    }
}

/// Filter and sort `skills`, returning indices into `skills`.
pub fn project_skills(
    skills: &[AuditSkillItem],
    filter: &AuditFilter,
    order: Order<AuditSort>,
) -> Vec<usize> {
    let needle = filter.query.trim().to_ascii_lowercase();
    let mut rows: Vec<usize> = skills
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            if let Some(agent_id) = filter.agent_id.as_deref() {
                if item.agent_id != agent_id {
                    return false;
                }
            }
            if let Some(issue) = filter.issue {
                if !item.issues.contains(&issue) {
                    return false;
                }
            }
            if !needle.is_empty() {
                let matches_query = item.name.to_ascii_lowercase().contains(&needle)
                    || item.slug.to_ascii_lowercase().contains(&needle)
                    || item.agent_label.to_ascii_lowercase().contains(&needle)
                    || item.agent_id.to_ascii_lowercase().contains(&needle)
                    || item.path.to_ascii_lowercase().contains(&needle);
                if !matches_query {
                    return false;
                }
            }
            true
        })
        .map(|(idx, _)| idx)
        .collect();

    rows.sort_unstable_by(|&ai, &bi| {
        let (a, b) = (&skills[ai], &skills[bi]);
        let primary = match order.key {
            AuditSort::Catalog => a.effective_catalog_tokens.cmp(&b.effective_catalog_tokens),
            AuditSort::Body => a
                .body_tokens
                .unwrap_or(-1)
                .cmp(&b.body_tokens.unwrap_or(-1)),
            AuditSort::Disk => a.disk_bytes.cmp(&b.disk_bytes),
            AuditSort::Unused => unused_sort_key(a).cmp(&unused_sort_key(b)),
            AuditSort::Name => by_name(&a.name, &b.name),
        };
        order
            .apply(primary)
            .then_with(|| b.effective_catalog_tokens.cmp(&a.effective_catalog_tokens))
            .then_with(|| b.disk_bytes.cmp(&a.disk_bytes))
            .then_with(|| by_name(&a.name, &b.name))
            .then_with(|| a.display_key.cmp(&b.display_key))
    });
    rows
}

/// Sort key for unused days: available skills with highest idle days rank first
/// on descending sort (never-used available skills sort above finite days, while
/// unavailable/ambiguous skills sort at the bottom).
fn unused_sort_key(item: &AuditSkillItem) -> (u8, i64) {
    match format::classify_unused(item) {
        format::UnusedDisplay::NeverUsed => (2, i64::MAX),
        format::UnusedDisplay::Days(days) => (1, days),
        format::UnusedDisplay::Ambiguous | format::UnusedDisplay::Unavailable => (0, -1),
    }
}

/// Count skills matching `kind` within the active agent scope (`None` = all agents).
pub fn issue_count_for(
    report: &SkillAuditReport,
    agent_id: Option<&str>,
    kind: AuditIssueKind,
) -> usize {
    report
        .skills
        .iter()
        .filter(|s| agent_id.is_none_or(|id| s.agent_id == id) && s.issues.contains(&kind))
        .count()
}

/// Count total skills within the active agent scope (`None` = all agents).
pub fn scoped_skill_count(report: &SkillAuditReport, agent_id: Option<&str>) -> usize {
    match agent_id {
        None => report.skills.len(),
        Some(id) => report.skills.iter().filter(|s| s.agent_id == id).count(),
    }
}

/// Projected 4-segment KPI strip summary (strictly factual, zero subjective score).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KpiProjection {
    pub physical_disk_bytes: u64,
    pub unique_physical_skills: usize,
    pub scoped_to_agent: bool,
    pub peak_catalog_tokens: i64,
    pub peak_agent_label: Option<String>,
    pub automatic_count: usize,
    pub name_only_count: usize,
    pub manual_or_conditional_count: usize,
    pub disabled_count: usize,
    pub skills_with_issues: usize,
    pub optimizable_mounts: usize,
    pub truncation_risk_agents: usize,
    pub unique_mounts: usize,
    pub warnings_count: usize,
}

/// Build the 4-segment KPI projection from a `SkillAuditReport` (all agents).
pub fn project_kpi(report: &SkillAuditReport) -> KpiProjection {
    project_kpi_for_scope(report, None)
}

/// Build the 4-segment KPI projection, specializing Segment 2 (catalog estimate +
/// 4-group visibility counts) to `active_agent` when a single agent scope is active.
pub fn project_kpi_for_scope(
    report: &SkillAuditReport,
    active_agent: Option<&str>,
) -> KpiProjection {
    let scoped_agent = active_agent.and_then(|id| report.agents.iter().find(|a| a.agent_id == id));
    let (
        scoped_to_agent,
        peak_catalog_tokens,
        peak_agent_label,
        automatic_count,
        name_only_count,
        manual_or_conditional_count,
        disabled_count,
    ) = if let Some(agent) = scoped_agent {
        (
            true,
            agent.catalog_tokens_estimate,
            Some(agent.display_name.clone()),
            agent.automatic_count,
            agent.name_only_count,
            agent.manual_or_conditional_count,
            agent.disabled_count,
        )
    } else {
        let peak_label = report.summary.max_agent_id.as_deref().map(|id| {
            report
                .agents
                .iter()
                .find(|a| a.agent_id == id)
                .map(|a| a.display_name.clone())
                .unwrap_or_else(|| id.to_string())
        });
        (
            false,
            report.summary.max_agent_catalog_tokens_estimate,
            peak_label,
            report.summary.automatic_count,
            report.summary.name_only_count,
            report.summary.manual_or_conditional_count,
            report.summary.disabled_count,
        )
    };
    let truncation_risk_agents = report
        .agents
        .iter()
        .filter(|a| a.host_truncation_risk)
        .count();
    KpiProjection {
        physical_disk_bytes: report.summary.total_physical_disk_bytes,
        unique_physical_skills: report.summary.unique_physical_skills,
        scoped_to_agent,
        peak_catalog_tokens,
        peak_agent_label,
        automatic_count,
        name_only_count,
        manual_or_conditional_count,
        disabled_count,
        skills_with_issues: report.summary.skills_with_issues,
        optimizable_mounts: report.summary.optimizable_mounts,
        truncation_risk_agents,
        unique_mounts: report.summary.unique_mounts,
        warnings_count: report.warnings.len(),
    }
}

/// Compact badge kind for a row's link/mount/sharing/shadowing state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountBadge {
    Broken,
    Unreadable,
    Alias,
    Shadowed,
    Shared(usize),
    Project,
    Symlink,
    Copy,
}

/// Primary badge for the Link / Mount column (highest-signal diagnostic first).
pub fn primary_mount_badge(item: &AuditSkillItem) -> MountBadge {
    match item.link_type {
        AuditLinkType::BrokenLink => MountBadge::Broken,
        AuditLinkType::UnreadableEntry => MountBadge::Unreadable,
        AuditLinkType::Alias => MountBadge::Alias,
        AuditLinkType::Symlink | AuditLinkType::Copy => {
            if item.shadowed_by.is_some() {
                MountBadge::Shadowed
            } else if item.affected_agents.len() > 1 {
                MountBadge::Shared(item.affected_agents.len())
            } else if item.is_project {
                MountBadge::Project
            } else if item.link_type == AuditLinkType::Symlink {
                MountBadge::Symlink
            } else {
                MountBadge::Copy
            }
        }
    }
}

/// Secondary row badges surfaced alongside the skill name when noteworthy.
pub fn inline_row_badges(item: &AuditSkillItem) -> (Option<SkillVisibility>, Vec<MountBadge>) {
    let vis_badge = match item.visibility {
        SkillVisibility::Automatic => None,
        other => Some(other),
    };
    let mut mount_badges = Vec::new();
    match item.link_type {
        AuditLinkType::BrokenLink => mount_badges.push(MountBadge::Broken),
        AuditLinkType::UnreadableEntry => mount_badges.push(MountBadge::Unreadable),
        AuditLinkType::Alias => mount_badges.push(MountBadge::Alias),
        AuditLinkType::Symlink | AuditLinkType::Copy => {}
    }
    if item.shadowed_by.is_some() {
        mount_badges.push(MountBadge::Shadowed);
    }
    if item.affected_agents.len() > 1 {
        mount_badges.push(MountBadge::Shared(item.affected_agents.len()));
    }
    if item.is_project {
        mount_badges.push(MountBadge::Project);
    }
    (vis_badge, mount_badges)
}

/// Compare issue counts deterministically for UI ordering.
pub fn compare_issue_priority(a: AuditIssueKind, b: AuditIssueKind) -> Ordering {
    let rank = |k: AuditIssueKind| match k {
        AuditIssueKind::BrokenOrLeftover => 0,
        AuditIssueKind::HeavyCatalog => 1,
        AuditIssueKind::DuplicateOrShadow => 2,
        AuditIssueKind::HeavyDisk => 3,
        AuditIssueKind::HeavyBody => 4,
        AuditIssueKind::Stale => 5,
    };
    rank(a).cmp(&rank(b))
}
