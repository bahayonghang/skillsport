//! The parts of a `--perf-report` run that need the shell: opening the page
//! selected with `--perf-page` and starting the `--perf-search` script. Nothing
//! here runs without the flags.

use std::time::Duration;

use gpui::{Context, SharedString, Window};

use super::AppShell;
use crate::models::central::CentralListState;
use crate::models::platforms::PlatformPhase;
use crate::models::projects::ProjectsPhase;
use crate::perf::{self, PerfPage, ScenarioMode};
use crate::shell::palette::perf_drive;
use crate::shell::route::Route;
use crate::views::platform_targets::sidebar_targets;

/// How long a scripted run waits for the page's rows before it gives up.
const LIST_TIMEOUT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(100);

/// The first id with the most skills, or `None` when every count is zero.
fn busiest(items: impl Iterator<Item = (String, usize)>) -> Option<SharedString> {
    items
        .filter(|(_, count)| *count > 0)
        .reduce(|best, item| if item.1 > best.1 { item } else { best })
        .map(|(id, _)| id.into())
}

impl AppShell {
    /// Called by every root render before it reads the route.
    pub(super) fn drive_perf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.perf_started || !perf::enabled() {
            return;
        }
        match perf::page() {
            Some(page) => self.open_perf_page(page, window, cx),
            None => self.start_palette_search(window, cx),
        }
    }

    fn start_palette_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !perf::search_script() {
            return;
        }
        let Some(skills) = self.central.read(cx).skills().cloned() else {
            return;
        };
        if self.skill_index.cached(&skills).is_none() {
            return;
        }
        self.perf_started = true;
        perf_drive::start(skills.len(), window, cx);
    }

    fn open_perf_page(&mut self, page: PerfPage, window: &mut Window, cx: &mut Context<Self>) {
        let route = match page {
            PerfPage::Central => Some(Route::Central),
            PerfPage::Platform => {
                let model = self.platforms.read(cx);
                if matches!(model.phase(), PlatformPhase::Loading) {
                    return;
                }
                let targets =
                    sidebar_targets(model.agents(), model.visibility(), model.counts(), false);
                busiest(targets.into_iter().map(|t| (t.id, t.count.unwrap_or(0))))
                    .map(Route::Platform)
            }
            PerfPage::Project => {
                let model = self.projects.read(cx);
                if !model.local || matches!(model.phase(), ProjectsPhase::Loading) {
                    return;
                }
                // Most of the page's rows are Central skills.
                if matches!(self.central.read(cx).state(), CentralListState::Loading) {
                    return;
                }
                let projects = model.projects().iter();
                busiest(projects.map(|p| (p.id.clone(), p.skill_count as usize)))
                    .map(Route::Project)
            }
        };
        self.perf_started = true;
        let scripted = perf::scenario().is_some_and(|s| s.mode == ScenarioMode::Script);
        let Some(route) = route else {
            eprintln!("skillport: --perf-page found no {page:?} with skills in this data");
            if scripted {
                cx.defer(perf::finish_run);
            }
            return;
        };
        self.history.navigate(route);
        if scripted {
            self.watch_perf_page(page, window, cx);
        }
    }

    /// Wait for the list. The list drives its own scroll and idle timeline
    /// (`perf::list_rendered`); a search run types into the page's field here.
    fn watch_perf_page(&self, page: PerfPage, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |shell, cx| {
            let executor = cx.background_executor().clone();
            let mut waited = Duration::ZERO;
            while !perf::list_ready() {
                if waited >= LIST_TIMEOUT {
                    eprintln!("skillport: --perf-page: the {page:?} list showed no rows");
                    cx.update(|_, cx| perf::finish_run(cx)).ok();
                    return;
                }
                executor.timer(POLL).await;
                waited += POLL;
            }
            if !perf::search_script() {
                return;
            }
            executor.timer(perf_drive::WARM_UP).await;
            let focused = shell
                .update_in(cx, |shell, window, cx| {
                    let field = shell.pages.search_field(shell.route(), cx)?;
                    field.update(cx, |field, cx| field.focus(window, cx));
                    Some(())
                })
                .ok()
                .flatten();
            if focused.is_some() {
                perf_drive::type_queries(cx).await;
            } else {
                eprintln!("skillport: --perf-search: the {page:?} page has no search field");
            }
            cx.update(|_, cx| perf::finish_run(cx)).ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_run_opens_the_target_with_the_most_skills() {
        let pick = |items: &[(&str, usize)]| {
            busiest(items.iter().map(|(id, count)| (id.to_string(), *count)))
        };
        assert_eq!(pick(&[("a", 2), ("b", 9), ("c", 9)]), Some("b".into()));
        assert_eq!(pick(&[("a", 0)]), None, "an empty list never becomes ready");
        assert_eq!(pick(&[]), None);
    }
}
