//! Structured choice controls shared across dialogs and pages:
//! - [`RadioCardGroup`] / [`RadioCardOption`]: left-aligned selectable radio
//!   cards with `Role::RadioGroup` / `Role::RadioButton`, `a11y_disabled`,
//!   roving keyboard arrows, and shared [`radio_box`](super::toggle::radio_box).
//! - [`CountTabStrip`] / [`CountTabItem`]: compact count-pill tab strip with
//!   `Role::TabList` / `Role::Tab`, roving keyboard arrows, and focus tracking.
//!   A zero count is a muted numeral without a pill, as on Facet rows.

use std::rc::Rc;

use gpui::{
    accesskit::Toggled, App, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use gpui_base::A11yDisabledExt as _;

use super::segmented::key_target;
use super::state;
use super::toggle::radio_box;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// Callback invoked when a choice index is activated (index, move_focus).
pub type ChoiceSelectHandler = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;

/// One left-aligned selectable radio card inside [`RadioCardGroup`].
pub struct RadioCardOption {
    pub id: SharedString,
    pub title: SharedString,
    pub description: SharedString,
    pub selected: bool,
    pub disabled: bool,
    pub focus: FocusHandle,
    pub tab_stop: bool,
}

/// Vertical group of left-aligned selectable radio cards (`Role::RadioGroup`).
#[derive(IntoElement)]
pub struct RadioCardGroup {
    id: SharedString,
    aria_label: SharedString,
    options: Vec<RadioCardOption>,
    selected_index: usize,
    arrow_enabled: bool,
    on_select: Option<ChoiceSelectHandler>,
}

impl RadioCardGroup {
    pub fn new(
        id: impl Into<SharedString>,
        aria_label: impl Into<SharedString>,
        options: Vec<RadioCardOption>,
    ) -> Self {
        let selected_index = options.iter().position(|o| o.selected).unwrap_or(0);
        let arrow_enabled = options.iter().filter(|o| !o.disabled).count() > 1;
        Self {
            id: id.into(),
            aria_label: aria_label.into(),
            options,
            selected_index,
            arrow_enabled,
            on_select: None,
        }
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(usize, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for RadioCardGroup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let count = self.options.len();
        let selected_index = self.selected_index;
        let selector = self.id.to_string();
        let mut group = gpui::div()
            .id(self.id.clone())
            .debug_selector(move || selector)
            .role(Role::RadioGroup)
            .aria_label(self.aria_label)
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .gap(spacing::SM);

        if self.arrow_enabled {
            if let Some(on_select) = self.on_select.clone() {
                group = group.on_key_down(move |event: &KeyDownEvent, w, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    if let Some(next) = key_target(&event.keystroke.key, selected_index, count) {
                        cx.stop_propagation();
                        on_select(next, true, w, cx);
                    }
                });
            }
        }

        for (index, option) in self.options.into_iter().enumerate() {
            let id = option.id;
            let selector = id.to_string();
            let ring = !option.disabled && state::focus_visible(&option.focus, window);
            let (bg, border, title_fg) = if option.disabled {
                (Tint::TRANSPARENT, tokens.divider, tokens.muted)
            } else if option.selected {
                (tokens.accent_wash, tokens.accent, tokens.ink)
            } else {
                (Tint::TRANSPARENT, tokens.border, tokens.ink)
            };

            let mut indicator = radio_box(option.selected, option.disabled, false, &tokens);
            if option.selected {
                let tag = format!("{id}-selected");
                indicator = indicator.debug_selector(move || tag.clone());
            } else if option.disabled {
                let tag = format!("{id}-disabled");
                indicator = indicator.debug_selector(move || tag.clone());
            }

            let mut card = gpui::div()
                .id(id.clone())
                .debug_selector(move || selector)
                .role(Role::RadioButton)
                .aria_label(option.title.clone())
                .aria_description(option.description.clone())
                .aria_toggled(if option.selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .flex()
                .flex_row()
                .items_start()
                .gap(spacing::MD)
                .w_full()
                .min_w_0()
                .px(spacing::MD)
                .py(spacing::MD)
                .rounded(radius::WELL)
                .border_1()
                .border_color(border)
                .bg(bg)
                .child(gpui::div().pt(spacing::XS).flex_shrink_0().child(indicator))
                .child(
                    gpui::div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(spacing::XS)
                        .child(
                            gpui::div()
                                .text_role(TextRole::Body)
                                .semibold()
                                .text_color(title_fg)
                                .child(option.title),
                        )
                        .child(
                            gpui::div()
                                .text_role(TextRole::Meta)
                                .text_color(tokens.muted)
                                .child(option.description),
                        ),
                );

            if !option.disabled {
                card = card.track_focus(&option.focus.tab_stop(option.tab_stop));
                if let Some(on_select) = self.on_select.clone() {
                    card = card.on_click(move |_, w, cx| on_select(index, true, w, cx));
                }
                if !option.selected {
                    let hover = tokens.hover;
                    let pressed = tokens.pressed;
                    card = card
                        .hover(move |style| style.bg(hover))
                        .active(move |style| style.bg(pressed));
                }
            }
            if ring {
                card = card.shadow(state::ring(tokens.accent));
            }
            group = group.child(card.a11y_disabled(option.disabled));
        }
        group
    }
}

/// Visual tone of a non-zero count pill inside [`CountTabItem`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountTabPillTone {
    Active,
    Danger,
    Count,
}

/// One tab inside [`CountTabStrip`].
pub struct CountTabItem {
    pub id: SharedString,
    pub label: SharedString,
    pub aria_label: SharedString,
    pub count: usize,
    pub selected: bool,
    pub pill_tone: CountTabPillTone,
    pub focus: FocusHandle,
}

/// Wrapping strip of compact count-pill tabs (`Role::TabList` / `Role::Tab`)
/// with roving Left/Right/Home/End keyboard navigation and focus tracking.
#[derive(IntoElement)]
pub struct CountTabStrip {
    id: SharedString,
    aria_label: SharedString,
    items: Vec<CountTabItem>,
    selected_index: usize,
    on_select: Option<ChoiceSelectHandler>,
}

impl CountTabStrip {
    pub fn new(
        id: impl Into<SharedString>,
        aria_label: impl Into<SharedString>,
        items: Vec<CountTabItem>,
    ) -> Self {
        let selected_index = items.iter().position(|item| item.selected).unwrap_or(0);
        Self {
            id: id.into(),
            aria_label: aria_label.into(),
            items,
            selected_index,
            on_select: None,
        }
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(usize, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CountTabStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let len = self.items.len();
        let selected_index = self.selected_index;
        let selector = self.id.to_string();
        let mut container = gpui::div()
            .id(self.id.clone())
            .debug_selector(move || selector)
            .role(Role::TabList)
            .aria_label(self.aria_label)
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(spacing::XS)
            .w_full()
            .min_w_0()
            .pb(spacing::SM)
            .border_b_1()
            .border_color(tokens.divider);

        if let Some(on_select) = self.on_select.clone() {
            container = container.on_key_down(move |event: &KeyDownEvent, w, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(next_idx) = key_target(&event.keystroke.key, selected_index, len) {
                    cx.stop_propagation();
                    on_select(next_idx, true, w, cx);
                }
            });
        }

        container.children(self.items.into_iter().enumerate().map(|(index, tab)| {
            let id = tab.id;
            let selector = id.to_string();
            let is_focused = tab.focus.is_focused(window);
            let ring = state::focus_visible(&tab.focus, window);

            let (tab_bg, tab_border, label_fg) = if tab.selected {
                (
                    tokens.accent_wash,
                    tokens.facet_active_border(),
                    tokens.accent_text,
                )
            } else {
                (
                    Tint::TRANSPARENT,
                    Tint::TRANSPARENT,
                    if tab.count > 0 {
                        tokens.ink
                    } else {
                        tokens.muted
                    },
                )
            };

            let count_selector = format!("{id}-count");
            let badge = gpui::div()
                .debug_selector(move || count_selector.clone())
                .flex_shrink_0()
                .text_role(TextRole::Meta)
                .child(tab.count.to_string());
            let badge = if tab.count == 0 {
                badge.regular().text_color(tokens.muted)
            } else {
                let (pill_bg, pill_fg) = match tab.pill_tone {
                    CountTabPillTone::Active => (tokens.accent, tokens.on_accent),
                    CountTabPillTone::Danger => (tokens.danger_wash, tokens.danger),
                    CountTabPillTone::Count => (tokens.tile_bg, tokens.ink),
                };
                badge
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_h(size::BADGE_H)
                    .min_w(size::BADGE_H)
                    .px(spacing::XS)
                    .rounded(radius::PILL)
                    .bg(pill_bg)
                    .text_color(pill_fg)
                    .semibold()
            };

            let label_selector = format!("{id}-label");
            let mut label_el = gpui::div()
                .debug_selector(move || label_selector.clone())
                .child(tab.label);
            if tab.selected {
                let active_selector = format!("{id}-active");
                label_el = gpui::div()
                    .debug_selector(move || active_selector.clone())
                    .child(label_el);
            }

            let mut item = gpui::div()
                .id(id.clone())
                .debug_selector(move || selector)
                .role(Role::Tab)
                .aria_selected(tab.selected)
                .aria_label(tab.aria_label)
                .track_focus(&tab.focus.tab_stop(tab.selected))
                .flex()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(spacing::XS)
                .min_h(size::CONTROL_H)
                .px(spacing::SM)
                .rounded(radius::PILL)
                .border_1()
                .border_color(tab_border)
                .bg(tab_bg)
                .text_role(TextRole::Meta)
                .text_color(label_fg)
                .whitespace_nowrap()
                .child(label_el)
                .child(badge);

            if let Some(on_select) = self.on_select.clone() {
                item = item.on_click(move |_, w, cx| on_select(index, true, w, cx));
            }
            if tab.selected {
                item = item.semibold();
            } else {
                let hover = tokens.hover;
                let ink = tokens.ink;
                item = item.hover(move |style| style.bg(hover).text_color(ink));
            }
            if is_focused {
                let focused_selector = format!("{id}-focused");
                item = item.child(gpui::div().debug_selector(move || focused_selector.clone()));
            }
            if ring {
                item = item.shadow(state::ring(tokens.accent));
            }
            item
        }))
    }
}
