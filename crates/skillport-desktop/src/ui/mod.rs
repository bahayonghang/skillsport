//! Project wrappers around gpui-component (spec D4). Pages use these, never the
//! library components directly.
//!
//! Flyouts are self-drawn: opaque fill, 1 px border, no shadow. gpui-component
//! menus (`.dropdown_menu(..)` -> `PopupMenu`) and `Button::tooltip("..")` hard-code
//! shadows an outer style cannot clear, so they are not used.

use gpui::{
    px, AnyView, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_component::popover::Popover;
use gpui_component::tooltip::Tooltip;
use gpui_component::Selectable;

use crate::theme::{self, typography};

/// The one flat tooltip: opaque `flyout`, 1 px `border`, 4 px radius, no shadow.
/// This is the only place allowed to call `Tooltip::new`.
pub fn flat_tooltip(text: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
    let tokens = theme::tokens(cx);
    Tooltip::new(text)
        .bg(tokens.flyout)
        .text_color(tokens.ink)
        .border_1()
        .border_color(tokens.border)
        .rounded(px(4.))
        .shadow_none()
        .build(window, cx)
}

/// Click handler of a [`MenuItem`].
pub type MenuAction = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// One row of a [`flat_menu`].
pub struct MenuItem {
    pub id: ElementId,
    pub label: SharedString,
    pub on_click: MenuAction,
}

/// A self-drawn menu on `Popover::new(..).shadow_none()` with an opaque
/// `flyout` fill, 1 px border and 8 px radius.
pub fn flat_menu<T>(id: impl Into<ElementId>, trigger: T, items: Vec<MenuItem>) -> Popover
where
    T: Selectable + IntoElement + 'static,
{
    let items = std::rc::Rc::new(items);
    Popover::new(id)
        .trigger(trigger)
        .appearance(false)
        .content(move |_, _, cx| {
            let tokens = theme::tokens(cx);
            let popover = cx.entity();
            gpui::div()
                .id("flat-menu")
                .flex()
                .flex_col()
                .min_w(px(160.))
                .p(px(4.))
                .bg(tokens.flyout)
                .border_1()
                .border_color(tokens.border)
                .rounded(px(8.))
                .shadow_none()
                .children(items.iter().map(|item| {
                    let on_click = item.on_click.clone();
                    let popover = popover.clone();
                    gpui::div()
                        .id(item.id.clone())
                        .h(px(32.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(6.))
                        .text_size(typography::BODY)
                        .font_weight(typography::REGULAR)
                        .text_color(tokens.ink)
                        .hover(move |style| style.bg(tokens.hover))
                        .on_click(move |_, window, cx| {
                            popover.update(cx, |state, cx| state.dismiss(window, cx));
                            on_click(window, cx);
                        })
                        .child(item.label.clone())
                }))
        })
}

/// Wrap `element` so hovering shows the flat tooltip.
pub fn with_tooltip(
    id: impl Into<ElementId>,
    text: SharedString,
    element: impl IntoElement,
) -> impl IntoElement {
    gpui::div()
        .id(id)
        .tooltip(move |window, cx| flat_tooltip(text.clone(), window, cx))
        .child(element)
}
