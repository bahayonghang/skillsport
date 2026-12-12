//! Sidebar project order (port of 1.x `lib/sidebarProjectOrder.ts`): pinned
//! projects first, then the chosen sort.

use std::cmp::Ordering;

use skillport_core::services::projects::ProjectDto;

use super::platform_targets::compare_names;

/// `sidebar_project_sort_v2` (1.x `SidebarProjectSort`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectSort {
    #[default]
    Name,
    SkillCount,
    /// Most recently scanned first; never-scanned after, newest added first.
    Recent,
}

impl ProjectSort {
    pub const ALL: [Self; 3] = [Self::Name, Self::SkillCount, Self::Recent];

    pub fn from_setting(value: &str) -> Option<Self> {
        match value {
            "name" => Some(Self::Name),
            "skillCount" => Some(Self::SkillCount),
            "recent" => Some(Self::Recent),
            _ => None,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::SkillCount => "skillCount",
            Self::Recent => "recent",
        }
    }
}

fn scanned_at(project: &ProjectDto) -> Option<&str> {
    project
        .last_scanned_at
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// 1.x `compareSidebarProjects`.
pub fn compare_projects(left: &ProjectDto, right: &ProjectDto, sort: ProjectSort) -> Ordering {
    if left.pinned != right.pinned {
        return if left.pinned {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    let by_name = || compare_names(&left.name, &right.name);
    match sort {
        ProjectSort::Name => by_name(),
        ProjectSort::SkillCount => right.skill_count.cmp(&left.skill_count).then_with(by_name),
        ProjectSort::Recent => match (scanned_at(left), scanned_at(right)) {
            (Some(l), Some(r)) if l != r => r.cmp(l),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            _ if left.added_at != right.added_at => right.added_at.cmp(&left.added_at),
            _ => by_name(),
        },
    }
}

/// The projects in sidebar order.
pub fn sort_projects(projects: &[ProjectDto], sort: ProjectSort) -> Vec<ProjectDto> {
    let mut sorted = projects.to_vec();
    sorted.sort_by(|left, right| compare_projects(left, right, sort));
    sorted
}

#[cfg(test)]
mod tests;
