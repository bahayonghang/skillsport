use gpui::{div, App, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _};
use gpui_component::chart::BarChart;

use crate::theme::{
    self,
    tokens::{radius, size},
    typography::{TextRole, TypographyExt as _},
};

/// A single series of local calendar days, oldest first. Each value has
/// a text equivalent even if a zero-height bar can't be hovered.
///
/// Pass `interactive = false` while an enclosing scroll container is actively
/// animating so hover hitboxes and tooltip callbacks do not run on scroll frames.
pub fn activity_chart(
    days: Vec<(SharedString, u32, SharedString)>,
    accessibility_label: SharedString,
    interactive: bool,
    cx: &App,
) -> impl IntoElement {
    let tokens = theme::tokens(cx);
    let mut bars = BarChart::new(days)
        .id("dashboard-activity-chart")
        .accessibility_label(accessibility_label)
        .appear(false)
        .interactive(interactive)
        .band(|day| day.0.clone())
        .value(|day| day.1 as f32)
        .fill(move |_, _, _, _| Hsla::from(tokens.accent))
        .label_axis(false)
        .grid(false)
        .padding_inner(0.25)
        .corner_radii(radius::CHECK);
    if interactive {
        bars = bars.tooltip_content(|day, _, cx| {
            div()
                .text_role(TextRole::Body)
                .text_color(theme::tokens(cx).ink)
                .child(day.2.clone())
        });
    }
    div()
        .w_full()
        .h(size::ACTIVITY_PLOT_H)
        .bg(tokens.chart_canvas())
        .child(bars)
}
