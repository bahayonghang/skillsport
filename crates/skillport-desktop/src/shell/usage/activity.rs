use super::*;
use skillport_core::services::usage::aggregate::SkillUsageDetail;

impl Page {
    pub(super) fn recent(&self, page: &UsagePageSnapshot, cx: &Context<Self>) -> Div {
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
                .on_click(cx.listener(move |p, _, w, cx| {
                    p.recent_origin = Some(key);
                    p.model.update(cx, |m, cx| m.detail(skill.clone(), cx));
                    p.close.focus(w, cx);
                }));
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

    pub(super) fn providers(&self, page: &UsagePageSnapshot, cx: &Context<Self>) -> Div {
        let available = page.providers.iter().filter(|p| p.available).count();
        let total = page.providers.len();
        let summary = t_with(
            k::providerSummary,
            &[
                ("available", &available.to_string()),
                ("total", &total.to_string()),
            ],
        );
        let toggle = Button::new("usage-health-toggle", t(k::panels::providers))
            .ghost()
            .expanded(self.health)
            .icon(if self.health {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .on_click(cx.listener(|p, _, _, cx| {
                p.health = !p.health;
                cx.notify()
            }));
        let panel = stack().child(
            row()
                .flex_wrap()
                .child(div().debug_selector(|| "usage-health".into()).child(toggle))
                .child(muted(summary, cx)),
        );
        if !self.health {
            return panel;
        }
        panel.child(
            row()
                .flex_wrap()
                .children(page.providers.iter().enumerate().map(|(i, p)| {
                    let name = p.display_name.clone();
                    let value = if p.available {
                        p.call_count.to_string()
                    } else {
                        t(k::unavailable).to_string()
                    };
                    let button = Button::new(("provider", i), format!("{name} · {value}"))
                        .disabled(p.call_count == 0)
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.model.update(cx, |m, cx| m.select(Some(name.clone()), cx));
                        }));
                    div()
                        .debug_selector(move || format!("usage-provider-{i}"))
                        .child(button)
                })),
        )
    }

    pub(super) fn breakdown(&self, d: &SkillUsageDetail, cx: &Context<Self>) -> Div {
        let metric = d
            .static_token_estimate
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into());
        let mut info = row().flex_1().flex_wrap().child(muted(
            format!("{} · {}", t(k::detail::staticEstimate), metric),
            cx,
        ));
        if let Some(id) = &d.resolved_skill_id {
            info = info.child(self.open_button(id, &d.skill, "detail-open".into(), cx))
        }
        let mut projects = stack()
            .flex_1()
            .child(info)
            .child(heading(t(k::detail::projects)));
        let n = d.by_project.len();
        if n > 0 {
            let h = size::LIST_ROW;
            let list = ui::virtual_list(
                cx.entity(),
                "usage-projects",
                ui::FixedRows::new(h).sizes(n),
                move |p, range, _, cx| {
                    let Some((_, Some(Ok(data)))) = &p.model.read(cx).detail else {
                        return vec![];
                    };
                    data.by_project[range.clone()]
                        .iter()
                        .zip(range)
                        .map(|(item, i)| {
                            row()
                                .debug_selector(move || format!("usage-project-{i}"))
                                .h(h)
                                .child(
                                    div()
                                        .truncate()
                                        .flex_1()
                                        .child(view::project_name(&item.project).to_owned()),
                                )
                                .child(muted(
                                    format!(
                                        "{} {} · {} {}",
                                        item.count,
                                        t(k::callsShort),
                                        item.sessions,
                                        t(k::sessionsShort)
                                    ),
                                    cx,
                                ))
                        })
                        .collect()
                },
            )
            .size_full();
            projects = projects.child(
                div()
                    .debug_selector(|| "usage-projects".into())
                    .h(h * n.min(3) as f32)
                    .child(list),
            )
        }
        let activity = stack()
            .child(heading(t(k::detail::activity)))
            .child(self.compact.draw(true, cx));
        if self.width >= size::DETAIL_SPLIT {
            row().gap(spacing::XL).child(activity).child(projects)
        } else {
            stack().child(activity).child(projects)
        }
    }
}
