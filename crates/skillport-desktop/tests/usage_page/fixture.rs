//! Synthetic usage data behind the mounted page, and what a user does with it.
//!
//! [`Data`] is one platform's view of one target. Its fields are the core types,
//! so a test sets the skills, names, sources, installations and times it is
//! about and leaves the rest. [`Usage`] serves it: per target, per platform,
//! held back, or failing.

use super::support::{
    shell::{mount_shell_with, Harness, ShellOptions},
    ui::{accessible_tree, bounds, click, redraw},
};
use gpui::{point, px, size, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent};
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{
    ipc_error::IpcError,
    services::usage::{aggregate::*, *},
};
use skillport_desktop::{
    models::{core_future::CoreFuture, usage::*},
    shell::route::Route,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

/// The columns of either table, in the order of the page.
pub const RANKING_COLUMNS: [&str; 8] = [
    "place",
    "skill",
    "status",
    "projects",
    "sessions",
    "last-used",
    "share",
    "calls",
];
pub const UNUSED_COLUMNS: [&str; 5] = ["skill", "source", "status", "calls", "last-used"];

/// 16 weeks that cross a year, each day with its own count. The last one,
/// 2026-03-19, is today unless a test says otherwise.
pub fn days() -> Vec<DayCount> {
    days_from("2025-11-28")
}

pub fn days_from(start: &str) -> Vec<DayCount> {
    let start = date(start);
    (0..112)
        .map(|i| DayCount {
            count: i,
            date: (start + chrono::Duration::days(i)).to_string(),
        })
        .collect()
}

pub fn date(day: &str) -> chrono::NaiveDate {
    day.parse().unwrap()
}

/// The page reads the clock for its thresholds, so ages are relative to now.
pub fn days_ago(days: i64) -> i64 {
    chrono::Utc::now().timestamp_millis() - days * 86_400_000
}

/// A moment as the page writes it.
pub fn local(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap()
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

/// A name that fits any row and one that fits none.
pub fn short_and_long() -> [String; 2] {
    ["a".into(), "a-name-that-does-not-fit-in-one-row-".repeat(8)]
}

pub fn skill(name: &str, count: i64, last_used_ms: i64) -> SkillUsageSummary {
    SkillUsageSummary {
        skill: name.into(),
        count,
        projects: 1,
        sessions: 1,
        last_used_ms,
        match_status: UsageSkillMatchStatus::Matched,
        resolved_skill_id: Some(name.into()),
        static_token_estimate: None,
        static_byte_count: None,
    }
}

pub fn call(name: &str, timestamp_ms: i64) -> RecentSkillCall {
    RecentSkillCall {
        skill: name.into(),
        timestamp_ms,
        session_id: String::new(),
        project: "/root/app".into(),
        source: "Claude".into(),
        match_status: UsageSkillMatchStatus::Unmatched,
        resolved_skill_id: None,
    }
}

pub fn provider(name: &str, call_count: i64, available: bool) -> ProviderHealth {
    ProviderHealth {
        display_name: name.into(),
        provider_id: name.into(),
        available,
        call_count,
        scanned_at_ms: 0,
    }
}

/// An installed skill nobody called. A test sets `call_count` and `last_used_ms`
/// for a stale one.
pub fn central_unused(name: &str) -> UnusedSkillEntry {
    UnusedSkillEntry {
        name: name.into(),
        skill_id: Some(name.into()),
        match_status: UsageSkillMatchStatus::Matched,
        origin: UnusedSkillOrigin::Central,
        agents: vec![],
        installs: vec![],
        installed_path: None,
        call_count: 0,
        last_used_ms: None,
        static_token_estimate: None,
        static_byte_count: None,
        status: UnusedSkillStatus::NeverUsed,
    }
}

/// The same outside the central library, one row per platform in `agents`.
pub fn platform_unused(name: &str, agents: &[&str]) -> UnusedSkillEntry {
    UnusedSkillEntry {
        skill_id: None,
        origin: UnusedSkillOrigin::Platform,
        installs: agents
            .iter()
            .map(|agent| UnusedPlatformInstall {
                agent_id: (*agent).into(),
                skill_id: name.into(),
                row_id: Some(format!("{agent}-{name}")),
                source_kind: Some("user".into()),
                link_type: "copy".into(),
                is_read_only: false,
                installed_path: String::new(),
                has_pending_recovery: false,
            })
            .collect(),
        ..central_unused(name)
    }
}

#[derive(Clone)]
pub struct Data {
    pub skills: Vec<SkillUsageSummary>,
    pub kpis: UsageKpis,
    pub recent: Vec<RecentSkillCall>,
    pub providers: Vec<ProviderHealth>,
    pub central: Vec<UnusedSkillEntry>,
    pub platforms: Vec<UnusedSkillEntry>,
    /// The 16 weeks of the page and of every skill's detail.
    pub heatmap: Vec<DayCount>,
    /// The projects of every skill's detail.
    pub projects: Vec<SkillProjectCount>,
    /// More than five minutes ago makes the page rescan when it is opened.
    pub scanned_at: Option<i64>,
}

impl Data {
    /// `count` ranked skills, the most called first and the only one without a
    /// central skill, on a target where Claude has calls and Codex none.
    pub fn skills(count: usize) -> Self {
        let mut skills: Vec<_> = (0..count)
            .map(|i| SkillUsageSummary {
                resolved_skill_id: Some(i.to_string()),
                ..skill(&format!("item-{i:04}"), (count - i) as i64, i as i64)
            })
            .collect();
        if let Some(first) = skills.first_mut() {
            first.match_status = UsageSkillMatchStatus::Unmatched;
            first.resolved_skill_id = None;
        }
        let mut unused = central_unused("old");
        unused.agents = ["native", "copy"]
            .map(|link| UnusedAgentInstall {
                agent_id: link.into(),
                link_type: link.into(),
                installed_path: String::new(),
                has_pending_recovery: false,
            })
            .into();
        Self {
            skills,
            kpis: UsageKpis {
                total_calls: count as i64,
                ..Default::default()
            },
            recent: vec![call("recent", 5); 2],
            providers: vec![provider("Claude", 3, true), provider("Codex", 0, true)],
            central: vec![unused],
            platforms: vec![],
            heatmap: days(),
            projects: vec![],
            scanned_at: Some(chrono::Utc::now().timestamp_millis()),
        }
    }

    /// A target on which nothing was ever called.
    pub fn empty() -> Self {
        Self {
            recent: vec![],
            providers: vec![provider("Claude", 0, true), provider("Codex", 0, false)],
            central: vec![],
            ..Self::skills(0)
        }
    }

    /// `count` central skills that were never called.
    pub fn with_unused(mut self, count: usize) -> Self {
        self.central = (0..count)
            .map(|i| central_unused(&format!("unused-{i:04}")))
            .collect();
        self
    }

    fn page(self) -> UsagePageSnapshot {
        UsagePageSnapshot {
            overview: UsageOverview {
                kpis: self.kpis,
                top_skills: self.skills,
                heatmap: self.heatmap,
                last_scan_ms: self.scanned_at,
            },
            recent: self.recent,
            providers: self.providers,
        }
    }
}

/// How a scan of a remote target ends.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Remote {
    /// Unreachable, with the calls of an earlier scan.
    Cached,
    /// Unreachable, and never scanned before.
    Unknown,
}

/// The reads a test holds back or makes fail; `None` for no read.
pub type Which = Option<fn(&Request) -> bool>;

#[derive(Default)]
struct State {
    /// By target and platform. A target that a test did not name is not read.
    data: HashMap<(String, Option<String>), Data>,
    remotes: HashMap<String, Remote>,
    requests: Vec<Request>,
    today: Option<chrono::NaiveDate>,
    held: Which,
    failing: Which,
}

#[derive(Clone, Default)]
pub struct Usage(Arc<Mutex<State>>);

impl Usage {
    /// `data` for all platforms of the local target.
    pub fn new(data: Data) -> Self {
        Self::default().target("local", data)
    }

    pub fn target(self, target: &str, data: Data) -> Self {
        self.set(target, None, data);
        self
    }

    /// What the local target shows once `platform` is selected.
    pub fn platform(self, platform: &str, data: Data) -> Self {
        self.set("local", Some(platform), data);
        self
    }

    pub fn today_is(self, day: &str) -> Self {
        self.0.lock().unwrap().today = Some(date(day));
        self
    }

    /// `None` once the target can be reached.
    pub fn remote(&self, target: &str, remote: Option<Remote>) {
        let remotes = &mut self.0.lock().unwrap().remotes;
        match remote {
            Some(remote) => remotes.insert(target.into(), remote),
            None => remotes.remove(target),
        };
    }

    /// Replaces the data the next read returns.
    pub fn set(&self, target: &str, platform: Option<&str>, data: Data) {
        let key = (target.into(), platform.map(Into::into));
        self.0.lock().unwrap().data.insert(key, data);
    }

    /// These reads wait until the test lets go of them.
    pub fn hold(&self, which: Which) {
        self.0.lock().unwrap().held = which;
    }

    pub fn fail(&self, which: Which) {
        self.0.lock().unwrap().failing = which;
    }

    pub fn requests(&self) -> Vec<Request> {
        self.0.lock().unwrap().requests.clone()
    }

    fn reply(&self, target: &str, request: Request) -> Reply {
        let state = self.0.lock().unwrap();
        let data = |platform: &Option<String>| {
            let named = state.data.get(&(target.into(), platform.clone()));
            named
                .or_else(|| state.data.get(&(target.into(), None)))
                .unwrap_or_else(|| panic!("the test has no data for {target}"))
                .clone()
        };
        match request {
            Request::Refresh(_, platform) => {
                let page = data(&platform).page();
                let remote = state.remotes.get(target).copied();
                Reply::Refresh(Box::new(UsageRefreshResult {
                    summary: RefreshSummary {
                        cached: false,
                        calls_written: 0,
                        providers_available: 1,
                        scanned_at_ms: 1,
                    },
                    overview: page.overview,
                    recent: page.recent,
                    providers: page.providers,
                    scope: UsageScopeInfo {
                        target_id: target.into(),
                        is_remote: target != "local",
                        label: "Lab".into(),
                        remote_reachable: remote.is_none(),
                    },
                    used_cached_data: remote == Some(Remote::Cached),
                    scanning: false,
                    refresh_error: remote.map(|_| "unreachable".into()),
                }))
            }
            Request::Page(platform) => Reply::Page(data(&platform).page()),
            Request::Detail(name, platform) => {
                let data = data(&platform);
                let ranked = data.skills.into_iter().find(|s| s.skill == name);
                // A recent call can be of a skill the ranking does not have.
                let ranked = ranked.unwrap_or_else(|| SkillUsageSummary {
                    match_status: UsageSkillMatchStatus::Unmatched,
                    resolved_skill_id: None,
                    ..skill(&name, 1, 2)
                });
                Reply::Detail(SkillUsageDetail {
                    skill: name,
                    count: ranked.count,
                    sessions: ranked.sessions,
                    first_used_ms: 1,
                    last_used_ms: ranked.last_used_ms,
                    by_project: data.projects,
                    weekly: data.heatmap,
                    match_status: ranked.match_status,
                    resolved_skill_id: ranked.resolved_skill_id,
                    static_token_estimate: ranked.static_token_estimate,
                    static_byte_count: ranked.static_byte_count,
                })
            }
            Request::Unused(platform) => {
                let data = data(&platform);
                Reply::Unused(UnusedSkillsReport {
                    central: data.central,
                    platforms: data.platforms,
                })
            }
            Request::Unlink(_) => Reply::Removed,
        }
    }
}

impl Source for Usage {
    fn call(&self, target: String, request: Request) -> CoreFuture<Reply> {
        self.0.lock().unwrap().requests.push(request.clone());
        let usage = self.clone();
        Box::pin(async move {
            let applies = |which: Which| which.is_some_and(|which| which(&request));
            while applies(usage.0.lock().unwrap().held) {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            if applies(usage.0.lock().unwrap().failing) {
                return Err(IpcError::new("internal.unexpected", "unreadable", true));
            }
            Ok(usage.reply(&target, request))
        })
    }

    fn today(&self) -> chrono::NaiveDate {
        let today = self.0.lock().unwrap().today;
        today.unwrap_or_else(|| date("2026-03-19"))
    }
}

/// The shell on the usage page, 1200 x 800 as the application starts. That is
/// too narrow for a column beside the list.
pub fn open<'a>(cx: &'a mut TestAppContext, usage: &Usage) -> (Harness, &'a mut VisualTestContext) {
    mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Usage,
            usage: Some(Arc::new(usage.clone())),
            ..Default::default()
        },
    )
}

/// The same in a window with the column, 1280 x 800.
pub fn open_wide<'a>(
    cx: &'a mut TestAppContext,
    usage: &Usage,
) -> (Harness, &'a mut VisualTestContext) {
    let (harness, cx) = open(cx, usage);
    resize(cx, 1280., 800.);
    (harness, cx)
}

pub fn resize(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.simulate_resize(size(px(width), px(height)));
    for _ in 0..3 {
        redraw(cx);
    }
}

pub fn has(cx: &mut VisualTestContext, id: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(id).is_some()
}

/// A tag that a test puts together: [`has`], [`tap`] and `bounds` take
/// literals.
pub fn tag(id: String) -> &'static str {
    Box::leak(id.into_boxed_str())
}

#[track_caller]
pub fn until(
    cx: &mut VisualTestContext,
    what: &str,
    done: impl Fn(&mut VisualTestContext) -> bool,
) {
    for _ in 0..400 {
        redraw(cx);
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("{what} did not happen")
}

#[track_caller]
pub fn wait(cx: &mut VisualTestContext, id: &'static str) {
    until(cx, id, |cx| cx.debug_bounds(id).is_some());
}

#[track_caller]
pub fn tap(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let p = cx.debug_bounds(id).unwrap().center();
    click(cx, p.x, p.y);
}

/// Two edges in the same place, give or take what is lost to whole pixels.
pub fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() <= px(1.)
}

/// Turns the wheel by `dy` over the middle of `id`.
pub fn wheel(cx: &mut VisualTestContext, id: &'static str, dy: Pixels) {
    let position = bounds(cx, id).center();
    wheel_at(cx, position, dy);
}

/// The same over the left margin of the page, where no list takes it.
pub fn wheel_page(cx: &mut VisualTestContext, dy: Pixels) {
    let page = bounds(cx, "usage-scroll");
    wheel_at(cx, point(page.left() + px(8.), page.center().y), dy);
}

fn wheel_at(cx: &mut VisualTestContext, position: Point<Pixels>, dy: Pixels) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), dy)),
        modifiers: Modifiers::default(),
        ..Default::default()
    });
    redraw(cx);
}

/// Points at `position` until its tip comes up, which must say `text`.
#[track_caller]
pub fn hover(cx: &mut VisualTestContext, position: Point<Pixels>, text: &str) {
    cx.simulate_mouse_move(position, None, Modifiers::default());
    redraw(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    redraw(cx);
    let tip = tag(format!("flat-tooltip:{text}"));
    assert!(has(cx, tip), "no tip {text:?} at {position:?}");
    cx.simulate_mouse_move(point(px(2.), px(2.)), None, Modifiers::default());
    redraw(cx);
}

/// `[role, name, description]` of everything a screen reader finds.
pub fn nodes(cx: &mut VisualTestContext) -> Vec<[String; 3]> {
    cx.simulate_accessibility_activation();
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    accessible_tree(&tree)["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| {
            ["role", "label", "description"]
                .map(|key| node["aria"][key].as_str().unwrap_or_default().to_owned())
        })
        .collect()
}

#[track_caller]
pub fn says(cx: &mut VisualTestContext, text: &str) {
    let nodes = nodes(cx);
    assert!(
        nodes.iter().any(|[_, name, _]| name == text),
        "{text:?} is not on the page: {nodes:#?}"
    );
}

/// The names of the list tabs, counts included.
pub fn tabs(cx: &mut VisualTestContext) -> Vec<String> {
    let mut tabs = nodes(cx)
        .into_iter()
        .filter(|[role, ..]| role == "Tab")
        .map(|[_, name, _]| name)
        .filter(|name| name.starts_with("Call ranking") || name.starts_with("Unused"))
        .collect::<Vec<_>>();
    tabs.sort();
    tabs
}
