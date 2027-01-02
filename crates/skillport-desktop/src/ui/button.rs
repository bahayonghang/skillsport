//! Button (`Primary` / `Secondary` / `Ghost` / `Destructive` / `DangerGhost` /
//! `ExternalLink` / `AccentSoft` / `WarningSoft` / `DangerSoft`) and `IconButton`.
//!
//! Self-drawn on a focusable `div`: `Enter` / `Space` activate through GPUI's
//! keyboard click, the 2 px inset ring shows only for keyboard focus, and a
//! disabled button leaves the tab order. An icon-only button must carry a
//! tooltip and an accessible name, so [`IconButton::new`] takes the label.
//! All variants share [`button_palette`] with [`super::page_header::GlyphIconButton`].

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use gpui_base::{A11yDisabledExt as _, Selectable};

use super::external_link::apply_external_link_semantics;
use super::icon::{Icon, IconName, UiGlyph};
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
    /// Dedicated neutral `control-bg` surface with a subtle `control_border`
    /// hairline (distinct from `card-bg`, softer than 3:1 `control-edge`).
    #[default]
    Secondary,
    /// Transparent until hovered; toolbars, menu triggers, icon buttons.
    Ghost,
    /// `danger` fill for irreversible modal / bulk confirmations.
    Destructive,
    /// Transparent until hovered (`danger` ink + `danger-wash` hover/pressed);
    /// inline destructive actions (`Delete`, `Clear token`, `Clear key`).
    DangerGhost,
    /// Transparent until hovered (`accent-text` + external-link glyph +
    /// `Role::Link` + sole allowed pointer cursor); actions opening a browser URL.
    ExternalLink,
    /// Soft emerald-tinted action (`accent-wash` + `accent-text` + subtle
    /// hairline); positive refresh / recovery actions without competing with
    /// the view's single solid `Primary` CTA.
    AccentSoft,
    /// Soft amber-tinted action (`warning-wash` + `warning-text` + subtle
    /// hairline); cautionary overwrite / reset triggers.
    WarningSoft,
    /// Soft crimson-tinted action (`danger-wash` + `danger` + subtle hairline);
    /// destructive bulk shortcuts, job stop controls, and armed deletion triggers.
    DangerSoft,
}

impl ButtonVariant {
    pub const ALL: [Self; 9] = [
        Self::Primary,
        Self::Secondary,
        Self::Ghost,
        Self::Destructive,
        Self::DangerGhost,
        Self::ExternalLink,
        Self::AccentSoft,
        Self::WarningSoft,
        Self::DangerSoft,
    ];
}

/// Resolved fills, edges and text colours for one [`ButtonVariant`], shared by
/// [`Button`], [`IconButton`], [`super::page_header::GlyphIconButton`], and
/// the four-chain contrast gate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonPalette {
    pub bg: Tint,
    pub hover: Tint,
    pub active: Tint,
    pub fg: Tint,
    pub edge: Option<Tint>,
    pub disabled_bg: Tint,
    pub disabled_fg: Tint,
    pub disabled_edge: Option<Tint>,
    /// Focus ring: `accent`, or `on-accent` inside an accent / danger fill.
    pub ring: Tint,
    /// Loading spinner: `accent`, `danger`, `accent-text`, or `on-accent` on a fill.
    pub spinner: Tint,
}

pub fn button_palette(variant: ButtonVariant, tokens: &Tokens) -> ButtonPalette {
    let filled = |fill: Tint| ButtonPalette {
        bg: fill,
        hover: tokens.fill_hover(fill),
        active: tokens.fill_pressed(fill),
        fg: tokens.on_accent,
        edge: None,
        disabled_bg: tokens.control_disabled(),
        disabled_fg: tokens.muted,
        disabled_edge: Some(tokens.control_disabled_border()),
        ring: tokens.on_accent,
        spinner: tokens.on_accent,
    };
    let soft = |raw_wash: Tint, fg: Tint| {
        let (bg, hover, active, border) = tokens.soft_button_surfaces(raw_wash, fg);
        ButtonPalette {
            bg,
            hover,
            active,
            fg,
            edge: Some(border),
            disabled_bg: tokens.control_disabled(),
            disabled_fg: tokens.muted,
            disabled_edge: Some(tokens.control_disabled_border()),
            ring: tokens.accent,
            spinner: fg,
        }
    };
    let raw_mode = if tokens.is_dark() {
        Tokens::dark()
    } else {
        Tokens::light()
    };
    match variant {
        ButtonVariant::Primary => filled(tokens.accent),
        ButtonVariant::Destructive => filled(tokens.danger),
        ButtonVariant::Secondary => ButtonPalette {
            bg: tokens.control_bg,
            hover: tokens.control_hover(),
            active: tokens.control_pressed(),
            fg: tokens.ink,
            edge: Some(tokens.control_border()),
            disabled_bg: tokens.control_disabled(),
            disabled_fg: tokens.muted,
            disabled_edge: Some(tokens.control_disabled_border()),
            ring: tokens.accent,
            spinner: tokens.accent,
        },
        ButtonVariant::Ghost => ButtonPalette {
            bg: Tint::TRANSPARENT,
            hover: tokens.hover,
            active: tokens.pressed,
            fg: tokens.ink,
            edge: None,
            disabled_bg: Tint::TRANSPARENT,
            disabled_fg: tokens.muted,
            disabled_edge: None,
            ring: tokens.accent,
            spinner: tokens.accent,
        },
        ButtonVariant::DangerGhost => ButtonPalette {
            bg: Tint::TRANSPARENT,
            hover: tokens.danger_ghost_hover(),
            active: tokens.danger_ghost_pressed(),
            fg: tokens.danger,
            edge: None,
            disabled_bg: Tint::TRANSPARENT,
            disabled_fg: tokens.muted,
            disabled_edge: None,
            ring: tokens.accent,
            spinner: tokens.danger,
        },
        ButtonVariant::ExternalLink => ButtonPalette {
            bg: Tint::TRANSPARENT,
            hover: tokens.hover,
            active: tokens.pressed,
            fg: tokens.accent_text,
            edge: None,
            disabled_bg: Tint::TRANSPARENT,
            disabled_fg: tokens.muted,
            disabled_edge: None,
            ring: tokens.accent,
            spinner: tokens.accent_text,
        },
        ButtonVariant::AccentSoft => soft(raw_mode.accent_wash, tokens.accent_text),
        ButtonVariant::WarningSoft => soft(raw_mode.warning_wash, tokens.warning_text),
        ButtonVariant::DangerSoft => soft(raw_mode.danger_wash, tokens.danger),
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
        let palette = button_palette(self.variant, &tokens);
        let interactive = !self.disabled && !self.loading;
        let bg = if self.disabled {
            palette.disabled_bg
        } else if self.selected || self.preview == Preview::Active {
            palette.active
        } else if self.preview == Preview::Hover {
            palette.hover
        } else {
            palette.bg
        };
        let fg = if self.disabled {
            palette.disabled_fg
        } else {
            palette.fg
        };
        let edge = if self.disabled {
            palette.disabled_edge
        } else {
            palette.edge
        };
        let ring = !self.disabled
            && (self.preview == Preview::FocusVisible || state::focus_visible(&focus, window));

        let mut root = gpui::div().id(self.id);
        root = if self.variant == ButtonVariant::ExternalLink {
            apply_external_link_semantics(root, interactive)
        } else {
            root.role(Role::Button)
        };
        root = root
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
        if let Some(edge) = edge {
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
    icon: Option<UiGlyph>,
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

    pub fn danger_ghost(self) -> Self {
        self.variant(ButtonVariant::DangerGhost)
    }

    pub fn external_link(self) -> Self {
        self.variant(ButtonVariant::ExternalLink)
    }

    pub fn accent_soft(self) -> Self {
        self.variant(ButtonVariant::AccentSoft)
    }

    pub fn warning_soft(self) -> Self {
        self.variant(ButtonVariant::WarningSoft)
    }

    pub fn danger_soft(self) -> Self {
        self.variant(ButtonVariant::DangerSoft)
    }

    pub fn icon(mut self, icon: impl Into<UiGlyph>) -> Self {
        self.icon = Some(icon.into());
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
        let variant = self.frame.variant;
        let spinner = button_palette(variant, &theme::tokens(cx)).spinner;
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
        let trailing = self.trailing.or_else(|| {
            (variant == ButtonVariant::ExternalLink && self.trailing_element.is_none())
                .then_some(IconName::ExternalLink)
        });
        root.children(leading)
            .child(label_slot)
            .children(trailing.map(|icon| Icon::new(icon).size(size::ICON).into_any_element()))
            .children(self.trailing_element)
            .a11y_disabled(disabled)
    }
}

/// An icon-only button. The label is both the accessible name and the flat
/// tooltip (`DESIGN.md`: "图标按钮必须有 tooltip 与可访问名称").
#[derive(IntoElement)]
pub struct IconButton {
    frame: Frame,
    icon: UiGlyph,
    label: SharedString,
}

impl IconButton {
    pub fn new(
        id: impl Into<ElementId>,
        icon: impl Into<UiGlyph>,
        label: impl Into<SharedString>,
    ) -> Self {
        let label = label.into();
        let mut frame = Frame::new(id.into(), ButtonVariant::Ghost);
        frame.accessible_name = label.clone();
        Self {
            frame,
            icon: icon.into(),
            label,
        }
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
        let spinner = button_palette(self.frame.variant, &theme::tokens(cx)).spinner;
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
