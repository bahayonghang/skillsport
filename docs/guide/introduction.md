# Introduction

SkillPort 2.0 is a native GPUI desktop application for managing AI coding agent skills. This guide describes the development version. Check [Installation](./installation.md) for published builds.

## Overview

`SkillPort` follows the [Agent Skills](https://github.com/anthropics/agent-skills) open pattern, but keeps its private Central library in `~/.skillsmanage/skills/`. The shared Universal Agents target remains `~/.agents/skills/`, so only skills explicitly installed there are exposed to Antigravity (Desktop 2.36.0+ and CLI `agy`), Codex CLI, Cursor, OpenCode, Amp, Copilot, and other universal tools that read that location (with workspace/project installs continuing to share `.agents/skills/`). Gemini CLI remains available as a legacy/shared Google target at `~/.gemini/skills/`. Upgrading Antigravity users and Antigravity IDE users should also see [Platforms](./platforms) for `~/.gemini/config/skills/` shadowing precedence and Custom Platform notes.

The app combines four roles in a single window:

- **Manager** for the local Central library and per-platform installs.
- **Marketplace** for browsing publishers and importing GitHub repositories.
- **Discoverer** for project-level skill libraries on local disks.
- **Remote agent** for managing skills on a Linux or macOS host over SSH.

## Highlights

- Central skill library plus per-platform install and uninstall flows.
- Claude Code surfaces native skills and read-only marketplace plugin skills in one platform view.
- Full skill detail view with Markdown preview, raw source view, and AI explanation generation.
- Collections for organizing skills and batch-installing them to platforms.
- Discover scan for project-level skill libraries on local disks.
- Marketplace browsing and GitHub repository import with authenticated requests and retry fallback.
- Search from the title bar or browse virtual lists and grids.
- Switch between English and Chinese, follow the system theme or choose light or dark. Windows 11 supports Mica with an opaque fallback.

## Privacy

- **Local-first storage** — metadata, collections, scan results, settings, and cached AI explanations stay in `~/.skillsmanage/db.sqlite` or the local skill directories you manage.
- Usage statistics stay local to your target and cache. No usage telemetry is sent.
- Online features include marketplace sync, GitHub import, SSH and AI. When enabled, the app checks for updates at startup. Downloads require a user action.
- **SSH is target-scoped** — SSH connections are made only for the active remote target, and remote file changes stay under that remote user's configured skills directories.
- `SecretStore` protects credentials outside SQLite. Without protected storage the session retains them in memory only.

## Disclaimer

`SkillPort` is an independent, unofficial desktop application for managing local skill directories and importing public skill metadata. It is not affiliated with, endorsed by, or sponsored by Anthropic, OpenAI, GitHub, MiniMax, or any other supported platform, publisher, or trademark owner.

## Where to go next

- Set the app up: [Installation](./installation).
- Read the project README on [GitHub](https://github.com/bahayonghang/skillsport).

---

Last reviewed: 2026-11-27
