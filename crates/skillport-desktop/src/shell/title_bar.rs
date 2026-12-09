//! 40 px self-drawn title bar (DESIGN.md "App Shell").
//!
//! Never wrap this in `.cached(..)`: GPUI's `reuse_prepaint` / `reuse_paint`
//! do not replay `window_control_hitboxes`, so a cached title bar stops
//! answering `WM_NCHITTEST` with caption codes (no drag, no Snap Layouts).

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window,
    WindowControlArea,
};
use gpui_component::{Icon, IconName};

use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};

#[derive(IntoElement)]
pub struct TitleBar;

fn caption(
    id: &'static str,
    icon: IconName,
    area: WindowControlArea,
    is_close: bool,
    cx: &App,
) -> impl IntoElement {
    let tokens = theme::tokens(cx);
    let hover = if is_close {
        tokens.danger
    } else {
        tokens.hover
    };
    gpui::div()
        .id(id)
        .w(size::CAPTION_W)
        .h(size::CAPTION_H)
        .flex()
        .items_center()
        .justify_center()
        .text_color(tokens.ink)
        .hover(move |style| style.bg(hover))
        .window_control_area(area)
        .child(Icon::new(icon).size(size::CAPTION_ICON))
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let maximize_icon = if window.is_maximized() {
            IconName::WindowRestore
        } else {
            IconName::WindowMaximize
        };
        gpui::div()
            .id("title-bar")
            .flex()
            .flex_row()
            .flex_shrink_0()
            .h(size::TITLE_BAR)
            .w_full()
            .child(
                gpui::div()
                    .id("title-bar-drag")
                    .flex()
                    .flex_1()
                    .h_full()
                    .items_center()
                    .pl(spacing::LG)
                    .window_control_area(WindowControlArea::Drag)
                    .text_role(TextRole::Body)
                    .semibold()
                    .child(t(keys::app::name)),
            )
            .child(
                gpui::div()
                    .flex()
                    .flex_col()
                    .h_full()
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .child(caption(
                                "caption-min",
                                IconName::WindowMinimize,
                                WindowControlArea::Min,
                                false,
                                cx,
                            ))
                            .child(caption(
                                "caption-max",
                                maximize_icon,
                                WindowControlArea::Max,
                                false,
                                cx,
                            ))
                            .child(caption(
                                "caption-close",
                                IconName::WindowClose,
                                WindowControlArea::Close,
                                true,
                                cx,
                            )),
                    )
                    // Continuous drag strip under the caption buttons.
                    .child(
                        gpui::div()
                            .id("title-bar-drag-strip")
                            .flex_1()
                            .w_full()
                            .window_control_area(WindowControlArea::Drag),
                    ),
            )
    }
}
