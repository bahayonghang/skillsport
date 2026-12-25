//! The column next to the list: the last 16 weeks and the latest calls.

use super::*;

impl Page {
    pub(super) fn aside(&self, cx: &Context<Self>) -> Div {
        let heatmap = card(cx).child(heading(t(k::panels::heatmap)));
        let column = stack()
            .debug_selector(|| "usage-aside".into())
            .gap(spacing::XL);
        let Some(page) = &self.snapshot else {
            // Seven days, and a line each for the months, the key and the day.
            let line = TextRole::Meta.scaled_size() * TextRole::Meta.line_height();
            return column
                .child(heatmap.child(Skeleton::new(spacing::LG * 7. + (line + spacing::XS) * 3.)))
                .child(
                    card(cx)
                        .child(heading(t(k::panels::recent)))
                        .child(Skeleton::new(size::ACTIVITY_PLOT_H + spacing::LG)),
                );
        };
        column
            .child(heatmap.child(self.chart.draw(false, cx)))
            .child(self.recent(page, cx))
    }

    fn recent(&self, page: &UsagePageSnapshot, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let title = row()
            .flex_wrap()
            .child(heading(t(k::panels::recent)))
            .child(muted(t_count(k::range::latestCalls, 20, &[]), cx));
        let panel = card(cx).child(title);
        if page.recent.is_empty() {
            return panel.child(muted(t(k::empty::noActivity), cx));
        }
        let keys = view::recent_keys(&page.recent);
        let calls = page.recent.iter().enumerate().map(|(i, call)| {
            let key = keys[i];
            let focus = &self.recent_focus[&key];
            let skill = call.skill.clone();
            let label = format!(
                "{} · {} · {}",
                view::project_name(&call.project),
                call.source,
                time(call.timestamp_ms)
            );
            let name = format!("{} · {}", skill, label);
            let mut line = row()
                .flex_shrink_0()
                .border_b_1()
                .border_color(tokens.divider);
            let trigger = stack()
                .gap_0()
                .px(spacing::XS)
                .py(spacing::XS)
                .min_h(size::LIST_ROW)
                .flex_1()
                .id(("usage-recent", key as usize))
                .debug_selector(move || format!("usage-recent-{i}"))
                .role(Role::Button)
                .aria_label(name)
                .track_focus(focus)
                .rounded(radius::CONTROL)
                .cursor_pointer()
                .hover(move |s| s.bg(tokens.hover))
                .focus(move |s| s.shadow(ui::ring(tokens.accent)))
                .child(
                    row()
                        .child(div().flex_1().truncate().child(skill.clone()))
                        .child(status(call.match_status, cx)),
                )
                .child(muted(label, cx).truncate())
                .on_click(
                    cx.listener(move |p, _, w, cx| p.open_detail(skill.clone(), Some(key), w, cx)),
                );
            line = line.child(trigger);
            if let Some(id) = &call.resolved_skill_id {
                line = line.child(self.open_button(id, &call.skill, format!("recent-open-{i}"), cx))
            }
            line
        });
        panel.child(
            stack()
                .gap_0()
                .id("usage-recent-calls")
                .max_h(size::ACTIVITY_PLOT_H + spacing::LG)
                .overflow_y_scroll()
                .children(calls),
        )
    }
}
