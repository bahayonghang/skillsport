//! The shortcut registry against the real keymap (W1-08): after the app's own
//! start-up order (`gpui_kit::init`, `theme::init`, `ui::init`,
//! `shell::bind_keys`) every binding the registry lists exists, wins for its
//! key in the context stack it is used in, and no key is bound to two actions
//! in one context.

use gpui::{App, KeyBinding, KeyContext, Keystroke, TestAppContext};
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::shell::shortcuts::{
    context, duplicate_bindings, registered_bindings, BoundKey, Conflict,
};
use skillport_desktop::shell::{self, app_shell::ToggleSidebar};
use skillport_desktop::theme::{self, tokens::Mode};
use skillport_desktop::ui;

fn install(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Opaque, Mode::Light, cx);
        ui::init(cx);
        shell::bind_keys(cx);
    });
}

fn keystroke(combo: &str, cx: &App) -> Keystroke {
    Keystroke::parse_with_os(combo, cx.platform_info().os).expect("a registry combo parses")
}

/// Every binding of the keymap, flattened.
fn keymap(cx: &App) -> Vec<BoundKey> {
    let os = cx.platform_info().os;
    cx.key_bindings()
        .borrow()
        .bindings()
        .map(|binding| BoundKey {
            keystrokes: binding
                .keystrokes()
                .iter()
                .map(|keystroke| keystroke.inner().unparse(os))
                .collect::<Vec<_>>()
                .join(" "),
            context: binding
                .predicate()
                .map(|predicate| predicate.to_string())
                .unwrap_or_default(),
            action: binding.action().name().to_string(),
        })
        .collect()
}

fn stack(contexts: &[&str]) -> Vec<KeyContext> {
    contexts
        .iter()
        .map(|context| KeyContext::parse(context).expect("a key context"))
        .collect()
}

/// The focus path a registry context is used under: the shell's own keys
/// under the window root, the palette's and the sheet's inside the overlay
/// modal (the palette with its search field focused).
fn path_for(context: &str) -> Vec<KeyContext> {
    match context {
        context::SHELL => stack(&["Root", context::SHELL]),
        context::PALETTE | context::PALETTE_INPUT => {
            stack(&["Root", "UiModal", context::PALETTE, "Input"])
        }
        context::SHEET => stack(&["Root", "UiModal", context::SHEET]),
        other => panic!("no focus path for context {other}"),
    }
}

/// The action the keymap runs for `combo` under `path` (the deepest, then
/// latest, binding).
fn winner(combo: &str, path: &[KeyContext], cx: &App) -> Option<String> {
    let (bindings, _) = cx
        .key_bindings()
        .borrow()
        .bindings_for_input(&[keystroke(combo, cx)], path);
    bindings
        .first()
        .map(|binding| binding.action().name().to_string())
}

/// Conflicts that involve a key or context the app owns. (A library's own
/// duplicates are its business; ours must not hide or be hidden.)
fn our_conflicts(conflicts: Vec<Conflict>) -> Vec<Conflict> {
    let ours = [
        context::SHELL,
        context::PALETTE,
        context::PALETTE_INPUT,
        context::SHEET,
        "UiModal",
    ];
    conflicts
        .into_iter()
        .filter(|conflict| {
            ours.contains(&conflict.context.as_str())
                || conflict
                    .actions
                    .iter()
                    .any(|action| action.starts_with("shell::") || action.starts_with("palette::"))
        })
        .collect()
}

#[gpui::test]
fn every_registry_binding_is_in_the_keymap(cx: &mut TestAppContext) {
    install(cx);
    cx.update(|cx| {
        let os = cx.platform_info().os;
        let bindings = keymap(cx);
        for (combo, action, context) in registered_bindings() {
            let keys = keystroke(combo, cx).unparse(os);
            assert!(
                bindings.iter().any(|binding| binding.keystrokes == keys
                    && binding.action == action
                    && binding.context == context),
                "the registry lists {combo} -> {action} in {context}, the keymap has no such binding"
            );
        }
    });
}

#[gpui::test]
fn every_registry_binding_wins_where_it_is_used(cx: &mut TestAppContext) {
    install(cx);
    cx.update(|cx| {
        for (combo, action, context) in registered_bindings() {
            let path = path_for(context);
            assert_eq!(
                winner(combo, &path, cx).as_deref(),
                Some(action),
                "{combo} in {context} does not reach {action}"
            );
        }
    });
}

#[gpui::test]
fn shell_keys_still_work_from_a_text_field(cx: &mut TestAppContext) {
    install(cx);
    cx.update(|cx| {
        let path = stack(&["Root", context::SHELL, "Input"]);
        assert_eq!(
            winner("ctrl-k", &path, cx).as_deref(),
            Some("shell::ToggleCommandPalette")
        );
        assert_eq!(
            winner("ctrl-/", &path, cx).as_deref(),
            Some("shell::ToggleShortcuts")
        );
        // `?` reaches the handler that lets the character through.
        assert_eq!(
            winner("?", &path, cx).as_deref(),
            Some("shell::ToggleShortcutsOutsideText")
        );
    });
}

#[gpui::test]
fn no_key_is_bound_twice_in_one_context(cx: &mut TestAppContext) {
    install(cx);
    cx.update(|cx| {
        let conflicts = our_conflicts(duplicate_bindings(&keymap(cx)));
        assert!(conflicts.is_empty(), "conflicting bindings: {conflicts:#?}");
    });
}

#[gpui::test]
fn a_planted_conflict_is_reported(cx: &mut TestAppContext) {
    install(cx);
    cx.update(|cx| {
        // `ctrl-k` in the shell already opens the palette.
        cx.bind_keys([KeyBinding::new(
            "ctrl-k",
            ToggleSidebar,
            Some(context::SHELL),
        )]);
        let conflicts = our_conflicts(duplicate_bindings(&keymap(cx)));
        let os = cx.platform_info().os;
        assert_eq!(
            conflicts,
            vec![Conflict {
                keystrokes: keystroke("ctrl-k", cx).unparse(os),
                context: context::SHELL.to_string(),
                actions: vec![
                    "shell::ToggleCommandPalette".to_string(),
                    "shell::ToggleSidebar".to_string(),
                ],
            }]
        );
    });
}
