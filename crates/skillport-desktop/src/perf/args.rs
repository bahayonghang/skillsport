//! `--perf-report` and its scenario flags (developer-facing, not localized).

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use super::recorder::{CardsLayout, PerfPage, Scenario, ScenarioMode};

pub const REPORT_FLAG: &str = "--perf-report";
pub const FIXTURE_FLAG: &str = "--perf-fixture";
pub const MANUAL_FLAG: &str = "--perf-manual";
pub const SCROLL_SECS_FLAG: &str = "--perf-scroll-secs";
pub const IDLE_SECS_FLAG: &str = "--perf-idle-secs";
/// `list` or `grid`: measure the Central rows as SkillCards (W2-01).
pub const CARDS_FLAG: &str = "--perf-cards";
/// Type a query script into the command palette and measure search (W1-08).
pub const SEARCH_FLAG: &str = "--perf-search";
/// `central`, `platform` or `project`: the page whose list is measured.
pub const PAGE_FLAG: &str = "--perf-page";
/// Start on Dashboard and run scripted scroll + idle measurement on it.
pub const DASHBOARD_FLAG: &str = "--perf-dashboard";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfArgs {
    pub fixture: bool,
    /// JSON report path; the Markdown summary goes next to it.
    pub report: PathBuf,
    pub scenario: Scenario,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PerfArgsError {
    #[error("--perf-fixture requires an explicit --data-dir under a generated fixture home")]
    MissingFixture,
    #[error("{0} needs a value")]
    MissingValue(&'static str),
    #[error("{0} needs a whole number of seconds")]
    InvalidSeconds(&'static str),
    #[error("--perf-cards needs list or grid")]
    InvalidCards,
    #[error("--perf-page needs central, platform or project")]
    InvalidPage,
    #[error("--perf-page and --perf-dashboard select different pages; use one of them")]
    PageWithDashboard,
    #[error("--perf-* scenario flags need --perf-report <path>")]
    MissingReport,
}

/// Pure parse of the process arguments (without argv[0]). `Ok(None)`: no perf
/// flag at all, so the recorder is never installed.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<PerfArgs>, PerfArgsError> {
    let args: Vec<_> = args.into_iter().collect();
    let fixture = args.iter().any(|arg| arg == FIXTURE_FLAG);
    let data_dir = crate::data_dir::requested_override(args.iter().cloned(), None);
    let mut report = None;
    let mut scenario = Scenario::default();
    let mut any_flag = fixture;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let Some(text) = arg.to_str() else { continue };
        let (flag, inline) = match text.split_once('=') {
            Some((flag, value)) if flag.starts_with("--perf-") => (flag, Some(value.to_string())),
            _ => (text, None),
        };
        let mut value = |name: &'static str| {
            inline
                .clone()
                .or_else(|| args.next().and_then(|v| v.into_string().ok()))
                .filter(|v| !v.is_empty())
                .ok_or(PerfArgsError::MissingValue(name))
        };
        match flag {
            REPORT_FLAG => report = Some(PathBuf::from(value(REPORT_FLAG)?)),
            MANUAL_FLAG => scenario.mode = ScenarioMode::Manual,
            SEARCH_FLAG => scenario.search = true,
            DASHBOARD_FLAG => scenario.dashboard = true,
            SCROLL_SECS_FLAG => {
                scenario.scroll = seconds(SCROLL_SECS_FLAG, value(SCROLL_SECS_FLAG)?)?
            }
            IDLE_SECS_FLAG => {
                scenario.idle_window = seconds(IDLE_SECS_FLAG, value(IDLE_SECS_FLAG)?)?
            }
            CARDS_FLAG => {
                scenario.cards = Some(
                    CardsLayout::parse(&value(CARDS_FLAG)?).ok_or(PerfArgsError::InvalidCards)?,
                )
            }
            PAGE_FLAG => {
                scenario.page =
                    Some(PerfPage::parse(&value(PAGE_FLAG)?).ok_or(PerfArgsError::InvalidPage)?)
            }
            _ => continue,
        }
        any_flag = true;
    }
    if scenario.dashboard && scenario.page.is_some() {
        return Err(PerfArgsError::PageWithDashboard);
    }
    match report {
        Some(_) if fixture && data_dir.is_none() => Err(PerfArgsError::MissingFixture),
        Some(report) => Ok(Some(PerfArgs {
            report,
            scenario,
            fixture,
        })),
        None if any_flag => Err(PerfArgsError::MissingReport),
        None => Ok(None),
    }
}

fn seconds(flag: &'static str, value: String) -> Result<Duration, PerfArgsError> {
    value
        .parse::<u64>()
        .map(Duration::from_secs)
        .map_err(|_| PerfArgsError::InvalidSeconds(flag))
}
