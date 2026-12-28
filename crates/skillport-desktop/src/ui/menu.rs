//! The self-drawn menu (`DESIGN.md` "Do": menus use `popup_surface` + 1 px
//! border + `.shadow_none()`; gpui-component `.dropdown_menu(..)` hard-codes a
//! shadow and is banned by the style guard).
//!
//! Built on gpui-base's unstyled `Popover`, which owns the open state, outside
//! click dismissal, `Esc`, and focus capture / restore. On top of it the menu
//! list takes focus when it opens and handles `↑` `↓` `Home` `End` to move
//! the highlight and `Enter` / `Space` to choose; choosing or `Esc` closes the
//! menu and focus returns to the trigger. The current item is marked with the
//! `hover` wash plus a check icon: `selection` fails contrast on the dark
//! flyout (W1-01).

use std::rc::Rc;

use gpui::{
    actions, Anchor, App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, KeyBinding,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use gpui_base::{Popover, Selectable};

use super::icon::{Icon, IconName};
use super::{state, OverlayLayer};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};

actions!(
    ui_menu,
    [SelectNext, SelectPrev, SelectFirst, SelectLast, Choose]
);

const CONTEXT: &str = "UiMenu";

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        KeyBinding::new("up", SelectPrev, Some(CONTEXT)),
        KeyBinding::new("home", SelectFirst, Some(CONTEXT)),
        KeyBinding::new("end", SelectLast, Some(CONTEXT)),
        KeyBinding::new("enter", Choose, Some(CONTEXT)),
        KeyBinding::new("space", Choose, Some(CONTEXT)),
    ]);
}

/// What a menu item runs when chosen.
pub type MenuAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// One row of a [`Menu`].
#[derive(Clone)]
pub struct MenuItem {
    pub id: ElementId,
    pub label: SharedString,
    pub icon: Option<IconName>,
    /// The current choice: `hover` wash + check icon.
    pub checked: bool,
    pub disabled: bool,
    /// Destructive item: `danger` text.
    pub danger: bool,
    /// Short trailing status or a second line for descriptive actions.
    pub detail: Option<SharedString>,
    stacked: bool,
    pub on_select: MenuAction,
}

impl MenuItem {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            checked: false,
            disabled: false,
            danger: false,
            detail: None,
            stacked: false,
            on_select: Rc::new(on_select),
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.stacked = true;
        self.detail(text)
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }
}

/// 延迟绘制的菜单不受弹窗遮罩裁剪。用栈顶实例而非业务 ID 区分同名替换。
#[derive(Default, PartialEq)]
pub(super) struct PopupOwner(Option<gpui::WeakFocusHandle>);

impl PopupOwner {
    pub(super) fn current(window: &Window, cx: &App) -> Self {
        Self(OverlayLayer::of(window, cx).and_then(|layer| {
            layer
                .read(cx)
                .modals
                .last()
                .map(|modal| modal.focus.downgrade())
        }))
    }
}

/// 外层 Popover 在捕获阶段先收起，阻止同一次按下再触发弹窗遮罩。
pub(super) fn consume_dialog_press(
    event: &gpui::MouseDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    if event.position.y >= size::TITLE_BAR && PopupOwner::current(window, cx).0.is_some() {
        cx.stop_propagation();
    }
}

/// Per-menu state kept across frames: the list focus and the highlight.
pub struct MenuState {
    focus: FocusHandle,
    owner: PopupOwner,
    highlighted: Option<usize>,
}

/// Index of the next enabled item from `from` in direction `step` (+1 / -1),
/// wrapping; `None` when every item is disabled.
pub fn step_highlight(enabled: &[bool], from: Option<usize>, step: isize) -> Option<usize> {
    let count = enabled.len();
    if count == 0 {
        return None;
    }
    let count_i = count as isize;
    let start = match from {
        Some(index) => index as isize,
        None if step > 0 => -1,
        None => count_i,
    };
    (1..=count_i)
        .map(|offset| (start + step * offset).rem_euclid(count_i) as usize)
        .find(|&index| enabled[index])
}

/// Where the highlight starts when the menu opens: the checked item, else the
/// first enabled one.
pub fn initial_highlight(items: &[MenuItem]) -> Option<usize> {
    items
        .iter()
        .position(|item| item.checked && !item.disabled)
        .or_else(|| items.iter().position(|item| !item.disabled))
}

/// A trigger plus a flat dropdown menu.
#[derive(IntoElement)]
pub struct Menu<T: Selectable + IntoElement + 'static> {
    id: ElementId,
    trigger: T,
    items: Vec<MenuItem>,
    label: Option<SharedString>,
    default_open: bool,
    min_w: gpui::Pixels,
}

impl<T: Selectable + IntoElement + 'static> Menu<T> {
    pub fn new(id: impl Into<ElementId>, trigger: T, items: Vec<MenuItem>) -> Self {
        Self {
            id: id.into(),
            trigger,
            items,
            label: None,
            default_open: false,
            min_w: size::MENU_MIN_W,
        }
    }

    /// Accessible name of the menu surface.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Open on first render (gallery screenshots).
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn min_w(mut self, width: gpui::Pixels) -> Self {
        self.min_w = width;
        self
    }
}

impl<T: Selectable + IntoElement + 'static> RenderOnce for Menu<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let initial = initial_highlight(&self.items);
        let menu = window.use_keyed_state(self.id.clone(), cx, |window, cx| MenuState {
            focus: cx.focus_handle(),
            owner: PopupOwner::current(window, cx),
            highlighted: initial,
        });
        let focus = menu.read(cx).focus.clone();
        let items = self.items;
        let label = self.label.unwrap_or_default();
        let min_w = self.min_w;
        let on_open = menu.clone();

        let mut popup = Popover::new(self.id);
        if menu.read(cx).owner != PopupOwner::current(window, cx) {
            popup = popup.open(false);
        }
        popup
            .anchor(Anchor::TopLeft)
            .offset(spacing::XS)
            .default_open(self.default_open)
            .track_focus(&focus)
            .trigger(self.trigger)
            .on_open_change(move |open, window, cx| {
                if *open {
                    on_open.update(cx, |state, cx| {
                        state.owner = PopupOwner::current(window, cx);
                        state.highlighted = initial;
                        cx.notify();
                    });
                }
            })
            .content(move |_, window, cx| {
                let popover = cx.entity();
                let tokens = theme::tokens(cx);
                let highlighted = menu.read(cx).highlighted;
                let keyboard = window.last_input_was_keyboard();
                let enabled: Rc<Vec<bool>> = Rc::new(items.iter().map(|i| !i.disabled).collect());
                let actions: Rc<Vec<MenuAction>> =
                    Rc::new(items.iter().map(|i| i.on_select.clone()).collect());

                let step = |delta: isize, menu: gpui::Entity<MenuState>, enabled: Rc<Vec<bool>>| {
                    move |window: &mut Window, cx: &mut App| {
                        menu.update(cx, |state, cx| {
                            state.highlighted = step_highlight(&enabled, state.highlighted, delta);
                            cx.notify();
                        });
                        window.refresh();
                    }
                };
                let next = step(1, menu.clone(), enabled.clone());
                let prev = step(-1, menu.clone(), enabled.clone());
                let first = step(1, menu.clone(), enabled.clone());
                let last = step(-1, menu.clone(), enabled.clone());
                let reset_first = menu.clone();
                let reset_last = menu.clone();
                let choose_menu = menu.clone();
                let choose_popover = popover.clone();
                let choose_actions = actions.clone();

                gpui::div()
                    .id("ui-menu")
                    .key_context(CONTEXT)
                    .track_focus(&focus)
                    .role(Role::Menu)
                    .aria_label(label.clone())
                    .on_mouse_down_out(consume_dialog_press)
                    .on_action(move |_: &SelectNext, window, cx| next(window, cx))
                    .on_action(move |_: &SelectPrev, window, cx| prev(window, cx))
                    .on_action(move |_: &SelectFirst, window, cx| {
                        reset_first.update(cx, |state, _| state.highlighted = None);
                        first(window, cx)
                    })
                    .on_action(move |_: &SelectLast, window, cx| {
                        reset_last.update(cx, |state, _| state.highlighted = None);
                        last(window, cx)
                    })
                    .on_action(move |_: &Choose, window, cx| {
                        let Some(index) = choose_menu.read(cx).highlighted else {
                            return;
                        };
                        choose_popover.update(cx, |state, cx| state.dismiss(window, cx));
                        (choose_actions[index])(window, cx);
                    })
                    .flex()
                    .flex_col()
                    .min_w(min_w)
                    .p(spacing::XS)
                    .bg(tokens.popup_surface())
                    .border_1()
                    .border_color(tokens.popup_edge())
                    .rounded(radius::MENU)
                    .shadow_none()
                    .children(items.iter().enumerate().map(|(index, item)| {
                        let is_highlighted = highlighted == Some(index);
                        let fg = if item.disabled {
                            tokens.muted
                        } else if item.danger {
                            tokens.danger
                        } else {
                            tokens.ink
                        };
                        let bg = if !item.disabled && (is_highlighted || item.checked) {
                            tokens.hover
                        } else {
                            Tint::TRANSPARENT
                        };
                        let leading = if item.checked {
                            Some(IconName::Check)
                        } else {
                            item.icon.clone()
                        };
                        let selector = format!("menu-item-{}", item.id);
                        let mut row = gpui::div()
                            .id(item.id.clone())
                            .debug_selector(move || selector)
                            .role(Role::MenuItem)
                            .aria_label(item.label.clone())
                            .min_h(size::NAV_ROW)
                            .px(spacing::ROW_X)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(spacing::SM)
                            .rounded(radius::CONTROL)
                            .text_role(TextRole::Body)
                            .text_color(fg)
                            .bg(bg)
                            .child(
                                gpui::div()
                                    .flex()
                                    .flex_shrink_0()
                                    .size(size::ICON)
                                    .text_color(if item.checked && !item.disabled {
                                        tokens.accent_text
                                    } else {
                                        fg
                                    })
                                    .children(leading.map(|icon| Icon::new(icon).size(size::ICON))),
                            );
                        let detail = item.detail.clone().map(|text| {
                            gpui::div()
                                .flex_shrink_0()
                                .text_role(TextRole::Meta)
                                .text_color(tokens.muted)
                                .child(text)
                        });
                        let label = gpui::div().min_w_0().child(item.label.clone());
                        row = if item.stacked {
                            row.py(spacing::SM).child(
                                gpui::div()
                                    .flex()
                                    .flex_col()
                                    .gap(spacing::XS)
                                    .max_w(size::MENU_DESCRIPTION_W)
                                    .child(label.semibold())
                                    .children(detail),
                            )
                        } else {
                            row.child(label.flex_1()).children(detail)
                        };
                        if let Some(detail) = item.detail.clone() {
                            row = row.aria_description(detail);
                        }
                        if item.checked {
                            row = row.aria_selected(true);
                        }
                        if is_highlighted {
                            row = row.aria_active_descendant();
                            if keyboard {
                                row = row.shadow(state::ring(tokens.accent));
                            }
                        }
                        if !item.disabled {
                            let hover_menu = menu.clone();
                            let click_popover = popover.clone();
                            let action = item.on_select.clone();
                            let hover = tokens.hover;
                            row = row
                                .hover(move |style| style.bg(hover))
                                .on_hover(move |hovered, window, cx| {
                                    if *hovered {
                                        hover_menu.update(cx, |state, cx| {
                                            state.highlighted = Some(index);
                                            cx.notify();
                                        });
                                        window.refresh();
                                    }
                                })
                                .on_click(move |_, window, cx| {
                                    click_popover.update(cx, |state, cx| state.dismiss(window, cx));
                                    action(window, cx);
                                });
                        }
                        row
                    }))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::step_highlight;

    #[test]
    fn highlight_skips_disabled_items_and_wraps() {
        let enabled = [true, false, true, true];
        assert_eq!(step_highlight(&enabled, None, 1), Some(0));
        assert_eq!(step_highlight(&enabled, Some(0), 1), Some(2));
        assert_eq!(step_highlight(&enabled, Some(3), 1), Some(0));
        assert_eq!(step_highlight(&enabled, Some(0), -1), Some(3));
        assert_eq!(step_highlight(&enabled, Some(2), -1), Some(0));
        assert_eq!(step_highlight(&enabled, None, -1), Some(3));
        assert_eq!(step_highlight(&[false, false], None, 1), None);
        assert_eq!(step_highlight(&[], None, 1), None);
    }
}
