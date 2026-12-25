//! Mounted shell, with all usage reads and mutations backed by synthetic data.
#[path = "usage_page/aside.rs"]
mod aside;
#[path = "usage_page/columns.rs"]
mod columns;
#[path = "usage_page/fixture.rs"]
mod fixture;
#[path = "usage_page/layout.rs"]
mod layout;
#[path = "usage_page/narrow.rs"]
mod narrow;
#[path = "usage_page/rows.rs"]
mod rows;
#[path = "usage_page/states.rs"]
mod states;
mod support;
#[path = "usage_page/table.rs"]
mod table;
#[path = "usage_page/unused.rs"]
mod unused;
use fixture::*;
use gpui::TestAppContext;
use skillport_desktop::{models::usage::*, shell::route::Route};
use support::ui::{press, redraw};

#[gpui::test]
fn browse_the_entire_ranking_and_return_from_inline_detail(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(10_000)).platform("Claude", Data::skills(3));
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    assert!(cx.debug_bounds("usage-rank-100").is_none());
    assert!(cx.debug_bounds("usage-open-0").is_none());
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    tap(cx, "usage-close");
    press(cx, "end");
    wait(cx, "usage-rank-9999");
    assert!(cx.debug_bounds("usage-rank-0").is_none());
    wait(cx, "usage-open-9999");
    press(cx, "enter");
    wait(cx, "usage-detail-ready");
    assert!(usage
        .requests()
        .contains(&Request::Detail("item-9999".into(), None)));
    tap(cx, "usage-close");
    press(cx, "home");
    wait(cx, "usage-rank-0");
    tap(cx, "usage-source-1");
    wait(cx, "usage-size-3");
    assert!(usage
        .requests()
        .contains(&Request::Page(Some("Claude".into()))));
}

#[gpui::test]
fn heatmap_exposes_daily_values_across_years_and_keeps_compact_detail_independent(
    cx: &mut TestAppContext,
) {
    let (_, cx) = open_wide(cx, &Usage::new(Data::skills(3)));
    wait(cx, "usage-heat-111");
    assert!(cx.debug_bounds("usage-heat-112").is_none());
    tap(cx, "usage-heat-28");
    press(cx, "right");
    wait(cx, "usage-readout-2026-01-02-35");
    press(cx, "up");
    wait(cx, "usage-readout-2026-01-01-34");
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-heat-111");
}

#[gpui::test]
fn unused_unlink_starts_empty_and_only_selects_writable_agents(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(10_000)).platform("Claude", Data::skills(3));
    let (_, cx) = open(cx, &usage);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(1300.)));
    tap(cx, "usage-tabs-1");
    tap(cx, "usage-unlink-0");
    tap(cx, "usage-confirm-0");
    assert_eq!(support::ui::modal_ids(cx), ["usage-unlink"]);
    tap(cx, "usage-all");
    tap(cx, "usage-confirm-1");
    for _ in 0..200 {
        redraw(cx);
        if support::ui::modal_ids(cx).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(support::ui::modal_ids(cx).is_empty());
    let requests = usage.requests();
    let removed = requests
        .iter()
        .filter_map(|q| match q {
            Request::Unlink(id) => Some(id.agent.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(removed, ["copy"]);
}

#[gpui::test]
fn unavailable_sources_stay_disabled_and_repeated_recent_calls_both_open_statistics(
    cx: &mut TestAppContext,
) {
    let usage = Usage::new(Data::skills(10_000)).platform("Claude", Data::skills(3));
    let (_, cx) = open(cx, &usage);
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(1400.)));
    wait(cx, "usage-recent-1");
    // Codex has no calls: no button, and nothing to choose in the menu.
    assert!(!has(cx, "usage-source-2"));
    tap(cx, "usage-health");
    tap(cx, "menu-item-provider-1");
    press(cx, "escape");
    assert!(!has(cx, "menu-item-provider-1"));
    for tag in ["usage-recent-0", "usage-recent-1"] {
        tap(cx, tag);
        wait(cx, "usage-detail-ready");
        tap(cx, "usage-close");
    }
    let requests = usage.requests();
    assert!(!requests.iter().any(|r| matches!(r, Request::Page(_))));
    assert_eq!(
        requests
            .iter()
            .filter(|r| **r == Request::Detail("recent".into(), None))
            .count(),
        2
    );
}

#[gpui::test]
fn tab_steps_between_rows_and_their_separate_open_actions(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(10_000)).platform("Claude", Data::skills(3));
    let (h, cx) = open(cx, &usage);
    tap(cx, "usage-rank-0");
    tap(cx, "usage-close");
    press(cx, "tab");
    press(cx, "enter");
    wait(cx, "usage-detail-ready");
    assert!(usage
        .requests()
        .contains(&Request::Detail("item-0001".into(), None)));
    tap(cx, "usage-close");
    press(cx, "tab");
    press(cx, "shift-tab");
    press(cx, "shift-tab");
    press(cx, "enter");
    wait(cx, "usage-detail-ready");
    assert_eq!(
        usage.requests().last(),
        Some(&Request::Detail("item-0000".into(), None))
    );
    tap(cx, "usage-close");
    press(cx, "down");
    press(cx, "tab");
    press(cx, "enter");
    redraw(cx);
    let route = cx.read(|cx| h.view.read(cx).route().clone());
    assert!(matches!(route,Route::Skill(key) if key.skill_id=="1"));
}
