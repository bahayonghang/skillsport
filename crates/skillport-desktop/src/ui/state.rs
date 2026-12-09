//! Interaction state shared by every control: the keyboard focus ring and
//! the gallery's static state preview.

use gpui::{point, App, BoxShadow, FocusHandle, Hsla, Pixels, Window};

use crate::theme::tokens::{size, Tint};

/// A state the `--gallery` window pins on a control so it can be inspected
/// and screenshotted without a pointer or keyboard. Pages never set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preview {
    /// Live behaviour: hover, press and focus follow the input devices.
    #[default]
    Live,
    Hover,
    FocusVisible,
    Active,
}

/// The 2 px inset keyboard focus ring (`DESIGN.md` "Sidebar" 状态: "2 px
/// `accent` 内嵌环，即时出现、不做动画"). Inset, so nothing paints outside the
/// control and no ancestor clips it.
pub fn ring(color: Tint) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: Hsla::from(color),
        offset: point(Pixels::ZERO, Pixels::ZERO),
        blur_radius: Pixels::ZERO,
        spread_radius: size::FOCUS_RING,
        inset: true,
    }]
}

/// `:focus-visible`: focused and the last input came from the keyboard.
pub fn focus_visible(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

/// A focus handle that lives as long as the element keyed by `id` keeps
/// rendering, unless the caller supplies its own.
pub fn keyed_focus(
    id: &gpui::ElementId,
    own: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    own.unwrap_or_else(|| {
        window
            .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone()
    })
}
