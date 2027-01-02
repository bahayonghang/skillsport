//! Checkbox, Radio and Switch.
//!
//! Controlled: the owner passes the current value and gets the requested one
//! in `on_change`. The box / track boundary is `control-edge` (>= 3:1, the
//! only identifier of an unchecked control); the whole row (box + label) is
//! the hit target and the focus stop, and the 2 px ring draws on the box.

use std::rc::Rc;

use gpui::{
    accesskit::Toggled, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_base::A11yDisabledExt as _;

use super::button::ClickHandler;

use super::icon::{Icon, IconName};
use super::state::{self, Preview};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// `on_change` of a toggle: receives the requested new value.
pub type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Checkbox,
    Radio,
    Switch,
}

/// Shared builder state of the three toggles.
struct Toggle {
    kind: Kind,
    id: ElementId,
    checked: bool,
    label: Option<SharedString>,
    accessible_name: Option<SharedString>,
    disabled: bool,
    keep_focusable: bool,
    tab_stop: bool,
    stop_propagation: bool,
    preview: Preview,
    focus: Option<FocusHandle>,
    on_change: Option<ToggleHandler>,
    on_click_event: Option<ClickHandler>,
}

impl Toggle {
    fn new(kind: Kind, id: ElementId, checked: bool) -> Self {
        Self {
            kind,
            id,
            checked,
            label: None,
            accessible_name: None,
            disabled: false,
            keep_focusable: false,
            tab_stop: true,
            stop_propagation: false,
            preview: Preview::Live,
            focus: None,
            on_change: None,
            on_click_event: None,
        }
    }

    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, self.focus.clone(), window, cx);
        let focusable = !self.disabled || self.keep_focusable;
        let ring = focusable
            && (self.preview == Preview::FocusVisible || state::focus_visible(&focus, window));
        let hovered = self.preview == Preview::Hover;
        let role = match self.kind {
            Kind::Checkbox => Role::CheckBox,
            Kind::Radio => Role::RadioButton,
            Kind::Switch => Role::Switch,
        };
        let name = self
            .accessible_name
            .clone()
            .or_else(|| self.label.clone())
            .unwrap_or_default();
        let indicator = match self.kind {
            Kind::Checkbox => checkbox_box(self.checked, self.disabled, hovered, &tokens),
            Kind::Radio => radio_box(self.checked, self.disabled, hovered, &tokens),
            Kind::Switch => switch_track(self.checked, self.disabled, hovered, &tokens),
        };

        let mut row = gpui::div()
            .id(self.id)
            .role(role)
            .aria_label(name)
            .aria_toggled(if self.checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::SM)
            .min_h(size::CONTROL_H)
            // Room for the ring: it frames the whole row, because an inset
            // ring on a checked (accent-filled) indicator would vanish.
            .px(spacing::XS)
            .rounded(radius::CONTROL)
            .text_role(TextRole::Body)
            .text_color(if self.disabled {
                tokens.muted
            } else {
                tokens.ink
            })
            .child(indicator)
            // Text never gets narrower than its line. In a box it can, so a
            // label in a truncated row ends in an ellipsis.
            .children(self.label.map(|label| {
                gpui::div()
                    .min_w_0()
                    .debug_selector(|| "toggle-label".into())
                    .child(label)
            }));
        if ring {
            row = row.shadow(state::ring(tokens.accent));
        }
        if focusable {
            row = row.track_focus(&focus.clone().tab_stop(self.tab_stop));
        }
        if self.stop_propagation {
            row = row
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        }
        if !self.disabled {
            if let Some(on_click_event) = self.on_click_event {
                let isolate = self.stop_propagation;
                row = row.on_click(move |event, window, cx| {
                    if isolate {
                        cx.stop_propagation();
                    }
                    on_click_event(event, window, cx);
                });
            } else if let Some(on_change) = self.on_change {
                let checked = self.checked;
                let isolate = self.stop_propagation;
                // A selected radio stays selected when activated again.
                let next = match self.kind {
                    Kind::Radio => true,
                    Kind::Checkbox | Kind::Switch => !checked,
                };
                row = row.on_click(move |_, window, cx| {
                    if isolate {
                        cx.stop_propagation();
                    }
                    if next != checked {
                        on_change(next, window, cx);
                    }
                });
            }
        } else if self.stop_propagation {
            row = row.on_click(|_, _, cx| cx.stop_propagation());
        }
        row.a11y_disabled(self.disabled)
    }
}

fn edge(disabled: bool, tokens: &Tokens) -> Tint {
    if disabled {
        tokens.border
    } else {
        tokens.control_edge
    }
}

pub(super) fn checkbox_box(
    checked: bool,
    disabled: bool,
    hovered: bool,
    tokens: &Tokens,
) -> gpui::Div {
    let base = gpui::div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(size::CHECK)
        .rounded(radius::CHECK)
        .border_1();
    if checked {
        let fill = if disabled {
            tokens.muted
        } else {
            tokens.accent
        };
        base.bg(fill)
            .border_color(fill)
            .text_color(tokens.on_accent)
            .child(Icon::new(IconName::Check).size(size::CHECK_GLYPH))
    } else {
        base.border_color(edge(disabled, tokens)).bg(if hovered {
            tokens.hover
        } else {
            Tint::TRANSPARENT
        })
    }
}

pub(super) fn radio_box(
    checked: bool,
    disabled: bool,
    hovered: bool,
    tokens: &Tokens,
) -> gpui::Div {
    let base = gpui::div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(size::CHECK)
        .rounded(radius::PILL)
        .border_1();
    if checked {
        let fill = if disabled {
            tokens.muted
        } else {
            tokens.accent
        };
        base.bg(fill).border_color(fill).child(
            gpui::div()
                .size(size::RADIO_DOT)
                .rounded(radius::PILL)
                .bg(tokens.on_accent),
        )
    } else {
        base.border_color(edge(disabled, tokens)).bg(if hovered {
            tokens.hover
        } else {
            Tint::TRANSPARENT
        })
    }
}

fn switch_track(on: bool, disabled: bool, hovered: bool, tokens: &Tokens) -> gpui::Div {
    let base = gpui::div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .w(size::SWITCH_W)
        .h(size::SWITCH_H)
        .px(spacing::XS)
        .rounded(radius::PILL)
        .border_1();
    let knob = |color: Tint| {
        gpui::div()
            .size(size::SWITCH_KNOB)
            .rounded(radius::PILL)
            .bg(color)
    };
    if on {
        let fill = if disabled {
            tokens.muted
        } else {
            tokens.accent
        };
        base.justify_end()
            .bg(fill)
            .border_color(fill)
            .child(knob(tokens.on_accent))
    } else {
        let line = edge(disabled, tokens);
        base.justify_start()
            .border_color(line)
            .bg(if hovered {
                tokens.hover
            } else {
                Tint::TRANSPARENT
            })
            .child(knob(if disabled {
                tokens.border
            } else {
                tokens.muted
            }))
    }
}

macro_rules! toggle_builder {
    ($name:ident, $kind:expr, $doc:literal) => {
        #[doc = $doc]
        #[derive(IntoElement)]
        pub struct $name(Toggle);

        impl $name {
            pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
                Self(Toggle::new($kind, id.into(), checked))
            }

            /// Visible label, also the accessible name.
            pub fn label(mut self, label: impl Into<SharedString>) -> Self {
                self.0.label = Some(label.into());
                self
            }

            /// Accessible name for a toggle without a visible label.
            pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
                self.0.accessible_name = Some(name.into());
                self
            }

            pub fn disabled(mut self, disabled: bool) -> Self {
                self.0.disabled = disabled;
                self
            }

            /// Stay in the Tab order while disabled, so that the keyboard
            /// can wait on the control or reach the reason in its name.
            pub fn keep_focusable(mut self) -> Self {
                self.0.keep_focusable = true;
                self
            }

            pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
                self.0.focus = Some(handle.clone());
                self
            }

            pub fn tab_stop(mut self, tab_stop: bool) -> Self {
                self.0.tab_stop = tab_stop;
                self
            }

            /// Prevent pointer events on this control from bubbling to a parent row.
            pub fn stop_propagation(mut self) -> Self {
                self.0.stop_propagation = true;
                self
            }

            pub fn on_change(
                mut self,
                handler: impl Fn(bool, &mut Window, &mut App) + 'static,
            ) -> Self {
                self.0.on_change = Some(Rc::new(handler));
                self
            }

            /// Click handler that preserves `ClickEvent` modifiers (e.g. `Shift+Click`).
            pub fn on_click_event(
                mut self,
                handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
            ) -> Self {
                self.0.on_click_event = Some(Rc::new(handler));
                self
            }

            /// Gallery only: pin a hover / focus look.
            pub fn preview(mut self, preview: Preview) -> Self {
                self.0.preview = preview;
                self
            }
        }

        impl RenderOnce for $name {
            fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
                self.0.render(window, cx)
            }
        }
    };
}

toggle_builder!(
    Checkbox,
    Kind::Checkbox,
    "A 16 px checkbox with an optional label."
);
toggle_builder!(
    Radio,
    Kind::Radio,
    "One option of a radio group; `on_change(true)` when chosen."
);
toggle_builder!(Switch, Kind::Switch, "A 40 x 20 toggle switch.");
