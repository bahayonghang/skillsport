use super::{
    duplicate_bindings, format_combo, BoundKey, Conflict, ShortcutPlatform, SHORTCUT_GROUPS,
};

fn bound(keystrokes: &str, context: &str, action: &str) -> BoundKey {
    BoundKey {
        keystrokes: keystrokes.into(),
        context: context.into(),
        action: action.into(),
    }
}

// 1.x `keyboardShortcuts.test.ts` "formats mod shortcuts".
#[test]
fn formats_control_shortcuts_for_each_platform() {
    let windows = format_combo("ctrl-k", ShortcutPlatform::NonMac);
    assert_eq!(windows.tokens, ["Ctrl", "K"]);
    assert_eq!(windows.aria_label, "Ctrl+K");
    let mac = format_combo("cmd-k", ShortcutPlatform::Mac);
    assert_eq!(mac.tokens, ["⌘", "K"]);
    assert_eq!(mac.aria_label, "Command+K");
    let alt = format_combo("alt-left", ShortcutPlatform::Mac);
    assert_eq!(alt.tokens, ["Option", "←"]);
    assert_eq!(alt.aria_label, "Option+Arrow Left");
}

// 1.x "formats named keys with display labels".
#[test]
fn formats_named_and_punctuation_keys() {
    let esc = format_combo("escape", ShortcutPlatform::NonMac);
    assert_eq!(esc.tokens, ["Esc"]);
    assert_eq!(esc.aria_label, "Escape");
    let up = format_combo("up", ShortcutPlatform::NonMac);
    assert_eq!(up.tokens, ["↑"]);
    assert_eq!(up.aria_label, "Arrow Up");
    assert_eq!(
        format_combo("down", ShortcutPlatform::NonMac).aria_label,
        "Arrow Down"
    );
    assert_eq!(format_combo("?", ShortcutPlatform::NonMac).tokens, ["?"]);
    let slash = format_combo("ctrl-/", ShortcutPlatform::NonMac);
    assert_eq!(slash.tokens, ["Ctrl", "/"]);
    assert_eq!(slash.aria_label, "Ctrl+/");
    let minus = format_combo("ctrl--", ShortcutPlatform::NonMac);
    assert_eq!(minus.tokens, ["Ctrl", "-"]);
    assert_eq!(
        format_combo("enter", ShortcutPlatform::NonMac).tokens,
        ["Enter"]
    );
}

#[test]
fn registry_ids_are_unique_and_every_entry_has_keys() {
    let mut ids = std::collections::HashSet::new();
    for group in SHORTCUT_GROUPS {
        assert!(!group.entries.is_empty(), "group {} is empty", group.id);
        for entry in group.entries {
            assert!(ids.insert(entry.id), "duplicate shortcut id {}", entry.id);
            assert!(!entry.keys.is_empty(), "{} has no keys", entry.id);
        }
    }
}

#[test]
fn registry_combos_list_each_key_once_in_order() {
    let entry = SHORTCUT_GROUPS
        .iter()
        .flat_map(|group| group.entries)
        .find(|entry| entry.id == "command-palette")
        .expect("command palette entry");
    // Bound in two contexts, shown once.
    assert_eq!(entry.combos(), ["ctrl-k"]);
}

#[test]
fn the_same_key_in_the_same_context_for_two_actions_is_a_conflict() {
    let bindings = [
        bound("ctrl-k", "AppShell", "shell::ToggleCommandPalette"),
        bound("ctrl-k", "CommandPalette", "shell::ToggleCommandPalette"),
        bound("ctrl-b", "AppShell", "shell::ToggleSidebar"),
        bound("ctrl-k", "AppShell", "logs::FocusSearch"),
        // The same binding twice is not a conflict.
        bound("ctrl-b", "AppShell", "shell::ToggleSidebar"),
    ];
    assert_eq!(
        duplicate_bindings(&bindings),
        [Conflict {
            keystrokes: "ctrl-k".into(),
            context: "AppShell".into(),
            actions: vec![
                "logs::FocusSearch".into(),
                "shell::ToggleCommandPalette".into()
            ],
        }]
    );
}

#[test]
fn different_contexts_do_not_conflict() {
    let bindings = [
        bound("up", "UiMenu", "ui_menu::SelectPrev"),
        bound("up", "Input", "input::MoveUp"),
        bound("up", "CommandPalette > Input", "palette::SelectPrev"),
    ];
    assert!(duplicate_bindings(&bindings).is_empty());
}
