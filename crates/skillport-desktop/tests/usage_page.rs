//! Mounted shell, with all usage reads and mutations backed by synthetic data.
mod support;
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::services::usage::{aggregate::*, *};
use skillport_desktop::{
    models::{core_future::CoreFuture, usage::*},
    shell::route::Route,
};
use std::sync::{Arc, Mutex};
use support::{
    shell::{mount_shell_with, ShellOptions},
    ui::{click, press, redraw},
};

#[derive(Default)]
struct Fixture(Mutex<Vec<Request>>);
fn days() -> Vec<DayCount> {
    let start = chrono::NaiveDate::from_ymd_opt(2025, 11, 28).unwrap();
    (0..112)
        .map(|i| DayCount {
            count: i,
            date: (start + chrono::Duration::days(i)).to_string(),
        })
        .collect()
}
fn snapshot(n: usize) -> UsagePageSnapshot {
    let top_skills = (0..n)
        .map(|i| SkillUsageSummary {
            skill: format!("item-{i:04}"),
            count: (n - i) as i64,
            projects: 1,
            sessions: 1,
            last_used_ms: i as i64,
            match_status: if i == 0 {
                UsageSkillMatchStatus::Unmatched
            } else {
                UsageSkillMatchStatus::Matched
            },
            resolved_skill_id: (i != 0).then(|| i.to_string()),
            static_token_estimate: None,
            static_byte_count: None,
        })
        .collect();
    UsagePageSnapshot {
        overview: UsageOverview {
            kpis: UsageKpis {
                total_calls: n as i64,
                ..Default::default()
            },
            top_skills,
            heatmap: days(),
            last_scan_ms: Some(chrono::Utc::now().timestamp_millis()),
        },
        recent: vec![
            RecentSkillCall {
                skill: "recent".into(),
                timestamp_ms: 5,
                session_id: String::new(),
                project: "/root/app".into(),
                source: "Claude".into(),
                match_status: UsageSkillMatchStatus::Unmatched,
                resolved_skill_id: None
            };
            2
        ],
        providers: ["Claude", "Codex"]
            .into_iter()
            .enumerate()
            .map(|(i, p)| ProviderHealth {
                display_name: p.into(),
                provider_id: p.into(),
                available: true,
                call_count: if i == 0 { 3 } else { 0 },
                scanned_at_ms: 0,
            })
            .collect(),
    }
}
impl Source for Fixture {
    fn call(&self, target: String, request: Request) -> CoreFuture<Reply> {
        assert_eq!(target, "local");
        self.0.lock().unwrap().push(request.clone());
        let reply = match request {
            Request::Refresh(..) => {
                let p = snapshot(10_000);
                Reply::Refresh(Box::new(UsageRefreshResult {
                    summary: RefreshSummary {
                        cached: false,
                        calls_written: 0,
                        providers_available: 1,
                        scanned_at_ms: 1,
                    },
                    overview: p.overview,
                    recent: p.recent,
                    providers: p.providers,
                    scope: UsageScopeInfo {
                        target_id: target,
                        is_remote: false,
                        label: "Local".into(),
                        remote_reachable: true,
                    },
                    used_cached_data: false,
                    scanning: false,
                    refresh_error: None,
                }))
            }
            Request::Page(_) => Reply::Page(snapshot(3)),
            Request::Detail(skill, _) => Reply::Detail(SkillUsageDetail {
                skill,
                count: 1,
                sessions: 1,
                first_used_ms: 1,
                last_used_ms: 2,
                by_project: vec![],
                weekly: days(),
                match_status: UsageSkillMatchStatus::Unmatched,
                resolved_skill_id: None,
                static_token_estimate: None,
                static_byte_count: None,
            }),
            Request::Unused(_) => Reply::Unused(UnusedSkillsReport {
                central: vec![UnusedSkillEntry {
                    name: "old".into(),
                    skill_id: Some("abc".into()),
                    match_status: UsageSkillMatchStatus::Matched,
                    origin: UnusedSkillOrigin::Central,
                    agents: ["native", "copy"]
                        .map(|link| UnusedAgentInstall {
                            agent_id: link.into(),
                            link_type: link.into(),
                            installed_path: String::new(),
                            has_pending_recovery: false,
                        })
                        .into(),
                    installs: vec![],
                    installed_path: None,
                    call_count: 0,
                    last_used_ms: None,
                    static_token_estimate: None,
                    static_byte_count: None,
                    status: UnusedSkillStatus::NeverUsed,
                }],
                platforms: vec![],
            }),
            Request::Unlink(_) => Reply::Removed,
        };
        Box::pin(async move { Ok(reply) })
    }
}
#[track_caller]
fn wait(cx: &mut VisualTestContext, id: &'static str) {
    for _ in 0..200 {
        redraw(cx);
        if cx.debug_bounds(id).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {id}")
}
fn tap(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let p = cx.debug_bounds(id).unwrap().center();
    click(cx, p.x, p.y);
}

#[gpui::test]
fn browse_the_entire_ranking_and_return_from_inline_detail(cx: &mut TestAppContext) {
    let data = Arc::new(Fixture::default());
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Usage,
            usage: Some(data.clone()),
            ..Default::default()
        },
    );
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
    assert!(data
        .0
        .lock()
        .unwrap()
        .contains(&Request::Detail("item-9999".into(), None)));
    tap(cx, "usage-close");
    press(cx, "home");
    wait(cx, "usage-rank-0");
    tap(cx, "usage-source-1");
    wait(cx, "usage-size-3");
    assert!(data
        .0
        .lock()
        .unwrap()
        .contains(&Request::Page(Some("Claude".into()))));
}

#[gpui::test]
fn heatmap_exposes_daily_values_across_years_and_keeps_compact_detail_independent(
    cx: &mut TestAppContext,
) {
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Usage,
            usage: Some(Arc::new(Fixture::default())),
            ..Default::default()
        },
    );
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
    let data = Arc::new(Fixture::default());
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Usage,
            usage: Some(data.clone()),
            ..Default::default()
        },
    );
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(1300.)));
    wait(cx, "usage-unused-0");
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
    let requests = data.0.lock().unwrap();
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
    let data = Arc::new(Fixture::default());
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Usage,
            usage: Some(data.clone()),
            ..Default::default()
        },
    );
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(1400.)));
    wait(cx, "usage-recent-1");
    tap(cx, "usage-source-2");
    tap(cx, "usage-health");
    wait(cx, "usage-provider-1");
    for tag in ["usage-recent-0", "usage-recent-1"] {
        tap(cx, tag);
        wait(cx, "usage-detail-ready");
        tap(cx, "usage-close");
    }
    let requests = data.0.lock().unwrap();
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
    let data = Arc::new(Fixture::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Usage,
            usage: Some(data.clone()),
            ..Default::default()
        },
    );
    tap(cx, "usage-rank-0");
    tap(cx, "usage-close");
    press(cx, "tab");
    press(cx, "enter");
    wait(cx, "usage-detail-ready");
    assert!(data
        .0
        .lock()
        .unwrap()
        .contains(&Request::Detail("item-0001".into(), None)));
    tap(cx, "usage-close");
    press(cx, "tab");
    press(cx, "shift-tab");
    press(cx, "shift-tab");
    press(cx, "enter");
    wait(cx, "usage-detail-ready");
    assert_eq!(
        data.0.lock().unwrap().last(),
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
