//! Update Center body composition. Session transitions stay in the parent.
use super::*;

/// Two-band body content for the fixed-height Update Center dialog:
/// fixed top strips and a flexible middle region. The pinned bottom action bar
/// is derived centrally from runtime state in `footer.rs`.
pub(super) struct BodyFrame {
    pub(super) top: Vec<gpui::AnyElement>,
    pub(super) middle: gpui::AnyElement,
}

impl BodyFrame {
    pub(super) fn scrollable(content: impl IntoElement) -> Self {
        Self {
            top: Vec::new(),
            middle: div()
                .id("center-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .px(spacing::XL)
                .py(spacing::MD)
                .child(content)
                .into_any_element(),
        }
    }
}

impl Render for Center {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut top: Vec<gpui::AnyElement> = Vec::new();
        let show_report =
            self.phase.shows_report() && self.pane == Pane::List && self.report.is_some();
        if show_report {
            top.push(self.result_summary(cx).into_any_element());
        }
        if let Some(err) = self.error.clone() {
            top.push(
                div()
                    .when(self.check && self.report.is_some(), |element| {
                        element.debug_selector(|| "update-recheck-required".into())
                    })
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).danger)
                    .child(err)
                    .into_any_element(),
            );
        }
        let frame = match self.phase {
            Phase::Waiting(_) => self
                .checking_frame(cx)
                .unwrap_or_else(|| BodyFrame::scrollable(self.progress(cx))),
            Phase::Reset(_) => BodyFrame::scrollable(self.reset_form(cx)),
            Phase::Check => BodyFrame::scrollable(self.check_form(window, cx)),
            Phase::Unavailable if !self.readback_pending() => BodyFrame::scrollable(tagged(
                "load",
                Button::new("load", t(keys::common::retry))
                    .disabled(self.is_locked())
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::Load, w, cx))),
            )),
            Phase::Summary | Phase::Unavailable => BodyFrame {
                top: Vec::new(),
                middle: div().flex_1().min_h_0().into_any_element(),
            },
            Phase::Inventory(_) | Phase::Confirm(_) => self.inventory_frame(window, cx),
        };
        top.extend(frame.top);
        let middle = if show_report && self.expanded {
            self.result_errors(window, cx).into_any_element()
        } else {
            frame.middle
        };
        // Scrolls only when the strips and the smallest list no longer fit together.
        let mut body = div()
            .id("center-body")
            .debug_selector(|| "center-body".into())
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_h_0()
            .track_scroll(self.result_view.body_scroll(self.expanded))
            .overflow_y_scroll();
        if !top.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .w_full()
                    .min_w_0()
                    .px(spacing::XL)
                    .pt(spacing::XS)
                    .pb(spacing::SM)
                    .gap(spacing::SM)
                    .children(top),
            );
        }
        div()
            .id("center")
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .track_focus(&self.focus)
            .child(body.child(middle))
            .children(self.footer(cx))
    }
}
