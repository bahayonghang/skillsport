//! Shared KPI / work-queue stat tile (`DESIGN.md` "Skill List & Cards").
//!
//! Renders a label (with optional leading `Glyph`), a prominent `Display`
//! metric value in `ink` with tabular numerals (`tnum`), and an optional
//! two-line clamped hint on a semantic surface wash (`radius::WELL`).
//! Interactive tiles (`on_click` set) expose `Role::Button`, pointer cursor,
//! hover/active states, keyboard Enter/Space activation and the 2 px inset
//! `accent` focus ring; static tiles expose `Role::Group` and stay out of the
//! Tab order.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};

use super::button::ClickHandler;
use super::icon::{Glyph, Icon};
use super::progress::Skeleton;
use super::state;
use super::tooltip::flat_tooltip;
use crate::i18n::{keys, t, t_with};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// Semantic surface tone of a [`StatTile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatTileTone {
    /// Mint `accent-wash` surface with `accent-text` label and icon.
    Accent,
    /// Lavender `secondary-wash` surface with `secondary-text` label and icon.
    Secondary,
    /// Neutral `tile-bg` surface with `muted` label and icon.
    #[default]
    Neutral,
}

impl StatTileTone {
    /// `(surface, label_fg)` resolved for the current token chain.
    pub fn colors(self, tokens: &Tokens) -> (Tint, Tint) {
        match self {
            StatTileTone::Accent => (tokens.tile_surface(tokens.accent_wash), tokens.accent_text),
            StatTileTone::Secondary => (
                tokens.tile_surface(tokens.secondary_wash),
                tokens.secondary_text,
            ),
            StatTileTone::Neutral => (tokens.tile_surface(tokens.tile_bg), tokens.muted),
        }
    }
}

/// Primary numeric / summary readout of a [`StatTile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatTileValue {
    /// Ready metric rendered with `TextRole::Display` in `tokens.ink` (`tnum`).
    Ready(SharedString),
    /// Fixed-height skeleton matching `TextRole::Display` so layout stays steady.
    Loading,
    /// Metric unavailable; displays `"--"` instead of `"0"`.
    Unavailable,
}

impl StatTileValue {
    /// Visible fallback text for [`StatTileValue::Unavailable`].
    pub const UNAVAILABLE_TEXT: &'static str = "--";
}

/// Reusable KPI / work-queue stat tile.
#[derive(IntoElement)]
pub struct StatTile {
    id: ElementId,
    label: SharedString,
    value: StatTileValue,
    tone: StatTileTone,
    icon: Option<Glyph>,
    hint: Option<SharedString>,
    tooltip: Option<SharedString>,
    debug_selector: Option<SharedString>,
    focus: Option<FocusHandle>,
    on_click: Option<ClickHandler>,
    min_w: Option<gpui::Pixels>,
    fixed_w: Option<gpui::Pixels>,
}

impl StatTile {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: StatTileValue,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value,
            tone: StatTileTone::Neutral,
            icon: None,
            hint: None,
            tooltip: None,
            debug_selector: None,
            focus: None,
            on_click: None,
            min_w: Some(size::STAT_TILE_MIN_W),
            fixed_w: None,
        }
    }

    /// Allow the tile to shrink evenly inside a fixed-column responsive grid
    /// without overflowing narrow rows.
    pub fn grid_cell(mut self) -> Self {
        self.min_w = None;
        self
    }

    /// Fix the tile to an explicit width (e.g. inset Readiness score plaque).
    pub fn w(mut self, width: gpui::Pixels) -> Self {
        self.fixed_w = Some(width);
        self.min_w = None;
        self
    }

    pub fn tone(mut self, tone: StatTileTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Style-guard-safe alias for [`Self::tooltip`] callable from `src/shell/`.
    pub fn hover_tooltip(self, text: impl Into<SharedString>) -> Self {
        self.tooltip(text)
    }

    pub fn debug_selector(mut self, selector: impl Into<SharedString>) -> Self {
        self.debug_selector = Some(selector.into());
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Formats the localized accessible name (`<label>: <value>`).
    pub fn accessible_label(label: &str, value: &StatTileValue) -> SharedString {
        let value_text: SharedString = match value {
            StatTileValue::Ready(text) => text.clone(),
            StatTileValue::Loading => t(keys::common::loading),
            StatTileValue::Unavailable => t(keys::ui::statUnavailable),
        };
        t_with(
            keys::ui::statAriaLabel,
            &[("label", label), ("value", value_text.as_ref())],
        )
    }
}

impl RenderOnce for StatTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let (surface, label_fg) = self.tone.colors(&tokens);
        let aria = Self::accessible_label(&self.label, &self.value);
        let interactive = self.on_click.is_some();

        let mut root = gpui::div()
            .id(self.id.clone())
            .role(if interactive {
                Role::Button
            } else {
                Role::Group
            })
            .aria_label(aria)
            .flex()
            .flex_col()
            .gap(spacing::XS)
            .p(spacing::MD)
            .rounded(radius::WELL)
            .bg(surface)
            .border_1()
            .border_color(tokens.border);

        if let Some(width) = self.fixed_w {
            root = root.w(width).flex_shrink_0();
        } else if let Some(min_w) = self.min_w {
            root = root.flex_1().min_w(min_w);
        } else {
            root = root.flex_1().min_w_0();
        }

        if let Some(selector) = self.debug_selector {
            let name = selector.to_string();
            root = root.accessibility_id(selector).debug_selector(move || name);
        }

        if let Some(text) = self.tooltip {
            root = root
                .aria_description(text.clone())
                .tooltip(move |window, cx| flat_tooltip(text.clone(), window, cx));
        }

        if let Some(on_click) = self.on_click {
            let focus = state::keyed_focus(&self.id, self.focus, window, cx);
            let hover_bg = tokens.hover.over(surface);
            let active_bg = tokens.pressed.over(surface);
            root = root
                .cursor_pointer()
                .track_focus(&focus.clone().tab_stop(true))
                .hover(move |style| style.bg(hover_bg))
                .active(move |style| style.bg(active_bg))
                .on_click(move |event, window, cx| on_click(event, window, cx));
            if state::focus_visible(&focus, window) {
                root = root.shadow(state::ring(tokens.accent));
            }
        }

        let label = gpui::div()
            .min_w_0()
            .text_role(TextRole::Meta)
            .text_color(label_fg)
            .child(self.label);
        let icon = self
            .icon
            .map(|glyph| Icon::new(glyph).size(size::ICON).text_color(label_fg));

        let value_node = match self.value {
            StatTileValue::Ready(text) => gpui::div()
                .text_role(TextRole::Display)
                .text_color(tokens.ink)
                .child(text)
                .into_any_element(),
            StatTileValue::Loading => Skeleton::new(size::STAT_TILE_SKELETON_H)
                .w(size::STAT_TILE_SKELETON_W)
                .into_any_element(),
            StatTileValue::Unavailable => gpui::div()
                .text_role(TextRole::Display)
                .text_color(tokens.muted)
                .child(StatTileValue::UNAVAILABLE_TEXT)
                .into_any_element(),
        };

        // A compact grid cell gives the full width to its wrapping label.
        // Anchor the counts to the same baseline even with mixed line counts.
        if self.min_w.is_none() && self.fixed_w.is_none() && self.hint.is_none() {
            return root.justify_between().child(label).child(
                gpui::div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(value_node)
                    .children(icon),
            );
        }

        let header = gpui::div()
            .flex()
            .items_center()
            .gap(spacing::XS)
            .min_w_0()
            .children(icon)
            .child(
                label
                    .flex_1()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap(),
            );
        root.child(header)
            .child(value_node)
            .children(self.hint.map(|hint| {
                gpui::div()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .line_clamp(2)
                    .child(hint)
            }))
    }
}
