//! Reusable virtualized, shadow-free searchable font picker (UI-02).
//!
//! Wraps `gpui_base::Combobox` + `gpui_base::Popover` + `ui::virtual_list`
//! (`FixedRows::new(size::NAV_ROW)` and `VirtualListScrollHandle`). The flyout
//! uses the menu glass surface with a 1 px edge,
//! `radius::MENU`, and `.shadow_none()`. Current and highlighted items use
//! `tokens.hover` plus the check icon (never `tokens.selection`).

mod view;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    actions, Anchor, AnyView, App, Context, ElementId, Entity, EntityId, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Render,
    RenderOnce, Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window,
};
use gpui_base::{Combobox, Popover, PopoverState};

use super::input::{input_state, search_input, InputEvent, InputState};
use super::menu::{consume_dialog_press, PopupOwner};
use super::virtual_list::{virtual_list, FixedRows, VirtualListScrollHandle};
use crate::i18n::{keys, t};
use crate::platform::fonts::{filter_font_entries, FontEntry};
use crate::theme;
use crate::theme::tokens::{radius, settings as geo, size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use view::{render_picker_row, PickerRowProps, TriggerButton};

actions!(
    ui_font_picker,
    [
        OpenPicker,
        MoveDown,
        MoveUp,
        MoveFirst,
        MoveLast,
        ConfirmSelection,
        CancelPicker
    ]
);

const TRIGGER_CONTEXT: &str = "UiFontPickerTrigger";
const FLYOUT_CONTEXT: &str = "UiFontPicker";
const FLYOUT_INPUT_CONTEXT: &str = "UiFontPicker > Input";

const SYSTEM_KEYWORDS: &[&str] = &[
    "system",
    "default",
    "system default",
    "system font",
    "默认",
    "系统",
    "系统默认",
    "系统字体",
];

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("space", OpenPicker, Some(TRIGGER_CONTEXT)),
        KeyBinding::new("down", MoveDown, Some(FLYOUT_CONTEXT)),
        KeyBinding::new("up", MoveUp, Some(FLYOUT_CONTEXT)),
        KeyBinding::new("home", MoveFirst, Some(FLYOUT_CONTEXT)),
        KeyBinding::new("end", MoveLast, Some(FLYOUT_CONTEXT)),
        KeyBinding::new("enter", ConfirmSelection, Some(FLYOUT_CONTEXT)),
        KeyBinding::new("escape", CancelPicker, Some(FLYOUT_CONTEXT)),
        KeyBinding::new("down", MoveDown, Some(FLYOUT_INPUT_CONTEXT)),
        KeyBinding::new("up", MoveUp, Some(FLYOUT_INPUT_CONTEXT)),
        KeyBinding::new("home", MoveFirst, Some(FLYOUT_INPUT_CONTEXT)),
        KeyBinding::new("end", MoveLast, Some(FLYOUT_INPUT_CONTEXT)),
        KeyBinding::new("enter", ConfirmSelection, Some(FLYOUT_INPUT_CONTEXT)),
        KeyBinding::new("escape", CancelPicker, Some(FLYOUT_INPUT_CONTEXT)),
    ]);
}

/// Callback invoked when the user chooses a font (`None` = system default).
pub type FontSelectHandler = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

/// One row rendered inside the picker's virtualized list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerRow {
    /// Row 0: reset/default option (`None`).
    SystemDefault,
    /// Installed GPUI font family, with optional localized display alias.
    Installed {
        family: String,
        localized: Option<String>,
    },
    /// Explicit custom family entry when `query` does not exactly match an
    /// installed family or alias.
    Custom(String),
}

/// Compute the virtualized rows for `entries` and `query`.
pub fn build_picker_rows(entries: &[FontEntry], query: &str, system_label: &str) -> Vec<PickerRow> {
    let trimmed = query.trim();
    let needle = trimmed.to_lowercase();
    let mut rows = Vec::new();
    if trimmed.is_empty() || matches_system_default(&needle, system_label) {
        rows.push(PickerRow::SystemDefault);
    }
    for idx in filter_font_entries(entries, trimmed) {
        let entry = &entries[idx];
        rows.push(PickerRow::Installed {
            family: entry.family.clone(),
            localized: entry.localized.clone(),
        });
    }
    if !trimmed.is_empty() && !has_exact_installed_match(entries, &needle) {
        rows.push(PickerRow::Custom(trimmed.to_string()));
    }
    rows
}

fn matches_system_default(needle: &str, system_label: &str) -> bool {
    system_label.to_lowercase().contains(needle)
        || SYSTEM_KEYWORDS
            .iter()
            .any(|keyword| keyword.contains(needle) || needle.contains(keyword))
}

fn has_exact_installed_match(entries: &[FontEntry], needle: &str) -> bool {
    entries.iter().any(|entry| {
        entry.family.to_lowercase() == needle
            || entry.aliases.iter().any(|a| a.to_lowercase() == needle)
    })
}

fn format_trigger_label(
    selected: Option<&SharedString>,
    entries: &[FontEntry],
    system_label: &SharedString,
) -> SharedString {
    let Some(current) = selected.filter(|s| !s.trim().is_empty()) else {
        return system_label.clone();
    };
    let needle = current.trim().to_lowercase();
    if let Some(entry) = entries.iter().find(|e| e.family.to_lowercase() == needle) {
        return match entry.localized.as_deref() {
            Some(loc) => SharedString::from(format!("{} ({loc})", entry.family)),
            None => SharedString::from(entry.family.clone()),
        };
    }
    current.clone()
}

struct PickerProps {
    parent_view: EntityId,
    entries: Arc<[FontEntry]>,
    selected: Option<SharedString>,
    system_label: SharedString,
    search_placeholder: SharedString,
    debug_id: Option<SharedString>,
    focus: Option<FocusHandle>,
    on_select: Option<FontSelectHandler>,
}

pub(super) struct FontPickerState {
    open: bool,
    owner: PopupOwner,
    trigger_focus: FocusHandle,
    parent_view: Option<EntityId>,
    popover: Option<WeakEntity<PopoverState>>,
    search: Entity<InputState>,
    _search_sub: Subscription,
    query: String,
    entries: Arc<[FontEntry]>,
    selected: Option<SharedString>,
    system_label: SharedString,
    search_placeholder: SharedString,
    debug_id: Option<SharedString>,
    rows: Vec<PickerRow>,
    pub(super) highlighted: Option<usize>,
    fixed_rows: FixedRows,
    scroll: VirtualListScrollHandle,
    on_select: Option<FontSelectHandler>,
}

impl FontPickerState {
    fn new(search_placeholder: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = input_state(search_placeholder.clone(), window, cx);
        let search_sub = cx.subscribe_in(&search, window, |this, input, event, _, cx| {
            if let InputEvent::Change = event {
                let next = input.read(cx).value().to_string();
                if this.query != next {
                    this.query = next;
                    this.rebuild_rows();
                    this.highlighted = (!this.rows.is_empty()).then_some(0);
                    this.scroll.scroll_to_item(0, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
        });
        Self {
            open: false,
            owner: PopupOwner::default(),
            trigger_focus: cx.focus_handle(),
            parent_view: None,
            popover: None,
            search,
            _search_sub: search_sub,
            query: String::new(),
            entries: Arc::from([]),
            selected: None,
            system_label: SharedString::default(),
            search_placeholder,
            debug_id: None,
            rows: Vec::new(),
            highlighted: Some(0),
            fixed_rows: FixedRows::new(size::NAV_ROW),
            scroll: VirtualListScrollHandle::new(),
            on_select: None,
        }
    }

    fn sync(&mut self, props: PickerProps) {
        self.parent_view = Some(props.parent_view);
        if let Some(handle) = props.focus {
            self.trigger_focus = handle;
        }
        let entries_changed = !Arc::ptr_eq(&self.entries, &props.entries);
        let label_changed = self.system_label != props.system_label;
        self.entries = props.entries;
        self.selected = props.selected;
        self.system_label = props.system_label;
        self.search_placeholder = props.search_placeholder;
        self.debug_id = props.debug_id;
        self.on_select = props.on_select;
        if entries_changed || label_changed || self.rows.is_empty() {
            self.rebuild_rows();
            self.clamp_highlight();
        }
    }

    fn rebuild_rows(&mut self) {
        self.rows = build_picker_rows(&self.entries, &self.query, &self.system_label);
    }

    fn clamp_highlight(&mut self) {
        self.highlighted = if self.rows.is_empty() {
            None
        } else {
            Some(self.highlighted.unwrap_or(0).min(self.rows.len() - 1))
        };
    }

    fn initial_highlight(&self) -> Option<usize> {
        if self.rows.is_empty() {
            return None;
        }
        match self.selected.as_ref().filter(|s| !s.trim().is_empty()) {
            None => self
                .rows
                .iter()
                .position(|r| matches!(r, PickerRow::SystemDefault))
                .or(Some(0)),
            Some(sel) => {
                let needle = sel.trim().to_lowercase();
                self.rows
                    .iter()
                    .position(|r| {
                        matches!(r, PickerRow::Installed { family, .. } if family.to_lowercase() == needle)
                    })
                    .or(Some(0))
            }
        }
    }

    fn notify_parent(&self, cx: &mut Context<Self>) {
        if let Some(parent) = self.parent_view {
            App::notify(cx, parent);
        }
    }

    fn prepare_open(&mut self, cx: &mut Context<Self>) -> Entity<InputState> {
        self.open = true;
        self.query.clear();
        self.rebuild_rows();
        self.highlighted = self.initial_highlight();
        if let Some(idx) = self.highlighted {
            self.scroll.scroll_to_item(idx, ScrollStrategy::Nearest);
        }
        self.notify_parent(cx);
        cx.notify();
        self.search.clone()
    }

    fn prepare_close(
        &mut self,
        cx: &mut Context<Self>,
    ) -> (
        bool,
        Entity<InputState>,
        Option<WeakEntity<PopoverState>>,
        FocusHandle,
    ) {
        let was_open = self.open;
        self.open = false;
        if !self.query.is_empty() {
            self.query.clear();
            self.rebuild_rows();
        }
        if was_open {
            self.notify_parent(cx);
            cx.notify();
        }
        (
            was_open,
            self.search.clone(),
            self.popover.clone(),
            self.trigger_focus.clone(),
        )
    }

    fn move_highlight(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.rows.len();
        if count == 0 {
            self.highlighted = None;
            return;
        }
        let next = match self.highlighted {
            Some(current) => (current as isize + delta).rem_euclid(count as isize) as usize,
            None if delta >= 0 => 0,
            None => count - 1,
        };
        self.highlighted = Some(next);
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn jump_highlight(&mut self, target: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            self.highlighted = None;
            return;
        }
        let next = target.min(self.rows.len() - 1);
        self.highlighted = Some(next);
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn is_row_selected(&self, row: &PickerRow) -> bool {
        match (row, self.selected.as_ref().filter(|s| !s.trim().is_empty())) {
            (PickerRow::SystemDefault, None) => true,
            (PickerRow::Installed { family, .. }, Some(sel)) => {
                family.to_lowercase() == sel.trim().to_lowercase()
            }
            _ => false,
        }
    }
}

fn open_picker(picker: &Entity<FontPickerState>, window: &mut Window, cx: &mut App) {
    if picker.read(cx).open {
        return;
    }
    let search = picker.update(cx, |state, cx| {
        state.owner = PopupOwner::current(window, cx);
        state.prepare_open(cx)
    });
    if !search.read(cx).value().is_empty() {
        search.update(cx, |input, cx| input.set_value(String::new(), window, cx));
    }
    search.read(cx).focus_handle(cx).focus(window, cx);
}

fn close_picker(
    picker: &Entity<FontPickerState>,
    restore_focus: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let (was_open, search, popover, trigger_focus) =
        picker.update(cx, |state, cx| state.prepare_close(cx));
    if !search.read(cx).value().is_empty() {
        search.update(cx, |input, cx| input.set_value(String::new(), window, cx));
    }
    if let Some(popover) = popover.and_then(|weak| weak.upgrade()) {
        if popover.read(cx).is_open() {
            popover.update(cx, |state, cx| state.dismiss(window, cx));
        }
    }
    if restore_focus {
        trigger_focus.focus(window, cx);
    }
    if was_open {
        window.refresh();
    }
}

pub(super) fn choose_row(
    picker: &Entity<FontPickerState>,
    index: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let (row, handler) = {
        let state = picker.read(cx);
        (state.rows.get(index).cloned(), state.on_select.clone())
    };
    let Some(row) = row else { return };
    let value = match row {
        PickerRow::SystemDefault => None,
        PickerRow::Installed { family, .. } => Some(family),
        PickerRow::Custom(custom) => Some(custom),
    };
    close_picker(picker, true, window, cx);
    if let Some(on_select) = handler {
        on_select(value, window, cx);
    }
}

impl Render for FontPickerState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let debug_prefix = self.debug_id.clone();
        let flyout_selector = debug_prefix
            .as_ref()
            .map(|p| format!("{p}-flyout"))
            .unwrap_or_else(|| "font-picker-flyout".into());
        let search_selector = debug_prefix
            .as_ref()
            .map(|p| format!("{p}-search"))
            .unwrap_or_else(|| "font-picker-search".into());
        let row_count = self.rows.len();

        let list_body = if row_count == 0 {
            gpui::div()
                .px(spacing::ROW_X)
                .py(spacing::SM)
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(t(keys::settingsPage::appearance::fontPickerEmpty))
                .into_any_element()
        } else {
            let sizes = self.fixed_rows.sizes(row_count);
            let list_h = (size::NAV_ROW * row_count as f32).min(geo::FONT_PICKER_LIST_MAX_H);
            let keyboard = window.last_input_was_keyboard();
            let row_prefix = debug_prefix.clone();
            virtual_list(
                cx.entity(),
                "font-picker-rows",
                sizes,
                move |this, range, _, cx| {
                    let tokens = theme::tokens(cx);
                    let entity = cx.entity();
                    range
                        .map(|index| {
                            let row = &this.rows[index];
                            render_picker_row(PickerRowProps {
                                entity: entity.clone(),
                                index,
                                row,
                                system_label: &this.system_label,
                                is_selected: this.is_row_selected(row),
                                is_highlighted: this.highlighted == Some(index),
                                keyboard,
                                row_prefix: row_prefix.as_ref(),
                                tokens: &tokens,
                            })
                        })
                        .collect()
                },
            )
            .track_scroll(&self.scroll)
            .h(list_h)
            .w_full()
            .into_any_element()
        };

        let confirm_picker = cx.entity();
        let cancel_picker = cx.entity();
        gpui::div()
            .id("font-picker-flyout")
            .debug_selector(move || flyout_selector)
            .key_context(FLYOUT_CONTEXT)
            .on_mouse_down_out(consume_dialog_press)
            .on_action(cx.listener(|this, _: &MoveDown, _, cx| this.move_highlight(1, cx)))
            .on_action(cx.listener(|this, _: &MoveUp, _, cx| this.move_highlight(-1, cx)))
            .on_action(cx.listener(|this, _: &MoveFirst, _, cx| this.jump_highlight(0, cx)))
            .on_action(cx.listener(|this, _: &MoveLast, _, cx| {
                this.jump_highlight(this.rows.len().saturating_sub(1), cx);
            }))
            .on_action(move |_: &ConfirmSelection, window, cx| {
                if let Some(idx) = confirm_picker.read(cx).highlighted {
                    choose_row(&confirm_picker, idx, window, cx);
                }
            })
            .on_action(move |_: &CancelPicker, window, cx| {
                close_picker(&cancel_picker, true, window, cx);
            })
            .flex()
            .flex_col()
            .w(geo::FONT_PICKER_FLYOUT_W)
            .p(spacing::XS)
            .gap(spacing::XS)
            .bg(tokens.popup_surface())
            .border_1()
            .border_color(tokens.popup_edge())
            .rounded(radius::MENU)
            .shadow_none()
            .child(
                gpui::div()
                    .debug_selector(move || search_selector)
                    .w_full()
                    .child(
                        search_input("font-picker-search-input", &self.search)
                            .label(self.search_placeholder.clone()),
                    ),
            )
            .child(
                gpui::div()
                    .id("font-picker-listbox")
                    .role(Role::ListBox)
                    .w_full()
                    .child(list_body),
            )
    }
}

/// Reusable searchable, virtualized font picker control.
#[derive(IntoElement)]
pub struct FontPicker {
    id: ElementId,
    label: SharedString,
    entries: Arc<[FontEntry]>,
    selected: Option<SharedString>,
    system_label: SharedString,
    search_placeholder: SharedString,
    debug_id: Option<SharedString>,
    disabled: bool,
    focus: Option<FocusHandle>,
    on_select: Option<FontSelectHandler>,
}

impl FontPicker {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            entries: Arc::from([]),
            selected: None,
            system_label: t(keys::settingsPage::appearance::fontSystemDefault),
            search_placeholder: t(keys::settingsPage::appearance::fontPickerSearch),
            debug_id: None,
            disabled: false,
            focus: None,
            on_select: None,
        }
    }

    pub fn entries(mut self, entries: Arc<[FontEntry]>) -> Self {
        self.entries = entries;
        self
    }

    pub fn selected(mut self, selected: Option<SharedString>) -> Self {
        self.selected = selected;
        self
    }

    pub fn system_label(mut self, label: impl Into<SharedString>) -> Self {
        self.system_label = label.into();
        self
    }

    pub fn search_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.search_placeholder = placeholder.into();
        self
    }

    pub fn debug_id(mut self, selector: impl Into<SharedString>) -> Self {
        self.debug_id = Some(selector.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(Option<String>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for FontPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let parent_view = window.current_view();
        let placeholder = self.search_placeholder.clone();
        let picker = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            FontPickerState::new(placeholder, window, cx)
        });
        let trigger_text =
            format_trigger_label(self.selected.as_ref(), &self.entries, &self.system_label);
        let accessible_name = SharedString::from(format!("{}: {trigger_text}", self.label));
        picker.update(cx, |state, _| {
            state.sync(PickerProps {
                parent_view,
                entries: self.entries,
                selected: self.selected,
                system_label: self.system_label,
                search_placeholder: self.search_placeholder,
                debug_id: self.debug_id.clone(),
                focus: self.focus,
                on_select: self.on_select,
            });
        });

        if picker.read(cx).open && picker.read(cx).owner != PopupOwner::current(window, cx) {
            close_picker(&picker, false, window, cx);
        }
        let (is_open, trigger_focus, search_focus) = {
            let state = picker.read(cx);
            (
                state.open,
                state.trigger_focus.clone(),
                state.search.read(cx).focus_handle(cx),
            )
        };
        let trigger = TriggerButton {
            id: (self.id.clone(), "trigger").into(),
            label: trigger_text,
            accessible_name,
            debug_id: self.debug_id,
            disabled: self.disabled,
            selected: is_open,
            trigger_focus: trigger_focus.clone(),
        };
        if self.disabled {
            return Combobox::new(self.id)
                .open(false)
                .disabled(true)
                .focus_handle(&trigger_focus)
                .child(trigger)
                .into_any_element();
        }

        let (combo_open, combo_dismiss, popover_toggle, content_picker, space_open) = (
            picker.clone(),
            picker.clone(),
            picker.clone(),
            picker.clone(),
            picker.clone(),
        );
        let popover = Popover::new((self.id.clone(), "popover"))
            .anchor(Anchor::TopLeft)
            .offset(spacing::XS)
            .open(is_open)
            .track_focus(&search_focus)
            .trigger(trigger)
            .on_open_change(move |open, window, cx| {
                if *open {
                    open_picker(&popover_toggle, window, cx);
                } else if popover_toggle.read(cx).open {
                    close_picker(&popover_toggle, false, window, cx);
                }
            })
            .content(move |_, _, cx| {
                let popover_weak = cx.entity().downgrade();
                content_picker.update(cx, |state, _| state.popover = Some(popover_weak));
                AnyView::from(content_picker.clone())
            });

        gpui::div()
            .key_context(TRIGGER_CONTEXT)
            .on_action(move |_: &OpenPicker, window, cx| open_picker(&space_open, window, cx))
            .child(
                Combobox::new(self.id)
                    .open(is_open)
                    .focus_handle(&trigger_focus)
                    .content_focus_handle(&search_focus)
                    .on_open_change(move |open, window, cx| {
                        if open {
                            open_picker(&combo_open, window, cx);
                        } else if combo_open.read(cx).open {
                            close_picker(&combo_open, true, window, cx);
                        }
                    })
                    .on_dismiss(move |window, cx| close_picker(&combo_dismiss, true, window, cx))
                    .child(popover),
            )
            .into_any_element()
    }
}
