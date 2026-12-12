# Contributing to skills-manage

Thanks for your interest in improving `skills-manage`.

## Before you start

- Use English for documentation, comments, commit messages, and pull request descriptions whenever practical.
- Keep changes focused. Small, reviewable pull requests are easier to merge and maintain.
- For large features, behavior changes, or new dependencies, open an issue first so the direction can be discussed before implementation work starts.

## Development setup

### Prerequisites

| Tool | Notes |
|------|-------|
| Node.js | Node 26, pinned by `.node-version` and `package.json` |
| pnpm | Latest stable pnpm; no repository version pin |
| Rust | Rust 1.100.0 with `rustfmt` and `clippy`, pinned by `rust-toolchain.toml` |
| Windows GPUI | Visual Studio C++ tools (MSVC), Windows SDK and CMake |
| 1.x compatibility only | Install the system dependencies listed in the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) guide |

### Clone and run

```bash
git clone <your-fork-url>
cd skills-manage
pnpm install --frozen-lockfile
cargo build -p skillport-desktop --locked
```

Use [the isolated GPUI launch instructions](docs/agents/build-and-test.md#desktop-build) to run the app. Only the 1.x compatibility shell uses Vite on port `24200`.

After installing dependencies, run `just doctor` to inspect the local toolchain
and Windows 1.x prerequisites. The command is read-only: it does not install
packages, switch Rust, modify PATH, or print credentials.

## Validation before opening a pull request

Run the complete local gate before you submit a PR:

```bash
just doctor
just check
just ci
just audit
```

`just check` is the quick static/generated-artifact lane for development
feedback. It does not replace the complete `just ci` and `just audit` gates.
`just ci` runs the platform-independent common lane (read-only version and
generated-artifact checks, frontend validation/build, documentation, and Rust
entrypoint/format/IPC contracts) in parallel with the current platform's
all-target Clippy and locked Rust tests. Local recipes synchronize version metadata. `just audit` checks production pnpm
high/critical advisories and Cargo vulnerabilities against the exact,
time-bounded exceptions in `security/dependency-audit-exceptions.json`.

For pull requests targeting `dev` or `main`, GitHub runs common, Windows Rust,
Linux Rust, macOS Rust, and supply-chain lanes independently. The stable
`just-ci` required check is an aggregate only and fails unless every required
lane succeeds. These hosted lanes use the same command plan as local `just ci`;
routine pull requests do not build installers, and package smoke remains a
direct-manual or release-workflow concern. CI is triggered by pull requests to
`dev` or `main`, not ordinary pushes.

For `crates/skillport-core/src/db/schema/` changes run `pnpm docs:gen`.
For 1.x Tauri commands run `pnpm ipc:codegen` and `pnpm docs:ipc`.
Review and commit generated changes. `pnpm docs:build` runs both read-only checks
(`docs:gen:check` and `docs:ipc:check`) before building VitePress.

- Keep production source files under `src/`, `src-tauri/src/`, and `crates/*/src/` at or below 800 lines.
- `pnpm sizecheck` enforces the 800-line limit uniformly; no production file has a per-file allowlist bypass.
- GPUI views observe domain models and use `crate::ui` controls. See [desktop rules](.trellis/spec/desktop/index.md).
- In the 1.x shell, components must not call Tauri `invoke()` directly. Route IPC through stores or service-layer helpers so UI code stays testable and platform boundaries remain explicit.

If your change touches UI behavior, include screenshots or a short screen recording in the pull request.
If your change touches packaging or release automation, verify the [Windows GPUI artifacts](packaging/windows/README.md). Also verify the Windows `pnpm tauri build` bundle while maintaining the 1.x shell.
For Windows releases, updater `.sig` and Authenticode are separate checks. Rehearse an exact `origin/main` commit SHA before a tag-bound publish; do not treat an updater signature as evidence that the installer is Authenticode-signed.

## Branch and merge model

Keep `dev` as the long-lived day-to-day development branch. Short-lived task
branches target `dev`, use squash merge, and are deleted automatically after
merge. A `dev` -> `main` promotion pull request must use a merge commit so the
ancestry remains explicit. After each promotion, refresh and verify the exact
promotion merge SHA, then fast-forward `dev` to that SHA before writing Trellis
bookkeeping or starting another task. Do not delete or retire `dev`.

## Pull request guidelines

- Describe the user-facing problem and the approach you took to solve it.
- Mention any tradeoffs, follow-up work, or known limitations.
- Add or update tests when behavior changes.
- Do not mix unrelated refactors with feature work or bug fixes.
- Never include real credentials, tokens, or private keys in code, screenshots, issues, or pull requests.

## Reporting bugs

When filing a bug report, include:

- Your operating system and version
- The app version or commit you tested
- Clear reproduction steps
- Expected behavior and actual behavior
- Relevant logs or screenshots

For security vulnerabilities, do not open a public issue. Follow [SECURITY.md](SECURITY.md) instead.

## License

By contributing to this repository, you agree that your contributions will be licensed under the Apache License 2.0. See [LICENSE](LICENSE).
