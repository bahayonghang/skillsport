# Build and test commands

Run from the repository root after `pnpm install --frozen-lockfile`.

| Command | Purpose |
| --- | --- |
| `cargo build -p skillport-desktop --locked` | Build the native GPUI desktop |
| `cargo test -p skillport-desktop --locked` | Check desktop state, interactions, design and localization |
| `cargo build -p skillport-cli --locked` | Build the companion CLI separately |
| `just doctor` | Read-only tool diagnostics |
| `just gpui-dev` | Launch the native GPUI desktop in debug mode (pass app flags after `--`, e.g. `-- --gallery`) |
| `just gpui-build` | Sync versions, build the native GPUI package (Windows NSIS by default; supports `-- --smoke`, `-- --only nsis,msi,zip`), and copy it to `outputs/` |
| `just gpui-install` | Sync versions, build and passively install the GPUI NSIS package on Windows (supports `-- --smoke`, `-- --skip-build`; falls back to `just gpui-build` on macOS) |
| `just version-check` / `just sync-version` | Check or write version metadata |
| `just check` | Sync versions and run quick checks |
| `just ci` | Sync versions and run common and platform checks |
| `just audit` | Check dependencies |
| `just docs` | Regenerate docs and start VitePress |
| `pnpm docs:gen` | Refresh only the schema table |
| `pnpm docs:gen` | Refresh the generated SQLite schema table |
| `pnpm docs:build` | Check generated files read-only and build `dist-docs/` |
| `just help` | List recipes |

## Compatibility commands

`just gpui-dev`, `just gpui-build` and `just gpui-install` target the **2.0 native GPUI desktop**, while `just dev`, `just build` and `just install` still drive the **1.x Tauri shell**. On Windows both install recipes run an NSIS installer passively. For isolated data/credential runs and full release workflows see the [isolated run instructions](../agents/build-and-test.md) and the [release guide](./release-process.md).

## CI

PRs targeting `dev` or `main` run hosted checks. Ordinary pushes rely on local CI. The common lane covers documentation and the compatibility renderer. The platform lane runs Clippy and locked tests for core, CLI and the 1.x shell separately from desktop to avoid Cargo feature unification.
