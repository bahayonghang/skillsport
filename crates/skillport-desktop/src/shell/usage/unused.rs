use super::*;
use gpui::AppContext as _;
use k::unused::{
    self as u,
    unlink::{self as reason, dialog as d},
};
use skillport_core::services::usage::aggregate::{UnusedSkillStatus as Status, UnusedSkillsReport};
use std::{cell::Cell, rc::Rc};
use view::{Lock, UnusedSort};

const ID: &str = "usage-unlink";

pub(super) struct Panel {
    report: Option<Arc<UnusedSkillsReport>>,
    filters: view::Unused,
    projection: view::Projection,
    scroll: VirtualListScrollHandle,
    /// The list, for a focus whose own place is on the other tab.
    pub(super) focus: FocusHandle,
}
impl Panel {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle(),
            report: None,
            filters: Default::default(),
            projection: Default::default(),
            scroll: VirtualListScrollHandle::new(),
        }
    }
    pub(super) fn update(&mut self, report: Option<Arc<UnusedSkillsReport>>) {
        if matches!((&self.report,&report),(Some(a),Some(b)) if Arc::ptr_eq(a,b)) {
            return;
        }
        self.report = report;
        self.rebuild()
    }
    fn rebuild(&mut self) {
        self.scroll = VirtualListScrollHandle::new();
        self.projection = self
            .report
            .as_ref()
            .map(|r| {
                self.filters
                    .project(r, chrono::Utc::now().timestamp_millis())
            })
            .unwrap_or_default();
    }
}
impl Page {
    /// Every skill that is unused for the chosen days, unless it is still
    /// being read.
    pub(super) fn unused_total(&self, cx: &App) -> Option<usize> {
        let read = self.unused.report.is_some() && !self.model.read(cx).unused_loading;
        read.then_some(self.unused.projection.total)
    }

    pub(super) fn unused_filters(&self, cx: &Context<Self>) -> Div {
        let filters = &self.unused.filters;
        let page = cx.entity();
        let days = [30, 60, 90];
        let threshold = Segmented::new("unused-threshold", t(u::threshold::label))
            .items(days.map(|n| t_count(u::threshold::days, n, &[])))
            .selected((filters.days / 30 - 1) as usize)
            .on_change(move |i, _, cx| {
                page.update(cx, |p, cx| {
                    p.unused.filters.days = days[i] as u32;
                    p.unused.rebuild();
                    cx.notify()
                })
            });
        let page = cx.entity();
        let modes = [None, Some(Status::NeverUsed), Some(Status::Stale)];
        let status = Segmented::new("unused-state", t(u::statusFilter::label))
            .items([
                t(u::statusFilter::all),
                t(u::statusFilter::never_used),
                t(u::statusFilter::stale),
            ])
            .selected(modes.iter().position(|s| *s == filters.status).unwrap_or(0))
            .on_change(move |i, _, cx| {
                page.update(cx, |p, cx| {
                    p.unused.filters.status = modes[i];
                    p.unused.rebuild();
                    cx.notify()
                })
            });
        row().flex_wrap().child(threshold).child(status)
    }

    fn unused_sort(&self, cx: &Context<Self>) -> Segmented {
        let page = cx.entity();
        Segmented::new("unused-sort", t(u::sort::label))
            .items([t(u::sort::idle), t(u::sort::size), t(u::sort::name)])
            .selected(self.unused.filters.sort as usize)
            .on_change(move |i, _, cx| {
                page.update(cx, |p, cx| {
                    p.unused.filters.sort =
                        [UnusedSort::Idle, UnusedSort::Size, UnusedSort::Name][i];
                    p.unused.rebuild();
                    cx.notify()
                })
            })
    }

    pub(super) fn unused_list(&self, window: &Window, cx: &Context<Self>) -> Div {
        let data = &self.unused.projection;
        let m = self.model.read(cx);
        let retry = |cx: &Context<Self>| {
            let button = Button::new("retry-unused", t(crate::i18n::keys::common::retry)).on_click(
                cx.listener(|p, _, _, cx| p.model.update(cx, |m, cx| m.read_unused(false, cx))),
            );
            div()
                .debug_selector(|| "usage-unused-retry".into())
                .child(button)
        };
        let filtered = self.unused.filters.status.is_some();
        let (note, rows) = if let (Some(error), None) = (&m.unused_error, &self.unused.report) {
            let state = ui::EmptyState::new("usage-unused-failed", t(k::loadFailed))
                .description(format_backend_error(error))
                .error(true)
                .action(retry(cx));
            (None, rows_area().child(message(state)))
        } else if self.unused_total(cx).is_none() {
            let rows = loading_rows("usage-unused-loading", window);
            (Some(t(u::loading)), rows)
        } else {
            let left = filtered.then(|| {
                t_count(
                    u::summaryFiltered,
                    data.count,
                    &[("total", &data.total.to_string())],
                )
            });
            let rows = if data.rows.is_empty() {
                let state = if data.total == 0 {
                    ui::EmptyState::new("usage-unused-empty", t(u::empty))
                } else {
                    ui::EmptyState::new("usage-unused-empty", t(k::empty::filteredTitle))
                        .description(t(u::filteredHint))
                };
                message(state)
            } else {
                let h = row_height();
                cover(
                    ui::virtual_list(
                        cx.entity(),
                        "usage-unused-list",
                        ui::FixedRows::new(h).sizes(data.rows.len()),
                        move |p, range, _, cx| range.map(|i| p.unused_row(i, h, cx)).collect(),
                    )
                    .track_scroll(&self.unused.scroll),
                )
            };
            let rows = rows_area()
                .debug_selector(|| "usage-unused-list".into())
                .child(rows);
            (left, rows)
        };
        let rows = rows
            .id("usage-unused")
            .role(Role::List)
            .aria_label(t(k::tabs::unused))
            .track_focus(&self.unused.focus);
        // A list that could not be read again after an unlink stays, as it was.
        let stale = m
            .unused_error
            .as_ref()
            .filter(|_| self.unused.report.is_some())
            .map(|error| {
                row()
                    .flex_wrap()
                    .child(
                        div()
                            .text_color(theme::tokens(cx).danger)
                            .child(format_backend_error(error)),
                    )
                    .child(retry(cx))
            });
        let heading = row()
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .children(note.map(|note| list_note(note, cx))),
            )
            .child(self.unused_sort(cx));
        self.list_card(
            Some(heading),
            stack().gap(spacing::MD).children(stale).child(rows),
            cx,
        )
    }

    fn unused_row(&self, index: usize, h: Pixels, cx: &Context<Self>) -> Div {
        let row_info = &self.unused.projection.rows[index];
        let item = row_info.entry(self.unused.report.as_ref().unwrap());
        let origin = row_info
            .agent
            .as_ref()
            .map(|id| t_with(u::groups::agentSection, &[("agent", id)]))
            .unwrap_or_else(|| t(u::groups::central));
        let state = match row_info.status {
            Status::NeverUsed => t(u::status::never_used),
            Status::Stale => t(u::status::stale),
        };
        let last = item
            .last_used_ms
            .map(time)
            .unwrap_or_else(|| t(u::never).to_string());
        let bytes = item
            .static_byte_count
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into());
        let size = t_with(
            crate::i18n::keys::skillsCli::detail::docBytes,
            &[("bytes", &bytes)],
        );
        let meta = format!(
            "{} · {} {} · {} · {}",
            origin,
            item.call_count,
            t(k::callsShort),
            last,
            size
        );
        let mut line = row()
            .h(h)
            .border_b_1()
            .border_color(theme::tokens(cx).divider)
            .debug_selector(move || format!("usage-unused-{index}"))
            .child(
                stack()
                    .gap_0()
                    .flex_1()
                    .child(
                        row()
                            .child(div().truncate().flex_1().child(item.name.clone()))
                            .child(status(item.match_status, cx)),
                    )
                    .child(muted(meta, cx).truncate()),
            )
            .child(muted(state, cx));
        if let Some(id) = &item.skill_id {
            line = line.child(self.open_button(
                id,
                &item.name,
                format!("usage-unused-open-{index}"),
                cx,
            ))
        }
        let disabled = item.agents.is_empty() && item.installs.is_empty();
        let label = if disabled {
            t(u::noAgents)
        } else {
            t_with(d::triggerLabel, &[("skill", &item.name)])
        };
        let unlink = IconButton::new(("unlink", index), IconName::Minus, label)
            .disabled(disabled)
            .on_click(cx.listener(move |p, _, w, cx| p.show_unlink(index, w, cx)));
        line.child(
            div()
                .debug_selector(move || format!("usage-unlink-{index}"))
                .child(unlink),
        )
    }
    fn show_unlink(&self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let item = self.unused.projection.rows[index].entry(self.unused.report.as_ref().unwrap());
        self.model.update(cx, |m, cx| m.open_unlink(item, cx));
        let model = self.model.clone();
        let locked = Rc::new(Cell::new(false));
        let guard = locked.clone();
        let body = cx.new(|cx: &mut Context<UnlinkBody>| {
            cx.observe_in(&model, w, move |_, m, w, cx| {
                if let Some(d) = &m.read(cx).dialog {
                    guard.set(d.busy());
                    cx.notify()
                } else {
                    guard.set(false);
                    ui::close_dialog(ID, w, cx)
                }
            })
            .detach();
            UnlinkBody(model.clone())
        });
        ui::Dialog::new(ID, t_with(d::title, &[("skill", &item.name)]))
            .alert(true)
            .lock_while(locked)
            .body(body)
            .on_close(move |_, cx| model.update(cx, |m, cx| m.dismiss(cx)))
            .open(w, cx)
    }
}

struct UnlinkBody(Entity<UsageModel>);
impl Render for UnlinkBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(dialog) = &self.0.read(cx).dialog else {
            return div();
        };
        let count = dialog.selected.len();
        let eligible = dialog
            .options
            .iter()
            .filter(|t| t.disabled.is_none())
            .count();
        let busy = dialog.busy();
        let all = self.0.clone();
        let select = ui::Checkbox::new("select-unlinks", count == eligible && eligible > 0)
            .label(t(d::selectAll))
            .disabled(busy || eligible == 0)
            .on_change(move |_, _, cx| all.update(cx, |m, cx| m.choose(None, cx)));
        let model = self.0.clone();
        let confirm = Button::new("confirm-unlinks", t_count(d::confirm, count, &[]))
            .destructive()
            .disabled(count == 0 || busy)
            .on_click(move |_, _, cx| model.update(cx, |m, cx| m.confirm(cx)));
        let actions = row()
            .justify_end()
            .child(
                Button::new("cancel-unlinks", t(d::cancel))
                    .disabled(busy)
                    .on_click(|_, w, cx| ui::close_dialog(ID, w, cx)),
            )
            .child(
                div()
                    .debug_selector(move || format!("usage-confirm-{count}"))
                    .child(confirm),
            );
        let options = stack()
            .id("unlink-options")
            .max_h(size::GALLERY_LIST_H)
            .overflow_y_scroll()
            .children(dialog.options.iter().enumerate().map(|(i, target)| {
                let model = self.0.clone();
                let id = &target.id;
                let pick = ui::Checkbox::new(("install", i), dialog.selected.contains(id))
                    .label(id.agent.clone())
                    .disabled(busy || target.disabled.is_some())
                    .on_change(move |_, _, cx| model.update(cx, |m, cx| m.choose(Some(i), cx)));
                let reason = target.disabled.map(|lock| {
                    t(match lock {
                        Lock::Pending => reason::disabledPendingRecovery,
                        Lock::Shared => reason::disabledSharedRoot,
                        Lock::ReadOnly => reason::disabledReadOnly,
                        Lock::Kind => reason::disabledSourceKind,
                        Lock::NoRow => reason::disabledNoRow,
                    })
                });
                stack()
                    .gap_0()
                    .flex_shrink_0()
                    .child(
                        row().child(pick).children(
                            dialog
                                .pending
                                .front()
                                .is_some_and(|first| first == id)
                                .then(ui::Spinner::new),
                        ),
                    )
                    .children(reason.map(|s| muted(s, cx)))
                    .children(dialog.errors.get(id).map(|e| {
                        div()
                            .text_color(theme::tokens(cx).danger)
                            .child(format_backend_error(e))
                    }))
            }));
        stack()
            .child(t(if dialog.central {
                d::descriptionCentral
            } else {
                d::descriptionPlatform
            }))
            .child(div().debug_selector(|| "usage-all".into()).child(select))
            .children((eligible == 0).then(|| muted(t(d::allDisabledTitle), cx)))
            .child(options)
            .child(actions)
    }
}
