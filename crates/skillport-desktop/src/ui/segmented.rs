//! Segmented control and Tabs: one choice out of a few, controlled.
//!
//! Keyboard follows the ARIA tabs pattern: only the selected item is a tab
//! stop, `←` / `→` (and `Home` / `End`) move the selection and the focus,
//! `Enter` / `Space` select the focused item.

use std::rc::Rc;

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};

use super::state::{self, Preview};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// `on_change` of a choice control: the newly selected index.
pub type ChangeHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// Pill segments in a recessed well (view switches: List / Grid).
    Segmented,
    /// Text tabs with a 3 px `accent` underline (page sections).
    Tabs,
    /// Lightweight semantic filter pills directly on the toolbar canvas
    /// (source filters: All / Local / Git / Manual), distinct from the
    /// neutral recessed `Segmented` view switch.
    FilterTabs,
}

/// Focus handles of the items, kept while the control renders.
struct ItemFocus(Vec<FocusHandle>);

#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    look: Look,
    items: Vec<SharedString>,
    selected: usize,
    disabled: bool,
    wraps: bool,
    full_width: bool,
    label: SharedString,
    preview: Option<(usize, Preview)>,
    on_change: Option<ChangeHandler>,
}

impl Segmented {
    /// `label` is the accessible name of the group.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            look: Look::Segmented,
            items: Vec::new(),
            selected: 0,
            disabled: false,
            wraps: false,
            full_width: false,
            label: label.into(),
            preview: None,
            on_change: None,
        }
    }

    /// The same control drawn as tabs.
    pub fn tabs(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            look: Look::Tabs,
            ..Self::new(id, label)
        }
    }

    /// Lightweight semantic filter tabs (`All / Local / Git / Manual`).
    pub fn filter_tabs(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            look: Look::FilterTabs,
            ..Self::new(id, label)
        }
    }

    pub fn items(mut self, items: impl IntoIterator<Item = SharedString>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.selected = index;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Goes on in another line where there is no room for all items, for example
    /// with large text. Only for tabs: the others are drawn as one shape.
    pub fn wraps(mut self) -> Self {
        self.wraps = true;
        self
    }

    /// Stretch the tab strip across its container width (for full-width divider tabs).
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Gallery only: pin a look on one item.
    pub fn preview(mut self, index: usize, preview: Preview) -> Self {
        self.preview = Some((index, preview));
        self
    }
}

/// The index an arrow / Home / End key moves to, if any.
pub fn key_target(key: &str, current: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match key {
        "left" | "up" => Some(if current == 0 { count - 1 } else { current - 1 }),
        "right" | "down" => Some((current + 1) % count),
        "home" => Some(0),
        "end" => Some(count - 1),
        _ => None,
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let count = self.items.len();
        let focus_state = window.use_keyed_state(self.id.clone(), cx, |_, _| ItemFocus(Vec::new()));
        let handles = focus_state.update(cx, |state, cx| {
            state.0.resize_with(count, || cx.focus_handle());
            state.0.clone()
        });
        let selected = self.selected.min(count.saturating_sub(1));
        let disabled = self.disabled;
        let on_change = self.on_change.clone();
        let key_handles = handles.clone();

        let group_id = self.id.clone();
        let mut group = gpui::div()
            .id(self.id.clone())
            .role(Role::TabList)
            .aria_label(self.label)
            .flex()
            .flex_row()
            .items_center()
            .text_role(TextRole::Body);
        group = match self.look {
            Look::Segmented => group
                .h(size::CONTROL_H)
                .p(spacing::XS)
                .gap(spacing::XS)
                .rounded(radius::WELL)
                .bg(tokens.tile_bg)
                .border_1()
                .border_color(tokens.border),
            Look::Tabs => group
                .h(size::CONTROL_H)
                .gap(spacing::LG)
                .border_b_1()
                .border_color(tokens.divider),
            Look::FilterTabs => group.h(size::CONTROL_H).gap(spacing::XS),
        };
        if self.wraps {
            group = group.h_auto().min_h(size::CONTROL_H).flex_wrap();
        }
        if self.full_width {
            group = group.w_full();
        }
        if !disabled {
            group = group.on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(next) = key_target(&event.keystroke.key, selected, count) {
                    cx.stop_propagation();
                    key_handles[next].focus(window, cx);
                    if next != selected {
                        if let Some(on_change) = on_change.as_ref() {
                            on_change(next, window, cx);
                        }
                    }
                }
            });
        }

        let item_height = if self.wraps {
            gpui::Length::from(size::CONTROL_H - size::HAIRLINE)
        } else {
            gpui::relative(1.).into()
        };
        let look = self.look;
        let preview = self.preview;
        group.children(self.items.into_iter().enumerate().map(|(index, label)| {
            let is_selected = index == selected;
            let pinned = preview.and_then(|(at, look)| (at == index).then_some(look));
            let ring = !disabled
                && (pinned == Some(Preview::FocusVisible)
                    || state::focus_visible(&handles[index], window));
            let hovered = pinned == Some(Preview::Hover);
            let fg = if disabled {
                tokens.muted
            } else if is_selected {
                match look {
                    Look::FilterTabs => tokens.accent_text,
                    Look::Segmented | Look::Tabs => tokens.ink,
                }
            } else if look == Look::FilterTabs && hovered {
                tokens.ink
            } else {
                tokens.muted
            };
            let tab_selector = format!("{group_id}-{index}");
            let mut item = gpui::div()
                .id(index)
                .debug_selector(move || tab_selector.clone())
                .role(Role::Tab)
                .aria_selected(is_selected)
                .aria_label(label.clone())
                .flex()
                .items_center()
                .justify_center()
                .h(item_height)
                .rounded(if look == Look::FilterTabs {
                    radius::PILL
                } else {
                    radius::CONTROL
                })
                .text_color(fg)
                .whitespace_nowrap()
                .child(label);
            item = if is_selected { item.semibold() } else { item };
            item = match look {
                Look::Segmented => {
                    let bg = if is_selected {
                        tokens.flyout()
                    } else if hovered {
                        tokens.hover
                    } else {
                        Tint::TRANSPARENT
                    };
                    // Disabled: the selected pill drops its raised fill and
                    // border so the whole group reads as inert.
                    let bg = if is_selected && disabled {
                        tokens.hover
                    } else {
                        bg
                    };
                    let item = item.px(spacing::MD).bg(bg);
                    if is_selected && !disabled {
                        item.border_1().border_color(tokens.border)
                    } else {
                        item
                    }
                }
                Look::Tabs => item
                    .px(spacing::XS)
                    .border_b(size::SELECTION_BAR)
                    .border_color(if is_selected && !disabled {
                        tokens.accent
                    } else {
                        Tint::TRANSPARENT
                    })
                    .when_hovered(hovered, tokens.ink),
                Look::FilterTabs => {
                    let bg = if is_selected && disabled {
                        tokens.hover
                    } else if is_selected {
                        tokens.accent_wash
                    } else if hovered {
                        tokens.hover
                    } else {
                        Tint::TRANSPARENT
                    };
                    let edge = if is_selected && !disabled {
                        tokens.facet_active_border()
                    } else {
                        Tint::TRANSPARENT
                    };
                    item.px(spacing::MD).bg(bg).border_1().border_color(edge)
                }
            };
            if !disabled {
                let hover = tokens.hover;
                let ink = tokens.ink;
                item = item
                    // Roving tab stop: only the selected item is in the tab
                    // order (flag set on the handle; see `button.rs`).
                    .track_focus(&handles[index].clone().tab_stop(is_selected));
                item = match look {
                    Look::Segmented if !is_selected => item.hover(move |style| style.bg(hover)),
                    Look::Tabs => item.hover(move |style| style.text_color(ink)),
                    Look::FilterTabs if !is_selected => {
                        item.hover(move |style| style.bg(hover).text_color(ink))
                    }
                    Look::Segmented | Look::FilterTabs => item,
                };
                if let Some(on_change) = self.on_change.clone() {
                    item = item.on_click(move |_, window, cx| {
                        if index != selected {
                            on_change(index, window, cx);
                        }
                    });
                }
            }
            if ring {
                item = item.shadow(state::ring(tokens.accent));
            }
            item
        }))
    }
}

/// `when(hovered, text_color)` for the pinned hover preview.
trait PinnedHover: Sized {
    fn when_hovered(self, hovered: bool, color: Tint) -> Self;
}

impl PinnedHover for gpui::Stateful<gpui::Div> {
    fn when_hovered(self, hovered: bool, color: Tint) -> Self {
        if hovered {
            self.text_color(color)
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::key_target;

    #[test]
    fn arrows_wrap_and_home_end_jump() {
        assert_eq!(key_target("right", 2, 3), Some(0));
        assert_eq!(key_target("left", 0, 3), Some(2));
        assert_eq!(key_target("right", 0, 3), Some(1));
        assert_eq!(key_target("home", 2, 3), Some(0));
        assert_eq!(key_target("end", 0, 3), Some(2));
        assert_eq!(key_target("enter", 0, 3), None);
        assert_eq!(key_target("right", 0, 0), None);
    }
}
