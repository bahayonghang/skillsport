//! Live task center shared by all Central producers. The page can be
//! revisited while its model continues tracking background work.
use super::*;
use crate::models::central::progress::{Family, Job, Status};
use skillport_core::services::portable_bundle::PortableBundlePhase as Phase;

const SHEET: &str = "central-tasks";

impl CentralPage {
    pub(in crate::shell::central) fn tasks(&self, w: &mut Window, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        let focus = cx.focus_handle();
        let entity = cx.new(|cx: &mut Context<TaskCenter>| {
            cx.observe(&self.central, |_, _, cx| cx.notify()).detach();
            let current = self.target.read(cx).state().active().id.clone();
            cx.observe_in(&self.target, w, move |_, target, w, cx| {
                if target.read(cx).state().active().id != current {
                    ui::close_dialog(SHEET, w, cx);
                }
            })
            .detach();
            TaskCenter {
                central: self.central.clone(),
                page,
                focus: focus.clone(),
            }
        });
        Dialog::new(SHEET, t(c::taskCenterTitle))
            .closable()
            .dismiss_on_backdrop()
            .text(t(c::taskCenterDesc))
            .body(entity)
            .open(w, cx);
        focus.focus(w, cx);
    }
}

struct TaskCenter {
    focus: FocusHandle,
    central: Entity<CentralModel>,
    page: gpui::WeakEntity<CentralPage>,
}

impl TaskCenter {
    fn row(&self, family: Family, j: &Job, cx: &Context<Self>) -> Div {
        let (title, cancel, tag) = match family {
            Family::Ai => (c::aiTagProgressTitle, c::cancelAiTagJob, "task-cancel-ai"),
            Family::Update => (
                c::updateProgressTitle,
                c::cancelUpdateJob,
                "task-cancel-update",
            ),
            Family::Bundle => (
                c::portabilityProgressTitle,
                c::portabilityCancel,
                "task-cancel-bundle",
            ),
            Family::Clear => (
                c::clearAll::progressLabel,
                c::clearAll::cancelRunning,
                "task-cancel-clear",
            ),
        };
        let status = match j.status {
            Status::Running => c::taskCenterStatusRunning,
            Status::Cancelling => c::taskCenterStatusCancelling,
            Status::Completed => c::taskCenterStatusCompleted,
            Status::Partial => c::taskCenterStatusPartial,
            Status::Failed => c::taskCenterStatusFailed,
            Status::Cancelled => c::taskCenterStatusCancelled,
            Status::Idle => return div(),
        };
        let mut row = stack().child(
            line()
                .flex_wrap()
                .justify_between()
                .child(t(title))
                .child(note(t(status), cx)),
        );
        if let Some(phase) = j.bundle_phase {
            use c::portabilityPhase as p;
            row = row.child(note(
                t(match phase {
                    Phase::Export => p::export,
                    Phase::Read => p::read,
                    Phase::Inspect => p::inspect,
                    Phase::Classify => p::classify,
                    Phase::Apply => p::apply,
                    Phase::Metadata => p::metadata,
                }),
                cx,
            ));
        }
        let mut stats = line().flex_wrap().child(t_with(
            c::aiTagCompleted,
            &[
                ("completed", &j.completed.to_string()),
                ("total", &j.total.to_string()),
            ],
        ));
        if matches!(family, Family::Ai | Family::Update) {
            stats = stats
                .child(count(c::aiTagSucceeded, j.succeeded))
                .child(count(c::aiTagFailed, j.failed));
            stats = stats.child(match family {
                Family::Ai => count(c::aiTagLowConfidence, j.reviews),
                _ => count(c::updateSkipped, j.skipped),
            });
        }
        if family == Family::Update && j.status == Status::Cancelled && j.total > j.completed {
            stats = stats.child(count(c::updateCenter::unstarted, j.total - j.completed));
        }
        row = row
            .child(ui::ProgressBar::new(
                ("task", family as usize),
                j.ratio(),
                t(title),
            ))
            .child(stats);
        if j.status.active() {
            row = row.child(
                div().debug_selector(move || tag.into()).child(
                    Button::new(tag, t(cancel))
                        .disabled(j.status != Status::Running)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.focus.focus(w, cx);
                            this.central.update(cx, |m, cx| m.cancel_job(family, cx));
                        })),
                ),
            );
        } else if family == Family::Ai && matches!(j.status, Status::Completed | Status::Failed) {
            row = row.child(
                Button::new("view-reviews", t(c::viewFailuresAndReviews)).on_click(cx.listener(
                    |this, _, w, cx| {
                        ui::close_dialog(SHEET, w, cx);
                        this.page
                            .update(cx, |page, cx| {
                                let mut view = page.view.clone();
                                view.q = "has:ai-review".into();
                                view.tags.clear();
                                view.repo = None;
                                view.installed = Installed::All;
                                page.apply(view, w, cx);
                            })
                            .ok();
                    },
                )),
            );
        }
        row
    }
}

impl Render for TaskCenter {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = stack().gap(spacing::XL);
        let tasks = self.central.read(cx).tasks();
        if tasks.jobs().next().is_none() {
            rows = rows.child(note(t(c::taskCenterEmpty), cx));
        }
        for (family, job) in tasks.jobs() {
            rows = rows.child(self.row(family, job, cx));
        }
        div()
            .id("central-task-rows")
            .track_focus(&self.focus)
            .max_h(w.viewport_size().height - size::PAGE_HEADER * 3.)
            .overflow_y_scroll()
            .child(rows)
    }
}
