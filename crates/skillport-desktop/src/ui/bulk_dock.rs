//! The floating bulk action dock shared by the pages with a selectable
//! [`CardList`] (`DESIGN.md` Layer 4: high-coverage notice surface,
//! 1 px edge, 1 px top specular highlight, concentric
//! `radius::DIALOG` corners, no outer shadow).
//!
//! [`BulkDock`] owns when the dock shows, the trailing scroll clearance of the
//! list and the toast lift, and it draws the button that clears the selection.
//! The page supplies the count and the actions, mounts the frame inside its
//! `relative` results viewport, and reports [`BulkDock::toast_bottom_offset`]
//! for its route in `shell/pages.rs`, which drops the lift when another page is
//! shown. An open modal suspends the lift (`ui/layer.rs`).

use gpui::{
    canvas, div, AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};

use super::layer::set_toast_bottom_offset;
use super::skill_card::{CardList, CardListEvent, SelectableScenario};
use super::{Button, IconName};
use crate::i18n::{keys::central as c, t};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};

pub struct BulkDock<S: SelectableScenario> {
    list: Entity<CardList<S>>,
    ready: bool,
    /// Clearance of the last measured dock height; zero while hidden.
    measured: Pixels,
    _selection: Subscription,
}

impl<S: SelectableScenario> BulkDock<S> {
    /// Hidden until the page reports [`Self::set_ready`] and a card is selected.
    pub fn new(list: Entity<CardList<S>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let selection = cx.subscribe_in(
            &list,
            window,
            |this, _, _: &CardListEvent<S::Action>, window, cx| {
                this.sync(cx);
                set_toast_bottom_offset(this.toast_bottom_offset(cx), window, cx);
            },
        );
        Self {
            list,
            ready: false,
            measured: Pixels::ZERO,
            _selection: selection,
        }
    }

    /// Whether the page has data its bulk actions can work on.
    pub fn set_ready(&mut self, ready: bool, cx: &mut Context<Self>) {
        self.ready = ready;
        self.sync(cx);
    }

    pub fn visible(&self, cx: &App) -> bool {
        self.ready && !self.list.read(cx).selection().is_empty()
    }

    /// How far toasts must rise to stay above the dock; zero while hidden.
    pub fn toast_bottom_offset(&self, cx: &App) -> Pixels {
        (self.clearance(cx) - spacing::LG).max(Pixels::ZERO)
    }

    fn clearance(&self, cx: &App) -> Pixels {
        if self.visible(cx) {
            self.measured.max(size::BULK_DOCK_CLEARANCE)
        } else {
            Pixels::ZERO
        }
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        if !self.visible(cx) {
            self.measured = Pixels::ZERO;
        }
        let clearance = self.clearance(cx);
        self.list
            .update(cx, |list, cx| list.set_bottom_clearance(clearance, cx));
    }

    fn set_measured(&mut self, needed: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if self.visible(cx) {
            self.measured = needed;
            self.sync(cx);
            set_toast_bottom_offset(self.toast_bottom_offset(cx), window, cx);
        }
    }

    /// The dock to mount over the results, or `None` while hidden. Elements are
    /// tagged `<scope>-bulk-dock`, `<scope>-bulk-count` and `<scope>-bulk-<slot>`.
    pub fn frame(
        this: &Entity<Self>,
        scope: &'static str,
        label: impl Into<SharedString>,
        cx: &App,
    ) -> Option<BulkDockFrame> {
        let state = this.read(cx);
        if !state.visible(cx) {
            return None;
        }
        let measured = state.measured;
        let list = state.list.clone();
        let clear = Button::new("clear-selection", t(c::bulkBarClearSelection))
            .ghost()
            .icon(IconName::Close)
            .accessible_name(t(c::bulkBarClearSelectionLabel))
            .on_click(move |_, _, cx| list.update(cx, |list, cx| list.clear_selection(cx)));
        let dock = this.downgrade();
        let measure = canvas(
            move |bounds, window, cx| {
                let needed = size::bulk_dock_clearance(bounds.size.height);
                if needed != measured {
                    window.defer(cx, move |window, cx| {
                        dock.update(cx, |dock, cx| dock.set_measured(needed, window, cx))
                            .ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        Some(BulkDockFrame {
            scope,
            label: label.into(),
            measure: measure.into_any_element(),
            items: Vec::new(),
            clear,
        })
    }
}

enum Item {
    Count(SharedString),
    Divider,
    Action(&'static str, AnyElement),
}

/// The dock surface; its items run left to right and wrap when narrow. Behind
/// them it always offers to clear the selection.
#[derive(IntoElement)]
pub struct BulkDockFrame {
    scope: &'static str,
    label: SharedString,
    measure: AnyElement,
    items: Vec<Item>,
    clear: Button,
}

impl BulkDockFrame {
    /// Standalone Layer 4 floating dock frame for pages that own a custom
    /// selection model (such as Skill Audit's `mount_key` Staging Dock) rather
    /// than a `CardList`-backed [`BulkDock`].
    pub fn standalone(scope: &'static str, label: impl Into<SharedString>, clear: Button) -> Self {
        Self {
            scope,
            label: label.into(),
            measure: gpui::Empty.into_any_element(),
            items: Vec::new(),
            clear,
        }
    }

    /// Attach an invisible layout-measurement overlay (e.g. a `canvas`) so the
    /// hosting page can track the dock's rendered height for clearance & toast lift.
    pub fn measure(mut self, measure: impl IntoElement) -> Self {
        self.measure = measure.into_any_element();
        self
    }

    /// The selected-count pill, followed by a divider.
    pub fn count(mut self, text: impl Into<SharedString>) -> Self {
        self.items.push(Item::Count(text.into()));
        self.divider()
    }

    pub fn divider(mut self) -> Self {
        self.items.push(Item::Divider);
        self
    }

    pub fn action(mut self, slot: &'static str, control: impl IntoElement) -> Self {
        self.items
            .push(Item::Action(slot, control.into_any_element()));
        self
    }
}

impl RenderOnce for BulkDockFrame {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let scope = self.scope;
        let clear = [
            Item::Divider,
            Item::Action("clear", self.clear.into_any_element()),
        ];
        let items = self.items.into_iter().chain(clear);
        let items = items.map(|item| match item {
            Item::Count(text) => div()
                .debug_selector(move || format!("{scope}-bulk-count"))
                .flex()
                .flex_shrink_0()
                .items_center()
                .min_h(size::BADGE_H)
                .px(spacing::MD)
                .py(spacing::XS)
                .rounded(radius::PILL)
                .bg(tokens.flyout_accent_pill())
                .text_color(tokens.accent_text)
                .text_role(TextRole::Meta)
                .semibold()
                .whitespace_nowrap()
                .child(text),
            Item::Divider => div()
                .w(size::HAIRLINE)
                .h(size::ICON)
                .bg(tokens.divider)
                .flex_shrink_0(),
            Item::Action(slot, control) => div()
                .flex_shrink_0()
                .min_w_0()
                .max_w_full()
                .debug_selector(move || format!("{scope}-bulk-{slot}"))
                .child(control),
        });
        let specular_top = div()
            .absolute()
            .top_0()
            .left(radius::DIALOG)
            .right(radius::DIALOG)
            .h(size::HAIRLINE)
            .bg(tokens.dialog_top_highlight());
        let dock = div()
            .id(SharedString::from(format!("{scope}-bulk-dock")))
            .debug_selector(move || format!("{scope}-bulk-dock"))
            .role(Role::Toolbar)
            .aria_label(self.label)
            .relative()
            .overflow_hidden()
            .max_w_full()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .bg(tokens.notice_surface())
            .border_1()
            .border_color(tokens.popup_edge())
            .rounded(radius::DIALOG)
            .shadow_none()
            .px(spacing::MD)
            .py(spacing::SM)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(spacing::SM)
            .child(specular_top)
            .child(self.measure)
            .children(items);
        div()
            .absolute()
            .bottom(spacing::LG)
            .left(spacing::LG)
            .right(spacing::LG)
            .flex()
            .justify_center()
            .child(dock)
    }
}
