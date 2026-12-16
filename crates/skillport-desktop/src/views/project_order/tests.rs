use skillport_core::services::projects::ProjectDto;

use super::*;

fn project(name: &str, pinned: bool, count: u32, scanned: Option<&str>, added: &str) -> ProjectDto {
    ProjectDto {
        id: format!("id-{name}"),
        path: format!("C:/work/{name}"),
        name: name.to_string(),
        pinned,
        added_at: added.to_string(),
        last_scanned_at: scanned.map(str::to_string),
        skill_count: count,
    }
}

fn names(projects: &[ProjectDto]) -> Vec<&str> {
    projects.iter().map(|p| p.name.as_str()).collect()
}

fn fixture() -> Vec<ProjectDto> {
    vec![
        project("beta", false, 2, Some("2026-12-01T00:00:00Z"), "2026-01-02"),
        project("Alpha", false, 7, None, "2026-01-05"),
        project("gamma", true, 1, Some("2026-11-01T00:00:00Z"), "2026-01-01"),
        project("delta", false, 7, Some("  "), "2026-01-03"),
        project(
            "epsilon",
            false,
            0,
            Some("2026-12-05T00:00:00Z"),
            "2026-01-04",
        ),
    ]
}

#[test]
fn pinned_first_then_case_insensitive_name() {
    let sorted = sort_projects(&fixture(), ProjectSort::Name);
    assert_eq!(
        names(&sorted),
        ["gamma", "Alpha", "beta", "delta", "epsilon"]
    );
}

#[test]
fn skill_count_descending_ties_by_name() {
    let sorted = sort_projects(&fixture(), ProjectSort::SkillCount);
    assert_eq!(
        names(&sorted),
        ["gamma", "Alpha", "delta", "beta", "epsilon"]
    );
}

#[test]
fn recent_scans_first_then_unscanned_by_added_date() {
    let sorted = sort_projects(&fixture(), ProjectSort::Recent);
    // Blank `last_scanned_at` counts as never scanned (1.x trims it).
    assert_eq!(
        names(&sorted),
        ["gamma", "epsilon", "beta", "Alpha", "delta"]
    );
}

#[test]
fn sort_setting_round_trips() {
    for sort in ProjectSort::ALL {
        assert_eq!(ProjectSort::from_setting(sort.as_setting()), Some(sort));
    }
    assert_eq!(ProjectSort::from_setting("skill_count"), None);
}
