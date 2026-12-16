use super::*;
use gpui::{DragMoveEvent, FocusHandle};

struct Resize;
impl Render for Resize {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

pub(super) struct Split {
    requested: Pixels,
    focus: FocusHandle,
}
impl Split {
    pub fn new(cx: &App) -> Self {
        Self {
            requested: size::SIDEBAR_W,
            focus: cx.focus_handle().tab_stop(true),
        }
    }
}

impl Page {
    fn max_list(&self) -> Pixels {
        (self.width - size::RULE_DETAIL_W - spacing::XXL)
            .clamp(size::RULE_LIST_MIN_W, size::SIDEBAR_MAX_W)
    }
    pub(super) fn list_width(&self) -> Pixels {
        self.split.requested.min(self.max_list())
    }
    fn resize(&mut self, w: Pixels, cx: &mut Context<Self>) {
        self.split.requested = w.clamp(size::RULE_LIST_MIN_W, self.max_list());
        cx.notify();
    }

    pub(super) fn splitter(&self, w: &Window, cx: &Context<Self>) -> AnyElement {
        let colors = theme::tokens(cx);
        let focused = ui::focus_visible(&self.split.focus, w);
        div()
            .id("rule-width")
            .debug_selector(|| "rules-split".into())
            .role(Role::Splitter)
            .aria_label(t(k::listTitle))
            .aria_orientation(gpui::accesskit::Orientation::Vertical)
            .aria_numeric_value(f32::from(self.list_width()) as f64)
            .aria_min_numeric_value(f32::from(size::RULE_LIST_MIN_W) as f64)
            .aria_max_numeric_value(f32::from(self.max_list()) as f64)
            .track_focus(&self.split.focus)
            .flex()
            .h_full()
            .w(size::SIDEBAR_RESIZE_HIT)
            .flex_shrink_0()
            .cursor_col_resize()
            .justify_center()
            .hover(move |s| s.bg(colors.selection))
            .on_key_down(cx.listener(|p, event: &KeyDownEvent, _, cx| {
                let step = match event.keystroke.key.as_str() {
                    "left" => -1.,
                    "right" => 1.,
                    _ => return,
                };
                p.resize(p.list_width() + size::SIDEBAR_RESIZE_STEP * step, cx);
                cx.stop_propagation();
            }))
            .on_drag(Resize, |_, _, _, cx| cx.new(|_| Resize))
            .child(div().w(size::SIDEBAR_RESIZE_LINE).h_full().bg(if focused {
                colors.accent
            } else {
                colors.divider
            }))
            .into_any_element()
    }

    pub(super) fn panes(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("rule-panes")
            .flex()
            .mx(spacing::LG)
            .pb(spacing::LG)
            .gap(spacing::SM)
            .flex_1()
            .min_h_0()
            .on_drag_move(cx.listener(|p, e: &DragMoveEvent<Resize>, _, cx| {
                p.resize(
                    e.event.position.x
                        - e.bounds.origin.x
                        - spacing::SM
                        - size::SIDEBAR_RESIZE_HIT / 2.,
                    cx,
                );
            }))
            .child(self.list(cx))
            .child(self.splitter(w, cx))
            .child(self.detail(w, cx))
            .into_any_element()
    }
}
