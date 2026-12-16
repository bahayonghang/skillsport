use gpui::{div, App, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _};
use gpui_component::chart::BarChart;

use crate::theme::{
    self,
    tokens::{dashboard as geo, radius, size, Tint, Tokens},
    typography::{TextRole, TypographyExt as _},
};

/// Opaque bar fill for one day in the 14-day Activity chart.
///
/// Active days use full emerald `accent`; zero-count days use the lowest
/// non-zero accent tint composited onto `chart_canvas` so the baseline stub
/// remains subtly visible across all four material chains.
pub fn activity_bar_fill(count: u32, tokens: &Tokens) -> Tint {
    if count > 0 {
        tokens.accent
    } else {
        tokens.usage_levels()[1]
    }
}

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
        .min_length(f32::from(geo::ACTIVITY_BAR_MIN_H))
        .fill(move |day, _, _, _| Hsla::from(activity_bar_fill(day.1, &tokens)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_zero_day_stub_has_visible_height_and_distinct_opaque_fill() {
        assert!(f32::from(geo::ACTIVITY_BAR_MIN_H) >= 2.0);
        for tokens in [
            Tokens::light(),
            Tokens::dark(),
            Tokens::light().opaque(),
            Tokens::dark().opaque(),
        ] {
            let zero = activity_bar_fill(0, &tokens);
            let active = activity_bar_fill(4, &tokens);
            assert!(zero.is_opaque(), "zero-day stub fill must stay opaque");
            assert_eq!(active, tokens.accent);
            assert_ne!(zero, active);
            assert_ne!(zero, tokens.chart_canvas());
        }
    }
}
