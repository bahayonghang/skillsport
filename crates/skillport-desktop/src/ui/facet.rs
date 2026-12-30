//! Secondary in-page Facet sidebar primitives (`DESIGN.md` "Sidebar"):
//! completely decoupled from the global [`super::NavRow`].
//!
//! Key contracts enforced here:
//! - Zero `3 px` left-edge selection bars (reserved exclusively for the far-left
//!   global navigation sidebar). Active local filters use a calm rounded pill
//!   (`accent-wash` + `facet_active_border()` + `accent-text` Semibold).
//! - Actionable queue badges (`Updates available`, `AI review queue`) apply
//!   Badge-Count Decoupling: when `count > 0`, their pill fill is pre-composited
//!   onto `tokens.facet_panel_ground()` via `tokens.facet_badge_surface(...)`
//!   (`alpha == 1.0`, never double-stacked onto an active row's `accent_wash`);
//!   at `0`, they fall back to calm `muted` tabular numerals with no pill.
//! - Conditional per-row overflow (`...`) actions are only mounted when real
//!   actions exist and reveal cleanly on hover or keyboard focus-within as a
//!   right-edge overlay with zero horizontal label width jitter.

mod chrome;
mod panel;

pub use chrome::{
    FacetDivider, FacetHeaderButton, FacetIconButton, FacetSectionHeader, FacetSectionTier,
    FacetTreeBranch,
};
pub use panel::FacetPanel;

use std::rc::Rc;

use gpui::{
    div, AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};

use super::icon::{Glyph, Icon, KubaiIcon, KubaiVariant, UiGlyph};
use super::platform_icon::PlatformIcon;
use super::state;
use super::tooltip::flat_tooltip;
use crate::theme;
use crate::theme::tokens::{radius, size, skill_card as geo, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

pub(super) type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Semantic tone for an actionable Smart view queue badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacetBadgeTone {
    /// Updates available (`warning-wash` / `warning-text`).
    Warning,
    /// AI review queue (`secondary-wash` / `secondary-text`).
    Secondary,
}

impl FacetBadgeTone {
    /// Independently pre-composited opaque badge surface (`alpha == 1.0`) over
    /// the recessed Facet panel ground so dark active rows stay >= 4.5:1.
    pub fn surface(self, tokens: &Tokens) -> Tint {
        let wash = match self {
            Self::Warning => tokens.warning_wash,
            Self::Secondary => tokens.secondary_wash,
        };
        tokens.facet_badge_surface(wash)
    }

    pub fn text(self, tokens: &Tokens) -> Tint {
        match self {
            Self::Warning => tokens.warning_text,
            Self::Secondary => tokens.secondary_text,
        }
    }

    /// Actionable queues show a capsule pill only when `count > 0`.
    pub fn shows_pill(count: usize) -> bool {
        count > 0
    }
}

/// Leading visual slot of a [`FacetRow`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FacetLeading {
    /// Monochrome 16 px Kubai `line` `Outline` icon.
    Kubai(KubaiIcon),
    /// Monochrome 16 px legacy semantic glyph (not-yet-migrated pages).
    Glyph(Glyph),
    /// Deterministic 8 px repository color dot matching skill card footers.
    RepoDot(usize),
    /// Brand icon of the platform with this id.
    Platform(SharedString),
}

struct FacetRowState {
    container_focus: FocusHandle,
    hovered: bool,
}

/// One local-filter row in the Central Facet secondary sidebar.
#[derive(IntoElement)]
pub struct FacetRow {
    id: ElementId,
    automation_id: Option<SharedString>,
    label: SharedString,
    tooltip: Option<SharedString>,
    leading: FacetLeading,
    count: Option<usize>,
    badge_tone: Option<FacetBadgeTone>,
    marker: Option<(UiGlyph, SharedString)>,
    active: bool,
    overflow: Option<(SharedString, AnyElement)>,
    on_click: Option<Handler>,
}

impl FacetRow {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        leading: FacetLeading,
    ) -> Self {
        Self {
            id: id.into(),
            automation_id: None,
            label: label.into(),
            tooltip: None,
            leading,
            count: None,
            badge_tone: None,
            marker: None,
            active: false,
            overflow: None,
            on_click: None,
        }
    }

    /// Stable `AutomationId` and test selector (e.g. `central-facet-updates`).
    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
        self
    }

    /// Full label for tooltip and accessible name when the visible label is shortened.
    pub fn full_label(mut self, label: impl Into<SharedString>) -> Self {
        self.tooltip = Some(label.into());
        self
    }

    /// Right-aligned `tabular-nums` count.
    pub fn count(mut self, count: Option<usize>) -> Self {
        self.count = count;
        self
    }

    /// Promote non-zero counts into an AA-compliant semantic capsule pill.
    pub fn badge_tone(mut self, tone: FacetBadgeTone) -> Self {
        self.badge_tone = Some(tone);
        self
    }

    /// Small trailing indicator glyph (e.g. pinned repository or saved view).
    pub fn marker(mut self, glyph: impl Into<UiGlyph>, meaning: impl Into<SharedString>) -> Self {
        self.marker = Some((glyph.into(), meaning.into()));
        self
    }

    /// Local-filter active styling (`accent-wash` + `1 px` border + `accent-text` Semibold).
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Conditional hover/focus-within overflow trigger (`...`). Only pass when
    /// the row has real available actions.
    pub fn overflow(mut self, key: impl Into<SharedString>, trigger: AnyElement) -> Self {
        self.overflow = Some((key.into(), trigger));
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

fn leading_slot(
    leading: FacetLeading,
    active: bool,
    automation_id: Option<&SharedString>,
    tokens: &Tokens,
) -> AnyElement {
    let mut slot = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(size::ICON);
    if active {
        if let Some(id) = automation_id.cloned() {
            slot = slot.debug_selector(move || format!("{id}-active"));
        }
    }
    match leading {
        FacetLeading::Kubai(icon) => {
            let fg = if active {
                tokens.accent_text
            } else {
                tokens.muted
            };
            slot.child(
                Icon::new(icon.asset(KubaiVariant::Outline))
                    .size(size::ICON)
                    .text_color(fg),
            )
            .into_any_element()
        }
        FacetLeading::Glyph(glyph) => {
            let fg = if active {
                tokens.accent_text
            } else {
                tokens.muted
            };
            slot.child(Icon::new(glyph).size(size::ICON).text_color(fg))
                .into_any_element()
        }
        FacetLeading::Platform(id) => slot
            .child(PlatformIcon::new(id).size(size::ICON).color(if active {
                tokens.accent_text
            } else {
                tokens.muted
            }))
            .into_any_element(),
        FacetLeading::RepoDot(index) => {
            let mut dot = div()
                .flex_shrink_0()
                .size(geo::REPO_DOT)
                .rounded(radius::PILL)
                .bg(tokens.repo_dot_color(index));
            if let Some(id) = automation_id.cloned() {
                dot = dot.debug_selector(move || format!("{id}-dot"));
            }
            slot.child(dot).into_any_element()
        }
    }
}

fn count_slot(
    count: usize,
    badge_tone: Option<FacetBadgeTone>,
    active: bool,
    automation_id: Option<&SharedString>,
    tokens: &Tokens,
) -> AnyElement {
    if let Some(tone) = badge_tone.filter(|_| FacetBadgeTone::shows_pill(count)) {
        let mut pill = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .min_h(size::BADGE_H)
            .min_w(size::BADGE_H)
            .px(spacing::SM)
            .rounded(radius::PILL)
            .bg(tone.surface(tokens))
            .text_role(TextRole::Meta)
            .semibold()
            .text_color(tone.text(tokens))
            .child(count.to_string());
        if let Some(id) = automation_id.cloned() {
            pill = pill.debug_selector(move || format!("{id}-badge"));
        }
        return pill.into_any_element();
    }
    let color = if active && badge_tone.is_none() {
        tokens.accent_text
    } else {
        tokens.muted
    };
    let mut value = div()
        .flex_shrink_0()
        .text_role(TextRole::Meta)
        .regular()
        .text_color(color)
        .child(count.to_string());
    if let Some(id) = automation_id.cloned() {
        value = value.debug_selector(move || format!("{id}-count-{count}"));
    }
    value.into_any_element()
}

impl RenderOnce for FacetRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let row_focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&row_focus, window);

        let wrap_state = self.overflow.as_ref().map(|_| {
            window.use_keyed_state((self.id.clone(), "facet-wrap-state"), cx, |_, cx| {
                FacetRowState {
                    container_focus: cx.focus_handle(),
                    hovered: false,
                }
            })
        });
        let (hovered, revealed) = match &wrap_state {
            Some(state) => {
                let s = state.read(cx);
                let focus_within = s.container_focus.contains_focused(window, cx);
                (s.hovered, s.hovered || focus_within)
            }
            None => (false, false),
        };

        let accessible = self.tooltip.clone().unwrap_or_else(|| self.label.clone());
        let bg = if self.active {
            tokens.accent_wash
        } else if hovered {
            tokens.hover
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
            tokens.ink
        };

        let mut button = div()
            .id(self.id.clone())
            .role(Role::Button)
            .aria_label(accessible.clone())
            .aria_selected(self.active)
            .track_focus(&row_focus.tab_stop(true))
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::SM)
            .w_full()
            .h(size::NAV_ROW)
            .px(spacing::SM)
            .rounded(radius::CONTROL)
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_role(TextRole::Body)
            .text_color(fg)
            .whitespace_nowrap();
        if self.active {
            button = button.semibold();
        } else {
            button = button
                .hover(move |style| style.bg(tokens.hover))
                .active(move |style| style.bg(tokens.pressed));
        }
        if let Some(id) = self.automation_id.clone() {
            let selector = id.to_string();
            button = button.accessibility_id(id).debug_selector(move || selector);
        }
        if let Some((_, meaning)) = &self.marker {
            button = button.aria_description(meaning.clone());
        }
        if ring {
            button = button.shadow(state::ring(tokens.accent));
        }
        let tip = accessible;
        button = button.tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx));
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }

        let mut label_el = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(self.label);
        if let Some(id) = self.automation_id.clone() {
            label_el = label_el.debug_selector(move || format!("{id}-label"));
        }

        let trailing_opacity = if revealed { 0.0 } else { 1.0 };
        let marker_el = self.marker.map(|(glyph, _)| {
            div().flex_shrink_0().opacity(trailing_opacity).child(
                Icon::new(glyph)
                    .size(size::CHECK_GLYPH)
                    .text_color(if self.active {
                        tokens.accent_text
                    } else {
                        tokens.muted
                    }),
            )
        });
        let count_el = self.count.map(|count| {
            div()
                .flex_shrink_0()
                .opacity(trailing_opacity)
                .child(count_slot(
                    count,
                    self.badge_tone,
                    self.active,
                    self.automation_id.as_ref(),
                    &tokens,
                ))
        });

        let row_el = button
            .child(leading_slot(
                self.leading,
                self.active,
                self.automation_id.as_ref(),
                &tokens,
            ))
            .child(label_el)
            .children(marker_el)
            .children(count_el);

        let Some((overflow_key, trigger)) = self.overflow else {
            return row_el.into_any_element();
        };
        let state = wrap_state.expect("wrap state created for overflow row");
        let container_focus = state.read(cx).container_focus.clone();
        let hover_state = state.clone();

        let overlay_bg = if !revealed {
            Tint::TRANSPARENT
        } else if self.active {
            tokens.facet_badge_surface(tokens.accent_wash)
        } else if hovered {
            tokens.hover.over(tokens.facet_panel_ground())
        } else {
            tokens.facet_panel_ground()
        };

        let inner_key = overflow_key.clone();
        let mut inner = div()
            .flex()
            .items_center()
            .justify_center()
            .w(size::CONTROL_H)
            .h(size::NAV_ROW)
            .rounded(radius::CONTROL)
            .bg(overlay_bg)
            .child(trigger);
        if revealed {
            inner =
                inner.debug_selector(move || format!("central-facet-more-revealed-{inner_key}"));
        }

        let outer_key = overflow_key;
        div()
            .id((self.id, "facet-wrap"))
            .relative()
            .w_full()
            .flex()
            .items_center()
            .flex_shrink_0()
            .track_focus(&container_focus.tab_stop(false))
            .on_hover(move |is_hovered, window, cx| {
                let mut changed = false;
                hover_state.update(cx, |s, cx| {
                    if s.hovered != *is_hovered {
                        s.hovered = *is_hovered;
                        changed = true;
                        cx.notify();
                    }
                });
                if changed {
                    window.refresh();
                }
            })
            .child(row_el)
            .child(
                div()
                    .debug_selector(move || format!("central-facet-more-{outer_key}"))
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(size::CONTROL_H)
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(if revealed { 1.0 } else { 0.0 })
                    .child(inner),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::FacetBadgeTone;
    use crate::theme::contrast::{contrast_ratio, TEXT_MIN};
    use crate::theme::tokens::Tokens;

    #[test]
    fn actionable_badges_precomposite_to_opaque_and_clear_aa_across_all_chains() {
        let chains = [
            ("light/mica", Tokens::light()),
            ("dark/mica", Tokens::dark()),
            ("light/opaque", Tokens::light().opaque()),
            ("dark/opaque", Tokens::dark().opaque()),
        ];
        for (name, tokens) in chains {
            let active_row = tokens.accent_wash.over(tokens.facet_panel_ground());
            for tone in [FacetBadgeTone::Warning, FacetBadgeTone::Secondary] {
                let surface = tone.surface(&tokens);
                assert!(
                    surface.is_opaque(),
                    "{name} {tone:?} badge surface must be opaque (alpha == 1.0)"
                );
                let on_active = surface.over(active_row);
                assert_eq!(on_active, surface);
                let ratio = contrast_ratio(tone.text(&tokens), on_active);
                assert!(
                    ratio >= TEXT_MIN,
                    "{name} {tone:?} badge contrast {ratio:.2} < {TEXT_MIN}"
                );
            }
        }
    }

    #[test]
    fn actionable_badges_only_show_pills_for_positive_counts() {
        assert!(!FacetBadgeTone::shows_pill(0));
        assert!(FacetBadgeTone::shows_pill(1));
        assert!(FacetBadgeTone::shows_pill(42));
    }
}
