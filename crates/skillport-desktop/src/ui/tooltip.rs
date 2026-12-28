//! The one flat tooltip (`DESIGN.md` "Do": high-coverage glass, 1 px border,
//! `.shadow_none()`). `Button::tooltip("…")` keeps the library `shadow_md`, so
//! this is the only place allowed to call `Tooltip::new`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use gpui_component::tooltip::Tooltip;

use super::OverlayLayer;
use crate::theme;
use crate::theme::tokens::{radius, size};

/// GPUI 的延迟提示只复查触发器矩形，鼠标按下也不会取消等待中的提示。
/// 以实际收到悬停事件的那一帧为准，不能用计时器到期时的栈顶认领它。
#[derive(Default)]
pub(super) struct HoverOwner {
    generation: u64,
    last_move: Rc<Cell<u64>>,
}

impl HoverOwner {
    pub(super) fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    pub(super) fn track(&self) -> Option<impl IntoElement> {
        let generation = self.generation;
        if self.last_move.get() == generation {
            return None;
        }
        let moved = self.last_move.clone();
        let held = self.last_move.clone();
        Some(
            gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    window.on_mouse_event(move |_: &gpui::MouseMoveEvent, phase, _, _| {
                        if phase.capture() {
                            moved.set(generation);
                        }
                    });
                    window.on_mouse_event(move |_: &gpui::LongPressEvent, phase, _, _| {
                        if phase.capture() {
                            held.set(generation);
                        }
                    });
                },
            )
            .absolute(),
        )
    }
}

struct FlatTooltipView {
    text: SharedString,
    inner: AnyView,
    owner: u64,
}

impl Render for FlatTooltipView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if OverlayLayer::of(window, cx)
            .is_some_and(|layer| layer.read(cx).hover.generation != self.owner)
        {
            return gpui::div();
        }
        let text = self.text.clone();
        gpui::div()
            .debug_selector(move || format!("flat-tooltip:{text}"))
            .child(self.inner.clone())
    }
}

/// Shared notice fill, 1 px edge, 4 px radius, no shadow.
pub fn flat_tooltip(text: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
    let tokens = theme::tokens(cx);
    let inner = Tooltip::new(text.clone())
        .bg(tokens.notice_surface())
        .text_color(tokens.ink)
        .border_1()
        .border_color(tokens.popup_edge())
        .rounded(radius::TOOLTIP)
        .max_w(size::TOOLTIP_MAX_W)
        .shadow_none()
        .build(window, cx);
    let owner =
        OverlayLayer::of(window, cx).map_or(0, |layer| layer.read(cx).hover.last_move.get());
    cx.new(|_| FlatTooltipView { text, inner, owner }).into()
}

/// Wrap `element` so hovering shows the flat tooltip. The wrapper also lets
/// a disabled control explain why it is disabled.
pub fn with_tooltip(
    id: impl Into<ElementId>,
    text: SharedString,
    element: impl IntoElement,
) -> Stateful<gpui::Div> {
    gpui::div()
        .id(id)
        .tooltip(move |window, cx| flat_tooltip(text.clone(), window, cx))
        .child(element)
}
