# Keyboard shortcuts

Press `?` outside a text field or `Ctrl+/` to open the shortcut sheet. The application displays shortcuts for the current platform.

| Context | Windows / Linux | Action |
| --- | --- | --- |
| Shell | `Ctrl+K` | Toggle the command palette |
| Shell | `Ctrl+B` | Toggle the sidebar |
| Shell | `Alt+←` / `Alt+→` | Go back or forward |
| Palette | `↑` / `↓`, `Enter` | Select and run |
| Palette or target menu | `Esc` | Close |
| Logs | `/`, `R`, `E` | Focus search, refresh or export |
| Logs | `↑` / `↓` | Move focus |

See `crates/skillport-desktop/src/shell/shortcuts.rs` for bindings and `tests/shortcuts_keymap.rs` in the same crate for conflict checks.
