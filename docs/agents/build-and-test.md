# Build And Test

Use the repository root as the working directory. `.node-version`, `package.json`, and
`rust-toolchain.toml` pin Node 26 and Rust 1.100.0. Prefer the latest stable pnpm. The repository
does not declare a pnpm version; hosted setup requests `latest`.

`pnpm-workspace.yaml` owns dependency overrides. `verifyDepsBeforeRun: false` prevents
`pnpm run` and `pnpm exec` from installing or replacing dependencies implicitly. Install
dependencies explicitly with `pnpm install --frozen-lockfile` before running checks.

## Read-only review entry

Hosted CI and local review that must not rewrite tracked files use:

```text
node scripts/check/sync-version.mjs --check
node scripts/check/run-ci.mjs --lane quick|common|rust-platform|all
```

`just version-check` is the same version check. These commands do not install a toolchain, do not
switch PATH, and do not rewrite version metadata.

A successful `just doctor` result reports the installed pnpm version. Doctor does not query the
registry or verify that the installed version is the latest release. Direct CLI such as
`node node_modules/vitest/vitest.mjs` is **direct** evidence only; the direct command is
not a substitute for canonical `pnpm exec` or `just ci`.

`just ci` is the parent repository completion gate. This harness-rules child does not treat it as
already run.

## Fast Feedback

- `just doctor` is read-only environment diagnostics. The pnpm probe is `pnpm --version` with a 5s
  timeout. Doctor checks availability and reports the actual version. Only the probe child env
  sets `pnpm_config_pm_on_fail=ignore`. Doctor never installs packages, switches a toolchain,
  modifies PATH, or prints credentials.
- `just check` runs the quick CI lane after synchronizing version metadata locally.
- `just version-check` verifies package, Tauri, and Cargo versions without changing files.

## Rust platform lane

The `rust-platform` lane runs `clippy` → `clippy-desktop` → `test` → `test-desktop`.
Both Clippy and the tests use separate locked Cargo invocations for the 1.x packages
and the GPUI desktop crate. See `scripts/check/run-ci.mjs`. Linux and macOS hosted
`rust-platform` runners remain **UNVERIFIED**.

## Required Gates

- `just ci` is the repository completion gate. It runs common checks, frontend validation/build,
  documentation checks, Rust formatting/IPC checks, current-platform Clippy and locked Rust tests.
- `just audit` checks dependency advisories.
- Frontend changes normally require `pnpm typecheck` and `pnpm lint`; interaction/state changes
  also require the focused Vitest tests.
- Rust changes normally require, from the repository root (one Cargo workspace:
  `crates/skillport-core`, `crates/skillport-cli`, `crates/skillport-desktop`, `src-tauri`),
  `cargo fmt --all -- --check`,
  `cargo clippy --workspace --exclude skillport-desktop --all-targets --locked -- -D warnings`,
  `cargo clippy -p skillport-desktop --all-targets --locked -- -D warnings`,
  `cargo test --workspace --exclude skillport-desktop --locked`, and
  `cargo test -p skillport-desktop --locked`. Never select the 1.x packages and
  `skillport-desktop` in one Cargo invocation: gpui-pre enables serde_json `preserve_order`
  and Cargo would unify it into the 1.x test build (see `.trellis/spec/quality/ci-quality-gate.md`).
- 2.0 desktop style changes run `cargo test -p skillport-desktop --locked`, which includes the
  `DESIGN.md` drift test, the four-chain contrast gate and `tests/style_guard.rs` (colour, text
  size, font family, raw `px(`, library menu / tooltip bans, and gpui-component / gpui-base
  imports outside `src/ui/` and `src/theme/`; exceptions go in its `ALLOW` table), plus the
  `tests/ui_*.rs` keyboard / focus / overlay interaction tests.
- Debug builds of `skillport-desktop` accept `--gallery` (component gallery; flags in
  `src/gallery/mod.rs`). It opens no database; still pass an isolated `--data-dir`.
- Performance (spec §8): `cargo run -p skillport-core --example perf_fixture -- --count <n> --out <dir>`
  builds an isolated 5k / 10k dataset; `skillport-desktop --data-dir <dir>/home/.skillsmanage
  --perf-report <file>.json` writes the in-app timing report; `scripts/perf/measure-presentmon.ps1`
  covers idle presents, start-up and memory. Steps and the 1.x baseline live in
  `docs/specs/2.0-gpui/perf-baseline.md`.

## Desktop Build

- `just help` lists the public recipes. `just` with no arguments still runs `sync-version`.
- `just dev` starts Tauri development mode after checking that installed Tauri npm packages match the lockfile and Cargo.lock major.minor.
- `just build` runs the platform bundle and copies the newest Windows NSIS installer into
  `outputs/`. It fails before the Tauri CLI when `node_modules` is behind `pnpm-lock.yaml`.
- `just install` builds first, then runs the newest Windows installer passively.
- Packaging changes require a successful `pnpm tauri build` and confirmation that the installer
  artifact exists. A frontend-only build is insufficient.
- That build checks the compatibility shell. GPUI release rehearsal separately builds
  `cargo build -p skillport-desktop --release --locked` and
  `cargo build -p skillport-cli --release --locked`, then uses
  `scripts/release/build-windows-artifacts.mjs` or `scripts/release/build-unix-artifacts.mjs`.
  See [Git and release](git-and-release.md) for Windows verification.

`just check`, `just ci`, and `just build` synchronize version metadata locally; CI workflows use
the read-only review entry above and fail on drift instead of rewriting tracked files.
