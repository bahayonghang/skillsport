# Build and test commands

Run from the repository root after `pnpm install --frozen-lockfile`.

| Command | Purpose |
| --- | --- |
| `cargo build -p skillport-desktop --locked` | Build the native GPUI desktop |
| `cargo test -p skillport-desktop --locked` | Check desktop state, interactions, design and localization |
| `cargo build -p skillport-cli --locked` | Build the companion CLI separately |
| `just doctor` | Read-only tool diagnostics |
| `just version-check` / `just sync-version` | Check or write version metadata |
| `just check` | Sync versions and run quick checks |
| `just ci` | Sync versions and run common and platform checks |
| `just audit` | Check dependencies |
| `just docs` | Regenerate docs and start VitePress |
| `pnpm docs:gen` | Refresh only the schema table |
| `pnpm docs:ipc` | Refresh only the 1.x command dictionary |
| `pnpm docs:build` | Check generated files read-only and build `dist-docs/` |
| `just help` | List recipes |

## Compatibility commands

`just dev`, `just build` and `just install` still drive the 1.x Tauri shell. The Windows install recipe runs an installer. For GPUI use the [isolated run instructions](../agents/build-and-test.md) and the [release guide](./release-process.md).

## CI

PRs targeting `dev` or `main` run hosted checks. Ordinary pushes rely on local CI. The common lane covers documentation and the compatibility renderer. The platform lane runs Clippy and locked tests for core, CLI and the 1.x shell separately from desktop to avoid Cargo feature unification.
