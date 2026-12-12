# Repository CI Quality Gate

## 1. Scope / Trigger

This contract applies whenever changing test commands, `just ci`, GitHub Actions CI/release/Pages triggers or job names, generated documentation commands, Rust toolchain checks, contributor validation docs, or `main` branch protection.

The repository is Windows-first, but the merge gate covers the GPUI desktop, shared core, CLI and 1.x compatibility shell. Cross-platform package builds are release/manual smoke evidence, not routine pull-request checks.

## 2. Signatures

```text
just ci
  -> node scripts/check/run-ci.mjs --lane all
  -> common + rust-platform in parallel

just version-check
  -> node scripts/check/sync-version.mjs --check (read-only)

just sync-version
  -> node scripts/check/sync-version.mjs (explicit write)

just audit
  -> node scripts/check/check-dependency-audit.mjs
  -> pnpm audit --prod --json + cargo audit --json

Toolchain:
  .node-version / package.json engines -> Node 26
  pnpm                               -> latest stable preferred; no repository version pin
  rust-toolchain.toml                 -> Rust 1.100.0 + rustfmt + clippy

just doctor
  -> node scripts/check/doctor.mjs (read-only environment diagnostics)
     pnpm probe: `pnpm --version`, 5s timeout, availability + actual version
     child env only `pnpm_config_pm_on_fail=ignore`
     Does not query the registry; does not install or switch toolchains

just check
  -> node scripts/check/run-ci.mjs --lane quick (development feedback only)

GitHub Actions required job/check:
  workflow: .github/workflows/ci.yml
  job id: ci
  job name / check context: just-ci
  check app id: 15368 (GitHub Actions)
  needs: common + windows-rust + linux-rust + macos-rust + supply-chain
  behavior: aggregate only, always(), fail closed

Required lanes (no inter-lane needs):
  common: ubuntu-22.04, node scripts/check/run-ci.mjs --lane common
  windows-rust: windows-2022, node scripts/check/run-ci.mjs --lane rust-platform
  linux-rust: ubuntu-22.04, node scripts/check/run-ci.mjs --lane rust-platform
  macos-rust: macos-15, node scripts/check/run-ci.mjs --lane rust-platform
  supply-chain: ubuntu-22.04, pnpm audit:dependencies

Reusable CI:
  workflow_call.inputs.checkout_ref: required string
  checkout: frozen commit SHA
  jobs run: five required lanes -> just-ci

Desktop release:
  trigger: push v* tag or workflow_dispatch(tag) from main
  context: tag + version + peeled commit SHA
  order: context -> reusable CI + required builds -> aggregate -> draft -> verify -> publish

Generated documentation:
  pnpm docs:gen       -> write the core schema table
  pnpm docs:ipc       -> write the 1.x IPC dictionary
  pnpm docs:build     -> docs:gen:check -> docs:ipc:check -> VitePress build

Production Pages:
  trigger: release.published or workflow_dispatch from canonical main
  order: build once -> Pages artifact -> github-pages deploy -> public smoke
```

The orchestrator owns explicit reusable lanes:

```text
quick: version:check -> docs:gen:check -> docs:ipc:check -> typecheck -> lint -> capabilitycheck
       -> sizecheck -> entrypointcheck -> fmt --check
common: quick -> ipc:codegen:check -> test -> build -> docs:site:build
rust-platform: clippy (1.x packages) -> clippy-desktop -> test (1.x packages) -> test-desktop
               1.x packages = `--workspace --exclude skillport-desktop`; desktop = `-p skillport-desktop`;
               every step `--locked`, clippy steps `--all-targets -- -D warnings`
all/default: common + rust-platform in parallel
```

### Cargo feature-unification contract (GPUI vs 1.x)

`gpui-pre` (pulled only by `crates/skillport-desktop`) enables serde_json `preserve_order`.
Cargo unifies features across every package selected in one invocation, so a
`cargo test --workspace` would build skillport-core, skillport-cli and src-tauri with
insertion-ordered JSON maps while the shipped 1.x Tauri and CLI binaries (built per package)
sort map keys. Rules:

- No Rust gate may select the 1.x packages (core, cli, src-tauri) and `skillport-desktop` in
  one Cargo invocation. 1.x gates use `--workspace --exclude skillport-desktop`; the desktop
  crate runs in its own `-p skillport-desktop` invocation (its own feature set is the one it
  ships with).
- Proof: `cargo tree --workspace --exclude skillport-desktop -e features -i serde_json` shows
  no `preserve_order`; `cargo tree -p skillport-desktop -e features -i serde_json` shows it.
- Guards: `runCi.test.ts` ("never builds the 1.x packages and the GPUI desktop crate in one
  Cargo invocation") checks every cargo step; the Rust tests
  `serde_json_maps_keep_the_sorted_key_order_of_the_shipped_binar*` in skillport-core and
  src-tauri fail when `preserve_order` leaks into a 1.x test build.
- Desktop-side code (and core code reached from the desktop) must not rely on serde_json map
  key order for hashes, signatures or byte contracts; sort explicitly.

The first failing local lane aborts its running sibling and terminates the
spawned command tree. Windows uses `taskkill /t /f`; Linux and macOS run each
step in an isolated process group and signal that group, so `pnpm`, Cargo, and
their descendants do not continue after the aggregate command has failed.

`pnpm sizecheck` enforces the 800-line limit uniformly across production source
files. The generated IPC contract artifact `src/lib/ipc/generatedCommandMap.ts`
is excluded because it is machine-written and must not be hand-split. There are
no frozen baseline exceptions or per-file allowlist bypasses for hand-written
production source.

The local developer entrypoints are intentionally layered:

```text
just doctor -> inspect Node/pnpm/Rust/just/Git and Windows Tauri prerequisites
               (read-only; pnpm probe cannot bootstrap or rewrite global config)
just check  -> quick static/generated-artifact lane while iterating
just ci     -> complete frontend and Rust quality gate before a PR
just audit  -> production dependency vulnerability gate before a PR
```

`just doctor` never installs packages, switches a toolchain, modifies PATH, or
prints credentials. Its pnpm probe is `pnpm --version` with a 5s timeout; only the
probe child env sets `pnpm_config_pm_on_fail=ignore`. Doctor checks availability
and reports the actual version without requiring an exact pnpm version or querying
the registry. Prefer the latest stable pnpm; hosted setup uses `version: latest`.
Dependency overrides live in `pnpm-workspace.yaml` and match the checked lockfile.
`verifyDepsBeforeRun: false` keeps `pnpm run` and `pnpm exec` from installing or replacing
dependencies. Dependency installation remains an explicit `pnpm install --frozen-lockfile` step.
`just check` is not a substitute for `just ci` or `just audit`.

## 3. Contracts

### Generated documentation and Pages contract

- `pnpm docs:gen` only writes the schema from `crates/skillport-core/src/db/schema/`. Until cutover, `pnpm docs:ipc` writes the separate 1.x dictionary from commands and registry policies. Both outputs live under `docs/architecture/_generated/`.
- `pnpm docs:gen:check` and `pnpm docs:ipc:check` compare bytes in memory and fail with the stale path and matching repair command. Generated output contains no wall-clock date and is fixed to LF in `.gitattributes`.
- `pnpm docs:build` runs the read-only check before `pnpm docs:site:build`. The CI quick steps own that check once, then the common lane invokes `docs:site:build`, so routine pull requests validate both drift and site bundling without repeating generated-document validation.
- `.github/workflows/docs.yml` retains `release.published` and accepts manual dispatch only from canonical `main`. The build job uploads one official Pages artifact; deploy neither checks out nor installs nor rebuilds.
- Only the deploy job receives `pages: write` and `id-token: write`, and it binds the `github-pages` environment. Production Pages concurrency does not cancel a deployment already in progress.
- Smoke consumes `deploy-pages`' `page_url`, requires the exact repository HTTPS Pages URL, retries for bounded CDN propagation, and fails unless the response is HTTP 200 with the SkillPort page identity.

### Repository scripts layout contract

- `scripts/` root contains only `build/`, `check/`, `docs/`, `release/`, and `lib/`. Business entry files live in those four groups. `lib/` holds shared helpers only.
- `build/` owns desktop bundle, Windows install, Vite dev server, and icon rebuild hints.
- `check/` owns CI lanes, doctor, version sync, sequential Vitest, and `check-*` gates.
- `docs/` owns IPC dictionary and schema table generators plus `generated-doc-file.mjs`.
- `release/` owns updater metadata, release body, artifact inventory, context freeze, draft state, preflight, and signing state.
- A script that needs the repository root calls `resolveRepoRoot(import.meta.url)` from `scripts/lib/repo-root.mjs`. That helper walks parents until `package.json.name === "skillport"`. Python helpers walk the same way. Do not use a fixed `dirname` count.
- Do not leave re-export shims at old `scripts/<file>.mjs` paths. Move the file, then update `package.json`, `justfile`, GitHub Actions `run:` lines, `src/test/scripts/`, contract tests, Usage strings, and this spec in the same change.
- `developerExperienceContract.test.ts` asserts the five root directories. A new script in the wrong folder, or a leftover file at `scripts/` root, fails that test.

### Event contract

| GitHub event | Common | Windows/Linux/macOS Rust | Supply chain | `just-ci` | Package smoke |
| --- | --- | --- | --- | --- | --- |
| Pull request to `dev` or `main` | Run | Run | Run | Aggregate | Skip |
| `workflow_dispatch` | Run | Run | Run | Aggregate | Run |
| `workflow_call(checkout_ref)` | Run at ref | Run at ref | Run at ref | Aggregate | Skip |

The CI workflow has no `push` or `release.published` trigger. Direct manual dispatch is
the only CI event that runs package smoke jobs. The canonical
`release-desktop.yml` workflow exclusively owns the formal Windows x64, macOS
universal, Linux x64, and optional Linux arm64 release matrix.

### Release context and publication contract

- Publish validates the explicit `v<semver>` tag and peels it to a commit on
  `origin/main`; manual rehearsal instead requires an exact 40-character
  `rehearsal_ref` SHA on `origin/main`. Checkout the frozen commit, then require
  `package.json`, any compatibility `tauri.conf.json`, Cargo metadata, and
  `Cargo.lock` to agree. GPUI 2.x requires desktop and CLI workspace members.
  The Tauri shell blocks 2.x publication but allows GPUI rehearsal.
- Every reusable CI/build checkout uses the frozen SHA. Manual dispatch must use
  the `main` workflow definition; a selected branch is never a release context.
- Required platform builds finish before a draft is created. Optional Linux
  arm64 may be absent, but any arm64 output must be a complete DEB/RPM/AppImage
  group.
- Validate the exact artifact inventory, independent Authenticode state and
  final-byte updater signature, `latest.json`, and
  deterministic `SHA256SUMS` before draft creation. Reset a reused draft, upload
  the validated set, verify API inventory, then fresh-download and recheck the
  manifest.
- `release.target_commitish` is not authoritative for an existing tag and may
  contain a branch such as `main`. Verify the remote tag's peeled commit instead,
  including immediately before publication.
- Rehearsal creates no GitHub Release and retains the validated asset set and
  frozen-SHA signing summary as a time-limited Actions artifact. Only publish
  enters `desktop-release`, receives `contents: write`, `id-token: write`, and
  `attestations: write`, then makes the sole public `draft=false` transition.
- `desktop-signing` is the only job with Azure OIDC. It Authenticode-signs EXE,
  NSIS, and MSI before generating the Tauri updater `.sig` over the final NSIS
  bytes. Rehearsal may report `authenticode=not-configured`; publish requires
  valid timestamped Authenticode and separately valid updater verification.
- The GPUI workflow packages the verified desktop directly, checks its digest
  in the portable ZIP and both installed binaries against packaging inputs.
  Check the final five Windows artifact hashes and the 25,000,000-byte NSIS
  ceiling before smoke and aggregation. Optional rehearsal staging rechecks
  the same run's full manifest and independently verifies the NSIS signature.
- For the legacy Tauri bundler, do not insert Authenticode-before-bundle
  unless a pinned `@tauri-apps/cli` rehearsal proves
  the bundler copies the signed predecessor **digest**. CLI 2.11.4 `tauri bundle`
  runs in-process `patch_binary` before NSIS `File`. Path identity is not digest
  identity. Keep that Tauri path unchanged and retain the documented
  REL-001/REL-002 scope decision. The 2026-09-02
  rehearsal and 2026-09-03 fail-closed scope decision are in the
  `windows-release-signing` Trellis research notes.
- The Windows install/launch/uninstall smoke is an aggregate prerequisite. It
  runs two isolated matrix cases (`nsis`, `msi`) via
  `scripts/release/windows-installer-smoke.ps1` with unique install roots,
  `timeout-minutes` on `release-context` (15) and `windows-install-smoke` (20),
  and per-process deadlines plus process-tree kill. Installed-exe Authenticode
  follows `windows-signing.json` (`valid` vs `not-configured`/`NotSigned`) and
  alone does not prove inner-exe-before-bundle signing. `release-context` must pin
  Node 26 and Rust 1.100.0 from `package.json#engines.node` and
  `rust-toolchain.toml` before resolver use. A real previous-to-candidate
  updater smoke remains guarded and deferred until a separately approved
  non-public staging feed and rollback plan exist.

Package job guards must remain:

```yaml
if: ${{ github.event_name == 'workflow_dispatch' }}
```

Manual package jobs must work on fresh hosted runners. Linux installs
`xdg-utils` explicitly because AppImage bundling requires `/usr/bin/xdg-mime`;
the macOS universal job builds and `lipo`-merges both `skillport-cli` and
`release-signature-verifier` before Tauri bundles the app. A successful main
binary build does not prove that required sidecars or package utilities exist.
These manual CI jobs cover the compatibility shell. For GPUI release builds,
use `build-unix-artifacts.mjs` with cargo-packager 0.11.8 and Linux
cargo-generate-rpm 0.21.1. Smoke launch the macOS ZIP and extracted Linux
DEB/AppImage in isolated homes and check both RPM binaries before upload.

### Supply-chain contract

- Every external Action in `.github/workflows/*.yml` is referenced by a full
  40-character commit SHA. Version comments are informational; Dependabot's
  weekly `github-actions` updates keep the commits reviewable and current.
- The pinned Node 24 Action runtimes require Actions Runner 2.327.1 or newer.
  The repository uses GitHub-hosted runners only. Checkout v7's unsafe fork
  opt-in remains disabled; the workflows do not use `pull_request_target` or
  `workflow_run`. Release artifact names are unique and immutable, and download
  digest mismatches fail closed. `actions/attest` v4 generates SLSA provenance
  directly; `create-storage-record: false` preserves the publish job's existing
  least-privilege permission set.
- `pnpm audit --prod --json` blocks high/critical advisories. `cargo audit
  --json` blocks every vulnerability. Moderate/low npm advisories and Cargo
  informational warnings remain visible without expanding this gate's scope.
- Exceptions are exact `(ecosystem, advisory)` entries with non-empty owner and
  reason plus an ISO expiry date. Malformed, duplicate, expired, cross-ecosystem,
  or unused entries fail closed.
- The exception list is empty. SQLx 0.9 with `libsqlite3-sys 0.39.1` removes
  the vulnerable SQLite wrapper and the old `rsa 0.9.10` closure; the
  `rust_decimal` upgrade removes the old `rkyv 0.7.46` closure. Do not retain
  expired or unused exceptions after dependency upgrades.
- SQLx 0.9 requires `AssertSqlSafe` for dynamic SQL. Every use must be backed by
  an audited construction path: fixed SQL fragments and placeholders, bound
  values, or an internal identifier allowlist. Do not bypass this check merely
  to silence the compiler or for unexamined user-controlled input.

### Branch protection contract

- `main` requires an up-to-date `just-ci` check bound to app id `15368`.
- `just-ci` uses `needs` plus an `always()` result assertion so any failed,
  cancelled, or skipped required lane fails the existing required context; no new remote
  required-check name is needed.
- Administrators are subject to the check.
- A pull request is required, with zero approvals for the single-maintainer repository.
- Conversations must be resolved; force pushes and deletion are disabled.
- Signed commits, linear history, branch locking, code-owner reviews, and merge queues are not enabled without a separate migration.

The long-lived branch and promotion contract is separate from the existing
`main` required-check contract:

- `dev` remains the day-to-day development branch and is never deleted or retired.
- `dev` accepts direct pushes after a local `just ci`; only `main` requires a pull request.
- Optional short-lived task branches target `dev`, use squash merge, and are automatically deleted after merge.
- `dev -> main` promotion pull requests use a merge commit to preserve ancestry.
- After each promotion, refresh and verify the exact promotion merge SHA, then
  fast-forward `dev` to that SHA before writing Trellis bookkeeping or starting
  another task. The fast-forward must not use force push.
- Repository CI runs for pull requests targeting `dev` or `main`; ordinary push
  events do not trigger the CI workflow. Manual dispatch remains the package-smoke
  entrypoint.
- The `dev` safety ruleset forbids force pushes and deletion without bypass. The
  `dev-flow` ruleset (PR, app-bound `just-ci`, strict update, linear history) is
  kept but disabled, so `dev` takes direct pushes; re-enable it to restore the PR
  gate. Remote settings are read before and after any authorized change.

For GitHub REST updates, `required_status_checks.checks` and legacy `contexts` are alternative schemas. Use `checks` alone when binding `app_id`; sending both returns HTTP 422.

## 4. Validation & Error Matrix

| Condition | Required result |
| --- | --- |
| `dev` or `main` PR trigger removed | `ciWorkflowContract.test.ts` fails |
| Node/pnpm/Rust declarations drift between package, toolchain, and Actions | `developerExperienceContract.test.ts` fails |
| `just doctor` changes files or exposes a secret | `doctor.test.ts` fails; diagnostics remain read-only and redacted |
| `just check` omits the quick lane or replaces `just ci` | `developerExperienceContract.test.ts` fails; full gate remains required |
| Task PR targets `main`, or promotion uses squash | PR template/branch contract review fails |
| Promotion leaves `dev` behind the `main` merge commit | Promotion closeout is incomplete; fast-forward `dev` before evidence |
| `just-ci` renamed or guarded | Contract test fails; do not update branch protection casually |
| Any required lane fails, cancels, or skips | Aggregate still reports `just-ci` and exits non-zero |
| External Action uses a tag, branch, or short SHA | CI workflow contract fails |
| Audit exception is malformed, expired, duplicate, cross-ecosystem, or unused | `just audit` fails closed |
| New npm high/critical or Cargo vulnerability appears | `just audit` fails unless one exact current exception exists |
| Package job lacks event guard | Contract test fails |
| Reusable CI runs package jobs | Contract test fails; `workflow_call` owns only `just-ci` |
| Manual release runs from a non-`main` workflow ref | Context job fails before checkout/build |
| Rehearsal ref is not an exact main-ancestor SHA | Context job fails before CI/build |
| Tag is absent, invalid, outside `main`, or version metadata differs | Context job fails before CI/build |
| Required build or aggregate check fails | Publish job is not scheduled; no new release exists |
| Optional arm64 has a partial set | Artifact inventory fails before draft creation |
| Existing same-tag release is public | Publish job fails closed without overwriting it |
| Draft upload/API/fresh-download check fails | Release remains a private draft |
| Remote tag moves after context freeze | Draft creation or final publish check fails |
| Existing release reports `target_commitish: main` | Accept only after the remote tag itself peels to the frozen SHA |
| Signature, metadata, asset inventory, or checksum is invalid | Aggregate/publish fails before `draft=false` |
| Azure is absent or Authenticode is invalid in publish | Publish path is never scheduled; rehearsal records `not-configured` only |
| Authenticode changes NSIS after updater signing | Final-byte updater verification fails |
| Windows install, launch, or uninstall fails | Aggregate fails and publish is not scheduled |
| Attestation or fresh-download provenance verification fails | Draft remains private and is not published |
| Rust is not formatted | `cargo fmt --check` fails |
| Renderer capability, plugin wiring, or inventory drifts | `pnpm capabilitycheck` fails before size/test/build |
| IPC or schema generated Markdown drifts | The corresponding read-only check fails with the stale path and repair command; working tree bytes stay unchanged |
| `pnpm docs:build` would refresh tracked Markdown | Contract tests fail; build must call the read-only check only |
| Docs deploy checks out or rebuilds after artifact upload | Docs workflow contract fails |
| Manual Docs dispatch uses a branch other than canonical `main` | Build fails before deployment |
| Pages URL, HTTP status, or SkillPort identity is wrong | Bounded post-deploy smoke fails the workflow |
| A hand-written production source file exceeds 800 lines | `pnpm sizecheck` fails; generated IPC artifacts are excluded, and no per-file baseline exemption is permitted for production source |
| A business script sits at `scripts/` root, or a caller uses `dirname` twice to find the repo root | `developerExperienceContract.test.ts` fails, or the script reads `scripts/` as the repo root |
| Rust/Serde IPC metadata drifts from the checked artifact | `pnpm ipc:codegen:check` fails before Rust fmt/Clippy/test |
| Test/bin target has a Clippy warning | all-target Clippy fails |
| A cargo step selects the 1.x packages together with `skillport-desktop` | `runCi.test.ts` fails; the serde_json sorted-order Rust tests fail if run that way |
| Cargo lockfile would change | `--locked` command fails |
| Frontend unit tests pass but bundling is invalid | `pnpm build` fails |
| GitHub protection payload sends `contexts` and `checks` | HTTP 422; retry with `checks` only after confirming no remote change |
| Environment `GH_TOKEN` lacks administration permission | Do not persist or print another token; use the authenticated keyring identity for that process |

## 5. Good / Base / Bad Cases

- Good: a PR to `dev` or `main` starts common, three real-platform Rust lanes,
  and the supply-chain audit independently; one stable `just-ci` aggregate waits
  for all five results while package jobs skip.
- Base: a manual run executes the same required lanes and `just-ci` plus all smoke
  packages for pre-release validation.
- Good: a release tag peels to `main`, reusable CI and all required builds pass,
  the draft survives fresh-download verification, and one final API call makes
  the complete release public.
- Base: optional Linux arm64 produces no artifact; the required x64 inventory is
  still valid. A retry reuses and resets the same-tag draft.
- Bad: trusting `release.target_commitish` as the tag commit. GitHub may return a
  branch name for an existing tag, so compare the peeled remote tag instead.
- Bad: creating or publishing a release before all required platform jobs and
  post-upload checks pass.
- Bad: expanding the whole release packaging matrix to every PR, which adds tens of minutes without improving routine feedback proportionally.
- Bad: adding a new local check without adding it to `scripts/check/run-ci.mjs`, or duplicating different commands directly in the workflow.
- Bad: placing a new helper at `scripts/<file>.mjs` and resolving the repo root with `dirname(dirname(import.meta.url))`. After one more nesting level that path becomes `scripts/`.
- Bad: allowing `docs:build` to refresh tracked files, rebuilding in the Pages deploy job, or treating `deploy-pages` success as proof that the public SkillPort URL works.
- Bad: adding non-required matrix jobs without propagating their result into the
  existing required `just-ci` context.
- Bad: suppressing an audit by package name, severity, or non-expiring ignore.

## 6. Tests Required

- `pnpm vitest run src/test/contracts/ciWorkflowContract.test.ts`
  - Parse YAML 1.2; assert event branches, reusable frozen checkout, stable job
    name, five independent required lanes, fail-closed result propagation, timeouts, audit job, full
    Action SHAs, Dependabot schedule, Rust components, and manual-only package guards.
- `pnpm vitest run src/test/scripts/syncVersion.test.ts src/test/scripts/runCi.test.ts`
  - Assert all version drift is reported without writes; explicit sync remains available; lane selection,
    unknown lanes, default/all, failure propagation, real spawned-command-tree cancellation, timing, and summary stay stable.
- `pnpm vitest run src/test/scripts/doctor.test.ts src/test/contracts/developerExperienceContract.test.ts`
  - Assert missing and mismatched tools, available pnpm, exact Rust versions versus Node major,
    Windows prerequisite checks, secret redaction, read-only behavior, quick/full
    gate commands, PR template fields, and synchronized branch/toolchain documentation.
- `pnpm exec vitest run src/test/contracts/dependencyAuditContract.test.ts`
  - Assert unknown high/RUSTSEC findings block; exact current exceptions pass;
    malformed, duplicate, expired, cross-ecosystem, and unused exceptions fail.
- `just audit`
  - Run the live pnpm and Cargo advisory databases; inspect the raw audit outputs
    when the wrapper reports a new or malformed finding.
- `pnpm vitest run src/test/contracts/releaseWorkflowContract.test.ts src/test/scripts/release*.test.ts`
  - Assert frozen tag checkout, required-job DAG, optional artifact rules, draft
    ordering, least privilege, final tag recheck, sole public transition,
    metadata/checksum failures, and updater signature tamper cases.
  - `generate-latest-json.mjs` rejects missing/empty `.sig` and zero or duplicate
    NSIS assets before writing `latest.json`; `prepare-release-body.mjs` covers
    exact notes, series `major.minor.md`, and fallback.
- `cargo test -p skillport --bin release-signature-verifier --locked`
  - A runtime-compatible wrapped minisign fixture passes; changed installer,
    signature, and public key fail.
- `just ci`
  - Assert the complete frontend and Rust chains pass from their shared local/remote entrypoint, including capability and typed-IPC drift checks.
- `pnpm exec vitest run src/test/contracts/capabilityDrift.test.ts`
  - Assert missing permissions, stale JSON/table state, unexpected imports, and stale dependency/initializer sets all fail.
- `pnpm exec vitest run src/test/scripts/docsGeneration.test.ts src/test/contracts/docsWorkflowContract.test.ts`
  - Assert stable generated bytes, read-only drift failures, one Pages build/artifact, official pinned Actions, least privilege, canonical manual dispatch, and public smoke.
- `pnpm docs:gen:check && pnpm docs:build`
  - Assert tracked generated Markdown is current and VitePress builds without modifying it.
- For CI, packaging, or release workflow changes on Windows: `pnpm tauri build` and confirm the expected NSIS/MSI bundle path.
- After changing protection: read the GitHub protection object and branch endpoint back; do not treat a successful PUT alone as evidence.

## 7. Wrong vs Correct

### Wrong

```yaml
on:
  release:
    types: [published]

jobs:
  ci:
    name: renamed-check
```

This starts validation after publication and cannot prevent an empty or partial
public release.

### Correct

```yaml
on:
  pull_request:
    branches: [dev, main]
  workflow_dispatch:
  workflow_call:
    inputs:
      checkout_ref:
        required: true
        type: string

jobs:
  common:
    runs-on: ubuntu-22.04
  windows-rust:
    runs-on: windows-2022
  linux-rust:
    runs-on: ubuntu-22.04
  macos-rust:
    runs-on: macos-15
  supply-chain:
    name: supply-chain
  ci:
    name: just-ci
    needs: [common, windows-rust, linux-rust, macos-rust, supply-chain]
    if: ${{ always() }}

# release-desktop.yml
jobs:
  quality-gate:
    uses: ./.github/workflows/ci.yml
    with:
      checkout_ref: ${{ needs.release-context.outputs.sha }}
  publish:
    needs: [release-context, aggregate]
```

Repository checks such as capability drift belong in the ordered `common` lane in
`scripts/check/run-ci.mjs`; local `just ci` and hosted jobs select lanes from that same
command plan. Formal release platform builds remain in
`release-desktop.yml`; CI manual smoke jobs do not become release dependencies.

```text
Wrong: node scripts/run-ci.mjs
       const repoRoot = dirname(dirname(fileURLToPath(import.meta.url)))
Correct: node scripts/check/run-ci.mjs
         import { resolveRepoRoot } from "../lib/repo-root.mjs"
         const repoRoot = resolveRepoRoot(import.meta.url)
```

## Scenario: 1.x Typed IPC Codegen And Parity Gate

### 1. Scope / Trigger

- 修改 Rust command 签名/Serde 字段、runtime registry、generated batch、IPC map 或 codegen 依赖时适用。

### 2. Signatures

```text
pnpm ipc:codegen       -> generate src/lib/ipc/generatedCommandMap.ts
pnpm ipc:codegen:check -> temporary generation + byte comparison + rename-drift probe
SkillUpdateState.status -> Rust/SQLx/Serde/Specta SkillUpdateStatus
cargo metadata bins     -> skillport, skillport-cli, release-signature-verifier
```

`ipc-codegen` feature 精确固定 `tauri-specta/specta = 2.0.0-rc.25` 与
`specta-typescript/specta-serde = 0.0.12`，正常 runtime/release 不启用该 feature。

### 3. Contracts

- runtime、generated、frontend、typed、allowlist、backend-only 与 fallible/infallible membership 由
  `ipcCommandCoverage.test.ts` 从权威 registry/map 计算；generated 必须是 runtime 子集，集合必须无重叠或缺口。
- generator 使用 structured Specta metadata 和 Serde phases；不得以 source regex 证明类型一致性。
- 对 codegen checker 按字节比较的受控生成文本，必须在 `.gitattributes` 中按路径固定 `text eol=lf`；不得依赖开发者本机的 `core.autocrlf` 设置维持 artifact parity。
- generated type 必须来自 Rust 字段的真实类型。持久化字段不得用 Specta-only override
  收窄：例如 SQLite `TEXT` 状态必须在 Rust 中使用实现 SQLx 文本编解码的 enum，Serde、
  Specta 与 SQLx 共享同一组 rename；既有合法值可回读，未知值 fail closed。
- application Cargo package 不得增加 feature-gated 独立 codegen bin。Tauri bundler 会从
  Cargo metadata 收集 package 的全部 bin，即使 `required-features` 未启用也可能继续查找
  未生成的 executable。codegen 复用 `skillport --ipc-codegen` tool mode；
  `entrypointcheck` 将 package bin 固定为上述三项。
- 唯一例外是 `skillport-cli` shim：CLI 实现在 `crates/skillport-cli`，application package
  只保留 `required-features = ["bundle-cli"]` 的 shim bin，避免 workspace 构建出现同名输出；
  `src-tauri/tauri.conf.json` 的 `build.features` 必须包含 `bundle-cli`，让每次 Tauri
  dev/build 都生成该 bin。`entrypointcheck` 同时校验 shim 的 feature 门控与 tauri.conf，
  并拒绝 `skillport-core` / `skillport-cli` 依赖图中出现任何 `tauri*` / `gpui*` crate。

### 4. Validation & Error Matrix

| Drift | Required failure |
| --- | --- |
| Rust arg/Serde field rename without artifact | byte check |
| generated name absent from runtime/caller | parity test |
| untyped string overload or generated/handwritten overlap | coverage/typecheck |
| artifact contains runtime import/callable invoke/unknown | artifact contract test |
| raw string command rejection returns | fallibility boundary test |
| Specta output narrower than the Rust/SQLx persisted field | typecheck or persisted-value compatibility test |
| SQLite contains an unknown persisted enum value | typed row decode fails; do not widen generated output to `string` |
| application package gains an unexpected Cargo bin | `entrypointcheck` fails before release build |
| feature-gated codegen bin is absent during Tauri bundle | Windows bundle failure; consolidate it into `skillport` tool mode |
| `bundle-cli` missing from tauri.conf `build.features` or the shim loses its gate | `entrypointcheck` fails |
| `skillport-core` / `skillport-cli` reaches a `tauri*` / `gpui*` crate | `entrypointcheck` fails |

### 5. Good / Base / Bad Cases

- Good: regenerate once, check twice, commit Rust source and deterministic artifact together.
- Good: a persisted status enum derives SQLx/Serde/Specta from one Rust definition and all historical
  text values decode to the generated TypeScript union.
- Base: every frontend-invoked command is in the generated or handwritten typed map; `invoke` has no string overload.
- Bad: hand-edit generated output, use a Specta-only type override over `String`, float RC
  dependencies, parse names as proof of result types, or add a feature-gated bin to the application package.

### 6. Tests Required

- `pnpm ipc:codegen:check`.
- `pnpm entrypointcheck`; assert Cargo metadata exposes exactly the three approved bins.
- `pnpm exec vitest run src/test/contracts/ipcCommandCoverage.test.ts`.
- Persisted enum compatibility test: raw-insert every historical SQLite text value, decode the typed
  row, and assert an unknown value returns an error.
- `cargo clippy --workspace --exclude skillport-desktop --all-targets --locked -- -D warnings`,
  `cargo clippy -p skillport-desktop --all-targets --locked -- -D warnings`,
  `cargo test --workspace --exclude skillport-desktop --locked`, and
  `cargo test -p skillport-desktop --locked` (never one invocation for both; see the
  Cargo feature-unification contract).
- Final `just ci`; Windows packaging changes also require `pnpm tauri build` and bundle inventory check.

### 7. Wrong vs Correct

```text
Wrong: edit generatedCommandMap.ts or add a Specta-only override until typecheck passes.
Correct: fix the authoritative Rust/SQLx/Serde type or the real caller, run pnpm ipc:codegen, then prove --check is clean.

Wrong: add src/bin/ipc-codegen.rs with required-features inside the Tauri application package.
Correct: dispatch --ipc-codegen from the existing skillport bin and keep entrypointcheck plus a real Windows bundle gate.
```
