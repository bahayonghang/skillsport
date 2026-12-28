# Build And Test

Use the repository root as the working directory. `.node-version`, `package.json`, and
`rust-toolchain.toml` pin Node 26 and Rust 1.100.0. Prefer the latest stable pnpm. The repository
does not declare a pnpm version; hosted setup requests `latest`.

`pnpm-workspace.yaml` owns dependency overrides. `verifyDepsBeforeRun: false` prevents
`pnpm run` and `pnpm exec` from installing or replacing dependencies implicitly. Install
dependencies explicitly with `pnpm install --frozen-lockfile` before running checks.

For GPUI on Windows install MSVC C++ tools, Windows SDK and CMake.
Node and pnpm drive VitePress, checks, contract tests and release scripts.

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
`node --test scripts/tests/scripts/runCi.test.mjs` is **direct** evidence only; the direct command is
not a substitute for canonical `pnpm test` or `just ci`.

For the full local completion gate use `just ci`. Its version sync can modify tracked metadata.

## Fast Feedback

- `just doctor` is read-only environment diagnostics. The pnpm probe is `pnpm --version` with a 5s
  timeout. Doctor checks availability and reports the actual version. Only the probe child env
  sets `pnpm_config_pm_on_fail=ignore`. Doctor never installs packages, switches a toolchain,
  modifies PATH, or prints credentials.
- `just check` runs the quick CI lane after synchronizing version metadata locally.
- `just version-check` verifies package and Cargo workspace versions without changing files.

## Rust platform lane

The `rust-platform` lane runs `clippy` → `test` across the single Cargo workspace
(`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked`). See `scripts/check/run-ci.mjs`. Linux and macOS hosted
`rust-platform` runners remain **UNVERIFIED**.

## Required Gates

- `just ci` is the repository completion gate. It runs common checks, script/workflow contract
  tests, documentation checks/build, Rust formatting/entrypoint checks, current-platform Clippy
  and locked Rust tests.
- `just audit` checks dependency advisories.
- Rust changes normally require, from the repository root (one Cargo workspace:
  `crates/skillport-core`, `crates/skillport-cli`, `crates/skillport-desktop`,
  `crates/skillport-release-verifier`),
  `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`, and
  `cargo test --workspace --locked`.
- 2.0 desktop style changes run `cargo test -p skillport-desktop --locked`, which includes the
  `DESIGN.md` drift test, the four-chain contrast gate and `tests/style_guard.rs` (colour, text
  size, font family, raw `px(`, library menu / tooltip bans, and gpui-component / gpui-base
  imports outside `src/ui/` and `src/theme/`; exceptions go in its `ALLOW` table), plus the
  `tests/ui_*.rs` keyboard / focus / overlay interaction tests.
- Debug builds of `skillport-desktop` accept `--gallery` (component gallery; flags in
  `src/gallery/mod.rs`). It opens no database; still pass an isolated `--data-dir`.
- Performance (spec §8): `cargo run -p skillport-core --example perf_fixture -- --count <n> --out <dir>`
  builds an isolated 5k / 10k dataset; `skillport --data-dir <dir>/home/.skillsmanage
  --perf-report <file>.json` writes the in-app timing report; `scripts/perf/measure-presentmon.ps1`
  covers idle presents, start-up and memory. Steps and the 1.x baseline live in
  `docs/specs/2.0-gpui/perf-baseline.md`.
- Performance of one page: add `--platform-installs <n>` and `--project-installs <n>` to the
  fixture command (n up to `--count`; they need Windows symlink permission) to fill Claude Code
  and one project. Then add `--perf-page central|platform|project` to the `--perf-report`
  command. The run opens the platform or project with the most skills, scrolls its list and
  reports `scroll.p95_ms`. With `--perf-search` it types the query script into that page's
  search field instead and reports `search.p95_ms`. Row counts of the platform and project
  lists are in `page_list`. Without `--perf-page` the run measures Central, and `--perf-search`
  uses the command palette. `--perf-page` cannot be combined with `--perf-dashboard`.
  Without these flags the generated data and the app are unchanged. Set `HOME`, `USERPROFILE`,
  `APPDATA` and `LOCALAPPDATA` to `<dir>/home` and add `--perf-fixture` so the run reads
  neither the real platform folders nor stored credentials.

## Windows pre-release check (#91 and #123)

Run from the repository root on Windows 11 x64 with Python 3.11+, psutil, Windows
PowerShell 5.1 and PresentMon 2.x console. Use a fresh output path outside the checkout
for each command. The script never changes display, accessibility or power settings.

```powershell
cargo build --release --locked -p skillport-core --example perf_fixture
cargo build --release --locked -p skillport-desktop --bins
python -B -m unittest discover -s scripts/perf
python -B scripts/perf/windows_check.py --phase all --out D:/lab/125 --presentmon D:/tools/PresentMon.exe --foreground
python -B scripts/perf/windows_check.py --phase visual --out D:/lab/150 --foreground
```

1. Use 125% scaling, AC power, high performance, a warm disk and no competing load.
   Keep the pointer away from the window. Supply `--nsis <file>` only for a matching
   candidate. `--phase prepare` builds the fixtures alone. `--phase perf` skips screenshots.
   See `docs/specs/2.0-gpui/perf-baseline.md` for 1.x steps and budget definitions.
2. The runner creates fresh fixture homes, redirects child profile and temporary
   directories, passes `--data-dir`, and uses `--perf-fixture` with `--perf-report`.
   The desktop checks the manifest before startup and uses a store with no credentials.
   Normal and legacy launches do not have this protection. Never point it at user data.
3. Review `environment.json`, `datasets.json`, `rounds.json`, per-round reports,
   PresentMon CSV and private working sets. One warm-up precedes five measured runs.
   The process tree needs startup presents to establish idle coverage. A missing trace
   leaves the metric unverified. Use an authorized ETW account if needed.
4. Visual checks capture light and dark solid windows without requesting activation.
   `--foreground` adds light and dark Mica and Mica Alt. Leave each window
   unobstructed. The probe checks foreground ownership, client geometry and
   occlusion before and after sampling. Compare the manual app report's loaded
   theme, requested and resolved material against each PNG's JSON (UIA nodes,
   client pixels, DPI, motion, contrast, transparency and DWM attributes).
   On supported systems expect DWM 2 for Mica and 4 for Mica Alt. High contrast,
   disabled transparency and explicit solid require 1; a forced solid result
   cannot count as a translucent sample. Review PNGs at native resolution for
   text, layout and focus, and compare navigation against `scripts/perf/uia-en.json`.
   Material checks alone do not demonstrate in-window blur.
5. Repeat the visual command at 100% and 150% in fresh output paths. Also inspect
   reduced motion and high contrast once each using separate output paths. Confirm
   readable focus and solid fallback in high contrast. Restore original settings.
   Keep all reports together. Each report lists gaps for that run only.

`report.md` and `summary.json` distinguish measurements from human acceptance.
Exit 0 means requested probes recorded, 1 indicates a failed check and 2 indicates
incomplete measurements or invalid arguments. Review outstanding items even on exit 0.

For a running isolated `--perf-manual` window, read its live modal counters with
`powershell -NoProfile -File scripts/perf/probe-window.ps1 -Mode glass -ProcessId <child-pid>`.
This reads one consistent HWND snapshot without focusing, sampling pixels or
asking the application to render. A missing or changing snapshot is not a zero.
Compare `captures` and `rebuilds` before and after a progress-only change; after
closing the last modal and draining work, check `active_sessions`, `in_flight`
and `textures` are zero. `foreground_us` and `ready_us` are separate latencies;
null is not a timing. For a sensitive parent, verify `excluded_at` precedes
`captured_at` in the same generation. No capture is not evidence of exclusion.

## Desktop Build

Build the native 2.0 app from the root. This PowerShell example redirects home
directories and `--data-dir` for a child process so you can test with a disposable
library. Close the app before leaving the test environment.

**Windows Credential Manager remains shared across processes in the same account.**
The app still uses `SystemSecretStore`. Opening integration settings can query existing
credentials, and saving or clearing a token can change the user's entries. Avoid these
actions on a personal account. For credential tests, inject a mock `SecretStore` or
run the app under a separate Windows account with test credentials.

```powershell
cargo build -p skillport-desktop --locked
if ($LASTEXITCODE -ne 0) { throw "Desktop build failed" }
$fixture = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid()))
$envs = @{
    HOME = $fixture.FullName
    USERPROFILE = $fixture.FullName
    APPDATA = $fixture.FullName
    LOCALAPPDATA = $fixture.FullName
}
$data = Join-Path $fixture.FullName '.skillsmanage'
Start-Process target/debug/skillport.exe -Environment $envs -ArgumentList "--data-dir `"$data`"" -Wait
```

Use PowerShell 7.4+ for `-Environment`. The explicit data directory skips production
protocol repair. For theme and interaction changes inspect native Windows captures
in light and dark, opaque without activation and Mica in the foreground. Track
reference hardware, UIA, PresentMon, DPI, motion and high contrast separately in #123.

## Generated documentation

- Schema in `crates/skillport-core/src/db/schema/` → `pnpm docs:gen` → `data-model.md`.
  Commit changed output in `docs/architecture/_generated/`.
- `pnpm docs:build` checks the generated schema file without writing it (`pnpm docs:gen:check`),
  then builds VitePress. CI runs `docs:gen:check` once in the quick lane before the common lane
  builds the site.

## Packaging and `just` recipes

- `just help` lists the public recipes. `just` with no arguments still runs `sync-version`.
- `just dev`, `just build`, and `just install` (plus compatible aliases `just gpui-dev`,
  `just gpui-build`, and `just gpui-install`) drive the **2.0 GPUI desktop** through
  `scripts/build/gpui.mjs`: `dev` runs `cargo run -p skillport-desktop --bin skillport --locked`
  (forwarding optional arguments after `--`), `build` builds `skillport-desktop` and
  `skillport-cli` separately, packages the current platform (Windows NSIS by default via
  `build-windows-artifacts.mjs`; supports `-- --smoke`, `-- --identity <path>`, and
  `-- --only nsis,msi,zip`), and copies artifacts into `outputs/`, and `install` builds and
  passively runs the matching Windows GPUI NSIS installer (`/P`, supporting `-- --smoke` and
  `-- --skip-build`; falls back to build on macOS).
- Packaging changes require a successful `just build` / `just gpui-build` and confirmation that
  the installer artifact exists. See [Git and release](git-and-release.md) for Windows verification.

`just check`, `just ci`, and `just build` synchronize version metadata locally; CI workflows use
the read-only review entry above and fail on drift instead of rewriting tracked files.
