//! Presentation helpers for `ui::FontPicker`: trigger button and virtualized
//! list rows.

use gpui::{
    App, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_base::Selectable;

use super::{choose_row, FontPickerState, PickerRow};
use crate::i18n::{keys, t_with};
use crate::theme;
use crate::theme::tokens::{radius, settings as geo, size, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::icon::{Icon, IconName};
use crate::ui::state;

pub(super) struct PickerRowProps<'a> {
    pub entity: Entity<FontPickerState>,
    pub index: usize,
    pub row: &'a PickerRow,
    pub system_label: &'a SharedString,
    pub is_selected: bool,
    pub is_highlighted: bool,
    pub keyboard: bool,
    pub row_prefix: Option<&'a SharedString>,
    pub tokens: &'a Tokens,
}

pub(super) fn render_picker_row(props: PickerRowProps<'_>) -> gpui::Stateful<gpui::Div> {
    let PickerRowProps {
        entity,
        index,
        row,
        system_label,
        is_selected,
        is_highlighted,
        keyboard,
        row_prefix,
        tokens,
    } = props;
    let (primary, secondary): (SharedString, Option<SharedString>) = match row {
        PickerRow::SystemDefault => (system_label.clone(), None),
        PickerRow::Installed { family, localized } => (
            SharedString::from(family.clone()),
            localized.clone().map(SharedString::from),
        ),
        PickerRow::Custom(custom) => (
            t_with(
                keys::settingsPage::appearance::fontPickerApplyCustom,
                &[("name", custom.as_str())],
            ),
            None,
        ),
    };
    let bg = if is_highlighted || is_selected {
        tokens.hover
    } else {
        Tint::TRANSPARENT
    };
    let hover_bg = tokens.hover;
    let hover_entity = entity.clone();
    let row_selector = row_prefix
        .map(|p| format!("{p}-row-{index}"))
        .unwrap_or_else(|| format!("font-picker-row-{index}"));

    let mut item = gpui::div()
        .id(("font-picker-row", index))
        .debug_selector(move || row_selector)
        .role(Role::ListItem)
        .aria_label(primary.clone())
        .aria_selected(is_selected)
        .h(size::NAV_ROW)
        .w_full()
        .px(spacing::ROW_X)
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::SM)
        .rounded(radius::CONTROL)
        .cursor_pointer()
        .bg(bg)
        .hover(move |style| style.bg(hover_bg))
        .child(
            gpui::div()
                .flex()
                .flex_shrink_0()
                .size(size::ICON)
                .text_color(tokens.accent_text)
                .children(is_selected.then(|| Icon::new(IconName::Check).size(size::ICON))),
        )
        .child(
            gpui::div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_role(TextRole::Body)
                .text_color(tokens.ink)
                .child(primary),
        )
        .children(secondary.map(|alias| {
            gpui::div()
                .flex_shrink_0()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .whitespace_nowrap()
                .child(alias)
        }))
        .on_hover(move |hovered, window, cx| {
            if *hovered {
                hover_entity.update(cx, |state, cx| {
                    if state.highlighted != Some(index) {
                        state.highlighted = Some(index);
                        cx.notify();
                    }
                });
                window.refresh();
            }
        })
        .on_click(move |_, window, cx| choose_row(&entity, index, window, cx));
    if is_highlighted {
        item = item.aria_active_descendant();
        if keyboard {
            item = item.shadow(state::ring(tokens.accent));
        }
    }
    item
}

/// Visual trigger button rendered inside `Popover::trigger`. Focus is owned by
/// the enclosing `Combobox` so Tab order never duplicates.
#[derive(IntoElement)]
pub(super) struct TriggerButton {
    pub id: ElementId,
    pub label: SharedString,
    pub accessible_name: SharedString,
    pub debug_id: Option<SharedString>,
    pub disabled: bool,
    pub selected: bool,
    pub trigger_focus: FocusHandle,
}

impl Selectable for TriggerButton {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for TriggerButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let bg = if self.disabled {
            tokens.hover
        } else if self.selected {
            tokens.pressed.over(tokens.card_bg)
        } else {
            tokens.card_bg
        };
        let hover_bg = tokens.hover.over(tokens.card_bg);
        let active_bg = tokens.pressed.over(tokens.card_bg);
        let fg = if self.disabled {
            tokens.muted
        } else {
            tokens.ink
        };
        let ring = !self.disabled && state::focus_visible(&self.trigger_focus, window);

        let mut root = gpui::div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.accessible_name)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(spacing::SM)
            .w(geo::FONT_PICKER_W)
            .h(size::CONTROL_H)
            .px(spacing::MD)
            .rounded(radius::CONTROL)
            .border_1()
            .border_color(tokens.border)
            .bg(bg)
            .text_role(TextRole::Body)
            .text_color(fg)
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(self.label),
            )
            .child(
                gpui::div()
                    .flex_shrink_0()
                    .text_color(tokens.muted)
                    .child(Icon::new(IconName::ChevronDown).size(size::ICON)),
            );
        if let Some(selector) = self.debug_id {
            root = root.debug_selector(move || selector.to_string());
        }
        if !self.disabled {
            root = root
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .active(move |style| style.bg(active_bg));
        }
        if ring {
            root = root.shadow(state::ring(tokens.accent));
        }
        root
    }
}
