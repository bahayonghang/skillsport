# Code Map

Use this file for navigation. It is not a replacement for behavior rules in `AGENTS.md`.

## Top-Level Routes

| Path | Role | Search anchors |
|---|---|---|
| `src/` | React + TypeScript renderer | `src/i18n/`, `src/stores/`, `src/components/` |
| `crates/skillport-core/` | UI-free Rust domain core (no `tauri*`/`gpui*` deps) | `operations/`, `services/`, `db/`, `cli_api/`, `paths.rs`, `events.rs` (`CoreEvent`, `EventSink`), `examples/perf_fixture/` (5k / 10k perf fixture generator, W0-07) |
| `crates/skillport-cli/` | `skillport-cli` binary over `skillport-core` | `src/lib.rs`, `tests/cli_api_e2e.rs` |
| `crates/skillport-desktop/` | 2.0 GPUI shell (W1 app shell; bin `skillport-desktop` until W3-08) | `src/app.rs`, `src/bridge.rs`, `src/launch.rs` (shell channel, deep-link routing), `src/theme/tokens.rs` (only colours / radius / spacing / size), `src/theme/typography.rs` (only sizes / weights / families), `src/theme/kit.rs`, `src/theme/motion.rs` (durations, reduced-motion helper), `src/ui/` (component layer; shell and pages import only `crate::ui`, never gpui-component), `src/gallery/` (debug `--gallery` window), `src/shell/` (`AppShell` root: `route.rs` route enum + history, `title_bar.rs`, `target_switcher.rs`, `sidebar.rs` + `layout.rs` + `nav_entries.rs`, `pages.rs` route → page view incl. `CentralPage`), `src/shell/collections.rs` + `src/shell/collections/` (collection rail, member cards, two-way pickers, batch install, JSON transfers), `src/models/{target,platforms,projects,collections}.rs` (shell models over core), `src/ui/{nav,page_header}.rs` (nav rows, page header, self-measuring command bar), `src/ui/skill_card/` (`SkillCard` typed scenarios, `CardList` virtual list / grid, collapsible groups and selection), `src/shell/central.rs` + `src/shell/central/` (Central toolbar, facets, view management and `--perf-cards` layout override), `src/views/central/` (query parser, grouping and saved-view codec), `src/models/central/` (active library, persisted edits and job progress), `tests/central_page.rs`, `src/core_state.rs` (shared `AppState`: lazily opened in tests, installed by start-up in the app), `src/models/startup.rs` (background start-up, recovery state, migration notice), `src/models/data_watch.rs` (activation-driven data-change refresh), `src/shell/{startup_view,onboarding}.rs` (recovery view, migration notice, first-run onboarding), `tests/shell_startup.rs`, `src/shell/palette.rs` + `src/shell/palette/` (`Ctrl+K` command palette: `PaletteAction` page commands, Central palette actions, `--perf-search` drive), `src/shell/search.rs` (background global search model), `src/shell/shortcuts.rs` + `src/shell/shortcuts_sheet.rs` (shortcut registry, conflict check, `?` sheet), `tests/shell_palette.rs`, `tests/shortcuts_keymap.rs`, `src/shell/settings/` (Settings categories and editors), `src/views/settings/` (search catalog, layout and form rules), `src/models/settings_data/` (core service adapters and page models), `src/ui/setting_card.rs`, `tests/shell_settings.rs`, `src/models/appearance.rs` (`AppearanceModel`: theme / material / reduced motion, DWM sync), `src/models/settings.rs` (`SettingsModel`: `ui_language_v2`, per-page `skill_list_presentation_v2`, sidebar pin, logs density, collapsed sections, font family / fallback / scale, `sidebar_*_v2` via `models/settings/sidebar.rs`), `src/platform/dwm.rs` (immersive dark mode, `DWMSBT_NONE`, `WM_SETTINGCHANGE` hook), `tests/style_guard.rs`, `tests/ui_{menu,overlay,controls,command_bar,skill_card}.rs`, `tests/shell_sidebar.rs` (+ `tests/support/shell.rs` in-memory shell harness), `tests/contrast.rs`, `tests/design_drift.rs`, `src/platform/{material,single_instance,protocol,launch_args}.rs`, `src/models/{appearance,central,import_intent,settings}.rs`, `src/perf.rs` + `src/perf/` (`--perf-report`: frame probe, scroll / search hooks, spec §8 report), `build.rs` + `src/i18n.rs` (typed locale keys), `build-support/windows_resources.rs` (VERSIONINFO, icon, static VC runtime) |
| `packaging/windows/` | Vendored tauri-bundler 2.11.0 NSIS / WiX templates, SkillPort hooks, release and smoke identities | `nsis/installer.nsi`, `wix/main.wxs`, `installer-hooks.nsh`, `skillport.json`, `README.md`; built by `scripts/release/build-windows-artifacts.mjs` |
| `src-tauri/src/` | Tauri 1.x shell | `commands/`, `event_bridge.rs`, `ipc_registry.rs`, `lib.rs` |
| `scripts/` | Version, CI, docs, build, and release helpers | `check/run-ci.mjs`, `check/sync-version.mjs`, `build/build.mjs`, `perf/measure-presentmon.ps1` (PresentMon idle / startup, private working set; see `docs/specs/2.0-gpui/perf-baseline.md`) |
| `packaging/macos/`, `packaging/linux/` | cargo-packager configs, Info.plist URL scheme, desktop entry, AppStream metainfo (W3-02) | `cargo-packager.json`, `Info.plist`, `skillport.desktop`; built by `scripts/release/build-unix-artifacts.mjs` |
| `.github/workflows/` | CI, docs, and desktop release workflows | `just-ci`, `release`, `docs` |
| `docs/` | User, architecture, and agent-facing documentation | `docs/agents/`, `docs/architecture/` |
| `.trellis/` | Workflow, specs, tasks, and journals | `.trellis/workflow.md`, `.trellis/spec/` |

## Backend Routes

- `crates/skillport-core/src/operations/` holds one function per registered command: target resolution,
  Operation Log context and success summary, reviewed failure, error boundary and the service call. Both
  shells call it; GPUI must not rebuild these per-operation definitions.
- `src-tauri/src/commands/` is the thin IPC shell: argument translation (`State`/`AppHandle` to `&AppState`
  and `Arc<dyn EventSink>`) and one call into `skillport_core::operations` (ipcCommandCoverage "thin
  adapters" test). Only window-bound commands (`set_window_material`) own logic there. Domain behavior
  belongs in `crates/skillport-core/src/services/` and repositories; operations never call `sqlx` or `db::`
  repository functions (`rustBoundaryContract.test.ts`).
- `crates/skillport-core/src/operation_runner.rs` (`OperationRunner`, `state.operations()`) is the single
  entry for external operations: registry policy lookup, Operation Log lifecycle, the error boundary
  (`OperationRunner::boundary`, `ipc_boundary!`), `run_reviewed` and the canonical active-target shape
  `AppState::run_on_active_target`. Golden rows: `operation_runner/golden_tests.rs`.
- `crates/skillport-core/src/services/installation/` owns Centralization and install/uninstall transport.
- `crates/skillport-core/src/services/rules/` owns Local rule files, import backups, file symlinks, and recovery.
- `crates/skillport-core/src/db/` owns SQLite schema and repositories; read the backend spec index before
  changing migrations or persistence.
- `crates/skillport-core/src/paths.rs` is the path-policy source for Central, Universal Agents, database, and
  target-cache paths. `set_app_data_dir_override` (desktop `--data-dir` / `SKILLPORT_DATA_DIR` only) moves the
  whole app data dir; see `.trellis/spec/backend/path-policy.md`.
- `crates/skillport-core/src/runtime.rs` owns the process-wide tokio runtime and abort-on-drop
  `TaskHandle`; shells start core async work there (`.trellis/spec/backend/core-runtime-bridge.md`).

## Frontend Routes

- `src/stores/` contains domain Zustand stores and their Tauri IPC adapters.
- `/rules` uses `src/pages/RulesView.tsx`, `src/components/rules/`, and `src/stores/rulesStore.ts`.
- `src/components/skill/UnifiedSkillCard.tsx` is the shared skill-card implementation.
- GPUI starts at Dashboard. See `crates/skillport-desktop/src/shell/route.rs` for
  startup and scripted Central scenarios, `shell/dashboard/` for the panels,
  `models/dashboard.rs` for their independent reads and `ui/chart.rs` for
  the activity plot. [Dashboard data contract](.trellis/spec/desktop/dashboard-data-contract.md).
- GPUI Obsidian lives in `crates/skillport-desktop/src/{shell,models,views}/obsidian.rs`.
  See `crates/skillport-core/src/operations/obsidian/source.rs` for source verification
  and `crates/skillport-desktop/tests/obsidian_page.rs` for the mounted page flow.
- GPUI Rules uses `crates/skillport-desktop/src/shell/rules.rs` and `shell/rules/`
  for the resizable editor and confirmations, `models/rules.rs` for core operations and
  `tests/rules_page.rs` for interactions. See the [Rules contract](.trellis/spec/desktop/rules.md).
- GPUI Marketplace uses `crates/skillport-desktop/src/{shell,models,views}/marketplace.rs`
  and their submodules. Central, the directory and deep links share the GitHub
  import wizard. See [Marketplace behavior](.trellis/spec/desktop/marketplace.md)
  and `crates/skillport-desktop/tests/marketplace_page.rs`.
- GPUI usage starts in `crates/skillport-desktop/src/shell/usage.rs`.
  `models/usage.rs` owns target and source snapshots, `models/usage/unlink.rs`
  serializes unlink operations and `views/usage.rs` projects the full ranking,
  activity and unused installations. See `tests/usage_{page,core}.rs` for
  mounted interactions and isolated linker checks.
- GPUI Skills CLI lives in `crates/skillport-desktop/src/{shell,models,views}/skills_cli.rs`
  and the matching subdirectories. See [Local-only behavior](.trellis/spec/desktop/skills-cli.md)
  and `crates/skillport-desktop/tests/skills_cli_page.rs`.
- GPUI Projects and Discover use `crates/skillport-desktop/src/shell/projects.rs`
  and `shell/projects/{manage,install}.rs`. See `views/projects.rs` for CLI groups,
  `models/projects.rs` for scan events, `models/projects/source.rs` for core operations,
  [Projects data contract](.trellis/spec/desktop/projects.md) and `tests/projects_page.rs`.
- GPUI Central card and bulk actions live under `crates/skillport-desktop/src/`.
  See `shell/central/manage/`, `views/central/actions.rs`, the shared target editor
  in `shell/settings/platforms.rs` and `models/central/{management,clear,progress}.rs`.
  `tests/central_management.rs` mounts the shell with isolated installation roots.
- GPUI Central opens ZIP import, folder migration, bundle export/import and tagging
  from `crates/skillport-desktop/src/shell/central/manage/{transfer,tags}.rs`.
  See `models/central/{transfer,tags}.rs` for target-scoped work,
  `views/central/portability.rs` for bundle decisions and
  `tests/central_transfers.rs` for the native picker and review flows.
- GPUI Central updates start in `src/shell/central/updates.rs` under
  `crates/skillport-desktop/`. Scope, tab priority and decisions are in
  `src/views/central/updates.rs`. Target-bound commands and progress live in
  `src/models/central/{updates,progress}.rs`. The Platform scan passes the
  current agent and its rows directly to the same sheet. See
  `tests/central_updates.rs` and `tests/platform_page.rs`.
- GPUI platform pages start at `crates/skillport-desktop/src/shell/platform.rs`.
  `models/platforms/catalog.rs` scopes reads and cleanup scans to one target and agent.
  `views/platform.rs` handles source filters, grouping, sorting and usage ranks.
  `views/platform/batch.rs` validates observations before the shared Central dialogs run.
  `tests/platform_page.rs` exercises the route with an isolated library and agent roots.
- GPUI skill details live under `crates/skillport-desktop/src/`. Global search opens
  `Route::Skill`, and Central card names and Enter open `views::detail::open_drawer`.
  Both use `models/detail.rs` and its `explanation.rs` stream, `views/detail.rs`,
  `views/skill_document.rs`, `views/skill_installations.rs` and `ui/document.rs`.
  The mounted reader and isolated library are exercised in `tests/skill_detail.rs`.
- The GPUI app updater lives under `crates/skillport-desktop/src/updater/`. The title bar
  and `shell/settings/updates.rs` share `models/app_update.rs`. See `tests/shell_settings.rs`
  and [the isolated NSIS rehearsal](packaging/windows/README.md#app-updates).
- `src/i18n/` contains English and Chinese user-visible strings; `src/i18n/locales/{en,zh}.json`
  is also the source for the 2.0 desktop typed keys (`crates/skillport-desktop/build.rs`).
- `src/test/` contains Vitest setup, fixtures, and renderer tests.

## Search Workflow

1. Start with `rg --files` and this map to identify the owning layer.
2. Search the symbol or persisted field across commands, services, repositories, stores, and tests
   before changing it.
3. For generated docs, inspect the source command/schema and run the documented generator rather
   than editing `_generated/` by hand.
