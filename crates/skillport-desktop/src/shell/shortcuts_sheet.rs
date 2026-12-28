//! The keyboard shortcuts sheet (1.x `ShortcutsSheet`): a right-edge sheet
//! listing [`SHORTCUT_GROUPS`]. Opens on `?` (outside text fields) or
//! `Ctrl+/`; the same keys, `Esc` or the close button close it, and focus
//! returns to where it was.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window,
};

use super::app_shell::ToggleShortcuts;
use super::shortcuts::{context, format_combo, ShortcutEntry, ShortcutPlatform, SHORTCUT_GROUPS};
use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::spacing;
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{close_dialog, Dialog, GroupLabel, Keycaps};

/// The overlay key of the sheet.
pub const SHEET_KEY: &str = "shortcuts-sheet";

pub struct ShortcutsSheet {
    focus: FocusHandle,
}

/// Open the sheet and move focus into it (so its own keys close it).
pub fn open(window: &mut Window, cx: &mut App) -> Entity<ShortcutsSheet> {
    let sheet = cx.new(|cx| ShortcutsSheet {
        focus: cx.focus_handle(),
    });
    Dialog::new(SHEET_KEY, t(keys::shortcuts::title))
        .closable()
        .dismiss_on_backdrop()
        .text(t(keys::shortcuts::description))
        .body(sheet.clone())
        .open(window, cx);
    let focus = sheet.read(cx).focus.clone();
    window.focus(&focus, cx);
    sheet
}

/// The spoken combos of an entry: "Ctrl+K", "? or Ctrl+/".
fn spoken(entry: &ShortcutEntry, platform: ShortcutPlatform) -> SharedString {
    let or = format!(" {} ", t(keys::shortcuts::or));
    entry
        .combos()
        .into_iter()
        .map(|combo| format_combo(combo, platform).aria_label)
        .collect::<Vec<_>>()
        .join(&or)
        .into()
}

fn entry_row(entry: &ShortcutEntry, cx: &App) -> impl IntoElement {
    let tokens = theme::tokens(cx);
    let platform = ShortcutPlatform::current();
    let mut combos = gpui::div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::XS);
    for (index, combo) in entry.combos().into_iter().enumerate() {
        if index > 0 {
            combos = combos.child(
                gpui::div()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(t(keys::shortcuts::or)),
            );
        }
        combos = combos.child(Keycaps::new(format_combo(combo, platform).tokens));
    }
    let mut row = gpui::div()
        .id(SharedString::from(format!("shortcut-{}", entry.id)))
        .debug_selector(move || format!("shortcut-{}", entry.id))
        .role(Role::ListItem)
        .aria_label(t(entry.description))
        .aria_keyshortcuts(spoken(entry, platform))
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap(spacing::LG)
        .py(spacing::XS)
        .child(
            gpui::div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    gpui::div()
                        .text_role(TextRole::Body)
                        .text_color(tokens.ink)
                        .child(t(entry.description)),
                )
                .children(entry.scope.map(|scope| {
                    gpui::div()
                        .text_role(TextRole::Meta)
                        .text_color(tokens.muted)
                        .child(t(scope))
                })),
        )
        .child(combos);
    if let Some(scope) = entry.scope {
        row = row.aria_description(t(scope));
    }
    row
}

impl Render for ShortcutsSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .id("shortcuts-sheet-body")
            .key_context(context::SHEET)
            .track_focus(&self.focus)
            .on_action(|_: &ToggleShortcuts, window, cx| close_dialog(SHEET_KEY, window, cx))
            .flex()
            .flex_col()
            .gap(spacing::XL)
            .children(SHORTCUT_GROUPS.iter().map(|group| {
                gpui::div()
                    .id(SharedString::from(format!("shortcut-group-{}", group.id)))
                    .role(Role::List)
                    .aria_label(t(group.title))
                    .flex()
                    .flex_col()
                    .child(GroupLabel::new(t(group.title)))
                    .children(group.entries.iter().map(|entry| entry_row(entry, cx)))
            }))
    }
}
