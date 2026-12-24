# Platforms

A platform is any AI coding agent or runtime that reads a `skills/` directory. SkillPort ships with 34 built-in platform definitions and lets you add custom ones from Settings.

## Categories

| Category | Meaning |
|----------|---------|
| Coding | AI coding agents and CLIs (Claude Code, Cursor, Codex, ...). |
| Lobster | OpenClaw-derived ecosystem (QClaw, EasyClaw, AutoClaw, WorkBuddy). |
| Central | The canonical Central Skills library; treated as a virtual platform. |

## Built-in platforms

| Category | Platform | Skills directory |
|----------|----------|-----------------|
| Coding | Claude Code | `~/.claude/skills/` |
| Coding | Codex CLI | `~/.agents/skills/` |
| Coding | Cursor | `~/.agents/skills/` |
| Coding | Antigravity | `~/.agents/skills/` |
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
| Lobster | OpenClaw | `~/.openclaw/skills/` |
| Lobster | QClaw | `~/.qclaw/skills/` |
| Lobster | EasyClaw | `~/.easyclaw/skills/` |
| Lobster | EasyClaw V2 | `~/.easyclaw-20260322-01/skills/` |
| Lobster | AutoClaw | `~/.openclaw-autoclaw/skills/` |
| Lobster | WorkBuddy | `~/.workbuddy/skills-marketplace/skills/` |
| Central | Central Skills | `~/.skillsmanage/skills/` |

Several coding platforms—including Antigravity (Desktop 2.36.0+ and CLI `agy`), Codex CLI, Cursor, OpenCode, Amp, Copilot, and other universal agents—read from the shared global Universal Agents path (`~/.agents/skills/`) and share `.agents/skills/` for project/workspace installs. Gemini CLI remains a standalone legacy/shared Google target at `~/.gemini/skills/`. SkillPort does not manage Antigravity plugin bundles in this workflow.

### Antigravity upgrade & `~/.gemini/config/skills/` warning

> **Warning — `~/.gemini/config/skills/` same-name shadowing**: Even though Antigravity Desktop (2.36.0+) and CLI (`agy`) now read global skills from `~/.agents/skills/`, any skill with the same name remaining in `~/.gemini/config/skills/` still takes precedence over `~/.agents/skills/` and will shadow the Universal copy.

- **No automatic disk deletion**: Upgrading SkillPort cleans stale `~/.gemini/config/skills/` rows from SkillPort's database metadata only. SkillPort intentionally never deletes, moves, or modifies files in `~/.gemini/config/skills/` on disk.
- **Manual inspection and cleanup steps**:
  1. Check `~/.gemini/config/skills/` for leftover skill directories whose names match skills managed under `~/.agents/skills/`.
  2. Verify each skill you want to keep is already backed up in Central (`~/.skillsmanage/skills/`) or installed in `~/.agents/skills/`.
  3. Manually remove (or archive elsewhere) the duplicate folders from `~/.gemini/config/skills/` so Antigravity loads the `~/.agents/skills/` copy cleanly.
- **Antigravity IDE fallback**: Official Antigravity IDE documentation has not yet announced `~/.agents/skills/` support. If you use Antigravity IDE and still need SkillPort to manage `~/.gemini/config/skills/`, add `~/.gemini/config/skills/` under **Settings → Custom Platforms** (for example, display name `Antigravity IDE`, directory `~/.gemini/config/skills/`, category `Coding`).

## Platform view

A platform page lists the skills SkillPort finds in that platform's directories. When some of them are read-only, the page has two tabs:

- **Manageable** opens first. It holds the skills you can install elsewhere or uninstall; its number matches the sidebar.
- **Read-only plugins** holds skills that come from plugins, such as the Claude Code marketplaces under `~/.claude/plugins/marketplaces/*`. They are shown for reference and cannot be selected or changed. The tab is called **Read-only** when it also holds other read-only skills.

The panel on the left filters the open tab. **Manageable** is filtered by source (Central Skills, Standalone, Skills CLI) and by the repository of Central installs, **Read-only plugins** by plugin package. The search looks at the open tab and tells you when the other one has matches.

Cards show where a skill comes from, its calls in the last 30 days, and its rank and total over all recorded history. The default order follows that rank. They have no platform switches: to change where a skill is installed, use the install action on the card or open its detail.

Two menus and a bar work on several skills:

- **Clean up** scans for writable copies that duplicate a plugin skill, and for skills whose upstream source is gone. Results open in the Update Center for review; nothing is deleted by the scan.
- **Select** selects the current results. On coding platforms it can also select the **Most universal** ones, which are installed on the most platforms.
- The bar at the bottom appears with a selection. It uninstalls the selected skills and, on coding platforms, installs them to other platforms.

## Custom platforms

Add your own platform from Settings → Custom Platforms with:

- A unique id and display name.
- The skills directory path (absolute or `~/`-relative).
- A category (Coding, Lobster, or Other).

Custom platforms participate in install, uninstall, and Discover scanning the same way as built-in ones.

## Platform visibility

You can hide platforms you do not use from Settings → Platform Visibility. Hidden platforms still scan in the background but are not rendered in the navigation.

## Where to go next

- Build a reusable bundle: [Collections](./collections).
- Connect to a remote machine: [SSH Remote](./ssh-remote).
- Adjust scan paths and visibility: [Settings](./settings).

---

Last reviewed: 2026-12-24
