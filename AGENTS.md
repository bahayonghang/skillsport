<!-- TRELLIS:START -->
# mini-trellis

This project uses mini-trellis as a memory layer. Working knowledge lives under `.trellis/`:

- `.trellis/spec/` — durable contracts (short markdown; read `index.md` first)
- `.trellis/research/` — cross-task research by recurring question (`<topic>.md`; `README.md` is not a topic)
- `.trellis/workspace/` — per-developer journals

Save project knowledge with `/mini-trellis:remember` (Claude/OpenCode), `/mini-trellis-remember` (Pi/OMP/Kiro/Antigravity/Droid/Trae), `$mini-trellis-remember` (Codex/ZCode), or the `mini-trellis-remember` skill (Cursor and DeepSeek Harness). Before proposing a design, changing existing behavior, or answering how this project does something, use the relevant project knowledge. If the current context is insufficient, check `.trellis/index.md` and open the entries that apply. Use `mini-trellis mem recall` when project documents may fill the remaining gap, or `--source history` for original dialogue. If evidence is still insufficient, try one query rewrite grounded in a project term. Stop when the evidence suffices, and skip lookup for unrelated work. Promote lasting boundaries into spec with `mini-trellis-update-spec`.

When the user confirms or corrects a project rule, save it through remember even without an explicit “remember” request, unless they ask not to save. An agreed future policy is recorded as agreed, not implemented. Save findings with evidence that another task can use for a specific decision. Questions, reviews, ordinary edits and unconfirmed proposals need no new record. New installs write notes without an automatic git commit; use `mini-trellis doctor` to check host wiring and `mini-trellis refresh --dry-run` before refreshing assets.

Keep one current rule in the document that already owns it. Preserve conditions with their rules: “when X, do not Y” must not become “never Y.” Unconfirmed scope, exceptions, and implementation choices stay open or are labeled as inference, not added to the contract.

For a confirmed update, use remember to edit the existing topic, verify the saved section once and finish. A journal entry is optional, including in older installations whose stock mini-memory guide required one. For the same event and outcome, link to the original entry as written. For a separate entry requested by the user or a new milestone worth dating, record it and check the entry/index row. Keep status, tests and next steps in the existing plan or report. Complete these authorized steps in the same turn without asking again between writes. Reuse returned file contents while unchanged instead of repeating reads. Journal-only success is not topic success; report partial writes accurately. New notes follow the requested or discussion language; updates preserve the document language.

For a memory-only update, reply with one short sentence linking the actual files updated; expand for conflicts or partial writes. In a development task, include the links briefly with the requested result. Update affected README/docs/spec/research descriptions, including stale implementation status, in the same turn as the code. This maintenance needs no separate remember request or new journal entry.

When recall excerpts already answer the question with source and qualifiers, cite them and stop. Expand only missing context; do not repeat a lookup or fall back to dialogue-only `search` merely to reconfirm sufficient evidence.

Use project knowledge or supply Markdown/text exports when working with earlier ZCode, Kiro, or OMP conversations. To organize selected past sessions or supplied exports into project knowledge, use `mini-trellis-session-insight`, update existing documents, and preserve sources.

mini-trellis does not create or drive tasks.

Managed by mini-trellis. Edits outside this block are preserved.
<!-- TRELLIS:END -->

# AGENTS.md

SkillPort 2.0 is a native Rust desktop app built with GPUI. Windows x64 is the primary
delivery target. Run Cargo, `pnpm` and `just` from the repository root. The 1.x React
and Tauri compatibility shell stays buildable until the maintainer cutover (#126).

The local toolchain pins Node 26 and Rust 1.100.0. Prefer the latest stable pnpm; the repository
does not pin a pnpm version. The standard local entry points are `just doctor`, `just check`, `just ci`, and `just audit`.

## Start Here

- Use [`code_map.md`](code_map.md) for repository navigation and search anchors.
- Read the relevant `.trellis/spec/<layer>/index.md` before editing backend, desktop or quality
  code. Start with [desktop](.trellis/spec/desktop/index.md) for UI work.
- Read [`docs/agents/build-and-test.md`](docs/agents/build-and-test.md) for commands and gates.
- Read [`docs/agents/git-and-release.md`](docs/agents/git-and-release.md) for branch, PR, and
  release operations.
- Read [`docs/agents/harness-guide.md`](docs/agents/harness-guide.md) for five-tool rule discovery,
  evidence layers, and task handoff.
- Read [`docs/agents/security-and-shared-state.md`](docs/agents/security-and-shared-state.md)
  before changing Central, persistence, credentials, or updater behavior.

## Durable Project Rules

- Treat the Windows x64 GPUI installers as a first-class acceptance surface. Preserve the
  1.x Tauri bundle while the compatibility shell exists. A frontend-only build
  does not establish a packaging or release result.
- In `crates/skillport-desktop` keep domain state in GPUI `Entity` models. Views observe models.
  Use the task bridge and `skillport-core` operations for domain work. Never call services
  directly from a view. Use `crate::ui` controls, `crate::theme` tokens and `SkillCard` scenarios.
- Route visible text through the typed desktop i18n layer generated from
  `src/i18n/locales/{en,zh}.json`. Keep both locales and both READMEs aligned.
- In the 1.x renderer only, use domain Zustand stores, no direct component `invoke()` calls,
  and `UnifiedSkillCard`. See [compatibility rules](.trellis/spec/desktop/compatibility.md).
- Put shared Central behavior in the Rust service/repository boundary. Preserve persisted `uid`
  semantics, use the existing Central mutation lock and `ensure_centralized` path, and retain
  target-only skills during Central migration.
- Keep credentials behind `SecretStore`; do not place PATs, API keys, passwords, or private keys
  in SQLite, logs, errors, telemetry, or portable exports.
- Run `pnpm docs:gen` after changes to `crates/skillport-core/src/db/schema/`. For 1.x
  commands run `pnpm ipc:codegen` and `pnpm docs:ipc`. Commit generated files separately.
  Keep `docs:gen:check`, `docs:ipc:check` and `docs:build` read-only on tracked files.
- For Windows updater delivery, preserve the Authenticode -> updater signature -> metadata order
  and keep NSIS, `.sig`, `latest.json`, MSI, and ZIP artifacts consistent. See the release guide.

## Completion Gate

Run the smallest relevant checks while iterating and run `just ci` before declaring repository
work complete. Report skipped checks and unverified external, provider, hardware, or production
evidence explicitly.

Only `main` requires a pull request. `dev` accepts direct pushes once `just ci` passes locally;
a task PR into `dev` is optional and uses squash merge. Promotion to `main` uses a merge commit,
after which `dev` is fast-forwarded to the promotion merge SHA; see the Git and release guide for
the full remote-write and read-back rules.
