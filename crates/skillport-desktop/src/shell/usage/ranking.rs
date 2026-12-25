//! The ranked skills: columns, order, keyboard and rows.

use super::{
    table::{self, Column, Fitted, Table},
    *,
};
use skillport_core::services::usage::aggregate::SkillUsageSummary;

#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Place,
    Skill,
    Status,
    Projects,
    Sessions,
    LastUsed,
    Share,
    Calls,
}

static TABLE: Table<Cell, Sort> = Table {
    id: "usage-rank",
    columns: &[
        Column::new(Cell::Place, "place", k::columns::place, geo::PLACE_W).end(),
        Column::new(Cell::Skill, "skill", k::columns::skill, geo::NAME_MIN_W)
            .fills()
            .sorts(Sort::Name),
        Column::new(Cell::Status, "status", k::columns::status, geo::STATUS_W),
        Column::new(
            Cell::Projects,
            "projects",
            k::columns::projects,
            geo::COUNT_W,
        )
        .end(),
        Column::new(
            Cell::Sessions,
            "sessions",
            k::columns::sessions,
            geo::COUNT_W,
        )
        .end(),
        Column::new(
            Cell::LastUsed,
            "last-used",
            k::columns::lastUsed,
            geo::TIME_W,
        )
        .sorts(Sort::Recent),
        Column::untitled(Cell::Share, "share", geo::SHARE_W),
        Column::new(Cell::Calls, "calls", k::columns::calls, geo::CALLS_W)
            .end()
            .sorts(Sort::Count),
    ],
    spare: &[
        Cell::Sessions,
        Cell::Projects,
        Cell::Share,
        Cell::Status,
        Cell::LastUsed,
    ],
    actions: 1,
};

/// The figures of a skill as text; its name and its bar have none.
fn figure(cell: Cell, skill: &SkillUsageSummary) -> Option<SharedString> {
    Some(match cell {
        Cell::Status => t(status_key(skill.match_status)),
        Cell::Projects => view::grouped(skill.projects).into(),
        Cell::Sessions => view::grouped(skill.sessions).into(),
        Cell::LastUsed => time(skill.last_used_ms).into(),
        Cell::Calls => view::grouped(skill.count).into(),
        Cell::Place | Cell::Skill | Cell::Share => return None,
    })
}

/// The whole name, what the columns have no room for, and the size estimate.
fn tip(table: &Fitted<Cell, Sort>, skill: &SkillUsageSummary) -> SharedString {
    let left_out = table
        .left_out()
        .filter_map(|column| Some((column.title()?, figure(column.id(), skill)?)))
        .map(|(title, figure)| format!("{title} {figure}"))
        .collect::<Vec<_>>();
    let mut lines = vec![skill.skill.clone()];
    if !left_out.is_empty() {
        lines.push(left_out.join(" · "));
    }
    match skill.static_token_estimate {
        Some(tokens) => {
            let count = view::grouped(tokens);
            lines.push(format!(
                "{} · {}",
                t(k::columns::estimate),
                t_with(k::tokenEstimate, &[("count", &count)])
            ));
            lines.push(t(k::staticEstimateTooltip).into());
        }
        None => lines.push(t(k::staticEstimateUnavailable).into()),
    }
    lines.join("\n").into()
}

/// The calls next to those of the most called skill of the platform.
fn share(index: usize, calls: i64, most: i64, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .w_full()
        .h(geo::SHARE_H)
        .rounded(radius::PILL)
        .overflow_hidden()
        .bg(tokens.pressed.over(tokens.chart_canvas()))
        .child(
            div()
                .debug_selector(move || format!("usage-share-{index}"))
                .h_full()
                .min_w(geo::SHARE_MIN_W)
                .w(gpui::relative(calls as f32 / most.max(1) as f32))
                .rounded(radius::PILL)
                .bg(tokens.accent),
        )
}

impl Page {
    /// For other skills: from the top, with no row in use.
    pub(super) fn reorder(&mut self) {
        let skills = self
            .snapshot
            .as_ref()
            .map_or(&[][..], |page| &page.overview.top_skills);
        self.rank = view::ranking(skills, self.filter, self.order);
        self.most = skills.iter().map(|skill| skill.count).max().unwrap_or(0);
        self.active = None;
        self.scroll = VirtualListScrollHandle::new();
    }

    /// For the same skills. The list starts at the top again, but the row in
    /// use stays with its skill for as long as the filter lets it through.
    fn rearrange(&mut self, cx: &mut Context<Self>) {
        let skill = self.active.map(|row| self.rank[row]);
        self.reorder();
        self.active = skill.and_then(|skill| self.rank.iter().position(|&i| i == skill));
        cx.notify()
    }

    /// The row the keyboard acts on: the one in use, or else the first.
    fn at(&self) -> usize {
        self.active.unwrap_or(0)
    }

    /// The keyboard came to the list, whose row in use may be out of sight.
    pub(super) fn ranking_focused(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // A press of the mouse is about to choose the row under it.
        if !w.last_input_was_keyboard() || self.rank.is_empty() {
            return;
        }
        self.show(self.at());
        cx.notify()
    }

    fn show(&mut self, row: usize) {
        self.active = Some(row);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        self.reveal(&self.scroll);
    }

    fn move_to(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.show(i);
        self.rank_focus.focus(w, cx);
        cx.notify()
    }

    /// Back to the row of `skill`, or to the list if a filter took it away.
    pub(super) fn focus_ranked(&mut self, skill: &str, w: &mut Window, cx: &mut Context<Self>) {
        let row = self.snapshot.as_ref().and_then(|page| {
            self.rank
                .iter()
                .position(|&i| page.overview.top_skills[i].skill == skill)
        });
        if let Some(i) = row {
            self.active = Some(i);
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        self.rank_focus.focus(w, cx);
        cx.notify()
    }

    fn select_rank(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.snapshot else { return };
        let skill = page.overview.top_skills[self.rank[i]].skill.clone();
        self.active = Some(i);
        self.open_detail(skill, None, w, cx);
    }

    fn tab(&mut self, backwards: bool, w: &mut Window, cx: &mut Context<Self>) {
        let on_open = self.rank_open.is_focused(w);
        let at = self.at();
        let Some(page) = &self.snapshot else { return };
        let can_open = |i: usize| {
            page.overview.top_skills[self.rank[i]]
                .resolved_skill_id
                .is_some()
        };
        if self.rank.is_empty() {
            if backwards {
                w.focus_prev(cx)
            } else {
                w.focus_next(cx)
            }
            return;
        }
        let (index, open) = match (backwards, on_open) {
            (true, true) => (at, false),
            (true, false) if at > 0 => (at - 1, can_open(at - 1)),
            (false, false) if can_open(at) => (at, true),
            (false, _) if at + 1 < self.rank.len() => (at + 1, false),
            _ => {
                if backwards {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
                return;
            }
        };
        cx.stop_propagation();
        self.move_to(index, w, cx);
        if open {
            self.rank_open.focus(w, cx)
        }
    }
    fn rank_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.rank.is_empty()
            || event.keystroke.modifiers.modified()
            || self.rank_open.is_focused(w)
        {
            return;
        }
        let last = self.rank.len() - 1;
        let next = match event.keystroke.key.as_str() {
            "up" => self.at().saturating_sub(1),
            "down" => (self.at() + 1).min(last),
            "home" => 0,
            "end" => last,
            "enter" | "space" => {
                cx.stop_propagation();
                self.select_rank(self.at(), w, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.move_to(next, w, cx)
    }

    /// The filter, and in front of it what it leaves of the tab's count.
    pub(super) fn rank_filters(&self, cx: &Context<Self>) -> Div {
        let total = self.snapshot.as_ref().map(|p| p.overview.top_skills.len());
        let left = total.filter(|_| self.filter != Filter::All).map(|total| {
            let total = total.to_string();
            t_count(k::rankingFiltered, self.rank.len(), &[("total", &total)])
        });
        let view = cx.entity();
        row()
            .flex_wrap()
            .children(left.map(|left| list_note(left, cx)))
            .child(
                Segmented::new("usage-matches", t(k::matchFilter::label))
                    .items([
                        t(k::matchFilter::all),
                        t(k::matchFilter::installed),
                        t(k::matchFilter::unlinked),
                    ])
                    .selected(self.filter as usize)
                    .on_change(move |i, _, cx| {
                        view.update(cx, |p, cx| {
                            p.filter = [Filter::All, Filter::Installed, Filter::Unlinked][i];
                            p.rearrange(cx)
                        })
                    }),
            )
    }

    pub(super) fn ranking(&mut self, window: &Window, cx: &Context<Self>) -> Div {
        let table = TABLE.fit(self.list_width);
        let page = cx.entity();
        let header = table.header(
            self.order,
            move |key, _, cx| {
                page.update(cx, |p, cx| {
                    p.order = p.order.click(key);
                    p.rearrange(cx)
                })
            },
            cx,
        );
        let content = stack().gap_0().child(header);
        let Some(page) = &self.snapshot else {
            let rows = table::loading("usage-loading", window);
            return self.list_card(None, content.child(rows), cx);
        };
        let total = page.overview.top_skills.len();
        let count = self.rank.len();
        let group = table::body()
            .id("usage-ranking")
            .debug_selector(|| "usage-ranking".into())
            .role(Role::List)
            .aria_label(t(k::tabs::ranking))
            .track_focus(&self.rank_focus)
            .key_context(RANKING)
            .on_action(cx.listener(|p, _: &NextTab, w, cx| p.tab(false, w, cx)))
            .on_action(cx.listener(|p, _: &PrevTab, w, cx| p.tab(true, w, cx)))
            .on_key_down(cx.listener(Self::rank_key));
        let rows = if count == 0 {
            let (title, hint) = if total == 0 {
                (k::empty::title, k::empty::noData)
            } else {
                (k::empty::filteredTitle, k::empty::filteredHint)
            };
            message(ui::EmptyState::new("usage-empty", t(title)).description(t(hint)))
        } else {
            let h = table::row_height();
            if self.fixed.height() != h {
                self.fixed = ui::FixedRows::new(h)
            }
            cover(
                ui::virtual_list(
                    cx.entity(),
                    "usage-ranking-list",
                    self.fixed.sizes(count),
                    move |p, range, w, cx| range.map(|i| p.rank_row(&table, i, h, w, cx)).collect(),
                )
                .track_scroll(&self.scroll),
            )
        };
        let rows = group.child(rows.debug_selector(move || format!("usage-size-{count}")));
        self.list_card(None, content.child(rows), cx)
    }

    fn rank_row(
        &self,
        table: &Fitted<Cell, Sort>,
        i: usize,
        h: Pixels,
        w: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let page = self.snapshot.as_ref().unwrap();
        let skill = &page.overview.top_skills[self.rank[i]];
        let tokens = theme::tokens(cx);
        let calls = view::grouped(skill.count);
        let mut cells = table
            .cells(i, |cell| match cell {
                Cell::Place => muted((i + 1).to_string(), cx),
                Cell::Skill => div().truncate().child(skill.skill.clone()),
                Cell::Status => status(skill.match_status, cx),
                Cell::Share => share(i, skill.count, self.most, cx),
                Cell::Calls => div().semibold().child(calls.clone()),
                Cell::Projects | Cell::Sessions | Cell::LastUsed => {
                    muted(figure(cell, skill).unwrap_or_default(), cx)
                }
            })
            .id(("usage-rank", i))
            .debug_selector(move || format!("usage-rank-{i}"))
            .role(Role::Button)
            .aria_label(format!("{} {calls} {}", skill.skill, t(k::callsShort)))
            .aria_position_in_set(i + 1)
            .aria_size_of_set(self.rank.len())
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(move |s| s.bg(tokens.hover))
            .on_click(cx.listener(move |p, _, w, cx| p.select_rank(i, w, cx)));
        let active = self.at() == i;
        if active {
            cells = cells.aria_active_descendant();
            if self.rank_focus.is_focused(w) {
                cells = cells.shadow(ui::ring(tokens.accent))
            }
        }
        let open = skill.resolved_skill_id.as_deref().map(|id| {
            let key = SkillKey::central(id);
            let button = IconButton::new(
                ("usage-open-rank", i),
                IconName::ArrowRight,
                t_with(k::openSkillNamed, &[("skill", &skill.skill)]),
            )
            .tab_stop(false)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(key.clone())));
            let button = if active {
                button.track_focus(&self.rank_open)
            } else {
                button
            };
            div()
                .debug_selector(move || format!("usage-open-{i}"))
                .child(button)
                .into_any_element()
        });
        let cells = ui::with_tooltip(("usage-tip", i), tip(table, skill), cells).size_full();
        table
            .line(h, cells, [open], cx)
            .debug_selector(move || format!("usage-rank-line-{i}"))
    }
}
