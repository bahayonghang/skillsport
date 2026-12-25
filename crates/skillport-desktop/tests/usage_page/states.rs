//! What the page says when it has no rows to show, and what happens to it when
//! the data, the platform or the target changes underneath.

use super::*;
use gpui::{px, VisualTestContext};
use support::{shell::Harness, ui::bounds};

#[gpui::test]
fn a_target_without_calls_says_so_and_keeps_both_platform_controls(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::empty()));
    wait(cx, "usage-size-0");
    says(cx, "No skill calls detected");
    assert!(has(cx, "usage-source-0") && !has(cx, "usage-source-1"));
    tap(cx, "usage-health");
    assert!(has(cx, "menu-item-provider-0") && has(cx, "menu-item-provider-1"));
    press(cx, "escape");
    tap(cx, "usage-tabs-1");
    until(cx, "the unused count", |cx| tabs(cx)[1] == "Unused 0");
    says(cx, "No unused skills at this threshold.");
}

#[gpui::test]
fn filters_that_leave_nothing_say_how_to_get_the_rows_back(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(1)));
    wait(cx, "usage-rank-0");
    tap(cx, "usage-matches-1");
    says(cx, "No skills match this filter");
    says(cx, "0 / 1 skills");
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-0");
    tap(cx, "unused-state-2");
    says(cx, "No skills match this filter");
    says(cx, "0 / 1 unused");
    assert_eq!(tabs(cx), ["Call ranking 1", "Unused 1"]);
    tap(cx, "unused-state-0");
    wait(cx, "usage-unused-0");
    tap(cx, "usage-tabs-0");
    tap(cx, "usage-matches-0");
    wait(cx, "usage-rank-0");
}

#[gpui::test]
fn a_failed_first_read_can_be_repeated(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(3));
    usage.fail(Some(|_| true));
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-retry");
    says(cx, "Could not load skill usage");
    assert!(bounds(cx, "usage-notice").bottom() <= bounds(cx, "usage-figures").top());
    assert_eq!(tabs(cx), ["Call ranking", "Unused"]);
    usage.fail(None);
    tap(cx, "usage-retry");
    wait(cx, "usage-rank-0");
    assert!(!has(cx, "usage-notice"));
    assert!(!has(cx, "usage-retry"));
}

#[gpui::test]
fn failed_reads_of_the_unused_skills_can_be_repeated(cx: &mut TestAppContext) {
    fn unused(request: &Request) -> bool {
        matches!(request, Request::Unused(_))
    }
    let usage = Usage::new(Data::skills(3));
    usage.fail(Some(unused));
    let (_, cx) = open(cx, &usage);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-retry");
    says(cx, "Could not load skill usage");
    assert_eq!(tabs(cx), ["Call ranking 3", "Unused"]);
    usage.fail(None);
    tap(cx, "usage-unused-retry");
    wait(cx, "usage-unused-0");
    assert!(!has(cx, "usage-unused-retry"));

    // The report that is read back after an unlink: the rows stay.
    tap(cx, "usage-unlink-0");
    tap(cx, "usage-all");
    usage.fail(Some(unused));
    tap(cx, "usage-confirm-1");
    wait(cx, "usage-unused-retry");
    assert!(has(cx, "usage-unused-0"));
    usage.set("local", None, Data::empty());
    usage.fail(None);
    tap(cx, "usage-unused-retry");
    until(cx, "the new report", |cx| tabs(cx)[1] == "Unused 0");
}

fn switch(h: &Harness, cx: &mut VisualTestContext, target: &str) {
    h.target.update(cx, |model, cx| model.switch(target, cx));
}

#[gpui::test]
fn an_unreachable_target_says_whether_it_shows_an_earlier_scan(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(5)).target("wsl-ubuntu", Data::skills(4));
    usage.remote("wsl-ubuntu", Some(Remote::Cached));
    let (h, cx) = open(cx, &usage);
    wait(cx, "usage-size-5");
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-0");
    switch(&h, cx, "wsl-ubuntu");
    until(cx, "the other target", |cx| tabs(cx)[0] == "Call ranking 4");
    says(
        cx,
        "Cannot reach remote host Lab; keeping the last successful scan.",
    );
    assert!(bounds(cx, "usage-notice").bottom() <= bounds(cx, "usage-figures").top());
    // The open tab is the reader's, not the target's.
    wait(cx, "usage-unused-0");
    tap(cx, "usage-tabs-0");
    wait(cx, "usage-size-4");

    switch(&h, cx, "local");
    until(cx, "the first target", |cx| tabs(cx)[0] == "Call ranking 5");
    assert!(!has(cx, "usage-notice"));
    usage.remote("wsl-ubuntu", Some(Remote::Unknown));
    switch(&h, cx, "wsl-ubuntu");
    wait(cx, "usage-retry");
    says(
        cx,
        "Cannot reach remote host Lab and no cache is available. Check the connection and refresh.",
    );
    assert_eq!(tabs(cx), ["Call ranking", "Unused"]);
    usage.remote("wsl-ubuntu", None);
    tap(cx, "usage-retry");
    wait(cx, "usage-size-4");
}

#[gpui::test]
fn a_platform_that_lost_its_calls_gives_way_to_all_of_them(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(9)).platform("Claude", Data::skills(2));
    let (_, cx) = open(cx, &usage);
    tap(cx, "usage-source-1");
    wait(cx, "usage-size-2");
    let mut gone = Data::skills(7);
    gone.providers = vec![provider("Claude", 0, true), provider("Codex", 7, true)];
    usage.set("local", None, gone.clone());
    usage.set("local", Some("Claude"), gone);
    tap(cx, "usage-refresh");
    until(cx, "all platforms", |cx| tabs(cx)[0] == "Call ranking 7");
    assert!(has(cx, "usage-source-0") && has(cx, "usage-source-2"));
    assert!(!has(cx, "usage-source-1"));
    assert_eq!(usage.requests().last(), Some(&Request::Unused(None)));
}

#[gpui::test]
fn a_detail_opens_in_sight_and_closes_to_where_it_came_from(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, &Usage::new(Data::skills(1000)));
    wait(cx, "usage-rank-0");
    // Without a column beside the list it comes up in the list's place.
    resize(cx, 1000., 480.);
    wheel_page(cx, px(-200.));
    let row = bounds(cx, "usage-rank-3");
    tap(cx, "usage-rank-3");
    wait(cx, "usage-detail-ready");
    let close = bounds(cx, "usage-close");
    assert!(
        close.top() > px(96.) && close.bottom() < px(480.),
        "{close:?}"
    );
    tap(cx, "usage-close");
    assert_eq!(bounds(cx, "usage-rank-3"), row);

    // Its row is on the other tab: the list that is there gets the focus.
    resize(cx, 1280., 800.);
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-0");
    assert!(has(cx, "usage-detail-ready"));
    tap(cx, "usage-close");
    press(cx, "tab enter");
    let route = cx.read(|cx| h.view.read(cx).route().clone());
    assert!(matches!(route, Route::Skill(key) if key.skill_id == "old"));
}
