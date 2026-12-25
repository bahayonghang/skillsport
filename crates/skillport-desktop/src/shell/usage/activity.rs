//! The last 16 weeks and the latest calls, in the height the main area has: in
//! the column next to the list, or in the list's place while their tab is open.
//! An open detail takes their place.

use super::*;

/// The most calls the core reports.
const RECENT_MAX: usize = 20;

/// One call: two lines and their padding, at any text size.
fn call_height() -> Pixels {
    (line(TextRole::Body) + line(TextRole::Meta) + spacing::SM + size::HAIRLINE).ceil()
}

impl Page {
    /// The keyboard came to the days, which may be out of sight.
    pub(super) fn chart_focused(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.handed_over) && w.last_input_was_keyboard() {
            self.sight = Some(Sight::Main);
            cx.notify()
        }
    }

    /// The keyboard came to a control of a call, which may be out of sight.
    pub(super) fn call_focused(&mut self, key: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self
            .snapshot
            .as_ref()
            .filter(|_| w.last_input_was_keyboard())
        else {
            return;
        };
        let mut keys = view::recent_keys(&page.recent).into_iter();
        if let Some(at) = keys.position(|other| other == key) {
            self.recent_scroll.scroll_to_item(at);
            self.reveal(self.recent_scroll.bounds());
            cx.notify()
        }
    }

    pub(super) fn aside(&self, cx: &Context<Self>) -> Div {
        let width = self.aside_w() - card_edges();
        let title = card_edges() + line(TextRole::Title) + spacing::MD;
        let heatmap = title + chart::height(width);
        let calls = title + call_height() * geo::RECENT_MIN_ROWS;
        let (cards, height) = if self.paired() {
            (row().items_stretch(), heatmap.max(calls))
        } else {
            (stack(), heatmap + spacing::XL + calls)
        };
        // The page is no shorter while a detail is open: a list beside it, which
        // is as tall as this column, must not move when one opens or closes.
        let column = cards
            .debug_selector(|| "usage-aside".into())
            .gap(spacing::XL)
            .min_h(height);
        if let Some((skill, data)) = &self.model.read(cx).detail {
            return column.child(self.details(skill, data.as_ref(), cx));
        }
        let heatmap = card(cx)
            .debug_selector(|| "usage-heatmap".into())
            .when(self.paired(), |card| card.w(self.aside_w()))
            .flex_shrink_0()
            .child(heading(t(k::panels::heatmap)));
        let (heatmap, title, calls) = match &self.snapshot {
            Some(page) => (
                heatmap.child(self.chart.draw(false, width, cx)),
                (!page.recent.is_empty())
                    .then(|| t_count(k::range::latestCalls, page.recent.len(), &[])),
                self.recent(page, cx),
            ),
            None => (
                heatmap.child(Skeleton::new(chart::height(width))),
                None,
                cover(ui::skeleton_rows(
                    "usage-recent-loading",
                    RECENT_MAX,
                    call_height(),
                ))
                .overflow_hidden()
                .into_any_element(),
            ),
        };
        let recent = card(cx)
            .debug_selector(|| "usage-recent".into())
            .flex_1()
            .child(
                row()
                    .flex_wrap()
                    .child(heading(t(k::panels::recent)))
                    .children(title.map(|title| {
                        spoken("usage-recent-count", Role::Label, title)
                            .text_role(TextRole::Meta)
                            .text_color(theme::tokens(cx).muted)
                    })),
            )
            // In the flow the calls would push the page down.
            .child(
                div()
                    .debug_selector(|| "usage-recent-calls".into())
                    .relative()
                    .flex_1()
                    .child(calls),
            );
        column.child(heatmap).child(recent)
    }

    fn recent(&self, page: &UsagePageSnapshot, cx: &Context<Self>) -> AnyElement {
        if page.recent.is_empty() {
            return spoken("usage-recent-empty", Role::Label, t(k::empty::noActivity))
                .text_role(TextRole::Meta)
                .text_color(theme::tokens(cx).muted)
                .into_any_element();
        }
        let keys = view::recent_keys(&page.recent);
        let calls = page.recent.iter().zip(keys).enumerate();
        scroll_area("usage-recent-list", &self.recent_scroll)
            .children(calls.map(|(i, (call, key))| self.recent_call(i, call, key, cx)))
            .into_any_element()
    }

    fn recent_call(&self, i: usize, call: &RecentSkillCall, key: u64, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let focus = &self.recent_focus[&key];
        let skill = call.skill.clone();
        let project = view::project_name(&call.project);
        let at = time(call.timestamp_ms);
        let label = SharedString::from(format!("{skill} · {project} · {} · {at}", call.source));
        // The time is always whole. The project gives way first, then the
        // platform.
        let place = row()
            .flex_1()
            .gap(spacing::XS)
            .overflow_hidden()
            .child(
                div()
                    .debug_selector(move || format!("recent-project-{i}"))
                    .min_w_0()
                    .truncate()
                    .child(project.to_owned()),
            )
            .child(
                div()
                    .debug_selector(move || format!("recent-source-{i}"))
                    .flex_shrink_0()
                    .max_w_full()
                    .truncate()
                    .child(format!("· {}", call.source)),
            );
        let facts = row()
            .text_role(TextRole::Meta)
            .text_color(tokens.muted)
            .child(place)
            .child(
                div()
                    .debug_selector(move || format!("recent-time-{i}"))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(at),
            );
        let trigger = stack()
            .gap_0()
            .justify_center()
            .size_full()
            .px(spacing::XS)
            .id(("usage-recent", key as usize))
            .debug_selector(move || format!("usage-recent-{i}"))
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus.call)
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(move |s| s.bg(tokens.hover))
            .focus(move |s| s.shadow(ui::ring(tokens.accent)))
            .child(
                row()
                    .child(div().flex_1().truncate().child(skill.clone()))
                    .child(status(call.match_status, cx)),
            )
            .child(facts)
            .on_click(
                cx.listener(move |p, _, w, cx| p.open_detail(skill.clone(), Some(key), w, cx)),
            );
        let open = match &call.resolved_skill_id {
            Some(id) => {
                let tag = format!("recent-open-{i}");
                self.open_button(id, &call.skill, tag, Some(&focus.open), cx)
            }
            // The times stay in one column.
            None => div().w(size::CONTROL_H),
        };
        row()
            .h(call_height())
            .flex_shrink_0()
            .border_b_1()
            .border_color(tokens.divider)
            .child(
                ui::with_tooltip(("recent-tip", i), label, trigger)
                    .min_w_0()
                    .flex_1()
                    .h_full(),
            )
            .child(open.flex_shrink_0())
    }
}
