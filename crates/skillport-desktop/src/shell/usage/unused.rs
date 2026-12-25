//! The skills nobody uses: columns, order, rows, and the dialog that unlinks one
//! of them.

use super::{
    table::{self, Column, Fitted, Table},
    *,
};
use gpui::AppContext as _;
use k::unused::{
    self as u,
    unlink::{self as reason, dialog as d},
};
use skillport_core::services::usage::aggregate::{
    UnusedSkillEntry, UnusedSkillStatus as Status, UnusedSkillsReport,
};
use std::{cell, rc::Rc};
use view::{Lock, UnusedRow, UnusedSort};

const ID: &str = "usage-unlink";

#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Skill,
    Source,
    Status,
    Calls,
    LastUsed,
}

static TABLE: Table<Cell, UnusedSort> = Table {
    id: "usage-unused",
    columns: &[
        Column::new(Cell::Skill, "skill", k::columns::skill, geo::NAME_MIN_W)
            .fills()
            .sorts(UnusedSort::Name),
        // Platforms the user added have names of any length.
        Column::new(Cell::Source, "source", u::columns::source, geo::SOURCE_W)
            .shortens()
            .sorts(UnusedSort::Source),
        Column::new(
            Cell::Status,
            "status",
            k::columns::status,
            geo::UNUSED_STATE_W,
        ),
        Column::new(Cell::Calls, "calls", u::columns::calls, geo::CALLS_W).end(),
        Column::new(
            Cell::LastUsed,
            "last-used",
            k::columns::lastUsed,
            geo::TIME_W,
        )
        .sorts(UnusedSort::Idle),
    ],
    spare: &[Cell::Calls, Cell::Status, Cell::Source, Cell::LastUsed],
    // Open, unlink.
    actions: 2,
};

/// The cells of a row as text.
fn figure(cell: Cell, row: &UnusedRow, skill: &UnusedSkillEntry) -> SharedString {
    match cell {
        Cell::Skill => skill.name.clone().into(),
        Cell::Source => match &row.agent {
            Some(platform) => platform.clone().into(),
            None => t(u::central),
        },
        Cell::Status => t(match row.status {
            Status::NeverUsed => u::status::never_used,
            Status::Stale => u::status::stale,
        }),
        Cell::Calls => view::grouped(skill.call_count).into(),
        Cell::LastUsed => match skill.last_used_ms {
            Some(ms) => time(ms).into(),
            None => t(u::never),
        },
    }
}

pub(super) struct Panel {
    report: Option<Arc<UnusedSkillsReport>>,
    filters: view::Unused,
    projection: view::Projection,
    scroll: VirtualListScrollHandle,
    /// The list. It takes the focus when the control that had it is gone, or is
    /// on the other tab.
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

    /// The keyboard came to a button of the list, which may be out of sight.
    pub(super) fn unused_focused(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // A press of the mouse is for a row in sight, which has to stay there.
        if !std::mem::take(&mut self.handed_over) && w.last_input_was_keyboard() {
            self.reveal(self.unused.scroll.bounds());
            cx.notify()
        }
    }

    /// The filters, and in front of them what they leave of the tab's count.
    pub(super) fn unused_filters(&self, cx: &Context<Self>) -> Div {
        let filters = &self.unused.filters;
        let note = self
            .unused_total(cx)
            .filter(|_| filters.status.is_some())
            .map(|total| list_note(u::summaryFiltered, self.unused.projection.count, total, cx));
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
        row()
            .flex_wrap()
            .children(note)
            .child(threshold)
            .child(status)
    }

    pub(super) fn unused_list(&mut self, window: &Window, cx: &Context<Self>) -> Div {
        let table = TABLE.fit(self.list_w());
        let page = cx.entity();
        let header = table.header(
            self.unused.filters.order,
            move |key, _, cx| {
                page.update(cx, |p, cx| {
                    p.unused.filters.order = p.unused.filters.order.click(key);
                    p.unused.rebuild();
                    cx.notify()
                })
            },
            cx,
        );
        let error = self.model.read(cx).unused_error.clone();
        let retry = |cx: &Context<Self>| {
            let button = Button::new("retry-unused", t(crate::i18n::keys::common::retry)).on_click(
                cx.listener(|p, _, _, cx| p.model.update(cx, |m, cx| m.read_unused(false, cx))),
            );
            div()
                .debug_selector(|| "usage-unused-retry".into())
                .child(button)
        };
        let failed = error.as_ref().filter(|_| self.unused.report.is_none());
        let (total, count) = (self.unused_total(cx), self.unused.projection.rows.len());
        let rows = if let Some(error) = failed {
            let state = ui::EmptyState::new("usage-unused-failed", t(k::loadFailed))
                .description(format_backend_error(error))
                .error(true)
                .action(retry(cx));
            rows_area().child(message(state))
        } else if let Some(total) = total {
            let rows = if count == 0 {
                let state = if total == 0 {
                    ui::EmptyState::new("usage-unused-empty", t(u::empty))
                } else {
                    ui::EmptyState::new("usage-unused-empty", t(k::empty::filteredTitle))
                        .description(t(u::filteredHint))
                };
                message(state)
            } else {
                self.rows(
                    "usage-unused-list",
                    count,
                    &self.unused.scroll.clone(),
                    move |p, i, h, _, cx| p.unused_row(&table, i, h, cx),
                    cx,
                )
            };
            rows_area()
                .debug_selector(|| "usage-unused-list".into())
                .child(rows)
        } else {
            table::loading("usage-unused-loading", window)
        };
        // The rows are no tab stops and show no focus, so the list does: above
        // them, or their lines would cut through the ring.
        let ring = ui::focus_visible(&self.unused.focus, window).then(|| {
            div()
                .debug_selector(|| "usage-unused-ring".into())
                .absolute()
                .inset_0()
                .rounded(radius::CONTROL)
                .shadow(ui::ring(theme::tokens(cx).accent))
        });
        let rows = rows
            .id("usage-unused")
            .role(Role::List)
            .aria_label(t(k::tabs::unused))
            .track_focus(&self.unused.focus)
            .children(ring);
        // A list that could not be read again after an unlink stays, as it was.
        let stale = error.filter(|_| self.unused.report.is_some()).map(|error| {
            row()
                .flex_wrap()
                .pb(spacing::MD)
                .child(
                    div()
                        .text_color(theme::tokens(cx).danger)
                        .child(format_backend_error(&error)),
                )
                .child(retry(cx))
        });
        self.list_card(
            stack().gap_0().children(stale).child(header).child(rows),
            cx,
        )
    }

    fn unused_row(
        &self,
        table: &Fitted<Cell, UnusedSort>,
        i: usize,
        h: Pixels,
        cx: &Context<Self>,
    ) -> Div {
        let Some(report) = &self.unused.report else {
            return div();
        };
        let rows = &self.unused.projection.rows;
        let (row, key) = (&rows[i], rows[i].key(report));
        let skill = row.entry(report);
        let text = |cell| figure(cell, row, skill);
        let cells = table
            .cells(i, |cell| match cell {
                Cell::Skill => div().truncate().child(text(cell)),
                Cell::Source => muted(text(cell), cx).truncate(),
                Cell::Status | Cell::Calls | Cell::LastUsed => muted(text(cell), cx),
            })
            .id(("usage-unused-row", i))
            .role(Role::ListItem)
            .aria_label(format!(
                "{} · {} · {} · {} {}",
                skill.name,
                text(Cell::Source),
                text(Cell::Status),
                text(Cell::Calls),
                t(k::callsShort)
            ))
            .aria_position_in_set(i + 1)
            .aria_size_of_set(rows.len());
        let tip = table.tip(&skill.name, |cell| Some(text(cell)));
        let cells =
            ui::with_tooltip(("usage-unused-tip", i), tip.join("\n").into(), cells).size_full();

        let open = skill.skill_id.as_deref().map(|id| {
            let target = SkillKey::central(id);
            let label = t_with(k::openSkillNamed, &[("skill", &skill.name)]);
            div()
                .debug_selector(move || format!("usage-unused-open-{i}"))
                .child(
                    IconButton::new(("usage-unused-open", key), IconName::ArrowRight, label)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(target.clone()))),
                )
                .into_any_element()
        });
        let disabled = skill.agents.is_empty() && skill.installs.is_empty();
        let label = if disabled {
            t(u::noAgents)
        } else {
            t_with(d::triggerLabel, &[("skill", &skill.name)])
        };
        let unlink = IconButton::new(("unlink", key), IconName::Minus, label)
            .disabled(disabled)
            .on_click(cx.listener(move |p, _, w, cx| p.show_unlink(key, w, cx)));
        let unlink = div()
            .debug_selector(move || format!("usage-unlink-{i}"))
            .child(unlink)
            .into_any_element();
        table
            .line(h, cells, [open, Some(unlink)], cx)
            .debug_selector(move || format!("usage-unused-{i}"))
    }

    /// The dialog for the row that was drawn with `key`. By the time of the
    /// click the page may have another report or order, so a place would not do.
    fn show_unlink(&self, key: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(report) = self.unused.report.clone() else {
            return;
        };
        let mut rows = self.unused.projection.rows.iter();
        let Some(row) = rows.find(|row| row.key(&report) == key) else {
            return;
        };
        let item = row.entry(&report);
        self.model.update(cx, |m, cx| m.open_unlink(item, cx));
        let (model, list) = (self.model.clone(), self.unused.focus.clone());
        let locked = Rc::new(cell::Cell::new(false));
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
            .on_close(move |w, cx| {
                // Without a cancel the list is being read again, and the button
                // that opened the dialog went with its rows.
                if model.read(cx).dialog.is_none() {
                    list.focus(w, cx)
                }
                model.update(cx, |m, cx| m.dismiss(cx))
            })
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
            .max_h(geo::UNLINK_LIST_MAX_H)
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
