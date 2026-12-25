//! 16 weeks of days, a week in each column: every day is a square that can be
//! pointed at, clicked and reached with the arrow keys.

use super::*;
use gpui::{canvas, fill, point, size, Bounds};
use skillport_core::services::usage::aggregate::DayCount;

const WEEKS: f32 = 16.;

/// Side of the square a day has when the chart is `width` wide.
fn step(compact: bool, width: Pixels) -> Pixels {
    let axis = if compact {
        Pixels::ZERO
    } else {
        geo::HEAT_AXIS_W
    };
    (width - axis) / WEEKS
}

/// Where day `i` goes in the grid, both to be painted and to be clicked. On
/// whole pixels, or some of the squares would come out blurred.
fn corner(step: Pixels, i: usize) -> Point<Pixels> {
    let at = |n: usize| (step * n as f32).round();
    point(at(i / 7), at(i % 7))
}

pub(super) fn compact_height(width: Pixels) -> Pixels {
    step(true, width) * 7.
}

/// Height of a chart that is not compact: the days, and a line each for the
/// months, the key and the day under the cursor.
pub(super) fn height(width: Pixels) -> Pixels {
    step(false, width) * 7. + (line(TextRole::Meta) + spacing::XS) * 3.
}

pub(super) struct Chart {
    days: Vec<DayCount>,
    levels: Arc<[usize]>,
    cursor: usize,
    pub(super) focus: FocusHandle,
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
    /// `today` is the last day that is shown, and where the cursor starts.
    pub(super) fn set(&mut self, days: &[DayCount], today: chrono::NaiveDate) {
        let days = view::until(days, today);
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
        self.cursor = days.len().saturating_sub(1);
    }
    pub(super) fn draw(&self, compact: bool, width: Pixels, cx: &Context<Page>) -> Div {
        if self.days.is_empty() {
            return muted(t(k::empty::noActivity), cx);
        }
        let step = step(compact, width);
        let tokens = theme::tokens(cx);
        let colors = tokens.usage_levels();
        let levels = self.levels.clone();
        let active = self.cursor;
        let focus = self.focus.clone();
        let paint = canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                for (i, &level) in levels.iter().enumerate() {
                    let origin = bounds.origin + corner(step, i);
                    let inset = size::FOCUS_RING;
                    if i == active && focus.is_focused(w) {
                        w.paint_quad(fill(
                            Bounds::new(origin, size(step, step)),
                            gpui::Hsla::from(tokens.ink),
                        ))
                    }
                    let side = step.floor() - inset * 2.;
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
                &[("date", &d.date), ("count", &view::grouped(d.count))],
            )
        };
        let day = &self.days[active];
        let readout = label(day);
        let debug = format!("{name}-readout-{}-{}", day.date, day.count);
        let cells = div()
            .id(SharedString::from(format!("{name}-chart")))
            .debug_selector(move || format!("{name}-chart"))
            .role(Role::Grid)
            .aria_label(format!("{} · {}", t(k::heatmap::ariaLabel), readout))
            .track_focus(&self.focus)
            .w(step * WEEKS)
            .h(step * 7.)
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
                let corner = corner(step, i);
                div()
                    .absolute()
                    .left(corner.x)
                    .top(corner.y)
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
                    .ml(geo::HEAT_AXIS_W)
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
            stack().gap_0().w(geo::HEAT_AXIS_W).children(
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
