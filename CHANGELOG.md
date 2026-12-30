# Changelog

All notable changes to this project will be documented in this file.

## 2.1.0 - Unreleased

SkillPort 2.1.0 refines the Settings centered axis and card pairing, migrates the shell and Settings iconography to Kubai Icons (`line`), bundles third-party license notices across distribution packages, and bumps the workspace version to `2.1.0`. Full specification: `docs/specs/2.9-settings-layout-kubai-icons-2.1/spec.md`; release notes: `release-notes/2.1.0.md`.

### Added

- Pinned `kubai-icons = "=0.39.0"` (MIT) via an alpha-mask `Paint` adapter (`theme::tokens::KUBAI_MASK_*`) keeping both 100% alpha primary strokes and 42% alpha decorative `LineDuo` fills across all four theme chains without extra caches or idle redraws.
- Added repo-root `THIRD-PARTY-NOTICES.txt` and bundled it into Windows portable ZIP, NSIS, MSI, macOS `cargo-packager.json` (`resources`), and Linux `deb`/`appimage`/`rpm` (`/usr/share/doc/skill-port/THIRD-PARTY-NOTICES.txt`) configurations.
- Assigned 14 unique semantic Kubai `line` `Outline` icons across every fixed Settings card, expander, and section header (including `Platforms`), leaving `SettingRowCard` sub-cards iconless.

### Changed

- Unified Settings `PageHeader` (with inline search), 3-section underline Tabs bar, and detail column under a centered `1120 px` outer frame (`24 px × 2` page padding, `1072 px` card inner width) while keeping the outer scroll viewport full-width to the window right edge.
- Flattened `Window material` into a standard `SettingCard` equal-height paired with `Text size` (combining description, active material, and forced-opaque reason, plus `aria_description` and legacy `backdrop`/`backdrop-status` aliases), tightened the wide `Fonts` preview pane to `288 px`, preserved `About` `2 + 2 + 1` symmetry, and moved `Scan Directories` full-width (`1072 px`) below `Central update check mode`.
- Migrated global sidebar fixed routes (`Outline` resting / `LineDuo` selected), sidebar controls, Ballast, non-OS TitleBar buttons, and Central Smart views / header / Facet controls (including pinned repository markers) to Kubai `line` (`1.5` stroke), retiring 20 zero-caller shell and Settings Lucide entries from `ui::SHELL_GLYPHS` (leaving 18 entries still used by not-yet-migrated pages).
- Bumped workspace version from `2.0.0` to `2.1.0` via `just sync-version`; OLED Pure Black (`-oled` tokens) remains retained in `2.1.0` without exposing the `black` UI option.

## 2.0.0 - 2026-12-16

SkillPort 2.0.0 rewrites the desktop application in native Rust using GPUI and replaces the 1.x Tauri v2 + React / WebView2 shell. Full specification: `docs/specs/2.0-gpui/spec.md`; release notes: `release-notes/2.0.0.md`.

### Added

- Cargo workspace split into UI-independent `skillport-core` (`OperationRunner`, `EventSink`, shared tokio runtime), standalone `skillport-cli`, and native `skillport-desktop` (`skillport.exe`).
- Native Glass design language (`DESIGN.md`): Windows 11 Mica / Mica Alt with automatic opaque fallback, emerald primary and lavender secondary accents, system typography with tabular figures, 40 px custom title bar, resizable / collapsible 232 px sidebar, and unified `SkillCard` with virtualized List (40 px) and Grid (112 px) views.
- Full 13-route GPUI parity, global `Ctrl+K` command palette and background search, keyboard shortcuts sheet, onboarding flow, single-instance named-pipe forwarding, `skillport://` deep links, and built-in Windows NSIS updater (`latest.json` + `minisign-verify`).
- Vendored tauri-bundler 2.11.0 NSIS / WiX packaging pipeline preserving 1.x upgrade identity and `upgradeCode` while cleaning up legacy `EBWebView` data and `release-signature-verifier.exe`; macOS universal and Linux x86_64 / arm64 `cargo-packager` / `cargo-generate-rpm` packaging.

### Changed

- Removed the 1.x React / Tauri shell (`src/`, `src-tauri/`), frontend bundler/linter dependencies, and IPC command dictionary; converged CI and contract tests onto Rust + Node 26 native `node --test` + VitePress docs.
- Archived the 1.x Light Glass design contract in `docs/design/DESIGN-1.x-light-glass.md` and maintained 1.x fixes on `release/1.x`.

## 1.1.1 - 2026-10-29

Central libraries can move between installations without GitHub.

### Added

- **Portable `.skillport` bundles**: export the active target's Central library — skill files, including skills with no GitHub source, plus tags, tag groups, saved views, and source registries — to one file. Import works offline on Local, SSH, and WSL targets. The dialog previews each skill, skips identical content, and asks before overwriting a changed skill (a backup is taken first). Conflicts can be skipped, overwritten, or renamed, including in bulk, and failed items can be retried. Credentials, absolute home paths, host names, and SSH connection details are never included. Settings, usage stats, operation logs, platform install links, projects, and collections stay on the machine.

### Removed

- Legacy `skillport/state-export` v1 JSON import and export. Opening a v1 file asks you to upgrade the source and export again.

## [Unreleased]

### Added

- **Light Glass interface (1.1.0)**: a new visual system with translucent panels over a low-saturation mint-to-lavender canvas, pill buttons and tags, 18–20px radii, and two semantic accents (mint = complete / input / primary actions, lavender = output / secondary data). New `StatTile`, `Badge`, `PageHeader`, `Menu`, `Sheet`, and `Toaster` primitives; real backdrop blur is limited to sticky bars and overlays. See `DESIGN.md`.
- **Glass Light / Glass Dark themes**, switched from the sidebar footer or **Settings → Appearance**; both are checked against WCAG 2.1 AA on composited translucent surfaces.
- **Windows 11 Mica window material**, on by default and switchable in **Settings → Appearance**. The window starts opaque and only turns translucent after Mica applies; Windows 10 and unsupported systems keep an opaque gradient canvas. New Tauri command `set_window_material`.
- **Update Center**: a unified dialog that aggregates updatable skills, remote additions, remote deletions, and platform duplicates into one screen with per-item decisions. Replaces the standalone *Check for updates*, *Remote missing*, and *Repository sync* dialogs. See `docs/guide/update-center.md`.
- New Tauri commands `refresh_skill_update_inventory`, `apply_skill_update_decisions`, `clear_skill_update_inventory`, `get_skill_update_inventory`, `scan_platform_duplicate_skills`.
- New DB table `skill_repository_pending_additions` and column `skill_repositories.last_synced_at` to persist refresh results across sessions.
- Backend `SkillUpdateStatus` enum replaces the previous string constants.
- **Central Library** now offers repository/source navigation, top filters, adaptive card grids, layout and density controls, inline tag editing, and per-skill or bulk platform uninstall.
- Update checks can be scoped to the current platform or selected repositories, with explicit refresh modes, repository progress, retry feedback, and one-click cleanup for stale platform copies.
- Add Reasonix and Grok built-in platform targets, plus an installation-origin navigator that separates SkillPort-managed, repository-linked, and independently installed skills, and usage-count sorting.
- Add a status and work-queue dashboard with activity and top-tag summaries; expand Usage with platform filters, rankings, heatmaps, provider health, recent calls, and skill details.
- Add an expanded built-in tag taxonomy, protected custom tags, AI tag proposals requiring review before creation, and an AI task control panel for progress, cancellation, and rate-limit visibility.
- Add a local runtime diagnostics console with separate Operation and Runtime logs, plus redacted read, export, and cleanup flows.
- Add unified import for local ZIPs and GitHub repositories, with safe ZIP preview/import, plugin-manifest and file-tree previews, selected subtree import, a tree-manifest fast path with bounded archive fallback, and branch selection.
- Add secure GitHub import deep links with pending-intent routing and Windows single-instance cold/warm lifecycle handling.
- Add stable skill identities and a versioned shared `skillport-cli` JSON contract for desktop/CLI interoperability.

### Changed

- **Breaking for appearance preferences (1.1.0)**: saved themes migrate once on first launch: Latte and Claude Light → Glass Light; Frappé, Macchiato, Mocha, and Claude Dark → Glass Dark. The saved accent is discarded and the `catppuccin-flavor` / `catppuccin-accent` keys are removed.
- The default body font is now Geist (sans-serif); JetBrains Mono remains for code, paths, IDs, and key caps. On upgrade, a body font still at the old default (JetBrains Mono, no custom font) is switched to Geist once; custom body fonts are kept and can be changed back in **Settings → Appearance**.
- Dashboard readiness and counts use stat tiles instead of the conic score ring; the light / dark switch moved from the top bar to the sidebar footer. Routes, data, and behavior are unchanged.
- Consolidated desktop publishing on the tag-based `Release Desktop` workflow and documented the release checklist plus updater invariants.
- Built-in app updates now fail closed on non-Windows desktop builds because the current updater metadata is Windows-only.
- PlatformView's *Scan duplicates* button now opens the Update Center on the *Platform duplicates* tab instead of a standalone dialog.
- `UnifiedSkillCard` shows additional badges for inventory-only signals (platform duplicate, orphan).
- `DuplicatePlatformSkillsDialog`, `CentralUpdateConfirmDialog`, `RemoteMissingSkillsDialog`, `CentralRepositorySyncDialog` are marked `@deprecated` and will be removed after one minor release.
- Central and Platform views now support configurable font fallbacks and type scale, compact typography, semantic status colors, keyboard-shortcut reference, and stronger keyboard focus/accessibility behavior.
- Remote update and sync operations batch SSH/WSL work, isolate cancellation per job, report bounded progress, and supervise process trees.

### Removed

- **Catppuccin (Latte / Frappé / Macchiato / Mocha) and Claude Light / Dark themes, and the 14-color accent picker** (1.1.0). Existing preferences migrate to Glass Light / Glass Dark as described under *Changed*.

### Fixed

- GitHub import now preserves root-level skill content, avoids treating valid top-level `skill/SKILL.md` files as false positives, continues after recoverable preview failures, and removes stale items from deleted repositories.
- Central refresh and cleanup now stay within the requested target and platform scope, handle repository/path migrations, preserve skipped decisions, and surface failed checks without mixing inventory with the installed baseline.
- Central mutations and database migrations now recover through versioned backups, foreign-key cleanup, transactional relationship repair, and a recoverable filesystem/database operation journal.
- Startup database and directory faults now open a recovery flow instead of terminating the desktop app, while invalid target configuration is isolated from healthy targets.

### Security

- GitHub import now enforces bounded resource budgets, constrained raw fetch authorities, and safe fallback paths; remote Central paths reject symbolic-link escapes.
- Renderer capabilities and credential access are narrowed behind backend policy, and Operation/Runtime logs share a redaction policy for sensitive values.

### Release & CI

- Desktop publishing now validates Windows EXE, NSIS, and MSI Authenticode separately from the updater signature, verifies `latest.json` and checksums, runs install smoke checks, and publishes only after the full artifact set passes validation.
- Release builds now stage macOS universal CLI and desktop assets portably and keep the Tauri multi-binary entrypoint explicit.
- CI now parallelizes common and cross-platform gates, adds fail-closed supply-chain and generated-doc drift checks, limits validation to pull requests targeting `dev` or `main`, and deploys one verified Pages artifact.

## 0.11.0 - 2026-05-11

Security and Central Library V2 release for the 0.10.x → 0.11.0 line. This release keeps the Windows-first packaging contract unchanged while making Central Skills the default high-density workspace.

### Features

- Make Central Library V2 the default layout, with a classic-layout fallback link and `featureFlag.central.newLayout=off` override for troubleshooting.
- Add structured Central search syntax for `tag:`, `repo:`, `owner:`, `source:`, `has:`, `platform:`, `created:`, and `updated:` filters while preserving free-text search.
- Add URL-backed Central view state for query text, multi-select facets, sorting, grouping, view mode, and saved-view identity.
- Add local Saved Views for reusable Central queries, plus sidebar and command-palette entry points.
- Add Tag Groups and sidebar assignment so large tag sets can be grouped without moving skill files.
- Add group-by views for repository, owner, tag, and update status.
- Add Central V2 command-palette actions for saving the current view, creating tag groups, changing group-by mode, and switching back to the classic layout.

### Security

- Move GitHub PAT storage from plaintext SQLite settings into the shared SecretStore path with keyring, Windows DPAPI, and session fallback support.
- Move AI API Key storage into SecretStore while keeping non-sensitive AI provider, region, model, URL, and tagging options in normal settings.
- Add guarded one-time migrations for legacy `github_pat` and `ai_api_key` settings rows: old values are cleared only after the secret is written and read back successfully.
- Block generic settings IPC from reading or writing protected secret keys so new plaintext writes cannot be reintroduced through `get_setting`, `set_setting`, `get_settings`, or `set_settings`.

### Improvements

- Route the remaining Settings store actions through the shared `@/lib/tauri` wrapper so browser fixtures and Tauri runtime checks stay consistent across stores.
- Replace direct `serde_yaml` usage with `serde_norway` for SKILL.md frontmatter parsing after confirming the planned `serde_yml` alternative is itself RustSec-flagged.
- Harden the operation-log warning test so concurrent Rust test runs no longer depend on the old flaky SQL error path.
- Extend the Central Skills guide and README with V2 search, Saved Views, Tag Groups, group-by, command-palette, and rollback guidance.
- Keep the Windows packaging contract unchanged; no installer, signing, or bundle output path changes are included in this release.

### Known gaps

- Drag-and-drop reorder UI for Saved Views and Tag Groups is deferred; the backend IPC and store actions are already present.
- Saved View and Tag Group management still use lightweight prompt/confirm flows until a dedicated dialog primitive is introduced.
- Backend FTS5 search remains deferred until library size or p95 filter latency justifies it.
## 0.10.0 - 2026-05-03

Alignment release focused on upstream 0.10.0 packaging parity, Linux desktop bundles, and safer Discover installs for this Windows-first SkillPort fork.

### Features

- Add Linux desktop bundle metadata, templates, and GitHub Actions jobs for `.deb`, `.rpm`, and `.AppImage` artifacts under the SkillPort identity.
- Extend Discover platform installs so the existing install dialog now forwards `symlink` or `copy` mode all the way to the Rust backend.
- Restore Windows release artifacts to include NSIS `.exe`, MSI, and portable ZIP assets alongside macOS and Linux bundles.

### Improvements

- Add cross-platform bundle metadata such as publisher, homepage, license file, descriptions, and AppStream integration to the Tauri config.
- Deduplicate shared Discover platform directory patterns like `.agents/skills` so scans stop producing repeated platform matches for the same project path.
- Add release notes for the 0.10.0 line and refresh README download guidance for the expanded desktop package matrix.

### Fixes

- Delete tracked `.factory/` factory artifacts and ignore future `.factory/` output without hiding `AGENTS.md`.
- Keep Linux packaging branded as `SkillPort` / `skillport` / `com.bahayonghang.skillport` instead of reverting to upstream identifiers.

## 0.9.1 - 2026-04-23

Maintenance release focused on full-path display consistency and small README polish.

### Fixes

- Show full absolute paths in Central, Platform, Settings, Global Search, and platform-edit flows instead of collapsing paths to `~`.
- Render Windows paths with drive letters and backslashes in display-oriented UI surfaces.
- Keep auto-generated custom platform paths aligned with the detected home-directory style on each platform.

### Improvements

- Add a `Star History` section to the English and Chinese READMEs.
- Extend path helper tests and affected UI assertions to cover the new display rules.

## 0.9.0 - 2026-04-23

Cross-platform merge release focused on upstream 0.9.0 compatibility while keeping this fork's Windows installer contract.

### Features

- Merge upstream 0.9.0 Windows and macOS packaging work so release builds can produce Windows NSIS, Windows MSI, Windows ZIP, and macOS universal DMG/ZIP/TAR.GZ assets.
- Add source-aware Claude rows, detail loading, and explanation continuity across platform lists, drawers, and refresh flows.
- Add Windows-friendly path rendering helpers in both backend and frontend surfaces, including home-path compaction in UI.

### Fixes

- Keep this fork's `~/.agents/skills` Windows-first path rules while absorbing upstream home expansion and cross-platform path utilities into the existing `paths.rs` module.
- Add automatic copy fallback when Windows cannot create a symlink during platform install or import flows.
- Propagate full rescans across central, platform, and discover stores so counts and row state stay aligned after refresh.
- Preserve local bootstrap hydration, platform visibility toggles, and agent enablement while extending the data model with Claude source-specific row identity.

## 0.8.2 - 2026-04-23

Patch release focused on cached shell hydration, cheaper refreshes, and smoother large skill lists.

### Performance

- Hydrate the app shell from a cached bootstrap snapshot before running a background scan so platform counts, collection counts, and Discover totals appear immediately.
- Virtualize large central and platform skill card grids, and memoize repeated card/icon rendering to reduce scroll and filter cost.

### Fixes

- Normalize Windows home and central skill directory resolution so cached scans, installs, and imports stay aligned with `~/.agents/skills`.
- Deduplicate shared scan roots across platforms and update cached installation rows in one transaction to avoid stale counts after rescans.
- Add lightweight bootstrap and discover summary endpoints so the sidebar and refresh flows stop loading full datasets when only counters are needed.
- Load central skills lazily when the platform install dialog opens instead of preloading them on every platform page visit.

## 0.8.1 - 2026-04-23

Patch release to repair the GitHub release pipeline.

### Fixes

- Update the release workflow to use the published `tauri-apps/tauri-action@action-v0.6.2` tag so Windows and macOS release jobs can start correctly.

## 0.8.0 - 2026-04-20

First public release.

### Features

- Launch `skills-manage` as a Tauri desktop app for managing AI agent skills across built-in and custom platforms from one place.
- Add platform and central skill views with install, uninstall, symlink-aware status, and canonical skill management.
- Add a full skill detail experience with markdown preview, in-place drawer navigation, install actions, and collection-aware workflows.
- Add collections management, custom platform settings, configurable scan roots, onboarding, toast feedback, and a responsive sidebar.
- Add Chinese and English UI support, a Catppuccin multi-flavor theme system, accent color controls, and a global command palette.
- Add project-level Discover scanning with recursive search, cached results, stop-scan controls, import to central, and improved navigation context.
- Add marketplace browsing, preview drawers, auto-centralized installs, and AI-generated skill explanations.
- Add GitHub repository import with preview, mirror fallback retries, optional authenticated requests, selection persistence, and post-import platform install flows.

### Performance

- Improve global search, central search, and project skill browsing with deferred queries, lazy indexing, lighter search result cards, and list virtualization for large datasets.

### Fixes

- Harden AI explanation generation by rejecting blank cached content and re-generating corrupted empty explanations.
- Improve frontmatter handling by extracting structured metadata such as `name`, `description`, and `version` instead of leaking raw YAML into markdown previews.
- Show existing collection membership in skill details and preselect already-added collections in add-to-collection flows.
- Refine detail drawer, marketplace preview, and GitHub import layouts to preserve context and reduce navigation friction.
