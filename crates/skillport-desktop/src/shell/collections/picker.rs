use super::*;
use crate::{
    i18n::keys::{collectionPicker as cp, skillPicker as sp},
    models::{
        collections::{Change, Created, Outcome},
        detail::SkillDetailModel,
    },
    ui::{Checkbox, Dialog, InputEvent, InputState},
    views::collections::{filter, Choice, Picks},
};
use gpui::{App, Task};
use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};
const KEY: &str = "collection-picker";

struct Pick {
    model: Entity<CollectionsModel>,
    detail: Option<Entity<SkillDetailModel>>,
    binding: (String, u64),
    picker: Picker,
    input: Entity<InputState>,
    picks: Picks,
    choices: Arc<Vec<Choice>>,
    shown: Vec<usize>,
    rows: FixedRows,
    scroll: VirtualListScrollHandle,
    locked: Rc<Cell<bool>>,
    loading: Option<Task<()>>,
    search: Option<Task<()>>,
    failed: bool,
    error: Option<gpui::SharedString>,
}

pub(super) fn open(
    model: Entity<CollectionsModel>,
    picker: Picker,
    detail: Option<Entity<SkillDetailModel>>,
    w: &mut Window,
    cx: &mut App,
) {
    let m = model.read(cx);
    if !m.live(cx) || m.busy {
        return;
    }
    let target = m.target.clone();
    let binding = m.binding();
    let skills = matches!(picker, Picker::Skills(_));
    let title = t(if skills { sp::title } else { cp::title });
    let locked = Rc::new(Cell::new(false));
    let input = ui::input_state(t(sp::searchPlaceholder), w, cx);
    let body = cx.new(|cx: &mut Context<Pick>| {
        cx.observe_in(&target, w, |this, t, w, cx| {
            if this.binding.0 != t.read(cx).state().active().id {
                this.locked.set(false);
                ui::close_dialog(KEY, w, cx);
            }
        })
        .detach();
        cx.subscribe(&model, |this, _, _: &Created, cx| this.load(cx))
            .detach();
        cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter(true, cx);
            }
        })
        .detach();
        let mut view = Pick {
            model,
            detail,
            binding,
            picker,
            input: input.clone(),
            picks: Picks::default(),
            choices: Arc::default(),
            shown: vec![],
            rows: FixedRows::new(size::LIST_ROW),
            scroll: VirtualListScrollHandle::new(),
            locked: locked.clone(),
            loading: None,
            search: None,
            failed: false,
            error: None,
        };
        view.load(cx);
        view
    });
    Dialog::new(KEY, title)
        .width(crate::theme::tokens::palette::PALETTE_W)
        .body(body)
        .lock_while(locked)
        .open(w, cx);
    if skills {
        w.focus(&input.read(cx).focus_handle(cx), cx);
    }
}

impl Pick {
    fn load(&mut self, cx: &mut Context<Self>) {
        let task = self.model.read(cx).choices(self.picker.clone(), cx);
        self.search = None;
        self.failed = false;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                match result {
                    Ok(rows) => {
                        this.choices = Arc::new(rows);
                        this.filter(false, cx);
                    }
                    Err(()) => {
                        this.failed = true;
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }
    fn filter(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value().to_string();
        let choices = self.choices.clone();
        let skills = matches!(self.picker, Picker::Skills(_));
        let background = cx.background_executor().clone();
        self.search = Some(cx.spawn(async move |this, cx| {
            if debounce {
                background.timer(Duration::from_millis(30)).await;
            }
            let shown = background
                .spawn(async move { filter(&choices, &query, skills) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.search = None;
                this.shown = shown;
                this.scroll.set_offset(Default::default());
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.locked.get() || self.picks.is_empty() {
            return;
        }
        let pairs = self
            .picks
            .ids()
            .into_iter()
            .map(|id| match &self.picker {
                Picker::Skills(c) => (c.clone(), id),
                Picker::Collections(s) => (id, s.clone()),
            })
            .collect();
        let task = self
            .model
            .update(cx, |m, cx| m.submit(Change::Add(pairs), &self.binding, cx));
        self.locked.set(true);
        self.error = None;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = match task {
                Some(task) => task.await,
                None => Err(()),
            };
            let _ = this.update_in(cx, |this, w, cx| this.finish(result, w, cx));
        })
        .detach();
    }
    fn finish(&mut self, result: Result<Outcome, ()>, w: &mut Window, cx: &mut Context<Self>) {
        self.locked.set(false);
        if let Some(detail) = &self.detail {
            detail.update(cx, |m, cx| m.reload(cx));
        }
        match result {
            Ok(report) if report.failed.is_empty() => ui::close_dialog(KEY, w, cx),
            Ok(report) => {
                self.error = Some(t_with(
                    keys::batchInstall::succeeded,
                    &[
                        ("succeeded", &report.succeeded.to_string()),
                        ("failed", &report.failed.len().to_string()),
                    ],
                ));
                self.picks.clear();
                self.load(cx);
            }
            Err(()) => self.error = Some(t(keys::shell::operationFailed)),
        }
        cx.notify();
    }

    fn row(&self, i: usize, cx: &Context<Self>) -> Div {
        let Some(&index) = self.shown.get(i) else {
            return div();
        };
        let row = &self.choices[index];
        let owner = cx.entity().downgrade();
        let check = Checkbox::new(("choice", index), self.picks.checked(row))
            .label(row.name.clone())
            .disabled(row.locked || self.locked.get())
            .on_change(move |_, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if let Some(row) = this.choices.get(index) {
                        this.picks.toggle(row);
                    }
                    cx.notify();
                });
            });
        let mut line = div()
            .flex()
            .items_center()
            .h(size::LIST_ROW)
            .gap(spacing::SM)
            .child(
                ui::with_tooltip(("choice-name", index), row.name.clone().into(), check)
                    .debug_selector(move || format!("choice-{i}"))
                    .truncate(),
            );
        if row.locked {
            line = line.child(
                div()
                    .debug_selector(|| "already-member".into())
                    .flex_shrink_0()
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).muted)
                    .child(t(cp::alreadyMember)),
            );
        }
        line.child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_role(TextRole::Meta)
                .text_color(theme::tokens(cx).muted)
                .child(row.description.clone()),
        )
    }
}

impl Render for Pick {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.locked.get();
        let count = self.picks.len();
        let skills = matches!(self.picker, Picker::Skills(_));
        let mut body = div().flex().flex_col().gap(spacing::SM);
        if skills {
            body = body.child(ui::search_input("search", &self.input).disabled(busy));
            body = body.child(
                div()
                    .flex()
                    .gap(spacing::SM)
                    .child(
                        Button::new("all", t(keys::common::selectAllVisible))
                            .ghost()
                            .disabled(busy || self.search.is_some())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.picks.select_all(&this.choices, &this.shown);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("none", t(keys::common::deselectAll))
                            .ghost()
                            .disabled(busy || count == 0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.picks.clear();
                                cx.notify();
                            })),
                    ),
            );
        } else {
            body = body.child(
                div().debug_selector(|| "picker-create".into()).child(
                    Button::new("create", t(cp::createNew))
                        .full_width()
                        .icon(ui::IconName::Plus)
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, w, cx| {
                            Form::Edit(None).open(this.model.clone(), w, cx)
                        })),
                ),
            );
        }
        if self.failed {
            body = body.child(t(keys::shell::operationFailed)).child(
                Button::new("retry", t(keys::common::retry))
                    .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
            );
        } else if self.loading.is_some() || self.search.is_some() {
            body = body.child(t(keys::common::loading));
        } else if self.shown.is_empty() {
            let msg = if !skills {
                t(cp::noCollections)
            } else if self.choices.is_empty() {
                t(sp::noSkills)
            } else if self.input.read(cx).value().trim().is_empty() {
                t(sp::allAdded)
            } else {
                t_with(sp::noMatch, &[("query", &self.input.read(cx).value())])
            };
            body = body.child(msg);
        } else {
            let sizes = self.rows.sizes(self.shown.len());
            body = body.child(
                div()
                    .h(size::LIST_ROW * self.shown.len().min(6) as f32)
                    .child(
                        ui::virtual_list(cx.entity(), "choices", sizes, |this, range, _, cx| {
                            range.map(|i| this.row(i, cx)).collect()
                        })
                        .track_scroll(&self.scroll)
                        .size_full(),
                    ),
            );
        }
        if let Some(error) = &self.error {
            body = body.child(
                div()
                    .text_color(theme::tokens(cx).danger)
                    .child(error.clone()),
            );
        }
        let submit = Button::new(
            "submit",
            t_with(
                if skills { sp::addCount } else { cp::addCount },
                &[("count", &count.to_string())],
            ),
        )
        .primary()
        .disabled(count == 0 || self.loading.is_some() || self.failed)
        .loading(busy)
        .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)));
        body.child(
            div()
                .flex()
                .gap(spacing::SM)
                .justify_end()
                .child(
                    Button::new("cancel", t(keys::common::cancel))
                        .disabled(busy)
                        .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
                )
                .child(
                    div()
                        .debug_selector(|| "picker-submit".into())
                        .child(submit),
                ),
        )
    }
}
