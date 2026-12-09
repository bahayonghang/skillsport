//! 40 px self-drawn title bar (DESIGN.md "App Shell").
//!
//! Never wrap this in `.cached(..)`: GPUI's `reuse_prepaint` / `reuse_paint`
//! do not replay `window_control_hitboxes`, so a cached title bar stops
//! answering `WM_NCHITTEST` with caption codes (no drag, no Snap Layouts).

use gpui::{
    px, App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Styled as _,
    Window, WindowControlArea,
};
use gpui_component::{Icon, IconName};

use crate::i18n::{keys, t};
use crate::theme::{self, typography};

pub const TITLE_BAR_HEIGHT: f32 = 40.;
const CAPTION_WIDTH: f32 = 46.;
const CAPTION_HEIGHT: f32 = 32.;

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
        .w(px(CAPTION_WIDTH))
        .h(px(CAPTION_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .text_color(tokens.ink)
        .hover(move |style| style.bg(hover))
        .window_control_area(area)
        .child(Icon::new(icon).size(px(14.)))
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
            .h(px(TITLE_BAR_HEIGHT))
            .w_full()
            .child(
                gpui::div()
                    .id("title-bar-drag")
                    .flex()
                    .flex_1()
                    .h_full()
                    .items_center()
                    .pl(px(16.))
                    .window_control_area(WindowControlArea::Drag)
                    .text_size(typography::BODY)
                    .font_weight(typography::SEMIBOLD)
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
