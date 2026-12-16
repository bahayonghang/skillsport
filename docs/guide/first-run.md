# First Run

SkillPort prepares its data store before showing the native workspace.

## What gets created

| Path | Purpose |
|------|---------|
| `~/.skillsmanage/` | Application data root |
| `~/.skillsmanage/db.sqlite` | SQLite database (WAL mode) |
| `~/.skillsmanage/skills/` | Central skill library — the single source of truth |
| `~/.skillsmanage/targets/<id>/db.sqlite` | Per-SSH-target cache (created on demand) |

The database is initialized automatically; existing installations keep their data because the directory name is preserved.

## Startup

The ordinary start page is **Dashboard**. A migration notice, onboarding or a pending import can appear at startup. If storage cannot open, follow the recovery screen before using the library. Back up your data before making changes.

## What to check

Open **Central Skills** to browse your library, or select a platform in the sidebar. Use the title bar to check the active target. If a list is empty, verify the selected target, enabled platforms and source directories before rescanning. Project discovery uses the local Projects page.

## Where to go next

- Browse and install skills: [Central Skills](./central-skills).
- Manage per-platform installs: [Platforms](./platforms).
- Pull skills from the network: [Marketplace](./marketplace) or [GitHub Import](./github-import).

---

Last reviewed: 2026-05-04
