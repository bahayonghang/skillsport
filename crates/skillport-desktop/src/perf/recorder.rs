//! Pure perf bookkeeping. Every time is a `Duration` since process start, so
//! the recorder can be driven by tests without a clock or a window.

use std::time::Duration;

use serde::Serialize;

use super::report::{self, IdleResult, PerfReport, ReportMeta, Stats};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioMode {
    /// List ready -> auto-scroll -> idle warm-up -> idle window -> write -> quit.
    Script,
    /// Record until the window closes; wheel scrolling counts as scroll frames.
    Manual,
}

/// `--perf-cards` selects the presentation of the measured page's real list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CardsLayout {
    List,
    Grid,
}

impl CardsLayout {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "list" => Some(Self::List),
            "grid" => Some(Self::Grid),
            _ => None,
        }
    }
}

/// `--perf-page`: the page whose skill list the run opens and measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfPage {
    Central,
    /// The platform with the most skills.
    Platform,
    /// The project with the most skills.
    Project,
}

impl PerfPage {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "central" => Some(Self::Central),
            "platform" => Some(Self::Platform),
            "project" => Some(Self::Project),
            _ => None,
        }
    }
}

/// The measurement run (spec §8: scroll 10 s, idle 5 s warm-up + 60 s).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Scenario {
    pub mode: ScenarioMode,
    #[serde(serialize_with = "report::as_secs")]
    pub scroll: Duration,
    #[serde(serialize_with = "report::as_secs")]
    pub idle_warmup: Duration,
    #[serde(serialize_with = "report::as_secs")]
    pub idle_window: Duration,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards: Option<CardsLayout>,
    /// `--perf-page`; `None` measures Central, with search in the palette.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<PerfPage>,
    /// `--perf-search`: instead of the scroll/idle timeline, type a fixed
    /// query script into the selected page's search field, or into the command
    /// palette (W1-08) when no page is selected, then write and quit.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub search: bool,
    /// `--perf-dashboard`: start on Dashboard and run the scripted scroll and
    /// idle timeline on the Dashboard page instead of Central.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dashboard: bool,
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            mode: ScenarioMode::Script,
            scroll: Duration::from_secs(10),
            idle_warmup: Duration::from_secs(5),
            idle_window: Duration::from_secs(60),
            cards: None,
            page: None,
            search: false,
            dashboard: false,
        }
    }
}

impl Scenario {
    /// Whether the list of `page` is the one this run measures.
    pub fn measures(&self, page: PerfPage) -> bool {
        self.page.unwrap_or(PerfPage::Central) == page
    }
}

#[derive(Debug, Default)]
pub struct PerfRecorder {
    main_entry: Option<Duration>,
    frames_total: u64,
    frame_begin: Option<Duration>,
    first_frame_end: Option<Duration>,
    viewport: Option<(f32, f32, f32)>,
    pub(super) window_material: Option<report::WindowMaterial>,
    /// Rows of the first rendered measured list, closed by the next frame end.
    list_pending: Option<usize>,
    list_ready: Option<(Duration, usize)>,
    scroll_pending: bool,
    scroll_ms: Vec<f64>,
    search_generation: u64,
    search_latest_input: Option<Duration>,
    search_pending: Option<Duration>,
    search_ms: Vec<f64>,
    idle_start: Option<Duration>,
    idle_end: Option<Duration>,
    idle_frames: u64,
    marks: Vec<(&'static str, Duration)>,
}

impl PerfRecorder {
    /// `main` started (separates loader time from app start-up).
    pub fn main_entered(&mut self, at: Duration) {
        self.main_entry = Some(at);
    }

    /// A named start-up milestone; only the first time of each name counts.
    pub fn mark(&mut self, name: &'static str, at: Duration) {
        if !self.marks.iter().any(|(seen, _)| *seen == name) {
            self.marks.push((name, at));
        }
    }

    /// Root view render started (first thing in `render`).
    pub fn frame_begin(&mut self, at: Duration) {
        self.frame_begin = Some(at);
    }

    /// The frame probe painted: the frame's CPU work is done.
    pub fn frame_end(&mut self, at: Duration) {
        self.frames_total += 1;
        self.first_frame_end.get_or_insert(at);
        if let Some(rows) = self.list_pending.take() {
            self.list_ready = Some((at, rows));
        }
        let cost = self
            .frame_begin
            .take()
            .map(|begin| millis(at.saturating_sub(begin)));
        if std::mem::take(&mut self.scroll_pending) {
            if let Some(cost) = cost {
                self.scroll_ms.push(cost);
            }
        }
        if let Some(input) = self.search_pending.take() {
            self.search_ms.push(millis(at.saturating_sub(input)));
        }
        if self.idle_start.is_some_and(|start| at >= start) && self.idle_end.is_none() {
            self.idle_frames += 1;
        }
    }

    /// Scale factor and logical viewport of the first frame.
    pub fn viewport(&mut self, scale: f32, width: f32, height: f32) {
        self.viewport.get_or_insert((scale, width, height));
    }

    /// A scroll input (wheel event or one auto-scroll step) reached the list;
    /// the next frame is a scroll frame.
    pub fn scroll_input(&mut self) {
        self.scroll_pending = true;
    }

    /// The measured list rendered with its rows; only the first call counts.
    pub fn list_rendered(&mut self, rows: usize) {
        if self.list_ready.is_none() && self.list_pending.is_none() {
            self.list_pending = Some(rows);
        }
    }

    pub fn list_ready_at(&self) -> Option<Duration> {
        self.list_ready.map(|(at, _)| at)
    }

    /// The query text changed; returns the generation to pass back with the
    /// results.
    pub fn search_input(&mut self, at: Duration) -> u64 {
        self.search_generation += 1;
        self.search_latest_input = Some(at);
        self.search_generation
    }

    /// Results for `generation` were applied; the next frame shows them. Older
    /// generations are ignored (their query was superseded).
    pub fn search_results_applied(&mut self, generation: u64) {
        if generation == self.search_generation {
            self.search_pending = self.search_latest_input.take();
        }
    }

    pub fn idle_started(&mut self, at: Duration) {
        self.idle_start = Some(at);
        self.idle_end = None;
        self.idle_frames = 0;
    }

    pub fn idle_ended(&mut self, at: Duration) {
        if self.idle_start.is_some() {
            self.idle_end = Some(at);
        }
    }

    fn startup_marks(&self) -> Vec<report::StartupMark> {
        let mut marks = self.marks.clone();
        marks.sort_by_key(|(_, at)| *at);
        marks
            .into_iter()
            .map(|(name, at)| report::StartupMark {
                name,
                ms: millis(at),
            })
            .collect()
    }

    pub fn report(&self, meta: ReportMeta) -> PerfReport {
        let idle = match (self.idle_start, self.idle_end) {
            (Some(start), Some(end)) => Some(IdleResult {
                warmup_secs: meta.scenario.idle_warmup.as_secs_f64(),
                window_secs: end.saturating_sub(start).as_secs_f64(),
                frames: self.idle_frames,
            }),
            _ => None,
        };
        let first = self.first_frame_end.map(millis);
        let rows = self.list_ready.map(|(_, rows)| rows);
        let interactive = self
            .list_ready
            .zip(self.first_frame_end)
            .map(|((ready, _), first)| millis(ready.saturating_sub(first)));
        // The Central row of the budget table stays unmeasured on other pages.
        let central = meta.scenario.measures(PerfPage::Central);
        PerfReport::new(
            meta,
            report::Measured {
                window_material: self.window_material,
                scale_factor: self.viewport.map(|(scale, _, _)| scale),
                viewport: self.viewport.map(|(_, w, h)| [w, h]),
                main_entry_ms: self.main_entry.map(millis),
                central_rows: rows.filter(|_| central),
                startup_first_frame_ms: first,
                central_list_interactive_ms: interactive.filter(|_| central),
                page_list: rows.zip(interactive).filter(|_| !central).map(
                    |(rows, interactive_ms)| report::PageList {
                        rows,
                        interactive_ms,
                    },
                ),
                scroll: Stats::of(&self.scroll_ms),
                search: Stats::of(&self.search_ms),
                idle,
                frames_total: self.frames_total,
                startup_marks: self.startup_marks(),
            },
        )
    }
}

/// Milliseconds, exact for whole-microsecond durations.
fn millis(duration: Duration) -> f64 {
    duration.as_nanos() as f64 / 1_000_000.0
}
