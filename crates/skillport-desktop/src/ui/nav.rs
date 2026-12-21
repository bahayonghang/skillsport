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
    Styled as _, Transformation, Window,
};
use gpui_base::Selectable;

use super::icon::{Glyph, Icon};
use super::menu::{Menu, MenuItem};
use super::platform_icon::{
    resolve_asset as resolve_platform_asset, PlatformAssetKind, PlatformIcon,
};
use super::progress::Spinner;
use super::state;
use super::tooltip::flat_tooltip;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a row shows in its 18 px icon slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavIcon {
    /// A unique line icon (fixed entries).
    Glyph(Glyph),
    /// A real platform brand icon (PNG or monochrome SVG).
    Platform(SharedString),
    /// Up to two letters on a `tile-bg` square (projects).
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

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

/// Resolved foreground and surface roles for a [`NavRow`] (`DESIGN.md` "Sidebar").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavRowColors {
    pub bg: Tint,
    pub bar: Option<Tint>,
    pub icon_fg: Tint,
    pub icon_hover_fg: Tint,
    pub label_fg: Tint,
    pub count_fg: Tint,
}

/// Semantic color restraint for global sidebar rows: selected keeps the sole
/// 3 px Emerald bar, `selection` wash, `ink` 600 label, and `accent-text` icon
/// and count; unselected softens icons to `muted` and elevates them to `ink`
/// on hover.
pub fn nav_row_colors(selected: bool, tokens: &Tokens) -> NavRowColors {
    if selected {
        NavRowColors {
            bg: tokens.selection,
            bar: Some(tokens.accent),
            icon_fg: tokens.accent_text,
            icon_hover_fg: tokens.accent_text,
            label_fg: tokens.ink,
            count_fg: tokens.accent_text,
        }
    } else {
        NavRowColors {
            bg: Tint::TRANSPARENT,
            bar: None,
            icon_fg: tokens.muted,
            icon_hover_fg: tokens.ink,
            label_fg: tokens.ink,
            count_fg: tokens.muted,
        }
    }
}

/// Accessible name and flat tooltip label for a [`NavRow`]. In the 52 px icon
/// rail, non-empty counts move into the label + tooltip instead of crowding
/// inside the 32 px icon slot.
pub fn nav_row_accessible_label(
    label: &SharedString,
    count: Option<usize>,
    rail: bool,
) -> SharedString {
    if rail {
        if let Some(count) = count {
            return SharedString::from(format!("{label} ({count})"));
        }
    }
    label.clone()
}

fn icon_slot(
    icon: NavIcon,
    selected: bool,
    icon_fg: Tint,
    icon_hover_fg: Tint,
    group_name: SharedString,
    cx: &App,
) -> AnyElement {
    match icon {
        NavIcon::Glyph(glyph) => {
            let mut svg = gpui::svg()
                .path(glyph.path())
                .flex_shrink_0()
                .size(size::NAV_ICON)
                .text_color(icon_fg);
            if !selected {
                svg = svg.group_hover(group_name, move |style| style.text_color(icon_hover_fg));
            }
            svg.into_any_element()
        }
        NavIcon::Platform(agent_id) => {
            let asset = resolve_platform_asset(&agent_id);
            match asset.kind {
                PlatformAssetKind::Png => PlatformIcon::new(agent_id)
                    .size(size::NAV_ICON)
                    .into_any_element(),
                PlatformAssetKind::Svg => {
                    let mut svg = gpui::svg()
                        .path(asset.path)
                        .flex_shrink_0()
                        .size(size::NAV_ICON)
                        .text_color(icon_fg);
                    if !selected {
                        svg = svg
                            .group_hover(group_name, move |style| style.text_color(icon_hover_fg));
                    }
                    svg.into_any_element()
                }
            }
        }
        NavIcon::Monogram(letters) => {
            let tokens = theme::tokens(cx);
            let mut badge = gpui::div()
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
                .text_color(icon_fg)
                .child(letters);
            if !selected {
                badge = badge.group_hover(group_name, move |style| style.text_color(icon_hover_fg));
            }
            badge.into_any_element()
        }
    }
}

impl RenderOnce for NavRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let colors = nav_row_colors(self.selected, &tokens);
        let accessible = nav_row_accessible_label(&self.label, self.count, self.rail);
        let group_name: SharedString = format!("nav-row-{:?}", self.id).into();
        let mut root = gpui::div()
            .id(self.id)
            .group(group_name.clone())
            .role(Role::Link)
            .aria_label(accessible.clone())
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
            .text_color(colors.label_fg)
            .whitespace_nowrap()
            .active(move |style| style.bg(tokens.pressed));
        if !self.selected {
            root = root.hover(move |style| style.bg(tokens.hover));
        }
        let indicator_selector = self
            .automation_id
            .as_ref()
            .map(|id| format!("{id}-indicator"));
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
        if let Some(bar_color) = colors.bar {
            let mut bar = gpui::div()
                .absolute()
                .left_0()
                .top(size::SELECTION_BAR_INSET)
                .bottom(size::SELECTION_BAR_INSET)
                .w(size::SELECTION_BAR)
                .rounded(radius::PILL)
                .bg(bar_color);
            if let Some(selector) = indicator_selector {
                bar = bar.debug_selector(move || selector);
            }
            root = root.bg(colors.bg).semibold().child(bar);
        }
        if ring {
            root = root.shadow(state::ring(tokens.accent));
        }
        // Expanded labels can also be truncated at narrow widths or large font scales;
        // rail buttons carry their label (and count when present) in the tooltip.
        root = root.tooltip(move |window, cx| flat_tooltip(accessible.clone(), window, cx));
        if let Some(handler) = self.on_click {
            root = root.on_click(move |event, window, cx| handler(event, window, cx));
        }
        root = root.child(icon_slot(
            self.icon,
            self.selected,
            colors.icon_fg,
            colors.icon_hover_fg,
            group_name,
            cx,
        ));
        if self.rail {
            return root;
        }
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
                    .text_color(colors.count_fg)
                    .child(count.to_string())
                    .into_any_element()
            })
        })
    }
}

/// Sentence-case `meta` 12 px `Semibold` `muted` group title (库 / 来源 / 洞察).
/// Hidden in the 52 px rail.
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
            .text_role(TextRole::Meta)
            .semibold()
            .text_color(theme::tokens(cx).muted)
            .child(self.label)
    }
}

/// 32 px ghost icon button triggered by any manifest [`Glyph`] inside a
/// [`SectionHeader`] action [`Menu`].
#[derive(IntoElement)]
struct GlyphMenuTrigger {
    id: ElementId,
    glyph: Glyph,
    label: SharedString,
    selected: bool,
}

impl Selectable for GlyphMenuTrigger {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for GlyphMenuTrigger {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let label = self.label;
        let group_name: SharedString = format!("section-action-{:?}", self.id).into();
        let resting_fg = if self.selected {
            tokens.ink
        } else {
            tokens.muted
        };
        let mut icon = gpui::svg()
            .path(self.glyph.path())
            .flex_shrink_0()
            .size(size::ICON)
            .text_color(resting_fg);
        if !self.selected {
            icon = icon.group_hover(group_name.clone(), move |style| {
                style.text_color(tokens.ink)
            });
        }
        let mut root = gpui::div()
            .id(self.id)
            .group(group_name)
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_expanded(self.selected)
            .track_focus(&focus.tab_stop(true))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(size::CONTROL_H)
            .rounded(radius::CONTROL)
            .text_color(resting_fg)
            .hover(move |style| style.bg(tokens.hover).text_color(tokens.ink))
            .active(move |style| style.bg(tokens.pressed).text_color(tokens.ink))
            .tooltip(move |window, cx| flat_tooltip(label.clone(), window, cx))
            .child(icon);
        if self.selected {
            root = root.bg(tokens.pressed);
        }
        if ring {
            root = root.shadow(state::ring(tokens.accent));
        }
        root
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
    title_action: Option<(SharedString, Handler)>,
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
            title_action: None,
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

    /// Give the title a separate navigation action, keeping the chevron for disclosure.
    pub fn on_title(
        mut self,
        id: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.title_action = Some((id.into(), Rc::new(handler)));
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

    /// Build a flat section action menu triggered by a 32 px [`Glyph`] icon
    /// button, keeping section controls visually cohesive with the header.
    pub fn glyph_menu(
        menu_id: impl Into<ElementId>,
        trigger_id: impl Into<ElementId>,
        glyph: Glyph,
        label: impl Into<SharedString>,
        items: Vec<MenuItem>,
    ) -> AnyElement {
        let label = label.into();
        let trigger = GlyphMenuTrigger {
            id: trigger_id.into(),
            glyph,
            label: label.clone(),
            selected: false,
        };
        Menu::new(menu_id, trigger, items)
            .label(label)
            .into_any_element()
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let toggle_group: SharedString = format!("section-toggle-{:?}", self.id).into();
        let chevron_selector = self
            .automation_id
            .as_ref()
            .map(|id| format!("{id}-chevron"));
        let busy_selector = self.automation_id.as_ref().map(|id| format!("{id}-busy"));
        let chevron_icon = gpui::svg()
            .path(Glyph::ChevronRight.path())
            .flex_shrink_0()
            .size(size::ICON)
            .text_color(tokens.muted)
            .group_hover(toggle_group.clone(), move |style| {
                style.text_color(tokens.ink)
            })
            .with_transformation(Transformation::rotate(gpui::radians(if self.open {
                std::f32::consts::FRAC_PI_2
            } else {
                0.0
            })));
        let mut chevron_box = gpui::div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(size::ICON)
            .child(chevron_icon);
        if let Some(selector) = chevron_selector {
            chevron_box = chevron_box.debug_selector(move || selector);
        }
        let busy_indicator = self.busy.then(|| {
            let mut slot = gpui::div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .child(Spinner::new().size(size::CHECK_GLYPH));
            if let Some(selector) = busy_selector {
                slot = slot.debug_selector(move || selector);
            }
            slot
        });
        let mut toggle = gpui::div()
            .id(self.id)
            .group(toggle_group)
            .role(Role::Button)
            .aria_label(self.toggle_label)
            .aria_expanded(self.open)
            .track_focus(&focus.tab_stop(true))
            .flex()
            .min_w_0()
            .flex_row()
            .items_center()
            .h(size::NAV_ROW)
            .rounded(radius::CONTROL)
            .text_role(TextRole::Meta)
            .semibold()
            .text_color(tokens.muted)
            .hover(move |style| style.bg(tokens.hover).text_color(tokens.ink));
        let label = gpui::div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(self.label.clone());
        let title = if let Some((id, action)) = self.title_action {
            let focus = state::keyed_focus(&id.clone().into(), None, window, cx);
            let selector = id.to_string();
            let mut title = gpui::div()
                .id(id.clone())
                .debug_selector(move || selector)
                .accessibility_id(id)
                .role(Role::Button)
                .aria_label(self.label)
                .track_focus(&focus.clone().tab_stop(true))
                .flex()
                .flex_1()
                .min_w_0()
                .flex_row()
                .items_center()
                .gap(spacing::XS)
                .h(size::NAV_ROW)
                .pl(spacing::ROW_X)
                .pr(spacing::XS)
                .rounded(radius::CONTROL)
                .text_role(TextRole::Meta)
                .semibold()
                .text_color(tokens.muted)
                .hover(move |style| style.bg(tokens.hover).text_color(tokens.ink))
                .on_click(move |event, window, cx| action(event, window, cx))
                .child(label)
                .children(busy_indicator);
            if state::focus_visible(&focus, window) {
                title = title.shadow(state::ring(tokens.accent));
            }
            toggle = toggle
                .flex_shrink_0()
                .w(size::NAV_ROW)
                .justify_center()
                .child(chevron_box);
            Some(title)
        } else {
            // Keep the chevron inside a fixed 32 px right-aligned slot so
            // whole-row toggles (`Platforms`) and split headers (`Projects`)
            // share the exact same chevron column regardless of title width or
            // background refresh spinners.
            let chevron_slot = gpui::div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(size::NAV_ROW)
                .h(size::NAV_ROW)
                .child(chevron_box);
            toggle = toggle
                .flex_1()
                .gap(spacing::XS)
                .pl(spacing::ROW_X)
                .child(label)
                .children(busy_indicator)
                .child(chevron_slot);
            None
        };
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
            .children(title)
            .child(toggle)
            .children(self.trailing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::contrast::{contrast_ratio, NON_TEXT_MIN, TEXT_MIN};

    #[test]
    fn nav_row_palette_enforces_semantic_restraint_and_four_chain_wcag_aa() {
        let chains = [
            ("light/mica", Tokens::light()),
            ("dark/mica", Tokens::dark()),
            ("light/opaque", Tokens::light().opaque()),
            ("dark/opaque", Tokens::dark().opaque()),
        ];
        for (name, tokens) in chains {
            let window = tokens.window_bg;
            let hover = tokens.hover.over(window);
            let selected_bg = tokens.selection.over(window);
            let tile = tokens.tile_bg.over(window);

            let inactive = nav_row_colors(false, &tokens);
            assert_eq!(inactive.bg, Tint::TRANSPARENT, "{name} inactive bg");
            assert_eq!(inactive.bar, None, "{name} inactive bar");
            assert_eq!(inactive.icon_fg, tokens.muted, "{name} inactive icon");
            assert_eq!(
                inactive.icon_hover_fg, tokens.ink,
                "{name} inactive hover icon"
            );
            assert_eq!(inactive.label_fg, tokens.ink, "{name} inactive label");
            assert_eq!(inactive.count_fg, tokens.muted, "{name} inactive count");

            let active = nav_row_colors(true, &tokens);
            assert_eq!(active.bg, tokens.selection, "{name} active bg");
            assert_eq!(active.bar, Some(tokens.accent), "{name} active bar");
            assert_eq!(active.icon_fg, tokens.accent_text, "{name} active icon");
            assert_eq!(active.label_fg, tokens.ink, "{name} active label");
            assert_eq!(active.count_fg, tokens.accent_text, "{name} active count");

            assert!(
                contrast_ratio(inactive.icon_fg, window) >= TEXT_MIN,
                "{name} muted icon on window_bg"
            );
            assert!(
                contrast_ratio(inactive.icon_hover_fg, hover) >= TEXT_MIN,
                "{name} hover icon on hover"
            );
            assert!(
                contrast_ratio(inactive.label_fg, window) >= TEXT_MIN,
                "{name} label on window_bg"
            );
            assert!(
                contrast_ratio(inactive.icon_fg, tile) >= TEXT_MIN,
                "{name} inactive monogram on tile_bg"
            );
            assert!(
                contrast_ratio(active.icon_fg, selected_bg) >= TEXT_MIN,
                "{name} active icon on selection"
            );
            assert!(
                contrast_ratio(active.icon_fg, tile) >= TEXT_MIN,
                "{name} active monogram on tile_bg"
            );
            assert!(
                contrast_ratio(active.label_fg, selected_bg) >= TEXT_MIN,
                "{name} active label on selection"
            );
            assert!(
                contrast_ratio(active.count_fg, selected_bg) >= TEXT_MIN,
                "{name} active count on selection"
            );
            assert!(
                contrast_ratio(active.bar.unwrap(), window) >= NON_TEXT_MIN,
                "{name} accent bar on window_bg"
            );
            assert!(
                contrast_ratio(active.bar.unwrap(), selected_bg) >= NON_TEXT_MIN,
                "{name} accent bar on selection"
            );
        }
    }

    #[test]
    fn rail_accessible_label_carries_count_without_crowding_expanded_mode() {
        let label = SharedString::from("Central Skills");
        assert_eq!(
            nav_row_accessible_label(&label, Some(12), true),
            "Central Skills (12)"
        );
        assert_eq!(
            nav_row_accessible_label(&label, None, true),
            "Central Skills"
        );
        assert_eq!(
            nav_row_accessible_label(&label, Some(12), false),
            "Central Skills"
        );
    }
}
