//! The shortcut registry (1.x `lib/shortcutRegistry.ts` +
//! `lib/keyboardShortcuts.ts`): every user-facing key, what it does, where it
//! applies and which keymap binding implements it. The shortcuts sheet
//! renders it; `tests/shortcuts_keymap.rs` checks it against the real keymap
//! (each listed binding exists and wins in its context, no two bindings share
//! a key in one context).
//!
//! A page that adds keys adds its group here (W2-15 brings the Operation Logs
//! keys of 1.x: `/`, `r`, `e`, arrows).

use std::collections::BTreeMap;

use crate::i18n::{keys, Key};

/// How a key reaches its behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyUse {
    /// GPUI keystroke syntax (`ctrl-k`, `alt-left`, `?`, `escape`).
    pub combo: &'static str,
    /// `(action name, context predicate)` of the keymap binding, or `None`
    /// when a view or a library control handles the key itself.
    pub binding: Option<(&'static str, &'static str)>,
}

impl KeyUse {
    pub const fn bound(combo: &'static str, action: &'static str, context: &'static str) -> Self {
        Self {
            combo,
            binding: Some((action, context)),
        }
    }

    pub const fn handled(combo: &'static str) -> Self {
        Self {
            combo,
            binding: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ShortcutEntry {
    pub id: &'static str,
    pub description: Key,
    /// When the key applies (shown under the description).
    pub scope: Option<Key>,
    pub keys: &'static [KeyUse],
}

impl ShortcutEntry {
    /// The distinct combos, in order (alternatives render as "A or B").
    pub fn combos(&self) -> Vec<&'static str> {
        let mut combos: Vec<&'static str> = Vec::new();
        for key in self.keys {
            if !combos.contains(&key.combo) {
                combos.push(key.combo);
            }
        }
        combos
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ShortcutGroup {
    pub id: &'static str,
    pub title: Key,
    pub entries: &'static [ShortcutEntry],
}

/// Key context names of the shell's bindings.
pub mod context {
    pub const SHELL: &str = "AppShell";
    pub const PALETTE: &str = "CommandPalette";
    /// The palette's search field: its arrows and Enter drive the results.
    pub const PALETTE_INPUT: &str = "CommandPalette > Input";
    pub const SHEET: &str = "ShortcutsSheet";
}

use context::{PALETTE, PALETTE_INPUT, SHEET, SHELL};

pub const SHORTCUT_GROUPS: &[ShortcutGroup] = &[
    ShortcutGroup {
        id: "global",
        title: keys::shortcuts::groups::global,
        entries: &[
            ShortcutEntry {
                id: "command-palette",
                description: keys::shortcuts::entries::commandPalette,
                scope: None,
                keys: &[
                    KeyUse::bound("ctrl-k", "shell::ToggleCommandPalette", SHELL),
                    KeyUse::bound("ctrl-k", "shell::ToggleCommandPalette", PALETTE),
                ],
            },
            ShortcutEntry {
                id: "shortcuts-sheet",
                description: keys::shortcuts::entries::shortcutsSheet,
                scope: Some(keys::shortcuts::scopes::questionNotWhileTyping),
                keys: &[
                    // Lets the key through while a text field has focus.
                    KeyUse::bound("?", "shell::ToggleShortcutsOutsideText", SHELL),
                    KeyUse::bound("?", "shell::ToggleShortcuts", SHEET),
                    KeyUse::bound("ctrl-/", "shell::ToggleShortcuts", SHELL),
                    KeyUse::bound("ctrl-/", "shell::ToggleShortcuts", SHEET),
                ],
            },
            ShortcutEntry {
                id: "toggle-sidebar",
                description: keys::shortcuts::entries::toggleSidebar,
                scope: None,
                keys: &[KeyUse::bound("ctrl-b", "shell::ToggleSidebar", SHELL)],
            },
            ShortcutEntry {
                id: "navigate-back",
                description: keys::shortcuts::entries::navigateBack,
                scope: None,
                keys: &[KeyUse::bound("alt-left", "shell::NavigateBack", SHELL)],
            },
            ShortcutEntry {
                id: "navigate-forward",
                description: keys::shortcuts::entries::navigateForward,
                scope: None,
                keys: &[KeyUse::bound("alt-right", "shell::NavigateForward", SHELL)],
            },
        ],
    },
    ShortcutGroup {
        id: "palette",
        title: keys::shortcuts::groups::palette,
        entries: &[
            ShortcutEntry {
                id: "palette-move",
                description: keys::shortcuts::entries::paletteMove,
                scope: None,
                keys: &[
                    KeyUse::bound("up", "palette::SelectPrev", PALETTE_INPUT),
                    KeyUse::bound("down", "palette::SelectNext", PALETTE_INPUT),
                ],
            },
            ShortcutEntry {
                id: "palette-run",
                description: keys::shortcuts::entries::paletteRun,
                scope: None,
                keys: &[KeyUse::bound("enter", "palette::Run", PALETTE_INPUT)],
            },
            ShortcutEntry {
                id: "palette-close",
                description: keys::shortcuts::entries::paletteClose,
                scope: None,
                // The search field lets Escape through to the modal layer.
                keys: &[KeyUse::handled("escape")],
            },
        ],
    },
    ShortcutGroup {
        id: "logs",
        title: keys::shortcuts::groups::logs,
        entries: &[
            ShortcutEntry {
                id: "logs-search",
                description: keys::shortcuts::entries::logsFocusSearch,
                scope: Some(keys::shortcuts::scopes::notWhileTyping),
                keys: &[KeyUse::handled("/")],
            },
            ShortcutEntry {
                id: "logs-refresh",
                description: keys::shortcuts::entries::logsRefresh,
                scope: Some(keys::shortcuts::scopes::notWhileTyping),
                keys: &[KeyUse::handled("r")],
            },
            ShortcutEntry {
                id: "logs-export",
                description: keys::shortcuts::entries::logsExport,
                scope: Some(keys::shortcuts::scopes::notWhileTyping),
                keys: &[KeyUse::handled("e")],
            },
            ShortcutEntry {
                id: "logs-focus",
                description: keys::shortcuts::entries::logsMoveFocus,
                scope: Some(keys::shortcuts::scopes::notWhileTyping),
                keys: &[KeyUse::handled("up"), KeyUse::handled("down")],
            },
        ],
    },
    ShortcutGroup {
        id: "targets",
        title: keys::shortcuts::groups::targets,
        entries: &[ShortcutEntry {
            id: "targets-close-menu",
            description: keys::shortcuts::entries::targetsCloseMenu,
            scope: Some(keys::shortcuts::scopes::menuOpen),
            // gpui-base `Popover` closes on Escape.
            keys: &[KeyUse::handled("escape")],
        }],
    },
];

/// Every keymap binding the registry claims, as `(combo, action, context)`.
pub fn registered_bindings() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    SHORTCUT_GROUPS
        .iter()
        .flat_map(|group| group.entries)
        .flat_map(|entry| entry.keys)
        .filter_map(|key| {
            key.binding
                .map(|(action, context)| (key.combo, action, context))
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutPlatform {
    Mac,
    NonMac,
}

impl ShortcutPlatform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::NonMac
        }
    }
}

/// Key caps and the accessible name of one combo (1.x `formatShortcut`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutLabel {
    pub tokens: Vec<String>,
    pub aria_label: String,
}

fn split_combo(combo: &str) -> Vec<&str> {
    // `ctrl--` is Ctrl plus the minus key.
    let mut parts: Vec<&str> = combo.split('-').collect();
    if combo.ends_with("--") {
        parts.truncate(parts.len().saturating_sub(2));
        parts.push("-");
    }
    parts.into_iter().filter(|part| !part.is_empty()).collect()
}

fn token(part: &str, platform: ShortcutPlatform) -> (String, String) {
    let mac = platform == ShortcutPlatform::Mac;
    let (display, aria) = match part {
        "ctrl" | "control" => ("Ctrl", "Ctrl"),
        "cmd" | "platform" | "super" | "win" if mac => ("⌘", "Command"),
        "cmd" | "platform" | "super" | "win" => ("Win", "Windows"),
        "secondary" if mac => ("⌘", "Command"),
        "secondary" => ("Ctrl", "Ctrl"),
        "alt" if mac => ("Option", "Option"),
        "alt" => ("Alt", "Alt"),
        "shift" => ("Shift", "Shift"),
        "escape" => ("Esc", "Escape"),
        "up" => ("↑", "Arrow Up"),
        "down" => ("↓", "Arrow Down"),
        "left" => ("←", "Arrow Left"),
        "right" => ("→", "Arrow Right"),
        "enter" => ("Enter", "Enter"),
        "space" => ("Space", "Space"),
        "tab" => ("Tab", "Tab"),
        "home" => ("Home", "Home"),
        "end" => ("End", "End"),
        other => {
            let upper = other.to_uppercase();
            return (upper.clone(), upper);
        }
    };
    (display.to_string(), aria.to_string())
}

pub fn format_combo(combo: &str, platform: ShortcutPlatform) -> ShortcutLabel {
    let (tokens, aria): (Vec<String>, Vec<String>) = split_combo(combo)
        .into_iter()
        .map(|part| token(part, platform))
        .unzip();
    ShortcutLabel {
        tokens,
        aria_label: aria.join("+"),
    }
}

/// One keymap binding, flattened for checking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundKey {
    pub keystrokes: String,
    /// The context predicate as written (`""` for none).
    pub context: String,
    pub action: String,
}

/// Several actions bound to one key in one context: only the last one added
/// ever runs, so the others are dead keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub keystrokes: String,
    pub context: String,
    /// The distinct actions, sorted.
    pub actions: Vec<String>,
}

pub fn duplicate_bindings(bindings: &[BoundKey]) -> Vec<Conflict> {
    let mut by_key: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for binding in bindings {
        let actions = by_key
            .entry((binding.keystrokes.as_str(), binding.context.as_str()))
            .or_default();
        if !actions.contains(&binding.action.as_str()) {
            actions.push(binding.action.as_str());
        }
    }
    by_key
        .into_iter()
        .filter(|(_, actions)| actions.len() > 1)
        .map(|((keystrokes, context), mut actions)| {
            actions.sort_unstable();
            Conflict {
                keystrokes: keystrokes.to_string(),
                context: context.to_string(),
                actions: actions.into_iter().map(str::to_string).collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
