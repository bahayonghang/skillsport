# GPUI desktop

The desktop crate is `crates/skillport-desktop`. The 2.0 window renders native GPUI elements. The old page URL is retained for existing documentation links.

## Routing

`src/shell/app_shell.rs` owns the window shell. `route.rs` tracks navigation history and `pages.rs` selects a page. Dashboard is the ordinary start page. Startup recovery takes precedence. The title bar includes the target switcher and command palette.

## Models

Views observe domain `Entity` values. Models under `src/models/` own requests, selection, progress and failures. The task bridge runs [core operations](./backend.md) asynchronously. Apply a result on the foreground thread only when its target and request are still current. Pure filtering, sorting, grouping and formatting live in `src/views/`.

## Components

Pages use `src/ui/` and `src/theme/`. `SkillCard` uses typed scenarios and `CardList` virtualizes rows or grids. Native menus, tooltips and overlays share keyboard focus handling. Debug builds offer `--gallery`.

## Theming and i18n

`AppearanceModel` and `SettingsModel` own [appearance and language](../guide/i18n-and-themes.md). `build.rs` generates typed keys from the repository's shared English and Chinese locale files. Code maps stable core error codes to safe localized text. The [IPC dictionary](./ipc-commands.md) covers only the 1.x renderer.
