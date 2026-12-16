//! Shared presentation for the settings backed by core operations.
use super::SettingsPage;
use crate::i18n::{format_backend_error, keys, t, Key};
use crate::theme::{
    self,
    tokens::spacing,
    typography::{TextRole, TypographyExt as _},
};
use crate::ui::{Button, Dialog, DialogAction, InputState, SettingExpander, SettingRow, TextInput};
use crate::views::settings::entry;
use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
};
use skillport_core::ipc_error::IpcError;

impl SettingsPage {
    pub(super) fn section(&self, id: &'static str, cx: &App) -> SettingExpander {
        let meta = entry(id).expect("registered settings section");
        let open = self.expander_open(id, cx);
        let title = t(meta.title);
        SettingExpander::new(id, title.clone(), self.toggle_label(&title, open), open)
            .icon(super::glyph(meta.category))
            .description(t(meta.description.expect("section description")))
            .highlighted(self.is_highlighted(id))
            .on_toggle(self.toggle_handler(id))
    }

    pub(super) fn item(&self, id: &'static str, row: SettingRow) -> AnyElement {
        self.anchor(id, row.highlighted(self.is_highlighted(id)))
    }
}

pub(super) fn actions() -> gpui::Div {
    gpui::div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(spacing::SM)
}

pub(super) fn stack() -> gpui::Div {
    gpui::div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(spacing::SM)
}

pub(super) fn note(text: SharedString, is_error: bool, cx: &App) -> gpui::Div {
    let tokens = theme::tokens(cx);
    gpui::div()
        .text_role(TextRole::Meta)
        .text_color(if is_error {
            tokens.danger
        } else {
            tokens.muted
        })
        .child(text)
}

pub(super) fn issue(error: &IpcError, cx: &App) -> AnyElement {
    note(format_backend_error(error), true, cx).into_any_element()
}

pub(super) fn retry(
    error: &IpcError,
    handler: impl Fn(&mut App) + 'static,
    cx: &App,
) -> AnyElement {
    actions()
        .child(issue(error, cx))
        .child(
            Button::new("settings-retry", t(keys::common::retry))
                .on_click(move |_, _, cx| handler(cx)),
        )
        .into_any_element()
}

pub(super) fn confirm(
    title: SharedString,
    action: Key,
    handler: impl Fn(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    Dialog::new("settings-confirm", title)
        .alert(true)
        .action(DialogAction::cancel())
        .action(DialogAction::new("confirm", t(action), move |_, cx| handler(cx)).destructive())
        .open(window, cx);
}

/// The editor may have been dismissed while a save was in flight. Check
/// that the original view still owns the dialog before touching the layer.
pub(super) fn completion<V: 'static>(
    key: &'static str,
    window: &Window,
    cx: &gpui::Context<V>,
    feedback: fn(&mut V) -> &mut crate::ui::ActionFeedback,
) -> crate::models::settings_data::Done {
    let view = cx.weak_entity();
    let handle = window.window_handle();
    Box::new(move |result, cx| {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |editor, cx| match result {
                    Ok(()) => crate::ui::close_dialog(key, window, cx),
                    Err(error) => {
                        crate::ui::report_failure(
                            feedback(editor),
                            format_backend_error(&error),
                            window,
                            cx,
                        );
                        cx.notify();
                    }
                });
            });
        });
    })
}

pub(super) fn field(id: &'static str, title: Key, input: &Entity<InputState>) -> gpui::Div {
    stack()
        .child(gpui::div().text_role(TextRole::Meta).child(t(title)))
        .child(TextInput::new(id, input).label(t(title)))
}
