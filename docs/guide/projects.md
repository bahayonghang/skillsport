# Projects

Projects gives you a manual, per-project view over project-level skill libraries — the SKILL.md folders that live inside a code repo at `.claude/skills/`, `.kiro/skills/`, `.agents/skills/`, and friends.

Unlike the old "Discover" workflow that scanned every disk on launch, Projects is **opt-in**: you add the roots you care about, then SkillPort scans just those roots whenever you ask.

## Adding a project

1. Open **Projects** in the sidebar.
2. Click **Add project**, pick the folder, confirm.
3. SkillPort persists the project, returns immediately, and runs a background scan that fills in the skill count.

The same path is idempotent — clicking **Add project** on a folder you already tracked simply re-selects it.

## What gets scanned

For each project root, SkillPort walks the per-platform skill directories of **enabled agents only**:

- `.claude/skills/` for Claude Code
- `.kiro/skills/`, `.codex/skills/`, `.opencode/skills/`, and the shared `.agents/skills/` workspace path used by Universal Agents (including Antigravity, which also shares `~/.agents/skills/` globally) and other Universal-compatible agents. Legacy Gemini CLI rows remain compatible, and Google project/workspace skills are represented through `.agents/skills/`.

Disabled agents are skipped, except that skills already recorded for an agent stay listed until their directory is gone. The `central` agent is always skipped (a project is never a global library by itself).

Each discovered SKILL.md becomes a `project_skill_installations` row keyed by `(project, skill_id, agent)`. Symlinks are tagged as `symlink`, real directories as `copy`.

The skill count next to a project counts skills, not platforms. A Central skill counts once however many platforms or directories have it; a skill that belongs to the project counts once per directory.

`.codex/skills/` and `.opencode/skills/` are older locations. When a skill of the same name is also in `.agents/skills/`, only that one is listed. Remove it, and the older copy appears.

## Layout

**Projects** in the sidebar lists the projects you track, with search and a pin button on each row. Open one to see its skills. The header shows how many skills it has and in how many install locations, and holds the list/grid switch, **Re-scan**, **Install from Central** and a **More** menu for renaming or removing the project. In a narrow window the other commands move into **More**.

The panel on the left filters by platform. A visible platform keeps its row even when nothing is installed there; hidden platforms are gathered under **Other platforms**. SkillPort remembers the filter of each project.

The skills come in two groups:

- **Installed** — what the project has. A Central skill is one card, however many platforms have it. A skill that belongs to the project itself has one card per directory.
- **In Central, not installed here** — every Central skill the project does not have. The platform filter does not apply to this group; the search covers both.

Both groups can be folded until you close SkillPort.

Clicking a card opens its detail. A Central skill opens the full detail, installed or not. A skill of the project itself opens a read-only preview with its document, its files, and the platforms that can use it.

## Installing and removing with the platform switches

In grid view a card from Central has one switch per install location. Platforms that share a directory, such as the Universal ones, share a switch. When there are more than fit, **+N** opens a dialog with all of them; in list view the first action of a row opens the same dialog.

- Click a platform that does not have the skill to link it there. In the second group, the card then moves up to **Installed**.
- Click a linked platform to remove the link. The skill in Central is not touched.
- SkillPort asks first when more than a link is at stake: an independent copy, a skill of the project itself, or a platform that is hidden or disabled. It lists the paths and what is lost.
- A switch with a dashed outline is unavailable because something else with that name is already there. Nothing is replaced; the tooltip says what is in the way.

**Remove from project** on a card always asks, and removes the skill from every location whatever the filter shows. If a directory cannot be deleted, its records stay and the error is shown. If a link was replaced by a real folder since the last scan, SkillPort leaves the folder alone and asks you to scan again.

A skill of the project itself has no switches. It can only be removed.

## Installing one skill from Central

**Install from Central** opens a dialog in which you:

1. Pick a Central skill; there is a search.
2. Check the target platforms. Universal targets are one row and go to `.agents/skills/`.
3. Choose symlink (default) or copy.

A platform switch always links; use this dialog when you want a copy. It is also the only one that replaces an installation that is already there, and it marks the targets where that would happen.

## Working on several skills

Select cards with their checkbox, `Shift`-click for a range, or `Ctrl`+`A`. The bar at the bottom offers:

- **Install to platforms** — takes the selected skills that are in Central, installed or not. You choose the platforms and the method. A location that already has the skill, or something else with its name, is skipped.
- **Remove from project** — takes the selected skills that are installed, from every location. One question shows how many locations are affected and how many hold real files.

If some of it fails, the dialog lists every failure with its reason. **Retry failed** repeats only those, and after you close it only the failed skills stay selected.

## Managing projects

- **Pin** — keeps a project at the top of the list, regardless of last-scanned order.
- **Rename** — display-only override; the underlying path is never changed.
- **Remove** — opens a dialog with a checkbox for **Uninstall all skills first**. Unchecked (default) leaves disk untouched; checked walks every psi row and clears the on-disk install before deleting the project.

## When to use Projects vs Marketplace

| Use case | Preferred entry point |
|----------|----------------------|
| Skills shipped with a local repo | Projects |
| Skills published by a vendor or community | [Marketplace](./marketplace) |
| Specific GitHub repo you want to mirror | [GitHub Import](./github-import) |

## Migration from Discover

The legacy Discover page was a full-disk crawl that depended on hard-coded scan roots; arbitrary user paths could not be added and the depth limit hid deeply nested projects. It was replaced by Projects in 0.10.x.

Visiting `/discover` now redirects to `/projects` and shows a one-time banner. Old discovered records are dropped on first migration; re-add the projects you care about.

## Where to go next

- Promote project skills to the central library: [Central Skills](./central-skills).
- Configure which agents are enabled: [Platforms](./platforms).

---

Last reviewed: 2026-12-24
