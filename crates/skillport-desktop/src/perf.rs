//! `--perf-report <path>`: in-app timing for the spec §8 budgets (W0-07).
//!
//! Off by default. Without the flag nothing is installed: every hook below is
//! one `OnceLock::get` returning `None`, the frame probe element and the wheel
//! listener are not added to the tree, and no timer or task exists (D17).
//!
//! With the flag, the process records (all times from process creation, see
//! [`clock`]):
//! - start -> first shell frame (end of the first paint),
//! - first frame -> first frame showing the Central list rows,
//! - CPU frame time (root render start -> probe paint) of frames that follow
//!   a scroll input,
//! - search input -> first frame showing its results ([`search_input`] /
//!   [`search_results_applied`], for the page that owns search),
//! - frames drawn inside the idle window,
//!
//! and writes `<path>` (JSON) plus `<path>` with `.md` (spec §8 table). The
//! default scenario is scripted: once the list shows, auto-scroll for 10 s,
//! wait 5 s, count idle frames for 60 s, write the report and quit.
//! `--perf-manual` records until the window closes instead. `--perf-cards
//! list|grid` overrides the presentation of the real Central list for the run.
//! `--perf-search` replaces the scroll/idle timeline with a typed query
//! script in the command palette (W1-08), then writes the report and quits.
//!
//! How a page adds markers: see `skillport-gpui-notes/w0-07.md` and
//! `docs/specs/2.0-gpui/perf-baseline.md`.

pub mod args;
mod clock;
pub(crate) mod fixture;
mod probe;
mod recorder;
pub mod report;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub use args::{PerfArgs, PerfArgsError};
pub use probe::{
    autoscroll_active, dashboard_rendered, drive_autoscroll, frame_probe, install, list_rendered,
    wheel_listener,
};
pub use recorder::{CardsLayout, Scenario, ScenarioMode};

use recorder::PerfRecorder;
use report::{PerfReport, ReportMeta};

struct PerfState {
    start: Instant,
    clock: &'static str,
    args: PerfArgs,
    recorder: Mutex<PerfRecorder>,
    /// Set by the scripted scenario once the list shows: auto-scroll runs
    /// until this time.
    autoscroll_until: Mutex<Option<Duration>>,
    written: AtomicBool,
}

static STATE: OnceLock<PerfState> = OnceLock::new();

/// Read the process arguments and install the recorder when `--perf-report`
/// is present. Call early in `main` (the clock anchor is process creation,
/// so calling late only costs precision on non-Windows hosts).
pub fn install_from_process() -> Result<bool, PerfArgsError> {
    let Some(mut args) = args::parse(std::env::args_os().skip(1))? else {
        return Ok(false);
    };
    if args.fixture {
        fixture::validate_process()?;
    }
    if let Ok(absolute) = std::path::absolute(&args.report) {
        args.report = absolute;
    }
    let (start, clock) = clock::process_start();
    let mut recorder = PerfRecorder::default();
    recorder.main_entered(start.elapsed());
    let _ = STATE.set(PerfState {
        start,
        clock,
        args,
        recorder: Mutex::new(recorder),
        autoscroll_until: Mutex::new(None),
        written: AtomicBool::new(false),
    });
    Ok(true)
}

pub fn enabled() -> bool {
    STATE.get().is_some()
}

pub(crate) fn fixture_enabled() -> bool {
    state().is_some_and(|state| state.args.fixture)
}

pub(crate) fn scenario() -> Option<Scenario> {
    state().map(|state| state.args.scenario)
}

/// `--perf-cards`: the SkillCard layout the Central route measures, or
/// `None` to respect the stored page preference (the default).
pub fn cards() -> Option<CardsLayout> {
    state()?.args.scenario.cards
}

/// `--perf-search` in the scripted mode: the shell types the query script
/// into the command palette once Central is indexed (W1-08).
pub fn search_script() -> bool {
    state().is_some_and(|state| {
        state.args.scenario.search && state.args.scenario.mode == ScenarioMode::Script
    })
}

/// `--perf-dashboard` in the scripted mode: start on Dashboard and drive the
/// scroll + idle timeline against the Dashboard scroll container.
pub fn dashboard_script() -> bool {
    state().is_some_and(|state| {
        state.args.scenario.dashboard && state.args.scenario.mode == ScenarioMode::Script
    })
}

/// End a scripted run: write the report and quit.
pub fn finish_run(cx: &mut gpui::App) {
    write_report();
    cx.quit();
}

fn state() -> Option<&'static PerfState> {
    STATE.get()
}

fn record<R>(f: impl FnOnce(&mut PerfRecorder, Duration) -> R) -> Option<R> {
    let state = state()?;
    let at = state.start.elapsed();
    let mut recorder = state.recorder.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut recorder, at))
}

/// A named start-up milestone (first time per name), reported as
/// `startup_marks` so the first-frame time can be split into phases.
pub fn mark(name: &'static str) {
    record(|recorder, at| recorder.mark(name, at));
}

/// First thing in the root view's `render`.
pub fn frame_begin() {
    record(|recorder, at| recorder.frame_begin(at));
}

/// A scroll input reached a long list (wheel event or auto-scroll step).
pub fn scroll_input() {
    record(|recorder, _| recorder.scroll_input());
}

/// Search hook for the page that owns search (W1-08): call when the query
/// text changes and keep the returned generation with the query.
pub fn search_input() -> u64 {
    record(|recorder, at| recorder.search_input(at)).unwrap_or(0)
}

/// Search hook: the results for `generation` were applied to the model (call
/// right before `cx.notify()`); the next frame closes the sample.
pub fn search_results_applied(generation: u64) {
    record(|recorder, _| recorder.search_results_applied(generation));
}

fn summary_path(report: &Path) -> PathBuf {
    if report.extension().is_some_and(|ext| ext == "md") {
        report.with_extension("summary.md")
    } else {
        report.with_extension("md")
    }
}

fn meta(state: &PerfState) -> ReportMeta {
    let os = match crate::platform::system_settings().os {
        crate::platform::material::HostOs::Windows { build } => {
            format!(
                "windows build {}",
                build.map_or("?".into(), |b| b.to_string())
            )
        }
        crate::platform::material::HostOs::Other => std::env::consts::OS.to_string(),
    };
    ReportMeta {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        build: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
        .to_string(),
        os,
        clock: state.clock.to_string(),
        data_dir: skillport_core::paths::app_data_dir_override()
            .map(|dir| dir.display().to_string()),
        scenario: state.args.scenario,
    }
}

/// Write the JSON report and the Markdown summary once; later calls do
/// nothing. Returns the JSON path when this call wrote it.
pub fn write_report() -> Option<PathBuf> {
    let state = state()?;
    if state.written.swap(true, Ordering::SeqCst) {
        return None;
    }
    let report: PerfReport = state
        .recorder
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .report(meta(state));
    let path = state.args.report.clone();
    let summary = report::summary_markdown(&report);
    let result = (|| -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&report).map_err(std::io::Error::other)?;
        std::fs::write(&path, json + "\n")?;
        std::fs::write(summary_path(&path), &summary)
    })();
    match result {
        Ok(()) => {
            eprintln!("skillport: perf report written to {}", path.display());
            eprintln!("{summary}");
            Some(path)
        }
        Err(error) => {
            eprintln!("skillport: could not write the perf report: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests;
