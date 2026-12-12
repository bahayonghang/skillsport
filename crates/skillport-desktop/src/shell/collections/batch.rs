use super::*;
use crate::{
    i18n::keys::batchInstall as strings,
    models::collections::{Change, Outcome},
    views::collections::{batch_targets, Choice, Picks},
};
use gpui::{App, SharedString};
use std::{cell::Cell, rc::Rc};
const KEY: &str = "collection-install";

struct Batch {
    model: Entity<CollectionsModel>,
    binding: (String, u64),
    collection: String,
    count: usize,
    targets: Vec<Choice>,
    picks: Picks,
    rows: FixedRows,
    scroll: VirtualListScrollHandle,
    locked: Rc<Cell<bool>>,
    cancel: gpui::FocusHandle,
    error: bool,
    report: Option<Outcome>,
}

pub(super) fn open(model: Entity<CollectionsModel>, w: &mut Window, cx: &mut App) {
    let m = model.read(cx);
    let Some(row) = m
        .rows
        .as_ref()
        .and_then(|rows| rows.iter().find(|r| Some(r.id.as_str()) == m.pane.id()))
    else {
        return;
    };
    let Some(data) = m.pane.data() else {
        return;
    };
    let count = data.cards.len();
    let title = t_with(strings::title, &[("name", &row.name)]);
    let collection = row.id.clone();
    let target = m.target.clone();
    let binding = m.binding();
    let platforms = m.platforms.read(cx);
    let targets = batch_targets(platforms.agents(), platforms.visibility());
    let mut picks = Picks::default();
    picks.select_all(&targets, &(0..targets.len()).collect::<Vec<_>>());
    let locked = Rc::new(Cell::new(false));
    let cancel = cx.focus_handle().tab_stop(true);
    let body = cx.new(|cx: &mut Context<Batch>| {
        cx.observe_in(&target, w, |this, t, w, cx| {
            if t.read(cx).state().active().id != this.binding.0 {
                this.locked.set(false);
                ui::close_dialog(KEY, w, cx);
            }
        })
        .detach();
        Batch {
            model,
            binding,
            collection,
            count,
            cancel: cancel.clone(),
            targets,
            picks,
            rows: FixedRows::new(size::LIST_ROW),
            scroll: VirtualListScrollHandle::new(),
            locked: locked.clone(),
            error: false,
            report: None,
        }
    });
    ui::Dialog::new(KEY, title)
        .width(theme::tokens::palette::PALETTE_W)
        .body(body)
        .lock_while(locked)
        .open(w, cx);
    cancel.focus(w, cx);
}

impl Batch {
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let agents = self.picks.platform_ids(&self.targets);
        if agents.is_empty() || self.locked.get() {
            return;
        }
        let change = Change::Install(self.collection.clone(), agents);
        let task = self
            .model
            .update(cx, |m, cx| m.submit(change, &self.binding, cx));
        self.locked.set(true);
        self.error = false;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = match task {
                Some(task) => task.await,
                None => Err(()),
            };
            let _ = this.update_in(cx, |this, w, cx| {
                this.locked.set(false);
                match result {
                    Ok(report) if report.failed.is_empty() => {
                        ui::close_dialog(KEY, w, cx);
                        ui::Toast::success(t_with(
                            keys::central::batchInstallSuccess,
                            &[
                                ("skillCount", &this.count.to_string()),
                                (
                                    "platformCount",
                                    &this.picks.platform_ids(&this.targets).len().to_string(),
                                ),
                            ],
                        ))
                        .push(w, cx);
                    }
                    Ok(report) => {
                        this.scroll.set_offset(Default::default());
                        this.report = Some(report);
                        this.cancel.focus(w, cx);
                    }
                    Err(()) => this.error = true,
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn row(&self, i: usize, cx: &Context<Self>) -> AnyElement {
        let mut line = div()
            .flex()
            .items_center()
            .h(size::LIST_ROW)
            .gap(spacing::SM);
        if let Some(report) = &self.report {
            return line
                .child(div().truncate().child(report.failed[i].clone()))
                .into_any_element();
        }
        let target = &self.targets[i];
        let tag = format!("batch-target-{}", target.id);
        let label: SharedString = if target.locked {
            t(keys::platformTargets::universalLabel)
        } else {
            target.name.clone().into()
        };
        let owner = cx.entity().downgrade();
        line = line.child(
            div().debug_selector(move || tag).child(
                ui::Checkbox::new(("batch", i), self.picks.checked(target))
                    .label(label)
                    .disabled(target.locked || self.locked.get())
                    .on_change(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.picks.toggle(&this.targets[i]);
                            cx.notify();
                        });
                    }),
            ),
        );
        if target.locked || !target.detected {
            line = line.child(
                div()
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).muted)
                    .child(t(if target.locked {
                        keys::platformTargets::alwaysIncluded
                    } else {
                        strings::notDetected
                    })),
            );
        }
        line.into_any_element()
    }
}

impl Render for Batch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div().flex().flex_col().gap(spacing::MD);
        let mut footer = div().flex().justify_end().gap(spacing::SM);
        let busy = self.locked.get();
        let len = if let Some(report) = &self.report {
            body = body.child(
                div()
                    .debug_selector(|| "batch-result".into())
                    .text_color(theme::tokens(cx).danger)
                    .child(t_with(
                        strings::succeeded,
                        &[
                            ("succeeded", &report.succeeded.to_string()),
                            ("failed", &report.failed.len().to_string()),
                        ],
                    )),
            );
            report.failed.len()
        } else {
            let local = self.model.read(cx).target.read(cx).state().active().kind
                == skillport_core::targets::TargetKind::Local;
            body = body.child(t_with(
                if local {
                    strings::desc
                } else {
                    keys::collection::remoteInstall
                },
                &[("count", &self.count.to_string())],
            ));
            if self.error {
                body = body.child(
                    div()
                        .text_color(theme::tokens(cx).danger)
                        .child(t(keys::shell::operationFailed)),
                );
            }
            if self.targets.is_empty() {
                body = body.child(t(strings::noPlatforms));
            }
            self.targets.len()
        };
        if len > 0 {
            let sizes = self.rows.sizes(len);
            body = body.child(
                div().h(size::LIST_ROW * len.min(6) as f32).child(
                    ui::virtual_list(cx.entity(), "batch-list", sizes, |this, range, _, cx| {
                        range.map(|i| this.row(i, cx)).collect()
                    })
                    .track_scroll(&self.scroll)
                    .size_full(),
                ),
            );
        }
        footer = footer.child(
            Button::new(
                "close",
                t(if self.report.is_some() {
                    strings::close
                } else {
                    strings::cancel
                }),
            )
            .track_focus(&self.cancel)
            .disabled(busy)
            .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
        );
        if self.report.is_none() {
            let selected = self.picks.platform_ids(&self.targets).len();
            footer = footer.child(
                div().debug_selector(|| "picker-submit".into()).child(
                    Button::new(
                        "install",
                        t_with(strings::install, &[("count", &selected.to_string())]),
                    )
                    .primary()
                    .loading(busy)
                    .disabled(selected == 0)
                    .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx))),
                ),
            );
        }
        body.child(footer)
    }
}
