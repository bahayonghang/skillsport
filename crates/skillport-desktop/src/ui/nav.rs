//! Sidebar navigation parts (`DESIGN.md` "Sidebar"): the 32 px [`NavRow`],
//! the collapsible [`SectionHeader`] and the [`GroupLabel`].
//!
//! A row is a focusable `div` (Enter / Space click through GPUI's keyboard
//! click) with `Role::Link`, its accessible name and `aria-selected`. In the
//! 52 px rail it shows only the icon, centred, and the label moves into the
//! flat tooltip; the selected row keeps its 3 px `accent` bar in both modes.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};

use super::icon::{Glyph, Icon};
use super::progress::Spinner;
use super::state;
use super::tooltip::flat_tooltip;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a row shows in its 18 px icon slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavIcon {
    /// A unique line icon (fixed entries).
    Glyph(Glyph),
    /// Up to two letters on a `tile-bg` square (platforms, projects).
    Monogram(SharedString),
}

/// One navigation entry.
#[derive(IntoElement)]
pub struct NavRow {
    id: ElementId,
    automation_id: Option<SharedString>,
    label: SharedString,
    icon: NavIcon,
    count: Option<usize>,
    marker: Option<(Glyph, SharedString)>,
    pending: bool,
    selected: bool,
    rail: bool,
    tooltip: bool,
    on_click: Option<Handler>,
}

impl NavRow {
    /// A small `muted` glyph before the count (a pinned project), with its
    /// meaning as the accessible description.
    pub fn marker(mut self, glyph: Glyph, meaning: impl Into<SharedString>) -> Self {
        self.marker = Some((glyph, meaning.into()));
        self
    }

    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: NavIcon) -> Self {
        Self {
            id: id.into(),
            automation_id: None,
            label: label.into(),
            icon,
            count: None,
            marker: None,
            pending: false,
            selected: false,
            rail: false,
            tooltip: false,
            on_click: None,
        }
    }

    /// The UIA `AutomationId` (stable, unique in the window).
    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
        self
    }

    /// Right-aligned `meta` count (`muted`, `accent-text` when selected).
    pub fn count(mut self, count: Option<usize>) -> Self {
        self.count = count;
        self
    }

    /// A small spinner in the count slot (a project being scanned).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The 52 px icon rail: icon only, label in the tooltip.
    pub fn rail(mut self, rail: bool) -> Self {
        self.rail = rail;
        self
    }

    /// Show the full label in a tooltip even when expanded (long names).
    pub fn full_name_tooltip(mut self, tooltip: bool) -> Self {
        self.tooltip = tooltip;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

fn icon_slot(icon: NavIcon, fg: Tint, cx: &App) -> AnyElement {
    match icon {
        NavIcon::Glyph(glyph) => Icon::new(glyph)
            .size(size::NAV_ICON)
            .text_color(fg)
            .into_any_element(),
        NavIcon::Monogram(letters) => {
            let tokens = theme::tokens(cx);
            gpui::div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(size::MONOGRAM)
                .rounded(radius::CHECK)
                .bg(tokens.tile_bg)
                .border_1()
                .border_color(tokens.border)
                .text_role(TextRole::Meta)
                .semibold()
                .text_color(fg)
                .child(letters)
                .into_any_element()
        }
    }
}

impl RenderOnce for NavRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let fg = tokens.ink;
        let mut root = gpui::div()
            .id(self.id)
            .role(Role::Link)
            .aria_label(self.label.clone())
            .aria_selected(self.selected)
            .track_focus(&focus.tab_stop(true))
            .relative()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::SM)
            .h(size::NAV_ROW)
            .rounded(radius::CONTROL)
            .text_role(TextRole::Body)
            .text_color(fg)
            .whitespace_nowrap()
            .hover(move |style| style.bg(tokens.hover))
            .active(move |style| style.bg(tokens.pressed));
        if let Some(id) = self.automation_id {
            // Tests find rows by the same id (a no-op outside test builds).
            let selector = id.to_string();
            root = root.accessibility_id(id).debug_selector(move || selector);
        }
        if let Some((_, meaning)) = &self.marker {
            root = root.aria_description(meaning.clone());
        }
        root = if self.rail {
            root.w(size::CONTROL_H).justify_center()
        } else {
            root.w_full().px(spacing::ROW_X)
        };
        if self.selected {
            root = root.bg(tokens.selection).semibold().child(
                gpui::div()
                    .absolute()
                    .left_0()
                    .top(size::SELECTION_BAR_INSET)
                    .bottom(size::SELECTION_BAR_INSET)
                    .w(size::SELECTION_BAR)
                    .rounded(radius::PILL)
                    .bg(tokens.accent),
            );
        }
        if ring {
            root = root.shadow(state::ring(tokens.accent));
        }
        if self.rail || self.tooltip {
            let label = self.label.clone();
            root = root.tooltip(move |window, cx| flat_tooltip(label.clone(), window, cx));
        }
        if let Some(handler) = self.on_click {
            root = root.on_click(move |event, window, cx| handler(event, window, cx));
        }
        root = root.child(icon_slot(self.icon, fg, cx));
        if self.rail {
            return root;
        }
        let count_color = if self.selected {
            tokens.accent_text
        } else {
            tokens.muted
        };
        root.child(
            gpui::div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .child(self.label),
        )
        .children(self.marker.map(|(glyph, _)| {
            Icon::new(glyph)
                .size(size::CHECK_GLYPH)
                .text_color(tokens.muted)
        }))
        .children(if self.pending {
            Some(Spinner::new().size(size::ICON).into_any_element())
        } else {
            self.count.map(|count| {
                gpui::div()
                    .flex_shrink_0()
                    .text_role(TextRole::Meta)
                    .regular()
                    .text_color(count_color)
                    .child(count.to_string())
                    .into_any_element()
            })
        })
    }
}

/// `meta` `muted` group title (库 / 来源 / 洞察). Hidden in the rail.
#[derive(IntoElement)]
pub struct GroupLabel {
    label: SharedString,
}

impl GroupLabel {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl RenderOnce for GroupLabel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        gpui::div()
            .px(spacing::ROW_X)
            .pb(spacing::XS)
            .text_role(TextRole::Meta)
            .text_color(theme::tokens(cx).muted)
            .child(self.label)
    }
}

/// A collapsible section title: the whole row toggles, the chevron turns
/// with a transform only. `trailing` holds the section's own controls (a
/// sort menu, a refresh indicator); they sit outside the toggle.
#[derive(IntoElement)]
pub struct SectionHeader {
    id: ElementId,
    automation_id: Option<SharedString>,
    label: SharedString,
    toggle_label: SharedString,
    open: bool,
    busy: bool,
    on_toggle: Option<Handler>,
    trailing: Vec<AnyElement>,
}

impl SectionHeader {
    /// `toggle_label` is the accessible name of the toggle ("Collapse
    /// Platforms" / "Expand Platforms").
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        toggle_label: impl Into<SharedString>,
        open: bool,
    ) -> Self {
        Self {
            id: id.into(),
            automation_id: None,
            label: label.into(),
            toggle_label: toggle_label.into(),
            open,
            busy: false,
            on_toggle: None,
            trailing: Vec::new(),
        }
    }

    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
        self
    }

    /// A background refresh is running: a small spinner after the title.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing.push(element.into_any_element());
        self
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let chevron = Icon::new(Glyph::ChevronRight)
            .size(size::ICON)
            .text_color(tokens.muted)
            .rotate(gpui::radians(if self.open {
                std::f32::consts::FRAC_PI_2
            } else {
                0.0
            }));
        let mut toggle = gpui::div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.toggle_label)
            .aria_expanded(self.open)
            .track_focus(&focus.tab_stop(true))
            .flex()
            .flex_1()
            .min_w_0()
            .flex_row()
            .items_center()
            .gap(spacing::XS)
            .h(size::NAV_ROW)
            .px(spacing::ROW_X)
            .rounded(radius::CONTROL)
            .text_role(TextRole::Meta)
            .text_color(tokens.muted)
            .hover(move |style| style.bg(tokens.hover))
            .child(
                gpui::div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(self.label),
            )
            .child(chevron)
            .children(
                self.busy
                    .then(|| Spinner::new().size(size::CHECK_GLYPH).into_any_element()),
            );
        if let Some(id) = self.automation_id {
            let selector = id.to_string();
            toggle = toggle.accessibility_id(id).debug_selector(move || selector);
        }
        if ring {
            toggle = toggle.shadow(state::ring(tokens.accent));
        }
        if let Some(handler) = self.on_toggle {
            toggle = toggle.on_click(move |event, window, cx| handler(event, window, cx));
        }
        gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::XS)
            .child(toggle)
            .children(self.trailing)
    }
}
