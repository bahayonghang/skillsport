use super::*;
use chrono::{DateTime, Local};
pub(super) fn status(value: &str) -> StatusChip {
    let (key, tone) = match value {
        "succeeded" => (k::status::succeeded, Tone::Success),
        "failed" => (k::status::failed, Tone::Danger),
        "partial" => (k::status::partial, Tone::Warning),
        "started" => (k::status::started, Tone::Info),
        "interrupted" => (k::status::interrupted, Tone::Warning),
        "cancelled" => (k::status::cancelled, Tone::Neutral),
        _ => (k::status::unknown, Tone::Neutral),
    };
    StatusChip::new(tone, t(key)).icon(tone.icon().or(Some(IconName::CircleX)))
}
pub(super) fn target(value: &str) -> SharedString {
    t(match value {
        "local" => k::targets::local,
        "ssh" => k::targets::ssh,
        "wsl" => k::targets::wsl,
        _ => k::targets::unknown,
    })
}
pub(super) fn origin(line: &RuntimeLogLine) -> StatusChip {
    let (key, tone, icon) = match line.event_source.as_deref() {
        Some("frontend") => (
            k::runtime::sources::frontend,
            Tone::Secondary,
            IconName::Settings,
        ),
        Some("backend") => (k::runtime::sources::backend, Tone::Info, IconName::Info),
        _ => (
            k::runtime::sources::legacy,
            Tone::Neutral,
            IconName::FileText,
        ),
    };
    StatusChip::new(tone, t(key)).icon(Some(icon))
}
fn cell(width: Pixels, child: impl IntoElement) -> Div {
    div()
        .w(width)
        .flex_shrink_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .child(child)
}
fn fill(child: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .child(child)
}
impl Page {
    pub(super) fn metrics(&self, s: &view::Summary, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let compact = self.width < size::DASHBOARD_SPLIT;
        let metrics = [
            (k::kpi::total, s.loaded.to_string()),
            (k::kpi::successRate, s.rate()),
            (k::kpi::failures, s.failures.to_string()),
            (k::kpi::avgDuration, view::duration(s.average())),
        ];
        let mut strip = row()
            .justify_between()
            .flex_shrink_0()
            .children(metrics.into_iter().map(|(key, value)| {
                column()
                    .gap(spacing::XS)
                    .min_w_0()
                    .child(
                        div()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.muted)
                            .text_ellipsis()
                            .child(t(key)),
                    )
                    .child(div().text_role(TextRole::Title).child(value))
            }));
        let mut activity = row().gap(spacing::XS);
        let high = s.activity.iter().map(|d| d.1).max().unwrap_or(0).max(1);
        for (i, (day, count)) in s.activity.iter().copied().enumerate() {
            let label = t_with(
                k::activity::dayLabel,
                &[
                    ("date", &format!("{day} UTC")),
                    ("count", &count.to_string()),
                ],
            );
            let selected = self.layer().read(cx).filter.utc_day == Some(day);
            let color = if selected {
                tokens.accent
            } else if count > 0 {
                tokens.accent_wash
            } else {
                tokens.hover
            };
            let field = div()
                .id(("logs-day", i))
                .tab_stop(true)
                .role(gpui::Role::Button)
                .aria_label(label.clone())
                .cursor_pointer()
                .flex()
                .items_end()
                .w(size::ICON)
                .h(size::BADGE_H)
                .rounded(radius::CHECK)
                .bg(color)
                .hover(move |s| s.bg(tokens.pressed))
                .focus(move |s| s.shadow(ui::ring(tokens.accent)))
                .on_click(cx.listener(move |page, _, w, cx| {
                    let mut filter = page.layer().read(cx).filter.clone();
                    filter.utc_day = (!selected).then_some(day);
                    filter.from.clear();
                    filter.to.clear();
                    page.apply(filter, w, cx);
                }))
                .child(
                    div()
                        .w_full()
                        .rounded(radius::CHECK)
                        .bg(tokens.accent)
                        .h(size::BADGE_H * (count as f32 / high as f32)),
                );
            activity = activity.child(ui::with_tooltip(("logs-day-tip", i), label, field));
        }
        let graph = column()
            .gap(spacing::XS)
            .child(
                row()
                    .justify_between()
                    .text_color(tokens.muted)
                    .text_role(TextRole::Meta)
                    .child(t(k::activity::title))
                    .child(format!(
                        "{} – {} UTC",
                        s.activity[0].0.format("%m-%d"),
                        s.activity[13].0.format("%m-%d")
                    )),
            )
            .child(activity);
        if compact {
            strip = strip.flex_wrap();
        }
        strip.child(graph)
    }
    fn cells(&self, entry: Option<&OperationLogEntry>, line: Option<&RuntimeLogLine>) -> Div {
        let wide = self.width >= size::DASHBOARD_SPLIT;
        let mut cells = row().px(spacing::MD).w_full().text_role(TextRole::Meta);
        if self.runtime {
            cells = cells.child(cell(
                size::CAPTION_W,
                line.map(|l| l.line_number.to_string())
                    .map(SharedString::from)
                    .unwrap_or_else(|| t(k::runtime::columns::line)),
            ));
            if wide {
                cells = cells.child(cell(
                    size::CAPTION_W * 1.5,
                    line.map(|l| display(l.level.as_deref().unwrap_or_default()))
                        .unwrap_or_else(|| t(k::columns::level)),
                ));
            }
            cells = cells.child(cell(
                size::LIST_ROW * 3.,
                line.map(|l| origin(l).into_any_element())
                    .unwrap_or_else(|| t(k::runtime::eventSourceLabel).into_any_element()),
            ));
            if wide {
                cells = cells.child(cell(
                    size::MENU_MIN_W,
                    line.map(|l| display(&l.source))
                        .unwrap_or_else(|| t(k::runtime::columns::source)),
                ));
            }
            return cells.child(fill(
                line.map(|l| display(&l.message))
                    .unwrap_or_else(|| t(k::runtime::columns::message)),
            ));
        }
        let time = entry
            .map(|r| {
                let day = t(match view::group(r, Local::now().date_naive()) {
                    view::Group::Today => k::groups::today,
                    view::Group::Yesterday => k::groups::yesterday,
                    view::Group::Earlier => k::groups::earlier,
                });
                r.created_at
                    .parse::<DateTime<Local>>()
                    .map(|d| {
                        if wide {
                            format!("{day}  {}", d.format("%m-%d %H:%M:%S"))
                        } else {
                            d.format("%m-%d %H:%M").to_string()
                        }
                    })
                    .unwrap_or_else(|_| "—".into())
                    .into()
            })
            .unwrap_or_else(|| t(k::columns::time));
        cells = cells.child(cell(
            if wide {
                size::SIDEBAR_MIN_W
            } else {
                size::LIST_ROW * 2.5
            },
            if let Some((item, (n, unit))) = entry.and_then(|r| {
                view::relative(&r.created_at, chrono::Utc::now()).map(|relative| (r, relative))
            }) {
                let unit = t(match unit {
                    view::Unit::Seconds => k::seconds,
                    view::Unit::Minutes => k::minutes,
                    view::Unit::Hours => k::hours,
                    view::Unit::Days => k::days,
                });
                let rel = t_with(
                    if n < 0 { k::past } else { k::future },
                    &[("n", &n.unsigned_abs().to_string()), ("unit", &unit)],
                );
                ui::with_tooltip(
                    SharedString::from(format!("time-{}", item.created_at)),
                    format!("{rel} · {}", item.created_at).into(),
                    time,
                )
                .into_any_element()
            } else {
                time.into_any_element()
            },
        ));
        if wide {
            cells = cells
                .child(cell(
                    size::CONTROL_H * 2.,
                    entry
                        .map(|e| display(&e.level))
                        .unwrap_or_else(|| t(k::columns::level)),
                ))
                .child(cell(
                    size::CONTROL_H * 2.,
                    entry
                        .map(|e| target(&e.target_kind))
                        .unwrap_or_else(|| t(k::columns::target)),
                ));
        }
        cells = cells.child(fill(
            entry
                .map(|e| display(&e.action))
                .unwrap_or_else(|| t(k::columns::action)),
        ));
        if wide {
            cells = cells.child(cell(
                size::LIST_ROW * 2.5,
                entry
                    .map(|e| view::duration(e.duration_ms.map(|v| v as f64)).into())
                    .unwrap_or_else(|| t(k::columns::duration)),
            ));
        }
        cells.child(cell(
            size::LIST_ROW * 3.,
            entry
                .map(|e| status(&e.status).into_any_element())
                .unwrap_or_else(|| t(k::columns::result).into_any_element()),
        ))
    }
    pub(super) fn headings(&self, cx: &App) -> Div {
        self.cells(None, None)
            .text_color(theme::tokens(cx).muted)
            .h(size::NAV_ROW)
            .flex_shrink_0()
    }
    pub(super) fn line(&self, index: usize, w: &Window, cx: &Context<Self>) -> AnyElement {
        let cells = match &self.layer().read(cx).rows {
            Rows::Operations { rows, .. } => self.cells(rows.get(index), None),
            Rows::Runtime { lines, .. } => self.cells(None, lines.get(index)),
        };
        let tokens = theme::tokens(cx);
        let tag = if self.runtime {
            "runtime-row"
        } else {
            "logs-row"
        };
        let mut wrapper = div()
            .id((tag, index))
            .debug_selector(move || format!("{tag}-{index}"))
            .flex()
            .items_center()
            .w_full()
            .h(self.sizes.height())
            .cursor_pointer()
            .border_t_1()
            .border_color(tokens.divider)
            .hover(move |s| s.bg(tokens.hover))
            .on_click(cx.listener(move |page, _, w, cx| page.open(index, w, cx)));
        if self.active == index && self.focus.is_focused(w) {
            wrapper = wrapper
                .bg(tokens.accent_wash)
                .shadow(ui::ring(tokens.accent));
        }
        wrapper.child(cells).into_any_element()
    }
    pub(super) fn footer(&self, data: &Layer, cx: &Context<Self>) -> Div {
        let count = data.rows.count();
        let mut strip = row()
            .flex_shrink_0()
            .h(size::CONTROL_H)
            .justify_between()
            .text_role(TextRole::Meta)
            .text_color(theme::tokens(cx).muted);
        if self.runtime {
            return strip.child(t_with(
                k::runtime::loadedWindow,
                &[
                    ("loaded", &count.to_string()),
                    ("total", &data.total.to_string()),
                    ("offset", &data.total.saturating_sub(count).to_string()),
                ],
            ));
        }
        strip = strip.child(t_count(k::kpi::basedOn, count, &[]));
        if data.total > count {
            strip.child(tagged(
                "logs-more",
                Button::new(
                    "logs-more",
                    t_with(
                        k::loadMore,
                        &[
                            ("loaded", &count.to_string()),
                            ("total", &data.total.to_string()),
                        ],
                    ),
                )
                .ghost()
                .disabled(data.loading())
                .on_click(cx.listener(|page, _, _, cx| {
                    page.layer().update(cx, Layer::more);
                })),
            ))
        } else {
            strip.child(tagged(
                "logs-all-loaded",
                t_with(k::allLoaded, &[("total", &data.total.to_string())]),
            ))
        }
    }
}
