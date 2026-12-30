//! Zone 4 sidebar Ballast status bar (`DESIGN.md` "Sidebar").
//!
//! Renders a compact 2-line clickable runtime status card in expanded sidebar
//! mode and collapses to a single `32 x 32 px` status indicator button in the
//! `52 px` icon rail, preserving accessible name, keyboard focus ring, and flat
//! tooltip without crowding text or numbers into the rail slot.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};

use super::icon::{Glyph, KubaiIcon, KubaiVariant};
use super::progress::Spinner;
use super::state;
use super::tooltip::flat_tooltip;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, BallastTone, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Leading indicator inside [`BallastBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BallastIndicator {
    /// Static status dot (resting idle state; zero animation frames).
    Dot,
    /// Active background work spinner.
    Spinner,
    /// Static Kubai `line` `Outline` status icon.
    Kubai(KubaiIcon),
    /// Static monochrome legacy status glyph.
    Glyph(Glyph),
}

/// Compact Zone 4 runtime status bar positioned directly above `Settings`.
#[derive(IntoElement)]
pub struct BallastBar {
    id: ElementId,
    automation_id: Option<SharedString>,
    tone: BallastTone,
    indicator: BallastIndicator,
    primary: SharedString,
    detail: SharedString,
    accessible: SharedString,
    rail: bool,
    on_click: Option<Handler>,
}

impl BallastBar {
    pub fn new(
        id: impl Into<ElementId>,
        tone: BallastTone,
        indicator: BallastIndicator,
        primary: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        accessible: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            automation_id: None,
            tone,
            indicator,
            primary: primary.into(),
            detail: detail.into(),
            accessible: accessible.into(),
            rail: false,
            on_click: None,
        }
    }

    pub fn automation_id(mut self, id: impl Into<SharedString>) -> Self {
        self.automation_id = Some(id.into());
        self
    }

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

fn indicator_slot(indicator: BallastIndicator, fg: Tint, selector: Option<String>) -> AnyElement {
    let inner = match indicator {
        BallastIndicator::Dot => gpui::div()
            .flex_shrink_0()
            .size(size::STATUS_DOT)
            .rounded(radius::PILL)
            .bg(fg)
            .into_any_element(),
        BallastIndicator::Spinner => Spinner::new().size(size::ICON).color(fg).into_any_element(),
        BallastIndicator::Kubai(icon) => gpui::svg()
            .path(icon.path(KubaiVariant::Outline))
            .flex_shrink_0()
            .size(size::ICON)
            .text_color(fg)
            .into_any_element(),
        BallastIndicator::Glyph(glyph) => gpui::svg()
            .path(glyph.path())
            .flex_shrink_0()
            .size(size::ICON)
            .text_color(fg)
            .into_any_element(),
    };
    let mut slot = gpui::div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(size::NAV_ICON)
        .child(inner);
    if let Some(selector) = selector {
        slot = slot.debug_selector(move || selector);
    }
    slot.into_any_element()
}

impl RenderOnce for BallastBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let palette = tokens.ballast_palette(self.tone);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let accessible = self.accessible;
        let indicator_selector = self
            .automation_id
            .as_ref()
            .map(|id| format!("{id}-indicator"));
        let text_selector = self.automation_id.as_ref().map(|id| format!("{id}-text"));

        let mut root = gpui::div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(accessible.clone())
            .track_focus(&focus.tab_stop(true))
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .rounded(radius::CONTROL)
            .bg(palette.bg)
            .border_1()
            .border_color(palette.border)
            .hover(move |style| style.bg(palette.hover))
            .active(move |style| style.bg(palette.active))
            .tooltip(move |window, cx| flat_tooltip(accessible.clone(), window, cx));

        if let Some(id) = self.automation_id {
            let selector = id.to_string();
            root = root.accessibility_id(id).debug_selector(move || selector);
        }
        if ring {
            root = root.shadow(state::ring(tokens.accent));
        }
        if let Some(handler) = self.on_click {
            root = root.on_click(move |event, window, cx| handler(event, window, cx));
        }

        let indicator = indicator_slot(self.indicator, palette.indicator_fg, indicator_selector);

        if self.rail {
            return root
                .w(size::CONTROL_H)
                .h(size::NAV_ROW)
                .justify_center()
                .child(indicator);
        }

        let mut text = gpui::div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                gpui::div()
                    .w_full()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(TextRole::Meta)
                    .semibold()
                    .text_color(palette.primary_fg)
                    .child(self.primary),
            )
            .child(
                gpui::div()
                    .w_full()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(TextRole::Meta)
                    .regular()
                    .text_color(palette.detail_fg)
                    .child(self.detail),
            );
        if let Some(selector) = text_selector {
            text = text.debug_selector(move || selector);
        }

        root.w_full()
            .px(spacing::ROW_X)
            .py(spacing::SM)
            .gap(spacing::SM)
            .child(indicator)
            .child(text)
    }
}
