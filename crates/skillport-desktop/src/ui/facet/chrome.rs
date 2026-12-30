//! Structural chrome for the secondary Facet sidebar: collapsible section and
//! repository owner headers, indented tree branches with `1 px` guides, header
//! controls (`Collapse all` / `Expand all`, `Pin` / `Unpin`), and section dividers.

use std::rc::Rc;

use gpui::{
    div, AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};

use super::super::icon::{Glyph, Icon, UiGlyph};
use super::super::state;
use super::super::tooltip::flat_tooltip;
use super::Handler;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// Visual hierarchy level for [`FacetSectionHeader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FacetSectionTier {
    /// Top-level Facet section (`Smart views`, `Saved views`, `Tag groups`, `Repositories`).
    #[default]
    Group,
    /// Secondary sub-section (`GitHub`, `Local`, tag group names).
    Sub,
    /// Collapsible GitHub owner node with right-aligned total count.
    Owner,
}

/// Collapsible section / sub-section / repository owner header for the Facet sidebar.
#[derive(IntoElement)]
pub struct FacetSectionHeader {
    id: ElementId,
    automation_id: Option<SharedString>,
    label: SharedString,
    toggle_label: SharedString,
    open: bool,
    tier: FacetSectionTier,
    count: Option<usize>,
    on_toggle: Option<Handler>,
    trailing: Vec<AnyElement>,
}

impl FacetSectionHeader {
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
            tier: FacetSectionTier::Group,
            count: None,
            on_toggle: None,
            trailing: Vec::new(),
        }
    }

    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
        self
    }

    pub fn tier(mut self, tier: FacetSectionTier) -> Self {
        self.tier = tier;
        self
    }

    /// Right-aligned total count (used on GitHub owner rows so counts never stick to names).
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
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

impl RenderOnce for FacetSectionHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let chevron = Icon::new(Glyph::ChevronRight)
            .size(size::CHECK_GLYPH)
            .text_color(tokens.muted)
            .rotate(gpui::radians(if self.open {
                std::f32::consts::FRAC_PI_2
            } else {
                0.0
            }));

        let (role, text_color) = match self.tier {
            FacetSectionTier::Group | FacetSectionTier::Sub => (TextRole::Meta, tokens.muted),
            FacetSectionTier::Owner => (TextRole::Body, tokens.ink),
        };

        let mut label_el = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(self.label.clone());
        if let Some(id) = self.automation_id.clone() {
            label_el = label_el.debug_selector(move || format!("{id}-label"));
        }

        let count_el = self.count.map(|count| {
            let mut value = div().child(count.to_string());
            if let Some(id) = self.automation_id.clone() {
                value = value.debug_selector(move || format!("{id}-count-{count}"));
            }
            let mut el = div()
                .flex_shrink_0()
                .text_role(TextRole::Meta)
                .regular()
                .text_color(tokens.muted)
                .child(value);
            if let Some(id) = self.automation_id.clone() {
                el = el.debug_selector(move || format!("{id}-count"));
            }
            el
        });

        let tip = self.label;
        let mut toggle = div()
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
            .px(spacing::SM)
            .rounded(radius::CONTROL)
            .text_role(role)
            .semibold()
            .text_color(text_color)
            .whitespace_nowrap()
            .hover(move |style| style.bg(tokens.hover))
            .active(move |style| style.bg(tokens.pressed))
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size(size::ICON)
                    .child(chevron),
            )
            .child(label_el)
            .children(count_el);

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

        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::XS)
            .w_full()
            .child(toggle)
            .children(self.trailing)
    }
}

/// Indented child container for repository tree branches, optionally painting
/// a crisp `1 px` vertical tree guide (`tokens.tree_guide()`).
#[derive(IntoElement)]
pub struct FacetTreeBranch {
    guide_id: Option<SharedString>,
    show_guide: bool,
    children: Vec<AnyElement>,
}

impl FacetTreeBranch {
    pub fn new(children: Vec<AnyElement>) -> Self {
        Self {
            guide_id: None,
            show_guide: false,
            children,
        }
    }

    /// Paint the `1 px` vertical tree guide line (GitHub 3-level owner branches).
    pub fn with_guide(mut self, id: impl Into<SharedString>) -> Self {
        self.show_guide = true;
        self.guide_id = Some(id.into());
        self
    }
}

impl RenderOnce for FacetTreeBranch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let guide = self.show_guide.then(|| {
            let mut line = div()
                .absolute()
                .left(spacing::SM)
                .top(spacing::XS)
                .bottom(spacing::XS)
                .w(size::HAIRLINE)
                .bg(tokens.tree_guide());
            if let Some(id) = self.guide_id {
                line = line.debug_selector(move || format!("central-facet-guide-{id}"));
            }
            line
        });
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(spacing::XS)
            .pl(size::TREE_INDENT)
            .children(guide)
            .children(self.children)
    }
}

/// Compact labeled icon+text action button for the Facet header (`Collapse all` / `Expand all`).
#[derive(IntoElement)]
pub struct FacetHeaderButton {
    id: ElementId,
    automation_id: Option<SharedString>,
    glyph: UiGlyph,
    label: SharedString,
    accessible_name: SharedString,
    tooltip: SharedString,
    on_click: Option<Handler>,
}

impl FacetHeaderButton {
    pub fn new(
        id: impl Into<ElementId>,
        glyph: impl Into<UiGlyph>,
        label: impl Into<SharedString>,
        accessible_name: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            automation_id: None,
            glyph: glyph.into(),
            label: label.into(),
            accessible_name: accessible_name.into(),
            tooltip: tooltip.into(),
            on_click: None,
        }
    }

    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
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

impl RenderOnce for FacetHeaderButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let tip = self.tooltip;
        let mut button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.accessible_name)
            .track_focus(&focus.tab_stop(true))
            .flex()
            .flex_row()
            .min_w_0()
            .items_center()
            .gap(spacing::XS)
            .h(size::CONTROL_H)
            .px(spacing::SM)
            .rounded(radius::CONTROL)
            .text_role(TextRole::Meta)
            .semibold()
            .text_color(tokens.ink)
            .whitespace_nowrap()
            .hover(move |style| style.bg(tokens.hover))
            .active(move |style| style.bg(tokens.pressed))
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .child(
                Icon::new(self.glyph)
                    .size(size::ICON)
                    .text_color(tokens.muted),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(self.label),
            );
        if let Some(id) = self.automation_id {
            let selector = id.to_string();
            button = button.accessibility_id(id).debug_selector(move || selector);
        }
        if ring {
            button = button.shadow(state::ring(tokens.accent));
        }
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        button
    }
}

/// Dedicated 32 px square glyph toggle button for the Facet header (`Pin` / `Unpin`).
#[derive(IntoElement)]
pub struct FacetIconButton {
    id: ElementId,
    automation_id: Option<SharedString>,
    glyph: UiGlyph,
    label: SharedString,
    active: bool,
    on_click: Option<Handler>,
}

impl FacetIconButton {
    pub fn new(
        id: impl Into<ElementId>,
        glyph: impl Into<UiGlyph>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            automation_id: None,
            glyph: glyph.into(),
            label: label.into(),
            active: false,
            on_click: None,
        }
    }

    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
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

impl RenderOnce for FacetIconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let bg = if self.active {
            tokens.accent_wash
        } else {
            Tint::TRANSPARENT
        };
        let border = if self.active {
            tokens.facet_active_border()
        } else {
            Tint::TRANSPARENT
        };
        let fg = if self.active {
            tokens.accent_text
        } else {
            tokens.muted
        };
        let tip = self.label.clone();
        let mut button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label)
            .aria_selected(self.active)
            .track_focus(&focus.tab_stop(true))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(size::CONTROL_H)
            .rounded(radius::CONTROL)
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .child(Icon::new(self.glyph).size(size::ICON));
        if !self.active {
            button = button
                .hover(move |style| style.bg(tokens.hover).text_color(tokens.ink))
                .active(move |style| style.bg(tokens.pressed));
        }
        if let Some(id) = self.automation_id {
            let selector = id.to_string();
            button = button.accessibility_id(id).debug_selector(move || selector);
        }
        if ring {
            button = button.shadow(state::ring(tokens.accent));
        }
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        button
    }
}

/// Subtle `1 px` hairline divider separating sibling Facet sections on the 4px grid.
#[derive(IntoElement)]
pub struct FacetDivider {
    automation_id: Option<SharedString>,
}

impl FacetDivider {
    pub fn new() -> Self {
        Self {
            automation_id: None,
        }
    }

    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
        self
    }
}

impl Default for FacetDivider {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for FacetDivider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut line = div()
            .flex_shrink_0()
            .w_full()
            .h(size::HAIRLINE)
            .my(spacing::MD)
            .bg(theme::tokens(cx).divider);
        if let Some(id) = self.automation_id {
            let selector = id.to_string();
            line = line.debug_selector(move || selector);
        }
        line
    }
}
