//! The page from top to bottom: header, notice, figures, platforms, tabs and
//! the main area. The main area takes the height that is left: the list, and
//! beside it the activity or the open detail, scroll in there. Only a window
//! too short for what they keep in sight, or one so narrow that the activity
//! goes below the list, scrolls the page.

use super::*;
use crate::i18n::Key;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Ranking,
    Unused,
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
    /// The card around the open tab's list. It measures the room for the list
    /// ([`Page::list_width`]), which is known only after layout: a change draws
    /// the page once more.
    pub(super) fn list_card(&self, list: Div, cx: &Context<Self>) -> Div {
        let (page, known) = (cx.weak_entity(), self.list_width);
        let measure = gpui::canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                if width != known {
                    cx.defer(move |cx| {
                        page.update(cx, |p, cx| {
                            p.list_width = width;
                            cx.notify()
                        })
                        .ok();
                    })
                }
            },
            |_, _, _, _| {},
        );
        card(cx)
            .debug_selector(|| "usage-list".into())
            .flex_1()
            .child(
                list.relative()
                    .flex_1()
                    .child(measure.absolute().top_0().left_0().size_full()),
            )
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

    /// Scrolls the page until the list is in sight, for a keyboard that moves
    /// in a list the window shows only a part of.
    pub(super) fn reveal(&self, list: &VirtualListScrollHandle) {
        let (page, list) = (self.page_scroll.bounds(), list.bounds());
        let above = page.top() - list.top();
        let below = list.bottom() - page.bottom();
        let by = if above > Pixels::ZERO {
            above
        } else {
            -below.max(Pixels::ZERO).min(-above)
        };
        if by != Pixels::ZERO && list.size.height > Pixels::ZERO {
            let at = self.page_scroll.offset();
            self.page_scroll.set_offset(Point::new(at.x, at.y + by));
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

    fn tabs(&self, cx: &Context<Self>) -> Div {
        // The count of what the tab holds, whatever its filters show of it.
        let label = |key, count: Option<usize>| match count {
            Some(count) => format!("{} {}", t(key), view::grouped(count as i64)).into(),
            None => t(key),
        };
        let ranked = self.snapshot.as_ref().map(|p| p.overview.top_skills.len());
        let page = cx.entity();
        let tabs = Segmented::tabs("usage-tabs", t(k::tabs::label))
            .items([
                label(k::tabs::ranking, ranked),
                label(k::tabs::unused, self.unused_total(cx)),
            ])
            .selected(self.tab as usize)
            .on_change(move |i, _, cx| {
                page.update(cx, |p, cx| {
                    p.tab = [Tab::Ranking, Tab::Unused][i];
                    cx.notify()
                })
            });
        let filters = match self.tab {
            Tab::Ranking => self.rank_filters(cx),
            Tab::Unused => self.unused_filters(cx),
        };
        row()
            .debug_selector(|| "usage-tabs".into())
            .flex_wrap()
            .justify_between()
            .child(tabs)
            .child(filters)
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

    /// Whether there is room for a column beside the list.
    pub(super) fn split(&self) -> bool {
        self.width >= geo::SPLIT_MIN_W
    }

    /// The width of that column. Below the list its cards span the page, and
    /// their content stays as wide as in the widest column.
    pub(super) fn aside_w(&self) -> Pixels {
        let page = self.width - spacing::PAGE * 2.;
        if self.split() {
            geo::aside_w(page)
        } else {
            page.min(geo::ASIDE_MAX_W)
        }
    }

    pub(super) fn frame(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let list = if self.failed(cx) {
            self.failure(cx)
        } else {
            match self.tab {
                Tab::Ranking => self.ranking(window, cx),
                Tab::Unused => self.unused_list(window, cx),
            }
        };
        let model = self.model.read(cx);
        let detail = model
            .detail
            .as_ref()
            .map(|(skill, data)| self.details(skill, data.as_ref(), cx));
        // Without a column beside the list the detail goes above the tabs.
        let (inside, above) = if self.split() {
            (detail, None)
        } else {
            (None, detail)
        };
        let aside = (!self.failed(cx)).then(|| self.aside(inside, cx));
        let (beside, below) = if self.split() {
            (aside, None)
        } else {
            (None, aside)
        };
        let main = row()
            .items_stretch()
            .flex_1()
            .gap(spacing::XL)
            .child(list)
            .children(beside.map(|aside| aside.flex_shrink_0().w(self.aside_w())));
        // As tall as the window, so that the list ends with it.
        let screen = stack()
            .min_h_full()
            .flex_shrink_0()
            .p(spacing::PAGE)
            .gap(spacing::XL)
            .children(self.notice(cx))
            .child(self.figures(cx))
            .child(self.sources(cx))
            .children(above)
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
                    .child(screen)
                    .children(
                        below
                            .map(|aside| aside.flex_shrink_0().px(spacing::PAGE).pb(spacing::PAGE)),
                    ),
            )
    }
}
