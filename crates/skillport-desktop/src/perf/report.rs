//! The perf report: JSON for machines, a Markdown table matching spec §8 for
//! people. Developer-facing output (not UI), so the row names are the spec's
//! own wording rather than i18n keys.

use std::fmt::Write as _;
use std::time::Duration;

use serde::{Serialize, Serializer};

use super::recorder::Scenario;

pub const SCHEMA: &str = "skillport.perf-report.v1";

/// Facts about the run that the recorder does not measure.
#[derive(Debug, Clone)]
pub struct ReportMeta {
    pub app_version: String,
    /// `debug` or `release` (spec §8 budgets apply to release builds).
    pub build: String,
    pub os: String,
    /// `process-creation` (Windows `GetProcessTimes`) or `main-entry`.
    pub clock: String,
    pub data_dir: Option<String>,
    pub scenario: Scenario,
}

/// Nearest-rank summary of a sample set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stats {
    pub samples: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

impl Stats {
    pub fn of(samples: &[f64]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        Some(Self {
            samples: samples.len(),
            p50_ms: percentile(samples, 50.0),
            p95_ms: percentile(samples, 95.0),
            max_ms: percentile(samples, 100.0),
        })
    }
}

/// A named start-up milestone (`perf::mark`), in ms since process creation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StartupMark {
    pub name: &'static str,
    pub ms: f64,
}

/// Nearest-rank percentile (`ceil(p / 100 * n)`-th smallest). `samples` must
/// not be empty.
pub fn percentile(samples: &[f64], p: f64) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IdleResult {
    pub warmup_secs: f64,
    pub window_secs: f64,
    /// Frames the app drew inside the window (in-app count; PresentMon gives
    /// the present-side upper bound).
    pub frames: u64,
}

/// The first rows of the list measured by `--perf-page platform|project`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageList {
    pub rows: usize,
    /// First shell frame -> first frame showing the rows.
    pub interactive_ms: f64,
}

/// 手动取样窗口实际加载的偏好和最后绘制的材质。DWM 由外部探针独立读取。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct WindowMaterial {
    pub theme: &'static str,
    pub requested: &'static str,
    pub resolved: &'static str,
}

/// What the recorder measured.
#[derive(Debug, Clone, Default)]
pub struct Measured {
    pub window_material: Option<WindowMaterial>,
    pub scale_factor: Option<f32>,
    pub viewport: Option<[f32; 2]>,
    /// Process creation -> `main` (loader, image verification).
    pub main_entry_ms: Option<f64>,
    pub central_rows: Option<usize>,
    pub startup_first_frame_ms: Option<f64>,
    pub central_list_interactive_ms: Option<f64>,
    pub page_list: Option<PageList>,
    pub scroll: Option<Stats>,
    pub search: Option<Stats>,
    pub idle: Option<IdleResult>,
    pub frames_total: u64,
    pub startup_marks: Vec<StartupMark>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    OverBudget,
    NotMeasured,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Pass => "通过",
            Status::OverBudget => "超预算",
            Status::NotMeasured => "未测",
        }
    }
}

/// One spec §8 row.
#[derive(Debug, Clone, Serialize)]
pub struct BudgetRow {
    pub key: &'static str,
    pub metric: &'static str,
    pub budget: f64,
    pub unit: &'static str,
    pub budget_text: &'static str,
    pub value: Option<f64>,
    pub status: Status,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct PerfReport {
    pub schema: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_material: Option<WindowMaterial>,
    pub app_version: String,
    pub build: String,
    pub os: String,
    pub clock: String,
    pub data_dir: Option<String>,
    pub scenario: Scenario,
    pub scale_factor: Option<f32>,
    pub viewport: Option<[f32; 2]>,
    pub main_entry_ms: Option<f64>,
    pub central_rows: Option<usize>,
    pub startup_first_frame_ms: Option<f64>,
    pub central_list_interactive_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_list: Option<PageList>,
    pub scroll: Option<Stats>,
    pub search: Option<Stats>,
    pub idle: Option<IdleResult>,
    pub frames_total: u64,
    /// Start-up milestones in time order (where the first-frame time goes).
    pub startup_marks: Vec<StartupMark>,
    pub budgets: Vec<BudgetRow>,
}

impl PerfReport {
    pub fn new(meta: ReportMeta, measured: Measured) -> Self {
        let budgets = budget_rows(&measured);
        Self {
            schema: SCHEMA,
            window_material: measured.window_material,
            app_version: meta.app_version,
            build: meta.build,
            os: meta.os,
            clock: meta.clock,
            data_dir: meta.data_dir,
            scenario: meta.scenario,
            scale_factor: measured.scale_factor,
            viewport: measured.viewport,
            main_entry_ms: measured.main_entry_ms,
            central_rows: measured.central_rows,
            startup_first_frame_ms: measured.startup_first_frame_ms,
            central_list_interactive_ms: measured.central_list_interactive_ms,
            page_list: measured.page_list,
            scroll: measured.scroll,
            search: measured.search,
            idle: measured.idle,
            frames_total: measured.frames_total,
            startup_marks: measured.startup_marks,
            budgets,
        }
    }
}

fn row(
    key: &'static str,
    metric: &'static str,
    (budget, unit, budget_text): (f64, &'static str, &'static str),
    value: Option<f64>,
    source: &'static str,
) -> BudgetRow {
    let status = match value {
        None => Status::NotMeasured,
        Some(value) if value <= budget => Status::Pass,
        Some(_) => Status::OverBudget,
    };
    BudgetRow {
        key,
        metric,
        budget,
        unit,
        budget_text,
        value,
        status,
        source,
    }
}

/// The spec §8 table, in its order.
fn budget_rows(m: &Measured) -> Vec<BudgetRow> {
    vec![
        row(
            "startup_first_frame",
            "冷启动 → 外壳首帧",
            (350.0, "ms", "≤ 350 ms"),
            m.startup_first_frame_ms,
            "应用内：进程创建 → 首帧绘制完成",
        ),
        row(
            "central_list_interactive",
            "5k 技能 Central 列表可交互",
            (800.0, "ms", "≤ 800 ms"),
            m.central_list_interactive_ms,
            "应用内：首帧 → 列表首屏绘制完成",
        ),
        row(
            "idle_frames",
            "空闲帧",
            (1.0, "frames", "预热 5 s 后 60 s 内 present ≤ 1 帧"),
            m.idle.as_ref().map(|idle| idle.frames as f64),
            "应用内绘制计数；present 上界用 scripts/perf/measure-presentmon.ps1 -Mode idle",
        ),
        row(
            "scroll_frame_p95",
            "滚动 10k 技能列表",
            (8.0, "ms", "p95 帧时间 ≤ 8 ms"),
            m.scroll.as_ref().map(|stats| stats.p95_ms),
            "应用内 CPU 帧时间（render 开始 → paint 结束）",
        ),
        row(
            "search_p95",
            "搜索输入 → 结果更新（10k）",
            (50.0, "ms", "p95 ≤ 50 ms"),
            m.search.as_ref().map(|stats| stats.p95_ms),
            "应用内：输入 → 结果首帧（perf::search_input / search_results_applied）",
        ),
        row(
            "private_working_set",
            "5k 技能常驻内存",
            (200.0, "MB", "≤ 200 MB（private working set）"),
            None,
            "不在应用内采集：scripts/perf/measure-presentmon.ps1 -Mode memory",
        ),
        row(
            "nsis_size",
            "NSIS 安装包体积",
            (25.0, "MB", "≤ 25 MB"),
            None,
            "不在应用内采集：CI 产物大小检查",
        ),
    ]
}

fn value_text(report: &PerfReport, row: &BudgetRow) -> String {
    let Some(value) = row.value else {
        return "—".to_string();
    };
    let stats = match row.key {
        "scroll_frame_p95" => report.scroll.as_ref(),
        "search_p95" => report.search.as_ref(),
        _ => None,
    };
    match (row.unit, stats) {
        (_, Some(stats)) => format!(
            "p95 {:.1} ms（p50 {:.1}，max {:.1}，n={}）",
            stats.p95_ms, stats.p50_ms, stats.max_ms, stats.samples
        ),
        ("frames", None) => format!("{value} 帧"),
        (unit, None) => format!("{value:.1} {unit}"),
    }
}

/// Human-readable summary: the spec §8 rows with this run's values.
pub fn summary_markdown(report: &PerfReport) -> String {
    let mut out = String::new();
    let opt = |value: Option<String>| value.unwrap_or_else(|| "—".to_string());
    let _ = writeln!(out, "# SkillPort 2.0 perf report\n");
    let _ = writeln!(out, "- schema: `{}`", report.schema);
    let _ = writeln!(
        out,
        "- version / build: {} / {}",
        report.app_version, report.build
    );
    let _ = writeln!(out, "- os: {}", report.os);
    let _ = writeln!(
        out,
        "- scale factor: {}；viewport: {}",
        opt(report.scale_factor.map(|s| format!("{s}"))),
        opt(report
            .viewport
            .map(|[w, h]| format!("{w}×{h} (logical px)")))
    );
    let _ = writeln!(
        out,
        "- clock: {}；process creation -> main: {}",
        report.clock,
        opt(report.main_entry_ms.map(|ms| format!("{ms:.1} ms")))
    );
    let _ = writeln!(out, "- data dir: {}", opt(report.data_dir.clone()));
    let _ = writeln!(
        out,
        "- Central rows: {}；frames drawn: {}",
        opt(report.central_rows.map(|rows| rows.to_string())),
        report.frames_total
    );
    if let Some((page, list)) = report.scenario.page.zip(report.page_list.as_ref()) {
        let _ = writeln!(
            out,
            "- measured page: {page:?}；rows: {}；first frame -> list: {:.1} ms",
            list.rows, list.interactive_ms
        );
    }
    let _ = writeln!(
        out,
        "- scenario: {:?}，scroll {} s，idle warm-up {} s + window {} s{}\n",
        report.scenario.mode,
        report.scenario.scroll.as_secs(),
        report.scenario.idle_warmup.as_secs(),
        report.scenario.idle_window.as_secs(),
        report
            .scenario
            .cards
            .map(|cards| format!("，SkillCard {cards:?}"))
            .unwrap_or_default()
    );
    let _ = writeln!(out, "| 指标 | 预算 | 2.0 结果 | 状态 | 来源 |");
    let _ = writeln!(out, "| --- | --- | --- | --- | --- |");
    for row in &report.budgets {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            row.metric,
            row.budget_text,
            value_text(report, row),
            row.status.label(),
            row.source
        );
    }
    out
}

pub fn as_secs<S: Serializer>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64(duration.as_secs_f64())
}
