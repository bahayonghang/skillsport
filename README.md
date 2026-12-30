# SkillPort

SkillPort 2.1 is a native Rust and GPUI desktop app for managing AI coding agent skills across platforms.

**Development version.** 2.1.0 is in development on `dev`. See [Download](#download) for published builds and upgrade guidance.

[中文文档](README_CN.md)

> **Disclaimer**
>
> `SkillPort` is an independent, unofficial desktop application for managing local skill directories and importing public skill metadata. It is not affiliated with, endorsed by, or sponsored by Anthropic, OpenAI, GitHub, MiniMax, or any other supported platform, publisher, or trademark owner.

## Overview

`SkillPort` follows the [Agent Skills](https://github.com/anthropics/agent-skills) open pattern, but keeps its private Central library in `~/.skillsmanage/skills/` by default. On the Local target, the Central page can change this location with a previewed migrate-and-switch flow: current Central skills overwrite same-name target skills, target-only skills are kept and scanned in, and the old directory is not deleted. The shared Universal Agents target remains `~/.agents/skills/`, so only skills explicitly installed there are exposed to Antigravity (Desktop 2.36.0+ and CLI `agy`), Codex CLI, Cursor, OpenCode, Amp, Copilot, and other universal tools that read that location (with workspace/project installs continuing to share `.agents/skills/`). Grok is managed as its own upstream-compatible target at `~/.grok/skills/`, with project installs under `.grok/skills/`. Gemini CLI remains available as a legacy/shared Google target at `~/.gemini/skills/`.

## Relationship to upstream

`SkillPort` is derived from [`iamzhihuix/skills-manage`](https://github.com/iamzhihuix/skills-manage). This fork is independently maintained and distributed. The upstream project remains credited as the original base, while this fork keeps a Windows-first build and release contract for installer packaging and release workflows.

## Highlights

- Central skill library plus per-platform install and uninstall flows.
- Skills CLI global (`npx skills -g`) install and uninstall on the Local target. SkillPort does not treat `~/.agents/skills/` as wholly owned by Skills CLI; ownership comes from the Skills CLI lock file.
- Claude Code can surface native skills and read-only marketplace plugin skills in one platform view.
- Full skill detail view with Markdown preview, raw source view, and AI explanation generation.
- Collections for organizing skills and batch-installing them to platforms.
- Discover scan for project-level skill libraries on local disks.
- Browse Marketplace or choose **Add → GitHub Repository** in Central Skills. Preview and confirm imports in a centered dialog, with authenticated requests and retry fallback.
- Dashboard with work queues, activity, smooth scrolling, and platform status with native brand icons. Queue names wrap; hover for details. Search with `Ctrl+K` or browse virtual lists and 4-band skill cards with inline platform toggles and quick tagging. In Central Skills, clearing filters returns focus to search.
- System, light and dark themes, adaptive wide-screen Settings, and a searchable system font picker (with bilingual Windows DirectWrite name lookup and live specimen preview). Windows 11 build 22621 or newer supports Mica and Mica Alt. A solid background is available everywhere and used when transparency is unavailable.
- Advanced filters, details, and confirmations open in centered dialogs. With Mica or Mica Alt, the page stays visible in soft focus behind the dialog. Close it to return to your place.
- Portable `.skillport` bundles: export the full Central library (skill files, tags, tag groups, saved views, and source registries) to one file and import it on another installation or target. Import previews every skill first, skips identical content automatically, and asks before overwriting changed skills (with a backup). Credentials are never included. Legacy JSON state exports are no longer accepted.
- Bilingual UI, onboarding, and responsive navigation.
- **Central Library**: structured query syntax (`tag:`, `repo:`, `owner:`, `has:source`, etc.), saved views, command palette (`Ctrl+K`), tag groups, and group-by views (none / repository / owner / tag / status).
- **[Update Center](docs/guide/update-center.md)**: see which step failed and whether Central was updated. Short lists open in a compact dialog. Longer lists and running tasks get more space. Switching tabs keeps the dialog at the same height. Write failures appear on the affected rows, separately from repository check failures. **Read again** refreshes the list without repeating writes. On Windows, **Check file use** shows which programs currently have a skill’s files or folders open on the Local target. Retry one failure or select ordinary failures in the results. Force updates require fresh confirmation; mirrors require a new preview. Rescanning skips recovery folders and leaves their files in place.

## Rules

The Rules page manages flat, unconditional Markdown rules on the Local target. Preview and import existing rules from `~/.claude/rules/` and `~/.omp/agent/rules/` into `~/.skillport/rules/`, then edit and preview their shared body. Each shared file includes `alwaysApply: true` and a description for OMP.

Import preserves source files. Enable Claude Code or OMP separately to create a file symlink to the shared rule. Replacing an equivalent ordinary file requires confirmation and creates a byte backup. Conflicting content and external links remain intact. Windows must permit file symlinks; SkillPort reports permission failures.

Backups and recovery receipts stay under `~/.skillport/rules/.backups/` and `~/.skillport/rules/.state/`. Recovery stops when a destination has changed externally. Session drafts survive page and target changes until the application closes. Rules management currently excludes SSH, WSL, project rules, conditional rules, custom configuration roots, and OMP profiles.

## SSH Remote Mode

SkillPort can manage a remote Linux or macOS user's global skills through SSH. The desktop UI still runs locally, while the backend connects to the selected target and scans the remote user's Central and platform skill directories.

- Add, test, delete, and switch SSH targets from Settings.
- SSH targets support key-based and password-based OpenSSH login. Private key contents are never stored; password login stores the password in the system credential store instead of SQLite.
- Remote HOME is detected after connection, then remote Central Skills use `~/.skillsmanage/skills/`, Universal Agents use `~/.agents/skills/`, and Grok uses `~/.grok/skills/` on that host.
- Each SSH target has its own local cache database under `~/.skillsmanage/targets/<target_id>/db.sqlite`.
- Remote installs use copy mode by default. Symlink install and remote Discover project scanning are not enabled in this version.
- File-manager actions are replaced by copying the remote path, because the path exists on the remote host, not on the local machine.

Remote mode manages the selected remote user's directories only. It does not modify local skills unless the active target is switched back to Local.

## Desktop preview

Windows 11 screenshots from a development build with a sample library. The sidebar groups the library, sources, insights, platforms and projects. Use **Browse Central Skills** to open the library.

![Light Dashboard with Mica, queues and enabled platforms](images/gpui-dashboard-light-mica.png)

<details>
<summary>Dark theme</summary>

![Dark Dashboard with a solid background](images/gpui-dashboard-dark-solid.png)

</details>

## Local CLI

The `skillport-cli` binary uses the same Local SQLite database, stable skill `uid`, GitHub/skills.sh import services, installation service, and cross-process Central mutation lock as the desktop app.

```powershell
npm run cli -- skills list
npm run cli -- skills show <uid-or-slug-or-unique-name>
npm run cli -- skills search "react" --limit 10
npm run cli -- skills install vercel-labs/agent-skills@react-best-practices --sync
npm run cli -- skills import --from-dir ./my-skill --dry-run
npm run cli -- skills sync <uid-or-slug> --agent codex --method copy --dry-run
npm run cli -- projects install . <uid> --agent claude-code --dry-run
npm run cli -- tags add <uid> --tag docs --dry-run
```

Beyond `skills`, the CLI has `agents`, `projects`, `tags`, and `notes` command groups. Write commands support `--dry-run`, and riskier writes require `--yes`. Duplicate installs stop by default; use `--replace` explicitly. The CLI manages only the Local target. A running desktop window reloads changed data when it regains focus. GitHub credentials continue to come from SkillPort's existing protected secret store.

For coding agents, the repository ships a guide skill in [`skills/skillport/`](skills/skillport/SKILL.md). Import it with `skillport-cli skills import --from-dir skills/skillport`, then sync it to your agents so they can manage SkillPort from any project.

Install the binary on `PATH` with:

```powershell
cargo install --path crates/skillport-cli --bin skillport-cli --locked --force
```

See the [full SkillPort CLI reference](docs/reference/skillport-cli.md) for command
options, JSON output, exit codes, write confirmation, and agent usage.

## Download

Choose a published version on [GitHub Releases](https://github.com/bahayonghang/skillsport/releases/latest). The 2.0 packages below describe the release plan. Check the version and assets on the release page before installing.

- **Windows x64** — run the NSIS `.exe` for a standard installation or choose the MSI `.msi` for managed deployment. Both install the companion CLI. The portable ZIP contains only `skillport.exe`. Extract it before launching. The GPUI app does not require WebView2.
- **macOS Universal** — open the `.dmg` and drag SkillPort to Applications, or use the `.zip` or `.tar.gz` archive. The macOS build is unsigned and not notarized.
- **Linux x86_64** — install a `.deb` or `.rpm` with your package manager, or make the `.AppImage` executable and launch it. Check for arm64 assets on the release page.
- **Moving from 1.x** — back up `~/.skillsmanage/` and any external Central directory first. The 1.1.4 bridge is designed to carry preferences across versions. Earlier builds may leave some interface settings at their defaults. In-place upgrade testing is still pending.
- **Updates** — Windows verifies the updater `.sig` over the final NSIS installer referenced by `latest.json`. Windows Authenticode is checked separately during release. macOS and Linux users download updates from Releases. See the [release process](docs/reference/release-process.md).

### macOS Unsigned Build

The current public macOS build is not notarized. If macOS shows a warning such as:

![macOS damaged app warning](images/app-damaged.png)

- `"SkillPort" is damaged and can't be opened`
- `"SkillPort" cannot be opened because Apple could not verify it`

the app is usually not actually corrupted; it is being blocked by Gatekeeper quarantine on an unsigned build.

After moving the app to `/Applications`, run:

```bash
xattr -dr com.apple.quarantine "/Applications/SkillPort.app"
```

Then launch the app again from Finder. If your app is stored somewhere else, replace the path with the actual `.app` path.

## Supported Platforms

| Category | Platform | Skills Directory |
|----------|----------|-----------------|
| Coding | Claude Code | `~/.claude/skills/` |
| Coding | Codex CLI | `~/.agents/skills/` |
| Coding | Grok | `~/.grok/skills/` |
| Coding | Cursor | `~/.agents/skills/` |
| Coding | Antigravity | `~/.agents/skills/` |
| Coding | Zed (community-compatible) | `~/.config/zed/skills/` |
| Coding | Gemini CLI (legacy) | `~/.gemini/skills/` |
| Coding | Trae | `~/.trae/skills/` |
| Coding | Factory Droid | `~/.factory/skills/` |
| Coding | Junie | `~/.junie/skills/` |
| Coding | Qwen | `~/.qwen/skills/` |
| Coding | Trae CN | `~/.trae-cn/skills/` |
| Coding | Windsurf | `~/.windsurf/skills/` |
| Coding | Qoder | `~/.qoder/skills/` |
| Coding | Augment | `~/.augment/skills/` |
| Coding | OpenCode | `~/.agents/skills/` |
| Coding | KiloCode | `~/.kilocode/skills/` |
| Coding | OB1 | `~/.ob1/skills/` |
| Coding | Amp | `~/.agents/skills/` |
| Coding | Kiro | `~/.kiro/skills/` |
| Coding | CodeBuddy | `~/.codebuddy/skills/` |
| Coding | Hermes | `~/.hermes/skills/` |
| Coding | Copilot | `~/.agents/skills/` |
| Coding | Aider | `~/.aider/skills/` |
| Lobster | OpenClaw (开爪) | `~/.openclaw/skills/` |
| Lobster | QClaw (千爪) | `~/.qclaw/skills/` |
| Lobster | EasyClaw (简爪) | `~/.easyclaw/skills/` |
| Lobster | EasyClaw V2 | `~/.easyclaw-20260322-01/skills/` |
| Lobster | AutoClaw | `~/.openclaw-autoclaw/skills/` |
| Lobster | WorkBuddy (打工搭子) | `~/.workbuddy/skills-marketplace/skills/` |
| Central | Central Skills | `~/.skillsmanage/skills/` |

> Note: Claude Code also surfaces marketplace plugin directories under `~/.claude/plugins/marketplaces/*` as read-only rows in the Claude view. Those entries are display-only and are not managed like native skills in `~/.claude/skills/`. Antigravity plugin bundles are a separate CLI plugin mechanism; SkillPort currently manages Google `SKILL.md` skill folders only, not plugin bundle import/export. Zed is listed with a community-compatible skills path; SkillPort does not claim this is an official Zed-native skills specification.

> **Antigravity upgrade & `~/.gemini/config/skills/` warning**
>
> - **Same-name shadowing precedence**: Antigravity Desktop (2.36.0+) and CLI (`agy`) read global skills from `~/.agents/skills/`, but any same-named skill left in `~/.gemini/config/skills/` still takes precedence over `~/.agents/skills/`.
> - **No automatic disk deletion & manual cleanup**: Upgrading SkillPort cleans stale database metadata only and intentionally does **not** delete, move, or modify files in `~/.gemini/config/skills/` on disk. To avoid shadowing after upgrading: (1) inspect `~/.gemini/config/skills/` for skills sharing names with `~/.agents/skills/`, (2) confirm those skills are already backed up in Central (`~/.skillsmanage/skills/`) or installed in `~/.agents/skills/`, and (3) manually remove the redundant copies from `~/.gemini/config/skills/`.
> - **Antigravity IDE fallback**: Official Antigravity IDE documentation has not yet announced `~/.agents/skills/` support. If you use Antigravity IDE and still want SkillPort to manage `~/.gemini/config/skills/`, add `~/.gemini/config/skills/` via **Settings → Custom Platforms**.

Custom platforms can be added through Settings.

## Privacy & Security

- **Local-first storage** — metadata, collections, scan results, settings, and cached AI explanations stay in `~/.skillsmanage/db.sqlite` or the local skill directories you manage. The `.skillsmanage` path is kept for compatibility with existing installations.
- **Local usage statistics** stay on the selected target or in its cache. The app does not send usage telemetry.
- **Network access** includes checking for updates on startup when enabled, marketplace sync, GitHub imports, remote connections and AI features. Downloading an app update requires a user action.
- **SSH is target-scoped** - SSH connections are made only for the active remote target, and remote file changes stay under that remote user's configured skills directories.
- **Credentials stay on this device** — GitHub PATs, AI API keys, and SSH passwords are saved through the OS credential store when available. On Windows, if the credential store is unavailable, SkillPort falls back to an app-local DPAPI-protected secret file under `~/.skillsmanage/protected-secrets/`.
- **Legacy secret migration** — older GitHub PAT and AI API key values found in SQLite settings are migrated to the secret store and then removed from settings. If no persistent protected store is available, the value is kept only for the current app session.
- Never post real secrets in issues, pull requests, screenshots, or logs.

## Development

The native desktop uses GPUI, gpui-kit, domain models and typed English and Chinese locale keys. The shared Rust core stores metadata in SQLite via SQLx. The 1.x React and Tauri shell remains for compatibility until cutover.

Use Node 26, the latest stable pnpm, Rust 1.100.0 and just. On Windows install MSVC, the Windows SDK and CMake. Full CI also requires the [1.x Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
pnpm install --frozen-lockfile
just doctor
cargo build -p skillport-desktop --locked
cargo test -p skillport-desktop --locked
just check
just ci
just audit
```

To try a development build, use the [isolated launch instructions](docs/agents/build-and-test.md#desktop-build). Use a disposable home and sample data. See [Windows packaging](packaging/windows/README.md) to build the 2.0 installers.

- `just doctor` diagnoses tools without installing anything. `just version-check` checks version metadata without writing.
- `just check` runs quick checks. `just ci` runs common checks, the 1.x build, documentation, Clippy and locked Rust tests. Both recipes synchronize version metadata locally. `just audit` checks dependencies.
- `just gpui-dev`, `just gpui-build` and `just gpui-install` target the **2.0 native GPUI desktop** (building desktop and CLI separately to avoid Cargo feature unification, copying platform packages to `outputs/`, and running the Windows NSIS installer passively; pass `-- --smoke` or `-- --only nsis,msi,zip` as needed).
- `just dev`, `just build` and `just install` still target the **1.x compatibility shell**. The last command runs an installer on Windows.

GitHub runs independent `common`, Windows Rust, Linux Rust, macOS Rust, and supply-chain lanes for pull requests targeting `dev` or `main`. The stable `just-ci` check reports success only when every required lane succeeds. Direct manual dispatches also run cross-platform smoke packages; the desktop release workflow calls the same frozen-SHA quality gate and owns formal release packaging.

### Branch and pull request flow

`dev` is the long-lived day-to-day development branch and is never retired. Short-lived task branches target `dev` and are squash-merged, then deleted automatically after merge. A `dev` -> `main` promotion pull request uses a merge commit to preserve ancestry. Immediately after a promotion, refresh the exact promotion merge SHA and fast-forward `dev` to it before adding Trellis evidence or starting another task. CI runs for pull requests to `dev` or `main`; it does not run from ordinary pushes.

## Project Structure

- `crates/skillport-desktop/` — GPUI shell, domain models, controls, themes, updater, and bundled locales/catalog assets.
- `crates/skillport-core/` — operations, services, database and target handling.
- `crates/skillport-cli/` — companion CLI.
- `packaging/` and `scripts/release/` — shared icons, platform packages and release verification. See [the code map](code_map.md).

## Database

The SQLite database lives at `~/.skillsmanage/db.sqlite` and is initialized automatically on first launch. This legacy directory name is retained so existing installations keep using their current data.

## Changelog

- English: [CHANGELOG.md](CHANGELOG.md)
- Chinese: [CHANGELOG.zh.md](CHANGELOG.zh.md)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for development setup, validation commands, and pull request expectations.

## Security

See [SECURITY.md](SECURITY.md) for vulnerability reporting and data-handling notes.

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=bahayonghang/skillsport&type=Date)](https://www.star-history.com/#bahayonghang/skillsport&Date)

## Documentation

A bilingual VitePress documentation site lives under `docs/`. To preview locally:

```bash
pnpm docs:dev
pnpm docs:build
pnpm docs:preview
```

Run `pnpm docs:gen` for database schema changes. Commit generated changes in `docs/architecture/_generated/`. `pnpm docs:dev` regenerates the schema table before serving. `pnpm docs:build` runs `pnpm docs:gen:check` without rewriting tracked files.

The English entry point is `/`, and the Chinese mirror is `/zh/`. Build output is written to `dist-docs/` at the repository root. Published releases deploy that artifact to GitHub Pages; maintainers can also dispatch the Docs workflow from canonical `main` for migration or recovery. The workflow deploys the single build artifact and then verifies the public SkillPort page.

## License

This project is licensed under the Apache License 2.0. See [LICENSE](LICENSE).
