//! Text input and search input.
//!
//! The editing engine is gpui-component's `InputState` (IME, selection,
//! undo); the frame is ours: 32 px, `control-edge` boundary (>= 3:1), `accent`
//! boundary plus the 2 px inset ring while focused, `danger` boundary and a
//! message below in the error state.

use gpui::{
    App, AppContext as _, ClipboardItem, ElementId, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_component::input::Input;

pub use gpui_component::input::{InputEvent, InputState};

use super::icon::{Icon, IconName};
use super::state::{self, Preview};
use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// A single-line input state with a placeholder. Subscribe to
/// [`InputEvent`] on the returned entity for changes and Enter.
pub fn input_state(
    placeholder: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

#[derive(IntoElement)]
pub struct TextInput {
    id: ElementId,
    state: Entity<InputState>,
    label: Option<SharedString>,
    leading: Option<IconName>,
    cleanable: bool,
    disabled: bool,
    error: Option<SharedString>,
    preview: Preview,
}

impl TextInput {
    pub fn new(id: impl Into<ElementId>, state: &Entity<InputState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            label: None,
            leading: None,
            cleanable: false,
            disabled: false,
            error: None,
            preview: Preview::Live,
        }
    }

    /// Accessible name (the visible field label, or the placeholder's intent).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn leading_icon(mut self, icon: IconName) -> Self {
        self.leading = Some(icon);
        self
    }

    /// Show a clear button while the field has text.
    pub fn cleanable(mut self, cleanable: bool) -> Self {
        self.cleanable = cleanable;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Error state with an already localized message (shown under the field).
    pub fn error(mut self, message: Option<SharedString>) -> Self {
        self.error = message;
        self
    }

    /// Gallery only: pin the focused look.
    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }
}

/// Search field: leading magnifier, clear button, "Search" accessible name.
pub fn search_input(id: impl Into<ElementId>, state: &Entity<InputState>) -> TextInput {
    TextInput::new(id, state)
        .leading_icon(IconName::Search)
        .cleanable(true)
        .label(t(keys::common::search))
}

impl RenderOnce for TextInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focused = self.preview == Preview::FocusVisible
            || (!self.disabled
                && self
                    .state
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx));
        let edge = if self.disabled {
            tokens.border
        } else if self.error.is_some() {
            tokens.danger
        } else if focused {
            tokens.accent
        } else {
            tokens.control_edge
        };
        let ring_color = if self.error.is_some() {
            tokens.danger
        } else {
            tokens.accent
        };
        let fill = if self.disabled {
            tokens.hover
        } else {
            tokens.card_bg
        };
        let label = self.label.clone().unwrap_or_default();

        let mut input = Input::new(&self.state)
            .appearance(false)
            .cleanable(self.cleanable)
            .disabled(self.disabled)
            .aria_label(label)
            .on_paste({
                let state = self.state.clone();
                move |clipboard, window, cx| paste_as_one_line(&state, clipboard, window, cx)
            });
        if let Some(icon) = self.leading {
            input = input.prefix(
                gpui::div()
                    .text_color(tokens.muted)
                    .child(Icon::new(icon).size(size::ICON)),
            );
        }
        let mut frame = gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h(size::CONTROL_H)
            .px(spacing::SM)
            .rounded(radius::CONTROL)
            .border_1()
            .border_color(edge)
            .bg(fill)
            .text_role(TextRole::Body)
            .text_color(if self.disabled {
                tokens.muted
            } else {
                tokens.ink
            })
            .child(if self.state.read(cx).presentation().is_masked() {
                super::sensitive_content(input)
            } else {
                input.into_any_element()
            });
        if focused {
            frame = frame.shadow(state::ring(ring_color));
        }

        gpui::div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(spacing::XS)
            .w_full()
            .child(frame)
            .children(self.error.map(|message| error_line(message, tokens.danger)))
    }
}

/// Paste without the line breaks. The kit would turn each one into a space,
/// so a password or a path copied together with its line end would silently
/// gain a trailing space. Text on one line is left to the kit.
fn paste_as_one_line(
    state: &Entity<InputState>,
    clipboard: &ClipboardItem,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(text) = clipboard.text().filter(|text| text.contains(['\n', '\r'])) else {
        return false;
    };
    let line = text.replace(['\n', '\r'], "");
    state.update(cx, |state, cx| state.replace(line, window, cx));
    true
}

fn error_line(message: SharedString, color: Tint) -> impl IntoElement {
    gpui::div()
        .id("error")
        .role(Role::Alert)
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::XS)
        .text_role(TextRole::Meta)
        .text_color(color)
        .child(Icon::new(IconName::CircleAlert).size(size::CHECK_GLYPH))
        .child(message)
}
