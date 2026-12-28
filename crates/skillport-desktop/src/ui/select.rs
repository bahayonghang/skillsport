//! Select: a secondary button showing the current value plus a [`Menu`] of
//! the options, the current one marked with the check icon. Same keyboard
//! contract as the menu: `Enter` / `Space` on the trigger open it, the
//! highlight starts on the current option, choosing or `Esc` returns focus to
//! the trigger.

use std::rc::Rc;

use gpui::{App, ElementId, FocusHandle, IntoElement, RenderOnce, SharedString, Window};

use super::button::Button;
use super::icon::IconName;
use super::menu::{Menu, MenuItem};
use super::segmented::ChangeHandler;
use crate::theme::tokens::size;

#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    options: Vec<SharedString>,
    selected: Option<usize>,
    placeholder: SharedString,
    label: SharedString,
    disabled: bool,
    default_open: bool,
    min_w: Option<gpui::Pixels>,
    focus: Option<FocusHandle>,
    on_change: Option<ChangeHandler>,
}

impl Select {
    /// `label` is the accessible name of the field ("Sort by").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            selected: None,
            placeholder: SharedString::default(),
            label: label.into(),
            disabled: false,
            default_open: false,
            min_w: None,
            focus: None,
            on_change: None,
        }
    }

    pub fn options(mut self, options: impl IntoIterator<Item = SharedString>) -> Self {
        self.options = options.into_iter().collect();
        self
    }

    pub fn selected(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// Text shown while nothing is selected.
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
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

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Open on first render (gallery screenshots).
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn min_w(mut self, width: gpui::Pixels) -> Self {
        self.min_w = Some(width);
        self
    }
}

impl RenderOnce for Select {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let min_w = self.min_w.unwrap_or(size::SELECT_MIN_W);
        let current = self
            .selected
            .and_then(|index| self.options.get(index).cloned())
            .unwrap_or(self.placeholder);
        // 禁用时没有 Menu 包裹，按钮自身必须保留字段的唯一身份。
        let trigger_id = if self.disabled {
            self.id.clone()
        } else {
            "select-trigger".into()
        };
        let mut trigger = Button::new(trigger_id, current.clone())
            .trailing_icon(IconName::ChevronDown)
            .min_w(min_w)
            .accessible_name(SharedString::from(format!("{}: {current}", self.label)))
            .disabled(self.disabled);
        if let Some(focus) = self.focus.as_ref() {
            trigger = trigger.track_focus(focus);
        }
        if self.disabled {
            // No popover at all: a disabled trigger must not open on click.
            return trigger.into_any_element();
        }
        let items = self
            .options
            .into_iter()
            .enumerate()
            .map(|(index, option)| {
                let on_change = self.on_change.clone();
                MenuItem::new(("option", index), option, move |window, cx| {
                    if let Some(on_change) = on_change.as_ref() {
                        on_change(index, window, cx);
                    }
                })
                .checked(self.selected == Some(index))
            })
            .collect();
        Menu::new(self.id, trigger, items)
            .label(self.label)
            .min_w(min_w)
            .default_open(self.default_open)
            .into_any_element()
    }
}
