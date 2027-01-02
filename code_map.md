# Code Map

Use this file for navigation. It is not a replacement for behavior rules in `AGENTS.md`.

## Top-Level Routes

| Path | Role | Search anchors |
|---|---|---|
| `crates/skillport-desktop/` | 2.1 Rust + GPUI desktop (`skillport` binary), Kubai Icons adapter (`ui/kubai_icon.rs`), and bundled locales/catalog assets | [Desktop routes](#desktop-routes), `assets/locales/`, `assets/marketplace.json`, `THIRD-PARTY-NOTICES.txt`, [desktop contracts](.trellis/spec/desktop/index.md) |
| `crates/skillport-core/` | UI-free Rust domain core (no `tauri*`/`gpui*` deps) | `operations/`, `services/`, `db/`, `cli_api/`, `paths.rs`, `events.rs` (`CoreEvent`, `EventSink`), `examples/perf_fixture/` (5k / 10k perf fixture generator, W0-07) |
| `crates/skillport-cli/` | `skillport-cli` binary over `skillport-core` | `src/lib.rs`, `src/audit.rs`, `tests/cli_api_e2e.rs` |
| `crates/skillport-release-verifier/` | Standalone updater signature verifier | `src/main.rs` |
| `packaging/` | Shared icons (`packaging/icons/`), vendored Windows NSIS/WiX templates & identities, macOS/Linux cargo-packager configs | `icons/`, `windows/skillport.json`, `macos/cargo-packager.json`, `linux/cargo-packager.json` |
| `scripts/` | Version, CI, docs, GPUI build, perf, release helpers, and Node 26 contract tests | `check/run-ci.mjs`, `check/sync-version.mjs`, `build/gpui.mjs`, `perf/windows_check.py`, `release/`, `tests/` |
| `.github/workflows/` | CI, docs, and desktop release workflows | `just-ci`, `release`, `docs` |
| `docs/` | User, architecture, and agent-facing documentation | `docs/agents/`, `docs/architecture/` |
| `.trellis/` | Contracts, research and journals | `.trellis/spec/`, `.trellis/research/` |

## Backend Routes

- `crates/skillport-core/src/operations/` holds one function per registered operation: target resolution,
  Operation Log context and success summary, reviewed failure, error boundary and the service call. The GPUI
  desktop shell calls it via `bridge.rs`. Domain behavior belongs in `crates/skillport-core/src/services/`
  and repositories (`scripts/tests/contracts/rustBoundaryContract.test.mjs`).
- `crates/skillport-core/src/operation_runner.rs` (`OperationRunner`, `state.operations()`) is the single
  entry for external operations: registry policy lookup, Operation Log lifecycle, the error boundary
  (`OperationRunner::boundary`, `ipc_boundary!`), `run_reviewed` and the canonical active-target shape
  `AppState::run_on_active_target`. Golden rows: `operation_runner/golden_tests.rs`.
- `crates/skillport-core/src/services/installation/` owns Centralization and install/uninstall transport.
- `crates/skillport-core/src/services/rules/` owns Local rule files, import backups, file symlinks, and recovery.
- `crates/skillport-core/src/services/skill_audit/` and `crates/skillport-core/src/operations/skill_audit.rs` own
  Local-only multi-agent Skill Audit scanning (three-key separation, five-state visibility precedence, ordered
  multi-root collision, Claude/Codex 8 KB budget, body-only 500-line rule, Agent ↔ Usage `source` mapping),
  `simulate_batch_plan`, TOCTOU-verified batch execution under `CentralMutationLock`, and two-layer Skill Archive
  (`archive/skills/`). Registered in `ipc_registry.rs`; companion optimization skill lives in `skills/skillport-audit/`.
  See [Backend Skill Audit contract](.trellis/spec/backend/skill-audit.md).
- `crates/skillport-core/src/db/` owns SQLite schema and repositories; read the backend spec index before
  changing migrations or persistence.
- `crates/skillport-core/src/paths.rs` is the path-policy source for Central, Universal Agents, database, and
  target-cache paths. `set_app_data_dir_override` (desktop `--data-dir` / `SKILLPORT_DATA_DIR` only) moves the
  whole app data dir; see `.trellis/spec/backend/path-policy.md`.
- `crates/skillport-core/src/runtime.rs` owns the process-wide tokio runtime and abort-on-drop
  `TaskHandle`; shells start core async work there (`.trellis/spec/backend/core-runtime-bridge.md`).

## Desktop Routes

The following paths are relative to `crates/skillport-desktop/src/` unless qualified.
The desktop package produces the `skillport` binary (`skillport.exe` on Windows).

| Start here | Follow through |
|---|---|
| Window and process | `app.rs`, `launch.rs`, `platform/{single_instance,protocol,launch_args}.rs`, `models/import_intent.rs` |
| Startup and recovery | `core_state.rs`, `bridge.rs`, `models/{startup,data_watch}.rs`, `shell/{startup_view,onboarding}.rs` |
| Navigation | `shell/{app_shell,pages,route,title_bar,sidebar,ballast,layout,nav_entries,target_switcher}.rs`, `models/target.rs` |
| Search and shortcuts | `shell/{palette,search,shortcuts,shortcuts_sheet}.rs`, `PaletteAction`, `--perf-search` |
| Settings | `shell/settings/` (`search_results.rs` for cross-tab live search), `views/settings/`, `models/{settings,settings_data}.rs`, `ui/setting_card.rs` |
| Appearance | `models/appearance.rs`, `platform/{dwm,material}.rs`, `theme/{tokens,tokens/controls,tokens/ballast,tokens/markdown,tokens/size,tokens/skill_audit,typography,markdown,kit,motion}.rs` |
| Shared controls | `ui/{button,external_link,ballast,nav,page_header,dialog,choice,segmented,semantic_icons}.rs` (`external_link.rs` isolates the sole allowed `.cursor_pointer()` boundary; `ballast.rs` renders the Zone 4 sidebar status bar), `ui/facet/` (`panel.rs`: shared facet panel frame, wired by `shell/facet_panel.rs`), `ui/bulk_dock.rs` (shared floating bulk dock), `ui/virtual_list.rs` (fixed-row list; `ListRow` makes rows as wide as the list), `gallery/` (debug `--gallery`) |
| Skill cards | `ui/skill_card/`: `card.rs` (`SkillCard`), `list.rs` + `list/rows.rs` (virtual `CardList`, body clicks, selection and keyboard; row drawing), `columns.rs` (List columns a scenario declares), `controls.rs` (embedded controls and pointer isolation), `render.rs` / `render_grid.rs` (List / Grid); `tests/{ui_skill_card,obsidian_page}.rs`, `tests/ui_skill_card/` |
| Central | `shell/central/` toolbar, facets, bulk dock actions (`bulk_dock.rs`) and updates workbench (`updates/{presentation,frame,identity,approval,approval/rows,footer,chips,inventory,tabs,check_form,checking,cleanup,background,reset,progress}.rs`), `views/central/` query/grouping/updates (`updates/{scope,meta,selection,time}.rs`), `models/central/` library and jobs |
| Collections | `shell/collections/` navigation, pickers, batch install and JSON, `models/collections.rs` |
| Performance | `perf.rs`, `perf/`, `shell/app_shell/perf_run.rs`, `--perf-report`, `--perf-page`, `--perf-cards` |
| Crate root | `build.rs` for typed locale keys, `build-support/windows_resources.rs` for VERSIONINFO and icons |
| Crate tests | `tests/support/shell.rs`, `tests/shell_*.rs`, `tests/ui_*.rs`, `tests/{style_guard,design_drift,contrast,settings_wide_layout,central_page,central_facets,central_updates,shortcuts_keymap,skill_audit_page,skill_audit_staging,skill_audit_scaled}.rs` |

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
- GPUI usage starts in `crates/skillport-desktop/src/shell/usage.rs`. In `shell/usage/`,
  `layout.rs` is the page skeleton (header, notices, figures, tabs, main area), `sources.rs`
  the platform row and its menu, `ranking.rs` and `unused.rs` the two lists, `table.rs` the
  header, columns and rows both are built from, `activity.rs` and `chart.rs` the heatmap
  and the recent calls and `detail.rs` one skill's statistics, which take their place while
  they are open. Those have a column beside the list, or in a narrow window the list's own
  place; `Page::pane` decides which one is shown there.
  `models/usage.rs` owns target and source snapshots, `models/usage/unlink.rs`
  serializes unlink operations and `views/usage.rs` projects the full ranking,
  activity and unused installations, with the sort rules in `views/usage/order.rs`. Widths,
  heights, breakpoints, the columns that fit and the heatmap grid follow from the page width
  and the text size, in `views/usage/layout.rs`.
  See `tests/usage_{page,page_scaled,table_scaled,core}.rs` and `tests/usage_page/`
  for mounted interactions and isolated linker checks, and the
  [Usage contract](.trellis/spec/desktop/usage.md).
- GPUI Skill Audit starts in `crates/skillport-desktop/src/shell/skill_audit/mod.rs`.
  `shell/skill_audit/` splits page states (`page.rs`), the 4-segment flat KPI strip (`kpi.rs`),
  Agent scope bar with `> 8 KB` truncation badge, 6-issue filters and global instructions (`filters.rs`),
  aligned virtualized table and responsive column collapse (`table.rs`, `columns.rs`), right-hand
  inspector (`inspector.rs`), Layer 4 floating `StagingDock` via `ui::BulkDockFrame::standalone`
  (`staging_dock.rs`), 5-group frosted review modal (`review_dialog.rs`), Archive History modal
  (`archive_dialog.rs`), and report export (`export.rs`).
  `models/skill_audit.rs` and `models/skill_audit/{archives,source,staging}.rs` own Local-only
  gating, generation-stamped scans, `mount_key` staging with auto `reconcile`, `simulate_batch_plan`
  net deltas, lock-protected execution/retry, and archives. Pure filtering, sorting, formatting,
  layout math (`940 px` split), prompt generation, and snapshot export live in `views/skill_audit/`,
  with geometry tokens in `theme/tokens/skill_audit.rs`.
  Mounted regressions live in `tests/skill_audit_{page,staging,scaled}.rs` (plus `tests/contrast.rs`
  and `tests/design_drift.rs`). See the [Skill Audit contract](.trellis/spec/desktop/skill-audit.md)
  and [Backend Skill Audit contract](.trellis/spec/backend/skill-audit.md).
- GPUI Skills CLI lives in `crates/skillport-desktop/src/{shell,models,views}/skills_cli.rs`
  and the matching subdirectories. See [Local-only behavior](.trellis/spec/desktop/skills-cli.md)
  and `crates/skillport-desktop/tests/skills_cli_page.rs`.
- GPUI Projects and Discover use `crates/skillport-desktop/src/shell/projects.rs`
  and `shell/projects/{overview,detail,groups,header,locations,preview,removal,install,install_many,targets,manage,bulk_dock,batch}.rs`.
  See `views/projects.rs` for the platform filter, search and cards,
  `views/projects/available.rs` for the Central skills that are not installed yet,
  `views/projects/batch.rs` for what the bulk actions apply to,
  `models/projects/batch.rs` for running and retrying them by skill and location,
  `views/projects/switches.rs` for the platform switches of cards and the locations dialog,
  `models/projects.rs` for scan events, `models/projects/source.rs` for core operations,
  `models/projects/preview.rs` and `views/detail/project.rs` for the read-only look at a project's
  own skill, `crates/skillport-core/src/services/projects/files.rs` for its bounded file reads,
  `crates/skillport-core/src/services/projects/{locations,location_ops}.rs` for install
  locations, card grouping, skill counts and install/remove by location,
  [Projects data contract](.trellis/spec/desktop/projects.md), `tests/projects_page.rs` and
  `tests/projects_page/` (real directories and links behind a write gate).
- GPUI Central card and bulk actions live under `crates/skillport-desktop/src/`.
  See `shell/central/bulk_dock.rs` (Central's actions on the shared `ui/bulk_dock.rs`:
  Layer 4 floating capsule, `CardList` bottom scroll clearance and `OverlayLayer` toast offset),
  `shell/central/manage/`, `views/central/actions.rs`, the shared target editor
  in `shell/settings/platforms.rs` and `models/central/{management,clear,progress}.rs`.
  `tests/central_management.rs` and `tests/central_page/bulk_dock.rs` mount the
  shell with isolated installation roots.
- GPUI Central opens ZIP import, folder migration, bundle export/import and tagging
  from `crates/skillport-desktop/src/shell/central/manage/{transfer,tags}.rs`
  (including direct AI suggest opening on `Tab::Ai` and `Family::Ai` view/cancel
  mode while `mutating()` is active).
  See `models/central/{transfer,tags}.rs` for target-scoped work,
  `views/central/portability.rs` for bundle decisions and
  `tests/central_transfers.rs` for the native picker and review flows.
- GPUI Central updates start in `src/shell/central/updates.rs` (centered
  modal, 1024 px wide, 480 px compact or 760 px workbench height, via
  `Dialog::fixed_height()`, `height_from()` and `clamp_dialog_size` in
  `src/ui/dialog.rs`) under `crates/skillport-desktop/`.
  `updates/frame.rs` composes three bands: a fixed top region (single-row toolbar with
  localized refresh time in `updates/inventory.rs`, mode cards in
  `updates/check_form.rs`, bucket tabs in `updates/tabs.rs`, and reusable
  `RadioCardGroup` / `CountTabStrip` primitives in `src/ui/choice.rs`), middle
  elastic virtual list (72 px inventory rows with one quiet metadata line
  in `updates/chips.rs`; reset rows in `updates/reset.rs` and measured, wrapping
  failure details in `updates/progress.rs`; the shared list surface
  and the empty states in `updates/list.rs`; 40 px repository status rows of a
  running check in `updates/checking.rs`), and a runtime-derived
  pinned 64 px action bar in `updates/footer.rs` (inventory actions and the
  selection note in `updates/footer/inventory.rs`).
  `Center::transition` in `updates.rs` publishes the same `Phase`
  (`updates/presentation.rs`) for the body, footer and height on Platform scan,
  command start or completion, queued review and reset cancellation. Loads and
  previews retain the previous height cap. Running checks and rechecks use the
  workbench (760 px), while running writes use the compact frame (480 px) with
  a hero progress card, 3-column segmented counter strip, and live observed
  activity feed (`models/central/progress.rs`). Approval panes (`updates/approval.rs`,
  `updates/approval/rows.rs`) combine a decision summary card + segmented metric
  strip with a full virtualized review list across all planned decisions (and a
  centered confirmation card for `Pane::Clear`). Cleanup rows (`updates/cleanup.rs`,
  `updates/identity.rs`) display semibold skill names, `PlatformIcon` + resolved
  `PlatformModel` display-name pills, and quiet path summaries. Each new list
  measures the tab opened first (including a retained tab or Platform scan);
  four items select the workbench. A failed check restores the retained list's
  cap. Tab, selection and sub-pane changes never resize it. See
  `tests/central_updates/first_screen.rs` for scrolling, text scaling,
  diagnostics and viewport constraints.
  `updates/background.rs` owns check notifications, the one-shot opening for
  the original target (`Background::open`), and write invalidation. `Origin`
  distinguishes direct checks, matching first loads, and ordinary readbacks for
  `updates/list.rs`, independently of dialog height. Pure scope resolution
  (`src/views/central/updates/scope.rs`), row metadata derivation
  (`src/views/central/updates/meta.rs`), selection parts and their total
  (`src/views/central/updates/selection.rs`), RFC3339 local time formatting
  (`src/views/central/updates/time.rs`), tab priority, and decisions live in
  `src/views/central/updates.rs`. Target-bound commands and progress live in
  `src/models/central/{updates,progress}.rs`. Write summaries and revocable
  references originate in `crates/skillport-core/src/services/central_updates/inventory/`
  (`summary.rs`, `reference.rs`, `writes.rs`). Compare `write_tests.rs` and
  `write_windows_tests.rs` with the desktop's `views/central/updates/failure.rs`.
  Windows Local file-use observations go through `operations/central_updates.rs` to
  `inventory/holders/windows.rs` and `holders/windows/handles.rs`. The per-dialog
  `models/central/updates/holders.rs` owns cancellation and expiration. See the mounted
  `tests/central_updates/holders.rs` for the protected panel and late-result cases.
  Targeted recovery enters `operations/skill_update_inventory.rs` through
  `retry_failed_writes`. See `inventory/retry_write.rs`, `fs/operation/retry.rs`
  and `core/batch/retry.rs` for journal ownership and late copy checks. See
  `inventory/{retry_write_tests,retry_late_tests}.rs` for the no-replay cases.
  Desktop `shell/central/updates/{open,retry}.rs` owns the opener and the second
  confirmation. `tests/central_updates/retry.rs` exercises both actions together.
  `models/central/updates/queued.rs` verifies a pending sync after the write.
  `tests/central_updates/readback.rs` drives consecutive failed reads and the
  read-only continuation from a mounted Update Center. `views/central/updates/failure.rs`
  and `shell/central/updates/{inventory,progress}.rs` separate check failures from inline
  write failures. `tests/central_updates/write_rows.rs` covers row identity, wrapping
  and result navigation.
  The Platform scan passes the
  current agent and its rows directly to the same centered dialog.
  `src/ui/dialog.rs` centers all modals, including Logs → Advanced filters.
  `src/ui/{layer,glass}.rs` coordinate the stack, protected content, and background;
  `src/platform/scene/` captures only the current window’s clean GPUI scene;
  see `tests/workspace_step_back.rs`. For the rest see
  `tests/central_updates.rs` (heights and empty states in
  `tests/central_updates/frames.rs`, check progress, background results,
  Platform scans and queued reviews in `tests/central_updates/progress.rs`),
  `tests/ui_overlay.rs`,
  `tests/design_drift.rs`, `tests/contrast.rs`, and `tests/platform_page.rs`.
- GPUI platform pages start at `crates/skillport-desktop/src/shell/platform.rs`.
  `models/platforms/catalog.rs` scopes reads and cleanup scans to one target and agent.
  `views/platform.rs` splits rows into the Manageable and Read-only tabs and handles
  origin filters, grouping, sorting and usage ranks. `shell/platform/` holds the header,
  facet panel, toolbar, cleanup menu and bulk dock; the repository rows come from
  `shell/repository_tree.rs`, shared with Central.
  `views/platform/batch.rs` validates observations before the shared Central dialogs run.
  `tests/platform_page.rs` exercises the route with an isolated library and agent roots;
  `tests/platform_page/classes.rs` covers tabs, cross-tab search and facets,
  `tests/platform_page/menus.rs` the menus, bulk dock and header, and
  `tests/platform_page/{usage,presentation}.rs` cover recorded calls and the List / Grid default
  that pages without a stored choice take from Central (`models/settings/presentation.rs`).
- GPUI skill details live under `crates/skillport-desktop/src/`. Global search opens
  standalone `Route::Skill` (`980 px` reading cap with page header and back button);
  plain clicking any detail-capable skill card body (or card name) and pressing `Enter`
  open the scenario's detail view (`views::detail::open_drawer` for Central, Collections,
  Central skills on the Projects page and Central-linked Obsidian, `open_project_preview` for a
  project's own skill, `open_platform_drawer` for Platform, and local read-only
  previews for Marketplace, Skills CLI, and unimported Obsidian), while `Ctrl/Cmd+click`,
  `Shift+click`, and inline card controls isolate selection and actions from opening
  detail. The shared detail entry points open a centered fixed-height `1320 x 860`
  (`size::DETAIL_DIALOG_W` / `DETAIL_DIALOG_H`, right inspector `size::DETAIL_ASIDE = 336 px`)
  glass modal via `Dialog::fixed_height().merged_header().dismiss_on_backdrop()` and
  `ui::dialog_close_button`. Modal mode renders one min-height `52 px` merged header bar,
  drops the `980 px` inner width cap, frames the reader card with `24 px` (`spacing::XL`)
  inner padding (omitting the outer duplicate `modal_card_surface` on the narrow folded
  `Metadata` tab), evaluates the `800 px` split threshold against clamped dialog width, and
  outlines internal reader/inspector cards with `Tokens::surface_hairline(dialog_ground())`.
  The inspector order is `platforms -> metadata -> file_tree -> collections -> projects -> frontmatter`;
  `Frontmatter` defaults to collapsed, deduplicates values against already visible fields
  (`description_source` + `FrontmatterDedup`), renders arrays as `Badge` pills, falls back to
  raw YAML on parse failure, and hides when only duplicates remain. Section headers, the
  merged header install action (`Download`), and Markdown copy / Alert icons use
  `ui::KubaiIcon`. `theme/markdown.rs` centralizes `gpui_base::TextViewStyle` and
  `MarkdownExtensions` (`TextRole::Prose` 14 px / 1.6, `tokens/markdown.rs` translucent
  surfaces, `Overflow::Scroll` wide tables, 5 GitHub Alerts, `raw_html(false)`), while
  `DocumentReader::source` keeps its independent read-only `Editor`, and non-modal callers
  use `DocumentReader::preview_inline` (`card_bg` hairline ground). `Marketplace` aligns to
  `1320 x 860`, `DETAIL_ASIDE`, and `modal_card_surface` + `surface_hairline(dialog_ground())`
  cards; `Obsidian` is a single-column `1320 x 860` `fixed_height()` modal with an elastic
  `vault-reader-card` (no `DETAIL_ASIDE` column). In Ready state for non-read-only Central
  skills (from Central, Collections, Platform, or Central-linked Obsidian, including when
  all enabled global platforms are already installed), the merged header renders a compact
  primary "Install to Platform" button gated by `CentralModel::install_readiness` (disabled
  with a localized flat tooltip while target-switching, mutating, not ready, projecting, or
  missing the snapshot row) that dispatches target-scoped `management::OpenInstall` to the
  retained `CentralPage` to stack `central-manage` above `skill-detail`.
  `views/detail/observation.rs::watch` binds the reader's lifetime to its source.
  A successful Platform catalog refresh must match both the row and skill IDs to reload.
  A replacement, disappearance or committed target change dismisses only `remove-install`,
  `overwrite-agent-note` and `skill-detail`; a failed read or switch does not. The install
  and collection dialogs observe the active target themselves (`shell/central/manage.rs`
  and `shell/collections/picker.rs`), retaining their locks across same-target rescans.
  `management::Finished` requires successes on the observed, still-active target;
  `updates::Updated` uses its own successful report. Installed platforms refresh everywhere;
  `models/detail.rs` reads Projects only on Local. Mounted cases are in `tests/platform_page.rs`,
  `tests/skill_detail/observation.rs` and `tests/skill_detail.rs`. Both `Route::Skill` and the shared
  detail modal share `models/detail.rs` and its `explanation.rs` stream, `views/detail.rs`
  (`views/detail/{explanation,files,frame,metadata,platforms}.rs`; `frame.rs` is the modal frame
  shared with `views/detail/project.rs`),
  `views/skill_document.rs`, `views/skill_installations.rs` and `ui/document.rs`.
  Mounted reader, clamping, merged header, live resize, frosted dialog stacking, and contrast
  checks live in `tests/skill_detail.rs`, `tests/workspace_step_back.rs`, `tests/ui_overlay.rs`,
  `tests/design_drift.rs`, and `tests/contrast.rs`.
- The GPUI app updater lives under `crates/skillport-desktop/src/updater/`. The title bar
  and `shell/settings/updates.rs` share `models/app_update.rs`. See `tests/shell_settings.rs`
  and [the isolated NSIS rehearsal](packaging/windows/README.md#app-updates).
- `crates/skillport-desktop/assets/locales/{en,zh}.json` contains English and Chinese user-visible strings
  and feeds typed keys generated by `crates/skillport-desktop/build.rs`.
- `crates/skillport-desktop/assets/marketplace.json` bundles the offline recommended & publisher catalog.

### Centered dialog entry points

Paths below are relative to `crates/skillport-desktop/src/`. Follow the constructor, not
the business ID: a single `ui::Dialog::new` may host several actions. All modal hosts use
`ui/{dialog,layer,glass}.rs`. Only the top receives business input. Mark sensitive
children with `ui::sensitive_content` before paint, never by redacting a captured image.

| Group | Constructors | Mounted checks |
|---|---|---|
| Former workspace opt-ins | `shell/central/updates.rs`, `views/detail.rs`, `shell/marketplace/wizard.rs` | `workspace_step_back`, `central_updates`, `skill_detail`, `marketplace_page` |
| Confirmations and Central | `views/detail/{platforms,explanation}.rs`, `shell/central/{edits,manage,manage/clear,manage/transfer}.rs` | `skill_detail`, `central_management`, `central_transfers` |
| Former side panels | `shell/shortcuts_sheet.rs`, `shell/central/manage/{tags,tasks}.rs`, `shell/logs/{filters,recovery}.rs`, `shell/marketplace/detail.rs`, `shell/obsidian/panel.rs` (read/install) | `shortcuts_keymap`, `central_management`, `logs_page`, `marketplace_page`, `obsidian_page` |
| Other former panels | `shell/projects/{install,install_many}.rs`, `shell/rules/review.rs` (also confirmations), `shell/skills_cli/surface.rs`, `shell/settings/platforms.rs` (manager and editor) | `projects_page`, `rules_page`, `skills_cli_page`, `shell_settings` |
| Remaining shell dialogs | `shell/{onboarding,palette,collections/batch,collections/editor,collections/picker,logs/detail,logs/toolbar,projects/batch,projects/locations,projects/manage,projects/removal,usage/unused}.rs` | `shell_startup`, `shell_palette`, `collections_page`, `logs_page`, `projects_page`, `usage_page` |
| Settings and secrets | `shell/settings/{integrations,shared,sources,sync,target_form}.rs` | `shell_settings`, `ui_text_input` |
| Skill Audit | `shell/skill_audit/{review_dialog,archive_dialog}.rs` | `skill_audit_staging` |
| Gallery without the shell | `gallery/mod.rs` (`--gallery-page=3`, `--gallery-open=dialog` or `--gallery-open=details`) | `ui_overlay` and the isolated debug Gallery |

Menus, selects, the font picker, tooltips, toasts and the bulk dock are nonmodal.
They do not add a background pass. Inline readers, routes and OS file pickers are not
dialogs in this stack.
`tests/ui_popups.rs` covers pending hovers, filter menus, toast focus and dock lift.
`tests/ui_overlay.rs` exercises instance replacement and input ownership. The mounted
`platform/scene/tests/overlay.rs` checks sampling exclusions, stale frames and drained
resources separately from the Windows foreground checks in `scripts/perf/`.

## Search Workflow

1. Start with `rg --files` and this map to identify the owning layer.
2. Search the symbol or persisted field across models, operations, services, repositories, and tests
   before changing it.
3. For generated docs, run `pnpm docs:gen` after `crates/skillport-core/src/db/schema/` changes. Never hand-edit `_generated/`.
