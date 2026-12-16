//! Button (primary / secondary / ghost / destructive) and IconButton.
//!
//! Self-drawn on a focusable `div`: `Enter` / `Space` activate through GPUI's
//! keyboard click, the 2 px inset ring shows only for keyboard focus, and a
//! disabled button leaves the tab order. An icon-only button must carry a
//! tooltip and an accessible name, so [`IconButton::new`] takes the label.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use gpui_base::{A11yDisabledExt as _, Selectable};

use super::icon::{Icon, IconName};
use super::progress::Spinner;
use super::state::{self, Preview};
use super::tooltip::flat_tooltip;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// Click handler shared by every `ui` control.
pub type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// `accent` fill; at most one per page header (`DESIGN.md` "App Shell").
    Primary,
    /// `card-bg` fill with a decorative hairline.
    #[default]
    Secondary,
    /// Transparent until hovered; toolbars, menus triggers, icon buttons.
    Ghost,
    /// `danger` fill for irreversible actions.
    Destructive,
}

/// Fills for one variant, from the tokens of the current chain.
struct Palette {
    bg: Tint,
    hover: Tint,
    active: Tint,
    fg: Tint,
    edge: Option<Tint>,
    /// Focus ring: `accent`, or `on-accent` inside an accent / danger fill.
    ring: Tint,
    /// Loading spinner: `accent`, or `on-accent` on a fill.
    spinner: Tint,
}

fn palette(variant: ButtonVariant, tokens: &Tokens) -> Palette {
    let filled = |fill: Tint| Palette {
        bg: fill,
        hover: tokens.fill_hover(fill),
        active: tokens.fill_pressed(fill),
        fg: tokens.on_accent,
        edge: None,
        ring: tokens.on_accent,
        spinner: tokens.on_accent,
    };
    match variant {
        ButtonVariant::Primary => filled(tokens.accent),
        ButtonVariant::Destructive => filled(tokens.danger),
        ButtonVariant::Secondary => Palette {
            bg: tokens.card_bg,
            hover: tokens.hover.over(tokens.card_bg),
            active: tokens.pressed.over(tokens.card_bg),
            fg: tokens.ink,
            edge: Some(tokens.border),
            ring: tokens.accent,
            spinner: tokens.accent,
        },
        ButtonVariant::Ghost => Palette {
            bg: Tint::TRANSPARENT,
            hover: tokens.hover,
            active: tokens.pressed,
            fg: tokens.ink,
            edge: None,
            ring: tokens.accent,
            spinner: tokens.accent,
        },
    }
}

/// The parts [`Button`] and [`IconButton`] share.
struct Frame {
    id: ElementId,
    variant: ButtonVariant,
    disabled: bool,
    loading: bool,
    selected: bool,
    preview: Preview,
    focus: Option<FocusHandle>,
    on_click: Option<ClickHandler>,
    accessible_name: SharedString,
    expanded: Option<bool>,
    /// In the Tab order (default). A list keeps the buttons of inactive rows
    /// out of it so Tab leaves the list instead of walking every row.
    tab_stop: bool,
}

impl Frame {
    fn new(id: ElementId, variant: ButtonVariant) -> Self {
        Self {
            id,
            variant,
            disabled: false,
            loading: false,
            selected: false,
            preview: Preview::Live,
            focus: None,
            on_click: None,
            accessible_name: SharedString::default(),
            expanded: None,
            tab_stop: true,
        }
    }

    /// The styled, focusable root; `square` makes an icon-only button.
    fn root(self, square: bool, window: &mut Window, cx: &mut App) -> gpui::Stateful<gpui::Div> {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, self.focus.clone(), window, cx);
        let palette = palette(self.variant, &tokens);
        let interactive = !self.disabled && !self.loading;
        let bg = if self.disabled {
            match self.variant {
                ButtonVariant::Ghost => Tint::TRANSPARENT,
                _ => tokens.hover,
            }
        } else if self.selected || self.preview == Preview::Active {
            palette.active
        } else if self.preview == Preview::Hover {
            palette.hover
        } else {
            palette.bg
        };
        let fg = if self.disabled {
            tokens.muted
        } else {
            palette.fg
        };
        let ring = !self.disabled
            && (self.preview == Preview::FocusVisible || state::focus_visible(&focus, window));

        let mut root = gpui::div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.accessible_name)
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(spacing::SM)
            .h(size::CONTROL_H)
            .rounded(radius::CONTROL)
            .text_role(TextRole::Body)
            .whitespace_nowrap()
            .bg(bg)
            .text_color(fg);
        root = if square {
            root.w(size::CONTROL_H)
        } else {
            root.px(spacing::MD)
        };
        if let Some(edge) = palette.edge {
            root = root.border_1().border_color(edge);
        }
        if let Some(expanded) = self.expanded {
            root = root.aria_expanded(expanded);
        }
        if !self.disabled {
            // A loading button keeps focus (and its ring) but ignores clicks.
            // A caller-owned handle keeps its own tab flags; set them on the
            // handle, not the element (GPUI ignores `.tab_stop` on tracked ones).
            root = root.track_focus(&focus.clone().tab_stop(self.tab_stop));
        }
        if interactive {
            let hover = palette.hover;
            let active = palette.active;
            root = root
                .hover(move |style| style.bg(hover))
                .active(move |style| style.bg(active));
            if let Some(on_click) = self.on_click {
                root = root.on_click(move |event, window, cx| on_click(event, window, cx));
            }
        }
        if ring {
            root = root.shadow(state::ring(palette.ring));
        }
        root
    }
}

/// A text button with an optional leading icon.
#[derive(IntoElement)]
pub struct Button {
    frame: Frame,
    label: SharedString,
    icon: Option<IconName>,
    leading: Option<gpui::AnyElement>,
    trailing: Option<IconName>,
    trailing_element: Option<gpui::AnyElement>,
    min_w: Option<gpui::Pixels>,
    full_width: bool,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        let mut frame = Frame::new(id.into(), ButtonVariant::Secondary);
        frame.accessible_name = label.clone();
        Self {
            frame,
            label,
            icon: None,
            leading: None,
            trailing: None,
            trailing_element: None,
            min_w: None,
            full_width: false,
        }
    }

    /// A custom leading element (e.g. a status dot) in place of the icon.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.frame.variant = variant;
        self
    }

    pub fn primary(self) -> Self {
        self.variant(ButtonVariant::Primary)
    }

    pub fn ghost(self) -> Self {
        self.variant(ButtonVariant::Ghost)
    }

    pub fn destructive(self) -> Self {
        self.variant(ButtonVariant::Destructive)
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A trailing glyph such as the chevron of a select trigger.
    pub fn trailing_icon(mut self, icon: IconName) -> Self {
        self.trailing = Some(icon);
        self
    }

    /// A custom trailing element (the key caps of a search trigger).
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing_element = Some(element.into_any_element());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.frame.disabled = disabled;
        self
    }

    /// Shows a spinner, keeps focus, ignores clicks.
    pub fn loading(mut self, loading: bool) -> Self {
        self.frame.loading = loading;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.frame.on_click = Some(Rc::new(handler));
        self
    }

    /// Use a caller-owned focus handle (to focus the button or return focus
    /// to it).
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.frame.focus = Some(handle.clone());
        self
    }

    /// Accessible name when the visible label is not enough.
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.frame.accessible_name = name.into();
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.frame.expanded = Some(expanded);
        self
    }

    pub fn min_w(mut self, width: gpui::Pixels) -> Self {
        self.min_w = Some(width);
        self
    }

    /// Fill the parent's width; the label takes the free space, so trailing
    /// content sits at the right edge (a field-like search trigger).
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Gallery only: pin a hover / focus / active look.
    pub fn preview(mut self, preview: Preview) -> Self {
        self.frame.preview = preview;
        self
    }
}

impl Selectable for Button {
    fn selected(mut self, selected: bool) -> Self {
        self.frame.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.frame.selected
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let disabled = self.frame.disabled;
        let loading = self.frame.loading;
        let spinner = palette(self.frame.variant, &theme::tokens(cx)).spinner;
        let mut label_slot = gpui::div()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(self.label);
        let mut root = self.frame.root(false, window, cx);
        if let Some(width) = self.min_w {
            root = root.min_w(width).justify_between();
        }
        if self.full_width {
            root = root.w_full();
            label_slot = label_slot.flex_1();
        }
        let leading = if loading {
            Some(Spinner::new().color(spinner).into_any_element())
        } else if let Some(element) = self.leading {
            Some(element)
        } else {
            self.icon
                .map(|icon| Icon::new(icon).size(size::ICON).into_any_element())
        };
        root.children(leading)
            .child(label_slot)
            .children(
                self.trailing
                    .map(|icon| Icon::new(icon).size(size::ICON).into_any_element()),
            )
            .children(self.trailing_element)
            .a11y_disabled(disabled)
    }
}

/// An icon-only button. The label is both the accessible name and the flat
/// tooltip (`DESIGN.md`: "图标按钮必须有 tooltip 与可访问名称").
#[derive(IntoElement)]
pub struct IconButton {
    frame: Frame,
    icon: IconName,
    label: SharedString,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        let mut frame = Frame::new(id.into(), ButtonVariant::Ghost);
        frame.accessible_name = label.clone();
        Self { frame, icon, label }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.frame.variant = variant;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.frame.disabled = disabled;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.frame.loading = loading;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.frame.on_click = Some(Rc::new(handler));
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.frame.focus = Some(handle.clone());
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.frame.expanded = Some(expanded);
        self
    }

    /// Keep the button out of the Tab order (still clickable and focusable
    /// by pointer).
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.frame.tab_stop = tab_stop;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.frame.preview = preview;
        self
    }
}

impl Selectable for IconButton {
    fn selected(mut self, selected: bool) -> Self {
        self.frame.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.frame.selected
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let disabled = self.frame.disabled;
        let loading = self.frame.loading;
        let spinner = palette(self.frame.variant, &theme::tokens(cx)).spinner;
        let label = self.label;
        let glyph = if loading {
            Spinner::new().color(spinner).into_any_element()
        } else {
            Icon::new(self.icon).size(size::ICON).into_any_element()
        };
        self.frame
            .root(true, window, cx)
            .tooltip(move |window, cx| flat_tooltip(label.clone(), window, cx))
            .child(glyph)
            .a11y_disabled(disabled)
    }
}
