use super::*;
use gpui::{canvas, fill, point, size, Bounds};
use skillport_core::services::usage::aggregate::DayCount;

pub(super) struct Chart {
    days: Vec<DayCount>,
    levels: Arc<[usize]>,
    cursor: usize,
    focus: FocusHandle,
}
impl Chart {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            days: vec![],
            levels: Arc::default(),
            cursor: 0,
            focus: cx.focus_handle().tab_stop(true),
        }
    }
    pub(super) fn set(&mut self, days: &[DayCount]) {
        if self
            .days
            .iter()
            .map(|d| (&d.date, d.count))
            .eq(days.iter().map(|d| (&d.date, d.count)))
        {
            return;
        }
        self.days = days.to_vec();
        self.levels = view::heat_levels(&days.iter().map(|d| d.count).collect::<Vec<_>>()).into();
        let today = chrono::Local::now().date_naive().to_string();
        self.cursor = days
            .iter()
            .position(|d| d.date == today)
            .unwrap_or_default();
    }
    pub(super) fn draw(&self, compact: bool, cx: &Context<Page>) -> Div {
        if self.days.is_empty() {
            return muted(t(k::empty::noActivity), cx);
        }
        let step = if compact { spacing::ROW_X } else { spacing::LG };
        let width = step * 16.;
        let height = step * 7.;
        let tokens = theme::tokens(cx);
        let colors = tokens.usage_levels();
        let levels = self.levels.clone();
        let active = self.cursor;
        let focus = self.focus.clone();
        let paint = canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                for (i, &level) in levels.iter().enumerate() {
                    let origin =
                        bounds.origin + point(step * (i / 7) as f32, step * (i % 7) as f32);
                    let inset = size::FOCUS_RING;
                    if i == active && focus.is_focused(w) {
                        w.paint_quad(fill(
                            Bounds::new(origin, size(step, step)),
                            gpui::Hsla::from(tokens.ink),
                        ))
                    }
                    let side = step - inset * 2.;
                    w.paint_quad(fill(
                        Bounds::new(origin + point(inset, inset), size(side, side)),
                        gpui::Hsla::from(colors[level]),
                    ));
                }
            },
        )
        .absolute()
        .size_full();
        let name = if compact { "usage-detail" } else { "usage" };
        let label = |d: &DayCount| {
            t_with(
                k::heatmap::cellLabel,
                &[("date", &d.date), ("count", &d.count.to_string())],
            )
        };
        let day = &self.days[active];
        let readout = label(day);
        let debug = format!("{name}-readout-{}-{}", day.date, day.count);
        let cells = div()
            .id(SharedString::from(format!("{name}-chart")))
            .role(Role::Grid)
            .aria_label(format!("{} · {}", t(k::heatmap::ariaLabel), readout))
            .track_focus(&self.focus)
            .w(width)
            .h(height)
            .relative()
            .bg(tokens.chart_canvas())
            .child(paint)
            .on_key_down(cx.listener(move |p, e: &KeyDownEvent, _, cx| {
                let chart = if compact {
                    &mut p.compact
                } else {
                    &mut p.chart
                };
                let end = chart.days.len().saturating_sub(1);
                let i = chart.cursor;
                chart.cursor = match e.keystroke.key.as_str() {
                    "right" => (i + 7).min(end),
                    "left" => i.saturating_sub(7),
                    "up" => i.saturating_sub(1),
                    "down" => (i + 1).min(end),
                    "home" => 0,
                    "end" => end,
                    _ => return,
                };
                cx.stop_propagation();
                cx.notify()
            }))
            .children(self.days.iter().enumerate().map(|(i, d)| {
                let text = label(d);
                let cell = div()
                    .id(i)
                    .role(Role::GridCell)
                    .aria_label(text.clone())
                    .size(step)
                    .debug_selector(move || format!("{name}-heat-{i}"))
                    .on_click(cx.listener(move |p, _, w, cx| {
                        let chart = if compact {
                            &mut p.compact
                        } else {
                            &mut p.chart
                        };
                        chart.cursor = i;
                        chart.focus.focus(w, cx);
                        cx.notify()
                    }));
                div()
                    .absolute()
                    .left(step * (i / 7) as f32)
                    .top(step * (i % 7) as f32)
                    .child(ui::with_tooltip(("heat-value", i), text, cell))
            }));
        let mut plot = stack().gap(spacing::XS);
        if !compact {
            let mut months = Vec::<(&str, usize)>::new();
            for day in self.days.iter().step_by(7) {
                let key = day.date.get(..7).unwrap_or("");
                if let Some((_, span)) = months.last_mut().filter(|(m, _)| *m == key) {
                    *span += 1
                } else {
                    months.push((key, 1))
                }
            }
            plot = plot.child(
                row()
                    .gap_0()
                    .ml(size::LIST_ROW)
                    .children(months.into_iter().map(|(key, weeks)| {
                        let text = if weeks < 2 {
                            String::new()
                        } else {
                            chrono::NaiveDate::parse_from_str(&format!("{key}-01"), "%Y-%m-%d")
                                .map(|d| {
                                    d.format(
                                        if crate::i18n::language() == crate::i18n::Language::Zh {
                                            "%m"
                                        } else {
                                            "%b"
                                        },
                                    )
                                    .to_string()
                                })
                                .unwrap_or_default()
                        };
                        muted(text, cx).w(step * weeks as f32).truncate()
                    })),
            );
        }
        let axis = (!compact).then(|| {
            stack().gap_0().w(size::LIST_ROW).children(
                t(k::heatmap::weekdays)
                    .split_whitespace()
                    .enumerate()
                    .filter(|(i, _)| i % 2 == 0)
                    .map(|(i, s)| muted(s.to_owned(), cx).h(if i == 6 { step } else { step * 2. })),
            )
        });
        plot = plot.child(row().gap_0().children(axis).child(cells));
        if !compact {
            plot = plot.child(
                row()
                    .child(muted(t(k::heatmap::less), cx))
                    .children(colors.map(|c| div().size(spacing::MD).bg(c)))
                    .child(muted(t(k::heatmap::more), cx)),
            )
        }
        plot.child(muted(readout, cx).debug_selector(move || debug.clone()))
    }
}
