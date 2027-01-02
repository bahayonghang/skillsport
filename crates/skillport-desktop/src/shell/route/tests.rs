use super::*;

#[test]
fn dashboard_is_home_except_for_central_list_benchmarks() {
    use crate::perf::{CardsLayout, Scenario, ScenarioMode};
    assert_eq!(Route::startup(None), Route::Dashboard);
    let manual = Scenario {
        mode: ScenarioMode::Manual,
        ..Default::default()
    };
    assert_eq!(Route::startup(Some(manual)), Route::Dashboard);
    assert_eq!(Route::startup(Some(Scenario::default())), Route::Central);
    assert_eq!(
        Route::startup(Some(Scenario {
            cards: Some(CardsLayout::Grid),
            ..manual
        })),
        Route::Central
    );
    assert_eq!(
        Route::startup(Some(Scenario {
            dashboard: true,
            ..Scenario::default()
        })),
        Route::Dashboard
    );
    assert_eq!(
        Route::startup(Some(Scenario {
            dashboard: true,
            cards: Some(CardsLayout::Grid),
            ..manual
        })),
        Route::Dashboard
    );
}

#[test]
fn a_selected_perf_page_decides_the_first_route() {
    use crate::perf::{PerfPage, Scenario, ScenarioMode};
    for mode in [ScenarioMode::Script, ScenarioMode::Manual] {
        let start = |page| {
            Route::startup(Some(Scenario {
                mode,
                page: Some(page),
                ..Default::default()
            }))
        };
        assert_eq!(start(PerfPage::Central), Route::Central);
        // Their target is known only once the models are loaded.
        assert_eq!(start(PerfPage::Platform), Route::Dashboard);
        assert_eq!(start(PerfPage::Project), Route::Dashboard);
    }
}

#[test]
fn skill_history_restores_the_selected_observation_for_duplicate_names() {
    use crate::models::detail::SkillKey;
    let mut history = NavHistory::new(Route::Platform("claude".into()));
    let user = Route::Skill(SkillKey::platform("check", "claude", "user:check"));
    assert!(history.navigate(user.clone()));
    assert!(history.navigate(Route::Skill(SkillKey::platform(
        "check",
        "claude",
        "plugin:check"
    ))));
    assert!(history.go_back());
    assert_eq!(history.current(), &user);
    assert!(history.go_back());
    assert_eq!(history.current(), &Route::Platform("claude".into()));
}

#[test]
fn navigate_back_and_forward() {
    let mut history = NavHistory::new(Route::Dashboard);
    assert!(!history.can_go_back());
    assert!(history.navigate(Route::Central));
    assert!(history.navigate(Route::Platform("codex".into())));
    assert!(history.go_back());
    assert_eq!(history.current(), &Route::Central);
    assert!(history.can_go_forward());
    assert!(history.go_forward());
    assert_eq!(history.current(), &Route::Platform("codex".into()));
    assert!(!history.go_forward());
    assert!(history.go_back());
    assert!(history.go_back());
    assert_eq!(history.current(), &Route::Dashboard);
    assert!(!history.go_back());
}

#[test]
fn same_route_is_not_recorded_and_new_route_clears_forward() {
    let mut history = NavHistory::new(Route::Dashboard);
    assert!(!history.navigate(Route::Dashboard));
    assert!(!history.can_go_back());
    history.navigate(Route::Rules);
    history.navigate(Route::Usage);
    history.go_back();
    assert!(history.navigate(Route::Settings));
    assert!(!history.can_go_forward());
    history.go_back();
    assert_eq!(history.current(), &Route::Rules);
}

#[test]
fn history_is_bounded() {
    let mut history = NavHistory::new(Route::Dashboard);
    for index in 0..(HISTORY_LIMIT + 10) {
        history.navigate(Route::Project(format!("p{index}").into()));
    }
    let mut steps = 0;
    while history.go_back() {
        steps += 1;
    }
    assert_eq!(steps, HISTORY_LIMIT);
}

#[test]
fn retain_drops_missing_routes_and_falls_back() {
    let mut history = NavHistory::new(Route::Dashboard);
    history.navigate(Route::Project("gone".into()));
    history.navigate(Route::Central);
    history.navigate(Route::Project("gone".into()));
    history.retain(
        |route| !matches!(route, Route::Project(id) if id == "gone"),
        Route::Dashboard,
    );
    assert_eq!(history.current(), &Route::Dashboard);
    assert!(history.go_back());
    assert_eq!(history.current(), &Route::Central);
    assert!(history.go_back());
    assert_eq!(history.current(), &Route::Dashboard);
    assert!(!history.go_back());
}

#[test]
fn nav_groups_list_ten_unique_entries() {
    let routes: Vec<&Route> = NavGroup::ALL.iter().flat_map(|g| g.routes()).collect();
    assert_eq!(routes.len(), 10);
    assert!(routes.contains(&&Route::SkillAudit));
    let mut slugs: Vec<&str> = routes.iter().map(|r| r.slug()).collect();
    slugs.sort_unstable();
    slugs.dedup();
    assert_eq!(slugs.len(), 10);
}
