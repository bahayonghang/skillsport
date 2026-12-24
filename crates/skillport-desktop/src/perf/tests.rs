use std::path::PathBuf;
use std::time::Duration;

use super::args::{parse, PerfArgs, PerfArgsError};
use super::recorder::{CardsLayout, PerfPage, PerfRecorder, Scenario, ScenarioMode};
use super::report::{percentile, summary_markdown, ReportMeta, Status};

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn meta() -> ReportMeta {
    ReportMeta {
        app_version: "2.0.0".into(),
        build: "release".into(),
        os: "windows build 26300".into(),
        clock: "process-creation".into(),
        data_dir: Some("D:/fixture/home/.skillsmanage".into()),
        scenario: Scenario::default(),
    }
}

/// One frame: render starts at `begin`, the probe paints at `end`.
fn frame(recorder: &mut PerfRecorder, begin: u64, end: u64) {
    recorder.frame_begin(ms(begin));
    recorder.frame_end(ms(end));
}

#[test]
fn nearest_rank_percentiles() {
    let samples: Vec<f64> = (1..=20).map(f64::from).collect();
    assert_eq!(percentile(&samples, 50.0), 10.0);
    assert_eq!(percentile(&samples, 95.0), 19.0);
    assert_eq!(percentile(&samples, 100.0), 20.0);
    assert_eq!(percentile(&[7.5], 95.0), 7.5);
}

#[test]
fn fixture_launch_cannot_silently_fall_back_to_normal_startup() {
    assert_eq!(
        parse(["--perf-fixture".into()]),
        Err(PerfArgsError::MissingReport)
    );
    assert!(
        parse([
            "--perf-report".into(),
            "report.json".into(),
            "--perf-fixture".into()
        ])
        .is_err(),
        "must supply an explicit data directory"
    );
}

#[test]
fn startup_and_list_interactive_come_from_the_first_frames() {
    let mut recorder = PerfRecorder::default();
    recorder.main_entered(ms(40)); // loader time before `main`
    frame(&mut recorder, 300, 312); // shell, list still loading
    recorder.list_rendered(5_000);
    recorder.list_rendered(5_000); // later renders do not move the mark
    frame(&mut recorder, 700, 712);
    frame(&mut recorder, 900, 905);

    let report = recorder.report(meta());
    assert_eq!(report.main_entry_ms, Some(40.0));
    assert_eq!(report.startup_first_frame_ms, Some(312.0));
    assert_eq!(report.central_list_interactive_ms, Some(400.0));
    assert_eq!(report.central_rows, Some(5_000));
    assert_eq!(report.frames_total, 3);
}

#[test]
fn startup_marks_keep_the_first_time_of_each_name_in_order() {
    let mut recorder = PerfRecorder::default();
    recorder.mark("gpui-ready", ms(120));
    recorder.mark("window-open", ms(180));
    recorder.mark("gpui-ready", ms(400)); // a repeat does not move the mark
    recorder.mark("startup-ready", ms(260));

    let report = recorder.report(meta());
    let marks: Vec<(&str, f64)> = report
        .startup_marks
        .iter()
        .map(|mark| (mark.name, mark.ms))
        .collect();
    // Ordered by time, not by first call.
    assert_eq!(
        marks,
        [
            ("gpui-ready", 120.0),
            ("window-open", 180.0),
            ("startup-ready", 260.0)
        ]
    );
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["startup_marks"][1]["name"], "window-open");
    assert_eq!(json["startup_marks"][1]["ms"], 180.0);
}

#[test]
fn only_frames_after_scroll_input_are_scroll_samples() {
    let mut recorder = PerfRecorder::default();
    frame(&mut recorder, 0, 10); // not a scroll frame
    for (begin, cost) in [(100, 4), (120, 6), (140, 9), (160, 5)] {
        recorder.scroll_input();
        recorder.scroll_input(); // several wheel events, one frame
        frame(&mut recorder, begin, begin + cost);
    }
    frame(&mut recorder, 500, 530); // after scrolling stopped

    let scroll = recorder.report(meta()).scroll.expect("scroll samples");
    assert_eq!(scroll.samples, 4);
    assert_eq!(scroll.p50_ms, 5.0);
    assert_eq!(scroll.p95_ms, 9.0);
    assert_eq!(scroll.max_ms, 9.0);
}

#[test]
fn search_latency_runs_from_the_latest_input_to_the_frame_showing_its_results() {
    let mut recorder = PerfRecorder::default();
    let stale = recorder.search_input(ms(1_000));
    let latest = recorder.search_input(ms(1_040));
    recorder.search_results_applied(stale); // superseded query: ignored
    frame(&mut recorder, 1_050, 1_052);
    recorder.search_results_applied(latest);
    frame(&mut recorder, 1_080, 1_085);

    let search = recorder.report(meta()).search.expect("search samples");
    assert_eq!(search.samples, 1);
    assert_eq!(search.p95_ms, 45.0);
}

#[test]
fn idle_frames_count_only_inside_the_closed_window() {
    let mut recorder = PerfRecorder::default();
    frame(&mut recorder, 0, 5);
    recorder.idle_started(ms(10_000));
    frame(&mut recorder, 20_000, 20_004);
    assert!(
        recorder.report(meta()).idle.is_none(),
        "open window: no idle result yet"
    );
    recorder.idle_ended(ms(70_000));
    frame(&mut recorder, 71_000, 71_004); // after the window

    let idle = recorder.report(meta()).idle.expect("idle window");
    assert_eq!(idle.frames, 1);
    assert_eq!(idle.window_secs, 60.0);
}

#[test]
fn budgets_follow_the_spec_rows_and_statuses() {
    let mut recorder = PerfRecorder::default();
    frame(&mut recorder, 0, 400); // over the 350 ms shell budget
    recorder.list_rendered(5_000);
    frame(&mut recorder, 500, 600); // 200 ms after the first frame
    recorder.scroll_input();
    frame(&mut recorder, 700, 703);
    recorder.idle_started(ms(1_000));
    recorder.idle_ended(ms(61_000));

    let report = recorder.report(meta());
    let rows: Vec<(&str, Status)> = report
        .budgets
        .iter()
        .map(|row| (row.key, row.status))
        .collect();
    assert_eq!(
        rows,
        [
            ("startup_first_frame", Status::OverBudget),
            ("central_list_interactive", Status::Pass),
            ("idle_frames", Status::Pass),
            ("scroll_frame_p95", Status::Pass),
            ("search_p95", Status::NotMeasured),
            ("private_working_set", Status::NotMeasured),
            ("nsis_size", Status::NotMeasured),
        ]
    );
}

#[test]
fn the_json_report_has_a_stable_machine_readable_shape() {
    let mut recorder = PerfRecorder::default();
    recorder.viewport(1.25, 1500.0, 1000.0);
    frame(&mut recorder, 100, 120);
    let value = serde_json::to_value(recorder.report(meta())).unwrap();

    assert_eq!(value["schema"], "skillport.perf-report.v1");
    assert_eq!(value["build"], "release");
    assert_eq!(value["scale_factor"], 1.25);
    assert_eq!(value["startup_first_frame_ms"], 120.0);
    assert_eq!(value["scroll"], serde_json::Value::Null);
    assert_eq!(value["scenario"]["mode"], "script");
    assert_eq!(value["budgets"][0]["key"], "startup_first_frame");
    assert_eq!(value["budgets"][0]["budget"], 350.0);
    assert_eq!(value["budgets"][0]["status"], "pass");
    assert_eq!(value["budgets"][4]["status"], "not_measured");
}

#[test]
fn the_summary_lists_the_spec_rows_in_order() {
    let mut recorder = PerfRecorder::default();
    frame(&mut recorder, 100, 120);
    let summary = summary_markdown(&recorder.report(meta()));

    let rows = [
        "| 冷启动 → 外壳首帧 | ≤ 350 ms | 120.0 ms | 通过 |",
        "| 5k 技能 Central 列表可交互 | ≤ 800 ms | — | 未测 |",
        "| 空闲帧 |",
        "| 滚动 10k 技能列表 |",
        "| 搜索输入 → 结果更新（10k） |",
        "| 5k 技能常驻内存 |",
        "| NSIS 安装包体积 |",
    ];
    let mut last = 0;
    for row in rows {
        let at = summary
            .find(row)
            .unwrap_or_else(|| panic!("missing row {row}\n{summary}"));
        assert!(at > last, "row out of order: {row}");
        last = at;
    }
    assert!(summary.contains("release"));
    assert!(summary.contains("windows build 26300"));
}

fn args(values: &[&str]) -> Result<Option<PerfArgs>, PerfArgsError> {
    parse(values.iter().map(std::ffi::OsString::from))
}

#[test]
fn no_perf_flag_means_no_recorder() {
    assert_eq!(args(&[]), Ok(None));
    assert_eq!(args(&["--data-dir", "x", "skillport://import"]), Ok(None));
}

#[test]
fn the_report_flag_selects_the_scripted_scenario_by_default() {
    let parsed = args(&["--perf-report", "out.json"]).unwrap().unwrap();
    assert_eq!(parsed.report, PathBuf::from("out.json"));
    assert_eq!(parsed.scenario, Scenario::default());
    assert_eq!(parsed.scenario.mode, ScenarioMode::Script);
    assert_eq!(parsed.scenario.scroll, Duration::from_secs(10));
    assert_eq!(parsed.scenario.idle_warmup, Duration::from_secs(5));
    assert_eq!(parsed.scenario.idle_window, Duration::from_secs(60));
}

#[test]
fn scenario_overrides_and_manual_mode() {
    let parsed = args(&[
        "--perf-report=r.json",
        "--perf-scroll-secs",
        "3",
        "--perf-idle-secs=7",
    ])
    .unwrap()
    .unwrap();
    assert_eq!(parsed.report, PathBuf::from("r.json"));
    assert_eq!(parsed.scenario.scroll, Duration::from_secs(3));
    assert_eq!(parsed.scenario.idle_window, Duration::from_secs(7));

    let manual = args(&["--perf-report", "m.json", "--perf-manual"])
        .unwrap()
        .unwrap();
    assert_eq!(manual.scenario.mode, ScenarioMode::Manual);
}

#[test]
fn cards_flag_picks_the_skill_card_layout() {
    let plain = args(&["--perf-report", "r.json"]).unwrap().unwrap();
    assert_eq!(plain.scenario.cards, None);
    let list = args(&["--perf-report", "r.json", "--perf-cards", "list"])
        .unwrap()
        .unwrap();
    assert_eq!(list.scenario.cards, Some(CardsLayout::List));
    let grid = args(&["--perf-report=r.json", "--perf-cards=grid"])
        .unwrap()
        .unwrap();
    assert_eq!(grid.scenario.cards, Some(CardsLayout::Grid));
    assert_eq!(
        args(&["--perf-report", "r.json", "--perf-cards", "table"]),
        Err(PerfArgsError::InvalidCards)
    );
    assert_eq!(
        args(&["--perf-cards", "list"]),
        Err(PerfArgsError::MissingReport)
    );
    // Without the recorder the bench is off.
    assert_eq!(super::cards(), None);
}

#[test]
fn search_flag_scripts_the_palette_search_run() {
    let plain = args(&["--perf-report", "r.json"]).unwrap().unwrap();
    assert!(!plain.scenario.search);
    let search = args(&["--perf-report", "r.json", "--perf-search"])
        .unwrap()
        .unwrap();
    assert!(search.scenario.search);
    assert_eq!(search.scenario.mode, ScenarioMode::Script);
    let value = serde_json::to_value(search.scenario).unwrap();
    assert_eq!(value["search"], true);
    assert!(serde_json::to_value(plain.scenario).unwrap()["search"].is_null());
    assert_eq!(args(&["--perf-search"]), Err(PerfArgsError::MissingReport));
    // Without the recorder the scripted search never starts.
    assert!(!super::search_script());
}

#[test]
fn dashboard_flag_scripts_the_dashboard_scroll_and_idle_run() {
    let plain = args(&["--perf-report", "r.json"]).unwrap().unwrap();
    assert!(!plain.scenario.dashboard);
    let dashboard = args(&["--perf-report", "r.json", "--perf-dashboard"])
        .unwrap()
        .unwrap();
    assert!(dashboard.scenario.dashboard);
    assert_eq!(dashboard.scenario.mode, ScenarioMode::Script);
    let value = serde_json::to_value(dashboard.scenario).unwrap();
    assert_eq!(value["dashboard"], true);
    assert!(serde_json::to_value(plain.scenario).unwrap()["dashboard"].is_null());
    assert_eq!(
        args(&["--perf-dashboard"]),
        Err(PerfArgsError::MissingReport)
    );
    // Without the recorder the scripted dashboard run never starts.
    assert!(!super::dashboard_script());
}

#[test]
fn page_flag_picks_the_measured_page() {
    let plain = args(&["--perf-report", "r.json"])
        .unwrap()
        .unwrap()
        .scenario;
    assert_eq!(plain.page, None);
    assert!(plain.measures(PerfPage::Central), "Central is the default");
    assert!(!plain.measures(PerfPage::Platform));
    assert!(serde_json::to_value(plain).unwrap().get("page").is_none());
    for (value, page) in [
        ("central", PerfPage::Central),
        ("platform", PerfPage::Platform),
        ("project", PerfPage::Project),
    ] {
        let scenario = args(&["--perf-report", "r.json", "--perf-page", value])
            .unwrap()
            .unwrap()
            .scenario;
        assert_eq!(scenario.page, Some(page));
        assert_eq!(serde_json::to_value(scenario).unwrap()["page"], value);
        let measured: Vec<_> = [PerfPage::Central, PerfPage::Platform, PerfPage::Project]
            .into_iter()
            .filter(|page| scenario.measures(*page))
            .collect();
        assert_eq!(measured, [page], "one list per run is measured");
    }
    // The page combines with the search run and the card layout.
    let search = args(&[
        "--perf-report=r.json",
        "--perf-page=platform",
        "--perf-search",
        "--perf-cards=grid",
    ])
    .unwrap()
    .unwrap()
    .scenario;
    assert!(search.search && search.measures(PerfPage::Platform));
    assert_eq!(search.cards, Some(CardsLayout::Grid));

    assert_eq!(
        args(&["--perf-report", "r.json", "--perf-page", "usage"]),
        Err(PerfArgsError::InvalidPage)
    );
    assert_eq!(
        args(&["--perf-page", "platform"]),
        Err(PerfArgsError::MissingReport)
    );
    assert_eq!(
        args(&[
            "--perf-report=r.json",
            "--perf-page=central",
            "--perf-dashboard"
        ]),
        Err(PerfArgsError::PageWithDashboard)
    );
}

#[test]
fn another_page_reports_its_own_list_and_leaves_the_central_budget_unmeasured() {
    let run = |page| {
        let mut recorder = PerfRecorder::default();
        frame(&mut recorder, 100, 120);
        recorder.list_rendered(1_000);
        frame(&mut recorder, 300, 320);
        let mut meta = meta();
        meta.scenario.page = page;
        recorder.report(meta)
    };
    let platform = run(Some(PerfPage::Platform));
    let json = serde_json::to_value(&platform).unwrap();
    assert_eq!(json["page_list"]["rows"], 1_000);
    assert_eq!(json["page_list"]["interactive_ms"], 200.0);
    assert!(json["central_rows"].is_null());
    assert_eq!(platform.budgets[1].key, "central_list_interactive");
    assert_eq!(platform.budgets[1].status, Status::NotMeasured);
    let summary = summary_markdown(&platform);
    assert!(
        summary.contains("measured page: Platform；rows: 1000"),
        "{summary}"
    );

    for page in [None, Some(PerfPage::Central)] {
        let central = run(page);
        let json = serde_json::to_value(&central).unwrap();
        assert!(json.get("page_list").is_none());
        assert_eq!(central.central_rows, Some(1_000));
        assert_eq!(central.central_list_interactive_ms, Some(200.0));
    }
    assert!(!summary_markdown(&run(None)).contains("measured page"));
}

#[test]
fn perf_flags_without_a_report_or_value_are_errors() {
    assert_eq!(args(&["--perf-manual"]), Err(PerfArgsError::MissingReport));
    assert_eq!(
        args(&["--perf-report"]),
        Err(PerfArgsError::MissingValue("--perf-report"))
    );
    assert_eq!(
        args(&["--perf-report", ""]),
        Err(PerfArgsError::MissingValue("--perf-report"))
    );
    assert_eq!(
        args(&["--perf-report", "r.json", "--perf-idle-secs", "soon"]),
        Err(PerfArgsError::InvalidSeconds("--perf-idle-secs"))
    );
}

#[test]
fn hooks_are_inert_without_a_recorder() {
    // The process-wide recorder is never installed in unit tests.
    assert!(!super::enabled());
    super::frame_begin();
    super::scroll_input();
    assert!(super::frame_probe().is_none());
    assert!(super::wheel_listener().is_none());
    assert_eq!(super::write_report(), None);
    assert_eq!(super::page(), None);
    assert_eq!(super::page_search_input(PerfPage::Central), None);
    assert!(!super::list_ready());
    let generation = super::search_input();
    super::search_results_applied(generation);
    assert!(!super::enabled());
}
