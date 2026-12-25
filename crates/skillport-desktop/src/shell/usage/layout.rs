//! The page from top to bottom: header, notice, figures, platforms, tabs and
//! the main area. The main area takes the height that is left: the list, and
//! beside it the activity or the open detail, scroll in there. A narrow page
//! shows one of the three at a time ([`Pane`]). Only a window too short for
//! what they keep in sight scrolls the page.

use super::*;
use crate::i18n::Key;
use gpui::Bounds;

/// The tabs with a list. The third one, for the activity, exists only while
/// there is no room for it beside them ([`Page::activity`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Ranking,
    Unused,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    /// Of the open [`Tab`].
    List,
    Activity,
    /// Of the skill that was opened, for as long as it is.
    Detail,
}

/// What a choice brings into the part of the page that the window shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Sight {
    Tabs,
    Main,
}

/// Room for the rows of a list: what its card has left. The rows go into a
/// `cover`, because in the flow ten thousand of them would push the page down.
pub(super) fn rows_area() -> Div {
    div()
        .relative()
        .flex_1()
        .min_h(table::row_height() * geo::LIST_MIN_ROWS)
}

pub(super) fn cover(rows: impl IntoElement) -> Div {
    div().absolute().size_full().child(rows)
}

/// A sentence in the middle of an area without rows.
pub(super) fn message(state: ui::EmptyState) -> Div {
    cover(state).flex().flex_col().justify_center()
}

/// What the filters left of the open tab's count, for in front of them.
pub(super) fn list_note(key: Key, left: usize, total: usize, cx: &App) -> Stateful<Div> {
    let [left, total] = [left, total].map(|n| view::grouped(n as i64));
    let note = t_with(key, &[("count", &left), ("total", &total)]);
    spoken("usage-list-note", Role::Status, note)
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
}

impl Page {
    /// The card around the open tab's list.
    pub(super) fn list_card(&self, list: Div, cx: &Context<Self>) -> Div {
        card(cx)
            .debug_selector(|| "usage-list".into())
            .flex_1()
            .child(list.flex_1())
    }

    /// The width the card has for the list.
    pub(super) fn list_width(&self) -> Pixels {
        let column = if self.split() {
            self.aside_w() + spacing::XL
        } else {
            Pixels::ZERO
        };
        // The workspace starts with a line.
        self.content_width() - size::HAIRLINE - column - card_edges()
    }

    /// The `count` rows of a table, of which only those in sight exist. `draw`
    /// gets the number of a row and the height they all have.
    pub(super) fn rows(
        &mut self,
        id: &'static str,
        count: usize,
        scroll: &VirtualListScrollHandle,
        draw: impl Fn(&Self, usize, Pixels, &Window, &Context<Self>) -> Div + 'static,
        cx: &Context<Self>,
    ) -> Div {
        let h = table::row_height();
        if self.fixed.height() != h {
            self.fixed = ui::FixedRows::new(h)
        }
        cover(
            ui::virtual_list(
                cx.entity(),
                id,
                self.fixed.sizes(count),
                move |p, range, w, cx| range.map(|i| draw(p, i, h, w, cx)).collect(),
            )
            .track_scroll(scroll),
        )
    }

    /// Scrolls the page until `area` is in sight, or from its top on what the
    /// window has room for.
    pub(super) fn reveal(&self, area: Bounds<Pixels>) {
        let page = self.page_scroll.bounds();
        let above = page.top() - area.top();
        let below = area.bottom() - page.bottom();
        let by = if above > Pixels::ZERO {
            above
        } else {
            -below.max(Pixels::ZERO).min(-above)
        };
        if by != Pixels::ZERO && area.size.height > Pixels::ZERO {
            let at = self.page_scroll.offset();
            self.page_scroll.set_offset(Point::new(at.x, at.y + by));
        }
    }

    /// Goes into the element that is `what`: if the page is to scroll there, it
    /// does so when the element has its place.
    fn sighted(&self, what: Sight, cx: &Context<Self>) -> Option<impl IntoElement> {
        let page = cx.weak_entity();
        let measure = move |place, _: &mut Window, cx: &mut App| {
            cx.defer(move |cx| {
                page.update(cx, |p, cx| {
                    p.sight = None;
                    p.reveal(place);
                    cx.notify()
                })
                .ok();
            })
        };
        (self.sight == Some(what)).then(|| {
            gpui::canvas(measure, |_, _, _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full()
        })
    }

    /// The list is back, where it was before the detail took its place.
    pub(super) fn uncover_list(&mut self) {
        if let Some(at) = self.list_at.take() {
            self.page_scroll.set_offset(at);
        }
    }

    fn header(&self, cx: &Context<Self>) -> PageHeader {
        let model = self.model.read(cx);
        let scan = self.snapshot.as_ref().and_then(|p| p.overview.last_scan_ms);
        let freshness = if model.refreshing {
            t(k::scanning)
        } else if model.scanning {
            t(k::scanningBackground)
        } else if let Some(ms) = scan {
            t_with(k::lastRefreshed, &[("time", &time(ms))])
        } else {
            t(k::neverRefreshed)
        };
        let target = self.target.read(cx).state().active();
        let scope = if target.kind == skillport_core::targets::TargetKind::Local {
            t(k::scope::local)
        } else {
            t_with(k::scope::remote, &[("label", &target.label)])
        };
        PageHeader::new("usage-header", t(k::title))
            .subtitle(format!("{scope} · {freshness}"))
            .action(
                div().debug_selector(|| "usage-refresh".into()).child(
                    Button::new("usage-refresh", t(k::refresh))
                        .icon(IconName::RefreshCw)
                        .disabled(model.refreshing)
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.model.update(cx, |m, cx| m.refresh(true, cx))
                        })),
                ),
            )
    }

    fn notice(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let model = self.model.read(cx);
        let tokens = theme::tokens(cx);
        let unreachable = model
            .scope
            .as_ref()
            .filter(|s| s.is_remote && !s.remote_reachable);
        let (role, color, text) = if let Some(scope) = unreachable {
            let key = if model.cached {
                k::remoteUnreachableCached
            } else {
                k::remoteUnreachableEmpty
            };
            let text = t_with(key, &[("host", &scope.label)]);
            (Role::Status, tokens.warning_text, text)
        } else if let Some(error) = &model.error {
            (Role::Alert, tokens.danger, format_backend_error(error))
        } else if model.cached {
            let text = t(k::showingCachedAfterError);
            (Role::Status, tokens.warning_text, text)
        } else {
            return None;
        };
        Some(spoken("usage-notice", role, text).text_color(color))
    }

    /// The calls, and next to them what they are spread over.
    fn figures(&self, cx: &Context<Self>) -> Div {
        let model = self.model.read(cx);
        let kpis = self.snapshot.as_ref().map(|p| &p.overview.kpis);
        let failed = self.failed(cx);
        let (spread, spread_over) = if model.source.is_none() {
            (k::kpi::sources, kpis.map(|m| m.unique_sources))
        } else {
            (k::kpi::sessions, kpis.map(|m| m.unique_sessions))
        };
        let tokens = theme::tokens(cx);
        let figure = |id: &'static str, role: TextRole, label, n: Option<i64>| {
            let label = t(label);
            let figure = row()
                .id(id)
                .debug_selector(move || id.into())
                .items_baseline()
                .gap(spacing::XS);
            let (figure, value) = match n {
                Some(n) => (
                    figure
                        .role(Role::Label)
                        .aria_value(format!("{} {label}", view::grouped(n))),
                    view::grouped(n).into_any_element(),
                ),
                None if failed => (figure, "—".into_any_element()),
                // On a blank line of the same text, to sit where it will.
                None => (
                    figure,
                    div()
                        .relative()
                        .w(size::STAT_TILE_SKELETON_W)
                        .child("\u{a0}")
                        .child(
                            cover(Skeleton::new(role.scaled_size() * role.line_height())).top_0(),
                        )
                        .into_any_element(),
                ),
            };
            figure
                .child(div().text_role(role).child(value))
                .child(muted(label, cx))
        };
        row()
            .debug_selector(|| "usage-figures".into())
            .flex_wrap()
            .items_baseline()
            .gap(spacing::LG)
            .child(figure(
                "usage-calls",
                TextRole::Display,
                k::kpi::calls,
                kpis.map(|m| m.total_calls),
            ))
            .children(
                [
                    (
                        "usage-projects-total",
                        k::kpi::projects,
                        kpis.map(|m| m.unique_projects),
                    ),
                    ("usage-spread", spread, spread_over),
                ]
                .map(|(id, label, n)| {
                    figure(id, TextRole::Meta, label, n).text_color(tokens.muted)
                }),
            )
            .child(
                spoken("usage-range", Role::Label, t(k::range::allRecorded))
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted),
            )
    }

    fn choose_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        // In the list's place it is part of the tab it was opened on.
        if self.pane(cx) == Pane::Detail {
            self.model.update(cx, |m, cx| m.close_detail(cx));
        }
        match i {
            0 => self.tab = Tab::Ranking,
            1 => self.tab = Tab::Unused,
            _ => {}
        }
        self.activity = i == 2;
        // The keyboard may have come to them from below.
        self.sight = Some(Sight::Tabs);
        cx.notify()
    }

    fn tabs(&self, cx: &Context<Self>) -> Div {
        // The count of what the tab holds, whatever its filters show of it.
        let label = |key, count: Option<usize>| match count {
            Some(count) => format!("{} {}", t(key), view::grouped(count as i64)).into(),
            None => t(key),
        };
        let ranked = self.snapshot.as_ref().map(|p| p.overview.top_skills.len());
        let page = cx.entity();
        let lists = [
            label(k::tabs::ranking, ranked),
            label(k::tabs::unused, self.unused_total(cx)),
        ];
        let activity = (!self.split()).then(|| t(k::tabs::activity));
        let tabs = Segmented::tabs("usage-tabs", t(k::tabs::label))
            .items(lists.into_iter().chain(activity))
            .selected(if self.activity && !self.split() {
                2
            } else {
                self.tab as usize
            })
            .wraps()
            .on_change(move |i, _, cx| page.update(cx, |p, cx| p.choose_tab(i, cx)));
        // They are about a list that is there.
        let filters = (self.pane(cx) == Pane::List).then(|| match self.tab {
            Tab::Ranking => self.rank_filters(cx),
            Tab::Unused => self.unused_filters(cx),
        });
        row()
            .debug_selector(|| "usage-tabs".into())
            .relative()
            .children(self.sighted(Sight::Tabs, cx))
            .flex_wrap()
            .justify_between()
            .child(tabs)
            .children(filters)
    }

    /// No snapshot, and none on its way.
    fn failed(&self, cx: &App) -> bool {
        self.snapshot.is_none() && self.model.read(cx).error.is_some()
    }

    fn failure(&self, cx: &Context<Self>) -> Div {
        let retry = Button::new("usage-retry", t(crate::i18n::keys::common::retry))
            .on_click(cx.listener(|p, _, _, cx| p.model.update(cx, |m, cx| m.refresh(true, cx))));
        let state = ui::EmptyState::new("usage-failed", t(k::loadFailed))
            .description(t(k::empty::placeholder))
            .error(true)
            .action(div().debug_selector(|| "usage-retry".into()).child(retry));
        card(cx)
            .debug_selector(|| "usage-list".into())
            .flex_1()
            .child(rows_area().child(message(state)))
    }

    fn content_width(&self) -> Pixels {
        self.width - spacing::PAGE * 2.
    }

    /// Whether there is room for a column beside the list.
    pub(super) fn split(&self) -> bool {
        self.content_width() >= geo::SPLIT_MIN_W
    }

    /// Whether what takes the list's place is wide enough for two parts next to
    /// each other, both at least as wide as the column.
    pub(super) fn paired(&self) -> bool {
        !self.split() && self.content_width() >= geo::ASIDE_MIN_W * 2. + spacing::XL
    }

    /// The width of a card with a heatmap: that of the column, or half of the
    /// list's place. Below each other the cards span the page, but the heatmap
    /// is no larger than in the widest column.
    pub(super) fn aside_w(&self) -> Pixels {
        let content = self.content_width();
        if self.split() {
            geo::aside_w(content)
        } else if self.paired() {
            ((content - spacing::XL) / 2.).floor()
        } else {
            content.min(geo::ASIDE_MAX_W)
        }
    }

    /// What is in the list's place.
    pub(super) fn pane(&self, cx: &App) -> Pane {
        if self.split() {
            Pane::List
        } else if self.model.read(cx).detail.is_some() {
            Pane::Detail
        } else if self.activity {
            Pane::Activity
        } else {
            Pane::List
        }
    }

    /// What decides which controls there are.
    pub(super) fn shape(&self, cx: &App) -> (Pixels, Pane, bool) {
        let detail = self.model.read(cx).detail.is_some();
        (self.width, self.pane(cx), detail)
    }

    /// The keyboard goes on in what is in the list's place.
    pub(super) fn focus_main(&self, w: &mut Window, cx: &mut Context<Self>) {
        let place = match (self.pane(cx), self.tab) {
            (Pane::Detail, _) => &self.close,
            (Pane::Activity, _) => &self.chart.focus,
            (Pane::List, Tab::Ranking) => &self.rank_focus,
            (Pane::List, Tab::Unused) => &self.unused.focus,
        };
        place.focus(w, cx)
    }

    /// The control that had the focus is gone: with its column or its tab as the
    /// window or the sidebar got another width, or with its detail or its row as
    /// a scan in the background no longer found the platform or the skill.
    pub(super) fn focus_lost(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let row = w.focus_lost_restore_target(cx).as_ref() == Some(&self.unused.focus);
        if self.visible && (self.moved || row) {
            self.handed_over = self.pane(cx) != Pane::Detail;
            self.focus_main(w, cx);
            // GPUI does not redraw for focus moved by a focus-lost listener.
            w.defer(cx, |w, _| w.refresh())
        }
    }

    pub(super) fn frame(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let pane = self.pane(cx);
        let shape = self.shape(cx);
        self.moved = std::mem::replace(&mut self.shape, shape) != shape;
        if pane != Pane::Detail {
            self.list_at = None;
        } else if self.list_at.is_none() {
            // The list may have been in sight only in part, at its end.
            self.list_at = Some(self.page_scroll.offset());
            self.sight = Some(Sight::Main);
        }
        let main = row()
            .relative()
            .children(self.sighted(Sight::Main, cx))
            .items_stretch()
            .flex_1()
            .gap(spacing::XL);
        let main = if self.failed(cx) {
            main.child(self.failure(cx))
        } else if pane != Pane::List {
            main.child(self.aside(cx).flex_1())
        } else {
            let list = match self.tab {
                Tab::Ranking => self.ranking(window, cx),
                Tab::Unused => self.unused_list(window, cx),
            };
            let column = self
                .split()
                .then(|| self.aside(cx).flex_shrink_0().w(self.aside_w()));
            main.child(list).children(column)
        };
        // As tall as the window, so that the list ends with it.
        let screen = stack()
            .min_h_full()
            .flex_shrink_0()
            .p(spacing::PAGE)
            .gap(spacing::XL)
            .children(self.notice(cx))
            .child(self.figures(cx))
            .child(self.sources(cx))
            .child(self.tabs(cx))
            .child(main);
        stack()
            .size_full()
            .gap_0()
            .text_color(theme::tokens(cx).ink)
            .text_role(TextRole::Body)
            .child(self.header(cx))
            .child(
                div()
                    .id("usage-scroll")
                    .debug_selector(|| "usage-scroll".into())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.page_scroll)
                    .child(screen),
            )
    }
}
