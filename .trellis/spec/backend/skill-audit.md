# Local Skill Audit, Archive & Optimization Contract

## 1. Scope / Trigger

Read this spec before changing `crates/skillport-core/src/services/skill_audit/`,
`crates/skillport-core/src/operations/skill_audit.rs`, `crates/skillport-cli/src/audit.rs`,
or `skills/skillport-audit/`. It protects deterministic static auditing, Local-only
target enforcement, ownership gating, under-lock TOCTOU integrity, two-layer Skill
Archive safety, and zero-side-effect CLI execution.

## 2. Signatures

```text
services::skill_audit::run_local_skill_audit(
    pool: Option<&DbPool>, env: AuditEnvironmentConfig, options: AuditOptions
) -> Result<SkillAuditReport, SkillAuditError>

services::skill_audit::simulate_batch_plan(
    report: &SkillAuditReport, selections: &[AuditBatchSelection]
) -> AuditBatchPlan

services::skill_audit::execute_batch_plan(
    pool: Option<&DbPool>, env: &AuditEnvironmentConfig, plan: &AuditBatchPlan
) -> Result<AuditBatchResult, SkillAuditError>

services::skill_audit::{list_archives, restore_archive, trash_archive}

operations::skill_audit::{
    skill_audit_scan, skill_audit_simulate, skill_audit_execute,
    skill_audit_list_archives, skill_audit_restore_archive, skill_audit_trash_archive
}
```

`ipc_registry.rs` registers all six operations: `skill_audit_scan` and
`skill_audit_list_archives` as `runtime_only(ReadOnly)`, `skill_audit_simulate` as
`runtime_only(Preview)`, `skill_audit_execute` and `skill_audit_trash_archive` as
`operation(SkillAudit, Filesystem, StartedThenTerminal)`, and
`skill_audit_restore_archive` as `operation(SkillAudit, Recovery, StartedThenTerminal)`.

## 3. Contracts

### Local-Only Boundary & Repository Layer
- `operations::skill_audit` resolves one request-scoped `TargetContext` via
  `state.resolve_target_context().await` and rejects SSH/WSL targets with
  `skill_audit.local_only` before touching the Local filesystem. Never mix
  `state.active_target()` and `state.active_db()`.
- All database reads/writes go exclusively through explicit `crate::db::repos::*_repo`
  modules (`agents_repo`, `projects_repo`, `skills_repo`, `installations_repo`,
  `observations_repo`, `fs_db_operations_repo`, `usage_repo`, `usage_unused_repo`).
  Never add wide `db::<fn>` calls (`scripts/tests/contracts/rustBoundaryContract.test.mjs`).
- Operation Log records for execute/restore/trash must stay redacted: only counts and
  safe codes/categories are written, never raw paths, skill bodies, or tokens.

### Three-Key Separation & Ownership Gating (`TKR-03`)
- Every `AuditSkillItem` separates three identities:
  - `display_key = "{agent_id}::{mount_key}"` (UI row & single-agent identity),
  - `mount_key = canonical_parent/entry_name` (dedupe & staging unit; shared
    `~/.agents/skills/<slug>` mounts share one `mount_key` and aggregate `affected_agents`),
  - `physical_key = realpath` (page-wide deduplicated physical disk & duplicate `copy` detection).
- `SkillOwnership`: `ManagedCentral`, `ManagedLocal`, `SkillsCliManaged`,
  `ReadOnlyPlugin`, `ParentAlias`, `Unknown`. Only `ManagedCentral` and `ManagedLocal`
  (with `!has_pending_recovery`, `!is_project`, and readable slot) are writable.
  External `.skill-lock.json` entries, read-only plugins, parent-directory symlink
  `Alias` mounts, project skills, pending-recovery skills, and `UnreadableEntry`
  slots are blocked in both simulation and under-lock execution.

### Five-State Visibility Precedence & 4-Group Counts (`TKR-06`)
- `SkillVisibility` resolves deterministically across all matching rules with strict
  precedence: `DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic`,
  preserving `visibility_source`.
- Only non-shadowed, non-broken `Automatic` (full frontmatter static estimate) and
  `NameOnly` (name-only static estimate) contribute to `effective_catalog_tokens` and
  `catalog_tokens_estimate`. `ManualOnly`, `Conditional`, `DisabledByHost`, and
  shadowed items contribute `0` and are exempt from `heavy_catalog`.
- Agent summaries always expose four groups: `automatic_count`, `name_only_count`,
  `manual_or_conditional_count`, and `disabled_count`.

### Ordered Multi-Root Collision Table & Non-Fatal Warnings (`TKR-09`, `TKR-13`)
- Built-in scan specs (`services/skill_audit/roots.rs`) use explicit ordered roots and
  collision policies after canonical path deduplication:
  - `antigravity`: `[~/.gemini/config/skills (User), ~/.agents/skills (User)]`, `FirstWins`.
  - `codex`: `[~/.codex/skills (User), ~/.agents/skills (User), <enabled latest ~/.codex/plugins/cache/.../skills> (Plugin)]`, `KeepAll`.
  - `claude-code`: `[~/.claude/skills (User), <enabled ~/.claude/plugins/.../skills> (Plugin)]`, `KeepAll`.
  - `cursor`: `[~/.cursor/skills (User), ~/.agents/skills (User)]`, `FirstWins`.
  - `opencode`: `[~/.agents/skills (User), ~/.config/opencode/skills (User)]`, `LastWins`.
  - Other built-in / universal / custom agents: single own root (plus `~/.agents/skills`
    for universal agents if distinct), `FirstWins`.
- Host config & plugin discovery failures (`~/.claude/settings.json`,
  `~/.codex/config.toml`, plugin caches, `agents/openai.yaml`) must never be silently
  swallowed: record structured non-fatal `AuditWarning { source, code, message }`.

### Deterministic 8 KB Host Budget & Body-Only 500-Line Rule (`TKR-10`, `TKR-11`)
- Static token estimates reuse `services::usage::estimate_static_tokens` (CJK 1:1,
  other non-whitespace 3.8:1 ceil, `TOKEN_METHODOLOGY = "static_estimate_cjk_1_1_other_3_8_ceil"`).
- Claude Code and Codex 8 KB budget (`HOST_CATALOG_BYTE_LIMIT = 8_000`) sorts active
  non-shadowed `Automatic`/`NameOnly` items by `(normalized_name ASC, mount_key ASC)`:
  - Claude: `- {name}: {desc_truncated_250_chars}\n` (`Automatic`) or `- {name}\n` (`NameOnly`).
  - Codex: `CODEX_CATALOG_WRAPPER_BYTES` + `- {name}: {desc} (file: {path})\n` or `- {name} (file: {path})\n`.
  - `estimated_catalog_bytes > 8_000` strictly (`7_999` and `8_000` do not trigger) sets
    `host_truncation_risk = true` and upgrades `BudgetTier::Danger` (Warning: `> 2_000` tok
    or `> 20` automatic; Danger: `>= 5_000` tok or `>= 50` automatic or truncation risk).
    `included_count` stops at the first item whose cumulative bytes exceed `8_000`.
- `split_frontmatter_and_body` handles UTF-8 BOM, leading blank lines, CRLF/LF, and
  EOF without trailing newline. `body_lines` and `body_tokens` measure the stripped body
  only; `heavy_body` triggers on `body_lines > 500 || body_tokens > 3_500`.

### Agent ↔ Usage `source` Mapping (`TKR-08`)
- `usage_source_for_agent` maps explicitly: `claude-code -> "Claude Code"`,
  `codex -> "Codex CLI"`, `factory-droid | droid -> "Droid CLI"`,
  `opencode -> "OpenCode"`, `grok -> "Grok CLI"`; all other agents return `None`.
- Agents with no mapped/available source get `UsageCoverage::Unavailable`; skills with
  same-agent multi-root same-name collisions or `ambiguous` usage metadata get
  `UsageCoverage::Ambiguous`. Both are strictly exempt from `stale` (`30 / 60 / 90` d).

### Five-Action Matrix, Mandatory Skill Archive, Simulation & TOCTOU Lock (`TKR-01`, `TKR-02`, `TKR-12`, `TKR-15`)
- Five mutually exclusive `AuditOptimizationAction` buckets:
  1. `RepairBrokenLinkToCentral`: broken link matching a unique valid Central skill
     (`repairable_central_uid`); temporarily moves old link in the same parent dir,
     recreates link via `directory_link`, rolls back in place on failure.
  2. `UnlinkCentralBacked`: symlink pointing to Central or `Copy` whose under-lock
     SHA-256 matches Central; removes platform mount only, preserving Central.
  3. `ArchiveAndRemove`: **mandatory for every non-Central or locally modified entity
     directory, including entity Platform leftovers**. Copies full tree preserving links
     into `<app_data_dir>/archive/skills/<YYYYMMDD-HHMMSS>-<agent>-<slug>-<short_id>/payload/`,
     verifies SHA-256, atomically writes `manifest.json` (`ARCHIVE_SCHEMA_VERSION = 1`),
     then removes original mount. Failure cleans partial archive and leaves original intact.
  4. `DeduplicateToSymlink`: Central-matching `Copy` converged via same-parent temp
     rename -> create link -> rollback rename on error -> remove temp dir on success.
  5. `CleanBrokenLink`: payload-free unrepairable link slot only (`DanglingTarget` or
     `TargetMissingSkillMd` — removes the link itself and **never deletes files in an
     existing target directory**). `UnreadableEntry` is always blocked.
- `restore_archive` refuses overwrite with `SkillAuditError::DestinationExists`
  (`skill_audit.destination_exists`); `trash_archive` moves the archive to OS Trash.
- `simulate_batch_plan` deduplicates selections by `mount_key`, captures
  `AuditExpectedFingerprint` (slot state + full directory SHA-256), and computes
  `removed_mount_bytes`, `archive_added_bytes`, `net_physical_disk_delta_bytes`, and
  per-agent `net_catalog_tokens_delta` after re-evaluating collisions (allowing positive
  `+N` when repairing a broken link or unshadowing a lower-priority skill).
- `execute_batch_plan` acquires `CentralMutationLock` (`acquire_audit_mutation_lock`) and
  re-verifies slot state, ownership, Central match, and full `compute_directory_content_sha256`
  under lock. Any external change (including same-size/same-mtime content edits or
  self-healed broken links) records `AuditExecutionStatus::SkippedDrift` without silent
  overwrite.

### Zero-Side-Effect `skillport-cli audit` (`TKR-04`, `TKR-13`, `TKR-14`)
- `crates/skillport-cli/src/lib.rs` dispatches `TopCommand::Audit` **before**
  `CliContext::open_default()`. When `<data_dir>/db.sqlite` does not exist, `audit`
  degrades cleanly to read-only filesystem scanning with no usage history and creates
  zero directories or SQLite files.
- Non-fatal `warnings` propagate into `CommandOutput.warnings` -> `SuccessEnvelope.warnings`.
- `--output <path>` writes versioned `AuditSnapshot` (`backend = "skillport-cli"`,
  `schema_version`, `warnings`, `summary`, `agents`, `skills`) compatible with
  `skills/skillport-audit/scripts/archive_and_diff.py compare`.

## 4. Validation & Error Matrix

| Condition | Required Result |
| --- | --- |
| Active target is SSH or WSL | Reject with `skill_audit.local_only` before local FS access |
| `unused_threshold_days` not in `{30, 60, 90}` | Reject with `skill_audit.invalid_unused_days` |
| Same-size/same-mtime file edit or self-healed link before execution | Under-lock SHA-256/slot mismatch -> `SkippedDrift`, no overwrite |
| Entity Platform leftover selected for cleanup | Planned & executed as `ArchiveAndRemove` (never bare delete) |
| Broken link pointing to existing dir lacking `SKILL.md` | `CleanBrokenLink` removes link slot only; target files intact |
| `UnreadableEntry`, `ReadOnlyPlugin`, `SkillsCliManaged`, `ParentAlias`, `has_pending_recovery` | Blocked in simulation and under-lock execution |
| `restore_archive` when `original_path` already exists | Fail with `skill_audit.destination_exists`; archive stays intact |
| `skillport-cli --json audit` in empty `--data-dir` | Exit 0, zero dirs/DB created, non-fatal warnings in `envelope.warnings` |

## 5. Good / Base / Bad Cases

- Good: Claude Code `7_999 B` and `8_000 B` stay `host_truncation_risk = false`; `8_001 B`
  sets `host_truncation_risk = true` and `BudgetTier::Danger`.
- Good: Universal `~/.agents/skills/foo` shared by `claude-code` and `codex` shares one
  `mount_key` with `affected_agents = ["claude-code", "codex"]` and counts once toward
  deduplicated physical disk.
- Bad: Using `db::<repo_fn>` wide calls or calling `CliContext::open_default()` before
  `audit` dispatch (violates `rustBoundaryContract.test.mjs` and zero-side-effect rule).
- Bad: Deleting an entity Platform leftover without archiving or checking only mtime/size
  instead of full directory SHA-256 under lock.

## 6. Tests Required

- `cargo test -p skillport-core skill_audit --locked` (unit + integration coverage across
  `services/skill_audit/{tests,archive_tests,optimize_tests}.rs` and `operations/skill_audit.rs`).
- `cargo test -p skillport-cli --locked` (zero-side-effect empty dir, warning envelope,
  `--output` snapshot compatibility).
- `node --test scripts/tests/contracts/rustBoundaryContract.test.mjs`.
- `python -B -m unittest discover -s skills/skillport-audit/tests -p "test_*.py"`.
