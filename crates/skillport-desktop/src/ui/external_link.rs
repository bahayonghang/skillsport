//! External-link control and sole permitted pointer-cursor boundary (DA15).
//!
//! Desktop in-app buttons, rows, cards, expanders, and pickers keep the native
//! arrow cursor. Only interactive actions that open an external browser URL
//! expose `Role::Link`, a monochrome external-link icon, and the pointing-hand
//! cursor. `tests/style_guard.rs` scopes its `cursor-pointer` exception solely
//! to this narrow module so regular buttons in `button.rs` or any other file
//! cannot accidentally opt back into a web-style hand cursor.

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, IntoElement, RenderOnce, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::button::Button;
use super::state::Preview;

/// Attach `Role::Link` and — only while interactive — the pointing-hand cursor.
pub(super) fn apply_external_link_semantics(
    mut root: Stateful<Div>,
    interactive: bool,
) -> Stateful<Div> {
    root = root.role(Role::Link);
    if interactive {
        root = root.cursor_pointer();
    }
    root
}

/// An external browser link rendered with `accent-text`, a trailing monochrome
/// external-link glyph, `Role::Link`, and the pointing-hand cursor.
#[derive(IntoElement)]
pub struct ExternalLink {
    button: Button,
}

impl ExternalLink {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        url: impl Into<SharedString>,
    ) -> Self {
        let url: SharedString = url.into();
        let button = Button::new(id, label)
            .external_link()
            .on_click(move |_, _, cx| cx.open_url(url.as_ref()));
        Self { button }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.button = self.button.disabled(disabled);
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.button = self.button.track_focus(handle);
        self
    }

    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.button = self.button.accessible_name(name);
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.button = self.button.preview(preview);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.button = self.button.on_click(handler);
        self
    }
}

impl RenderOnce for ExternalLink {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.button
    }
}
