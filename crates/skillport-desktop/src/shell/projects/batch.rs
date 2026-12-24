//! Running a batch from a dialog: the lock while it writes, what failed and
//! the retry of exactly that. Also the question before many skills go; the
//! install dialog is in `install.rs`.
use super::*;
use crate::i18n::t_count;
use crate::models::projects::{Batch, Step};
use crate::ui::Dialog;
use crate::views::projects::{Leaving, ALL};
use gpui::{Role, StatefulInteractiveElement as _};
use k::batch as b;
use std::{cell::Cell, rc::Rc};

const KEY: &str = "project-batch-removal";

/// A step with the skill and the path the user knows it by.
pub(super) type Named = (Step, SharedString);

/// The batch of one dialog, from the first try to the last retry.
pub(super) struct Run {
    model: Entity<ProjectsModel>,
    project: SharedString,
    pub locked: Rc<Cell<bool>>,
    steps: Vec<Named>,
    /// How the last try went, when something failed.
    pub last: Option<Batch>,
}

impl Run {
    pub fn new(model: Entity<ProjectsModel>, project: SharedString) -> Self {
        Self {
            model,
            project,
            locked: Rc::default(),
            steps: vec![],
            last: None,
        }
    }

    pub fn writable(&self, cx: &App) -> bool {
        self.model.read(cx).writable(&self.project)
    }

    pub fn start(&mut self, steps: Vec<Named>, symlink: bool, cx: &mut App) {
        self.steps = steps;
        let steps = self.steps.iter().map(|(step, _)| step.clone()).collect();
        self.write(steps, symlink, cx);
    }

    /// Only the combinations that failed, not every skill times every place.
    pub fn retry(&mut self, symlink: bool, cx: &mut App) {
        let failed = self.last.iter().flat_map(|batch| &batch.failed);
        let steps = failed.map(|(step, _)| step.clone()).collect();
        self.write(steps, symlink, cx);
    }

    fn write(&self, steps: Vec<Step>, symlink: bool, cx: &mut App) {
        if !self.writable(cx) {
            return;
        }
        self.model.update(cx, |m, cx| {
            m.run_batch(&self.project, steps, symlink, cx);
            self.locked.set(m.busy());
        });
    }

    /// Take over how the batch went; whether all of it is done. The model
    /// also tells of failed pins and scans: they do not end the batch.
    pub fn finished(&mut self, event: &Finished) -> Option<Done> {
        let Ok(Changed::Batch(batch)) = &event.0 else {
            return None;
        };
        if self.project != batch.id || !self.locked.replace(false) {
            return None;
        }
        let done = Done {
            succeeded: batch.succeeded,
            skipped: batch.skipped,
        };
        self.last = (!batch.failed.is_empty()).then(|| batch.clone());
        self.last.is_none().then_some(done)
    }

    /// The counts of the last try and every failure with its reason.
    pub fn failures(&self, cx: &App) -> Option<impl IntoElement> {
        let batch = self.last.as_ref()?;
        let counts = [batch.succeeded, batch.skipped, batch.failed.len()].map(|n| n.to_string());
        let [succeeded, skipped, failed] = &counts;
        let args = [
            ("succeeded", succeeded.as_str()),
            ("skipped", skipped),
            ("failed", failed),
        ];
        let summary = t_with(b::partial, &args);
        let names: HashMap<_, _> = self.steps.iter().map(|(step, name)| (step, name)).collect();
        let lines = batch
            .failed
            .iter()
            .enumerate()
            .map(|(index, (step, error))| {
                let name = names.get(step).copied().cloned().unwrap_or_default();
                let text = format!("{name} · {}", i18n::format_backend_error(error));
                div()
                    .id(("batch-failure", index))
                    .role(Role::Label)
                    .aria_label(text.clone())
                    .child(text)
            });
        Some(
            div()
                .flex()
                .flex_col()
                .gap(spacing::SM)
                .child(
                    div()
                        .id("batch-summary")
                        .role(Role::Alert)
                        .aria_label(summary.clone())
                        .child(summary),
                )
                .child(
                    div()
                        .id("batch-failures")
                        .flex()
                        .flex_col()
                        .gap(spacing::XS)
                        .max_h(size::LIST_ROW * 5.0)
                        .overflow_y_scroll()
                        .text_role(TextRole::Meta)
                        .text_color(theme::tokens(cx).danger)
                        .children(lines),
                ),
        )
    }

    /// Closing, and trying what failed again.
    pub fn retry_row(
        &self,
        key: &'static str,
        cx: &App,
        retry: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Option<Div> {
        let failed = self.last.as_ref()?.failed.len();
        let label = t_with(b::retry, &[("count", &failed.to_string())]);
        let close = Button::new("batch-close", t(keys::common::close))
            .disabled(self.locked.get())
            .on_click(move |_, w, cx| ui::close_dialog(key, w, cx));
        let retry = Button::new("batch-retry", label)
            .disabled(!self.writable(cx))
            .loading(self.locked.get())
            .on_click(move |_, w, cx| retry(w, cx));
        Some(
            row()
                .justify_end()
                .flex_wrap()
                .child(tagged("project-batch-close", close))
                .child(tagged("project-retry", retry)),
        )
    }
}

/// How a batch without failures went.
pub(super) struct Done {
    succeeded: usize,
    skipped: usize,
}

impl Done {
    /// Close the dialog keyed `key` and say it in `text`.
    pub fn close(&self, key: &str, text: i18n::Key, w: &mut Window, cx: &mut App) {
        ui::close_dialog(key, w, cx);
        let counts = [self.succeeded, self.skipped].map(|n| n.to_string());
        let args = [("count", counts[0].as_str()), ("skipped", &counts[1])];
        Toast::success(t_with(text, &args)).push(w, cx);
    }
}

fn tagged(tag: &'static str, control: impl IntoElement) -> Div {
    div().debug_selector(move || tag.into()).child(control)
}

impl Page {
    /// “Remove from project” of the dock: every location of the selected
    /// cards, after one question.
    pub(super) fn remove_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let cards = self.chosen(cx).remove;
        let Some(project) = self.id.clone().filter(|_| !cards.is_empty()) else {
            return;
        };
        let model = self.deps.model.clone();
        let epoch = model.read(cx).epoch;
        let title = t_count(b::removeTitle, cards.len(), &[]);
        let run = Run::new(model.clone(), project);
        let locked = run.locked.clone();
        let body = cx.new(|cx: &mut Context<Removal>| {
            cx.observe_in(&model, w, move |view, model, w, cx| {
                if model.read(cx).epoch != epoch {
                    view.run.locked.set(false);
                    ui::close_dialog(KEY, w, cx);
                }
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&model, w, |view, _, event: &Finished, w, cx| {
                if let Some(done) = view.run.finished(event) {
                    done.close(KEY, b::removed, w, cx);
                }
                cx.notify();
            })
            .detach();
            Removal { run, cards }
        });
        Dialog::new(KEY, title)
            .alert(true)
            .body(body)
            .lock_while(locked)
            .open(w, cx);
    }

    /// Leave only the cards selected that failed, once the page has read back
    /// what is there. A platform filter or a folded group must not hide them.
    pub(super) fn show_failed(&mut self, cx: &mut Context<Self>) {
        let writing = |id: &SharedString| self.deps.model.read(cx).writing(id);
        let (Some(id), Some(board)) = (self.id.clone(), self.board.clone()) else {
            return;
        };
        if writing(&id) {
            return;
        }
        let Some(steps) = self.failed.take() else {
            return;
        };
        let cards = steps.iter().filter_map(|step| match step {
            Step::Install { skill, .. } => Some(skill.clone().into()),
            Step::Remove { seen, .. } => board.holder(&seen.location),
        });
        let cards: Vec<SharedString> = cards.collect();
        let shown = self
            .list
            .update(cx, |list, cx| list.select_only(&cards, cx));
        let filtered = self.platform.get(&id).is_some_and(|filter| filter != ALL);
        if !shown && filtered {
            self.failed = Some(steps);
            self.filter(ALL.into(), cx);
        }
    }
}

/// The question before the selected skills are removed, then what failed.
struct Removal {
    run: Run,
    cards: Vec<Leaving>,
}

impl Removal {
    fn submit(&mut self, cx: &mut Context<Self>) {
        let steps = self.cards.iter().flat_map(|card| {
            card.locations.iter().map(|(seen, path)| {
                let step = Step::Remove {
                    skill: card.skill.clone(),
                    seen: seen.clone(),
                };
                (step, format!("{} · {path}", card.name).into())
            })
        });
        self.run.start(steps.collect(), true, cx);
        cx.notify();
    }

    fn question(&self, cx: &mut Context<Self>) -> Div {
        let locations = self.cards.iter().map(|card| card.locations.len()).sum();
        let losing = self.cards.iter().map(|card| card.losing).sum();
        let files = match losing {
            0 => t(b::linksOnly),
            losing => t_count(b::losing, losing, &[]),
        };
        let lines = [t_count(b::removeLocations, locations, &[]), files];
        let locked = self.run.locked.get();
        div()
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .children(lines.into_iter().enumerate().map(|(index, text)| {
                div()
                    .id(("batch-line", index))
                    .role(Role::Label)
                    .aria_label(text.clone())
                    .child(text)
            }))
            .child(
                row()
                    .justify_end()
                    .flex_wrap()
                    .child(tagged(
                        "project-cancel",
                        Button::new("cancel", t(keys::common::cancel))
                            .disabled(locked)
                            .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
                    ))
                    .child(tagged(
                        "project-confirm",
                        Button::new("confirm", t(k::removeConfirm))
                            .destructive()
                            .disabled(!locked && !self.run.writable(cx))
                            .loading(locked)
                            .on_click(cx.listener(|view, _, _, cx| view.submit(cx))),
                    )),
            )
    }
}

impl Render for Removal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let retry = self.run.retry_row(KEY, cx, move |_, cx| {
            view.update(cx, |view, cx| {
                view.run.retry(true, cx);
                cx.notify();
            })
            .ok();
        });
        match retry {
            Some(retry) => div()
                .flex()
                .flex_col()
                .gap(spacing::MD)
                .children(self.run.failures(cx))
                .child(retry),
            None => self.question(cx),
        }
    }
}
