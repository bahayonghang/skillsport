//! The frame of an in-page facet panel: the header with `Collapse all` and
//! `Pin`, the scroll area, the right-hand divider and the panel ground of the
//! four theme chains. Pages supply sections of headers and rows;
//! `shell::facet_panel` wires the header to the shared expansion state.

use gpui::{
    div, AnyElement, App, ClickEvent, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::super::icon::semantic_icons;
use super::{FacetDivider, FacetHeaderButton, FacetIconButton};
use crate::i18n::{keys::central::v2 as v, t};
use crate::theme;
use crate::theme::tokens::{size, spacing, Tint};

/// Elements are tagged `<scope>-facets`, `<scope>-pin-facets`,
/// `facet-collapse-all` and `<scope>-facet-divider-<n>`.
#[derive(IntoElement)]
pub struct FacetPanel {
    scope: &'static str,
    collapse_all: Option<FacetHeaderButton>,
    pin: Option<FacetIconButton>,
    sections: Vec<Vec<AnyElement>>,
}

impl FacetPanel {
    pub fn new(scope: &'static str) -> Self {
        Self {
            scope,
            collapse_all: None,
            pin: None,
            sections: Vec::new(),
        }
    }

    /// `expanded`: nothing is collapsed, so the button collapses all groups.
    /// `accessible_name` says which page's groups it acts on.
    pub fn collapse_all(
        mut self,
        expanded: bool,
        accessible_name: SharedString,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let (glyph, label, tooltip) = if expanded {
            (
                semantic_icons::COLLAPSE_ALL_GROUPS,
                v::sidebarCollapseAllShort,
                v::sidebarCollapseAllGroups,
            )
        } else {
            (
                semantic_icons::EXPAND_ALL_GROUPS,
                v::sidebarExpandAllShort,
                v::sidebarExpandAllGroups,
            )
        };
        self.collapse_all = Some(
            FacetHeaderButton::new(
                "facet-collapse-all",
                glyph,
                t(label),
                accessible_name,
                t(tooltip),
            )
            .automation_id("facet-collapse-all")
            .on_click(on_click),
        );
        self
    }

    pub fn pin(
        mut self,
        pinned: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let (glyph, label) = if pinned {
            (semantic_icons::UNPIN, v::sidebarUnpin)
        } else {
            (semantic_icons::PIN, v::sidebarPin)
        };
        self.pin = Some(
            FacetIconButton::new("pin-facets", glyph, t(label))
                .automation_id(SharedString::from(format!("{}-pin-facets", self.scope)))
                .active(pinned)
                .on_click(on_click),
        );
        self
    }

    /// One top-level section, header first. Sections are separated by dividers.
    pub fn section(mut self, rows: Vec<AnyElement>) -> Self {
        self.sections.push(rows);
        self
    }
}

impl RenderOnce for FacetPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let scope = self.scope;
        // Sit directly on the parent `content_bg` canvas in Mica (avoiding a
        // second translucent `content_bg` stack that would brighten to `card_bg`)
        // and paint solid `content_bg` in opaque chains.
        let ground = if tokens.is_opaque_chain() {
            tokens.content_bg
        } else {
            Tint::TRANSPARENT
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(spacing::XS)
            .flex_shrink_0()
            .px(spacing::SM)
            .py(spacing::XS)
            .border_b_1()
            .border_color(tokens.divider)
            .child(div().min_w_0().flex_1().children(self.collapse_all))
            .children(self.pin);
        let mut body = div()
            .id(SharedString::from(format!("{scope}-facets-scroll")))
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .px(spacing::SM)
            .py(spacing::SM);
        for (index, rows) in self.sections.into_iter().enumerate() {
            if index > 0 {
                body = body.child(
                    FacetDivider::new().automation_id(SharedString::from(format!(
                        "{scope}-facet-divider-{}",
                        index - 1
                    ))),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(spacing::XS)
                    .children(rows),
            );
        }
        div()
            .id(SharedString::from(format!("{scope}-facets")))
            .debug_selector(move || format!("{scope}-facets"))
            .flex_shrink_0()
            .w(size::FACET_PANEL_W)
            .h_full()
            .flex()
            .flex_col()
            .bg(ground)
            .border_r_1()
            .border_color(tokens.divider)
            .overflow_hidden()
            .child(header)
            .child(body)
    }
}
