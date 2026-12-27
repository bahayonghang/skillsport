//! The one flat tooltip (`DESIGN.md` "Do": high-coverage glass, 1 px border,
//! `.shadow_none()`). `Button::tooltip("…")` keeps the library `shadow_md`, so
//! this is the only place allowed to call `Tooltip::new`.

use gpui::{
    AnyView, App, AppContext as _, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use gpui_component::tooltip::Tooltip;

use crate::theme;
use crate::theme::tokens::{radius, size};

struct FlatTooltipView {
    text: SharedString,
    inner: AnyView,
}

impl Render for FlatTooltipView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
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
    cx.new(|_| FlatTooltipView { text, inner }).into()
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
