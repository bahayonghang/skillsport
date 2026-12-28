# Update Center

Update Center is the single entry for refreshing remote state, applying upgrades, removing platform duplicates, and cleaning up stale local copies. It replaces three older dialogs — *Check for updates*, *Remote missing skills*, and *Repository sync* — with one screen that aggregates every pending change into one set of tabs.

## When to use it

- After importing a GitHub repository, to discover newly added or removed skills upstream.
- When you suspect a skill has changed upstream but the local card has no update badge yet.
- When the platform copy and central copy fall out of sync after manual edits.
- When you want a single review pass before pushing many decisions at once.

## Open the dialog

Open **Update Center** in the Central Skills toolbar.

The first tab you see sets the dialog height. Up to three items fit the compact layout. Four or more items, running checks and writes use the taller layout when space allows. Switching tabs keeps the height fixed. Scroll the list to reach more items; the action bar stays in view.

PlatformView's **Scan duplicates** button now also routes here, opening directly on the *Duplicates* tab. You no longer need to keep a separate dialog for that case.

## Refresh and apply are separate steps

Refresh is read-only. A manual refresh bypasses the in-memory GitHub snapshot cache, fetches the latest remote tree for each repository in scope, compares content hashes against your local central library and platform installs, and writes the diff into inventory tables. Nothing on disk changes during a refresh. You can refresh as often as you want without side effects.

Apply runs the actual mutations against the central library and platform symlinks or copies. Selections from all tabs are aggregated into one submit, then executed in a stable order so add / remove / update / duplicate cleanup never collide on the same skill id. Afterwards, items that are still listed keep your choices: one you left out is not selected again, even when the update failed. Items that were not listed before start with their defaults.

While a check runs, the dialog shows how many repositories are done and the status of each one: checking, failed, or checked. You can close the dialog and the check keeps running. A notification tells you when it ends, and the next time you open Update Center it shows that result, once.

This split is intentional. Browsing the inventory should never trigger a write, and a write should never be hidden behind what looks like a "refresh" button. `skill_update_states` is treated as the installed baseline after successful apply/update; refresh results live in the separate update inventory.

Update detection is content-hash based. A `version` field in `SKILL.md` is displayed only as diagnostic metadata when available; it is not required and does not override equal content hashes.

## Scope

The dropdown next to the refresh button decides what gets scanned.

| Scope | What it does |
|-------|--------------|
| All | Every central skill plus every registered GitHub repository. |
| Current repository | Only the repositories backing the currently filtered Central view. |
| Current results | Only the skills currently visible after search and facet filters. |

Scope is sticky per session. The current selection is shown next to the refresh button so a narrow refresh cannot be mistaken for an empty inventory.

## The tabs

Each tab is a bucket of pending changes. A regular check shows eight: *Updates*, *Added*, *Removed*, *Check failures*, *Duplicates*, *Leftovers*, *Orphans*, and *Unsupported*. A repository sync shows four: *Added*, *Skipped*, *Removed*, and *Check failures*. Counts on the tab headers reflect inventory length, not the current selection. The note next to the apply button lists what is selected, for example "4 updates, 5 additions". Only repository checks count toward *Check failures*.

### Updates

Skills whose remote content has changed since the last successful sync. Each row shows the source repository, the path in it, and the short content hash before and after the update. Hover a value to read it in full. Check the rows you want to update; the apply step pulls the new SKILL.md tree and refreshes any linked platform copies that follow the central library.

### Added

Skills the remote repository now contains but the central library does not. Each row offers three per-item decisions:

- **Overwrite** — only available when a central skill already uses the same id; replaces the existing tree.
- **Rename** — store the new tree under a different id.
- **Skip** — leave the central library unchanged for this row.

When a row's id already collides with a central skill, the default decision is *Skip* so an accidental apply cannot blow away local edits.

### Removed

Skills the remote repository deleted while a local central copy remains. Each row offers two per-item decisions:

- **Keep** — detach the remote source link but retain the local files. Use this when you want to preserve work even if upstream gave up on the skill.
- **Delete** — remove the skill from the central library and from any linked platforms.

### Duplicates

The same skill id exists as both a plugin read-only copy (for example, `~/.claude/plugins/marketplaces/...`) and a manually installed writable copy on the same agent. Pick which writable paths to remove. Read-only plugin copies are listed for context but cannot be removed from here.

This tab is the same surface that PlatformView's *Scan duplicates* opens; the data is shared.

### Orphans

Reserved for stale symlinks pointing to deleted central directories. Detection is not yet implemented; the tab is a placeholder so its layout and decision affordances stay consistent across releases.

## Persisted inventory

Refresh results are persisted in the local SkillPort database, so closing the dialog and reopening it does not lose work. The persisted inventory survives application restarts and is keyed by scope, so a *Current results* refresh does not overwrite a previous *All* refresh in the unrelated buckets.

The **Clear inventory** footer button drops the persisted refresh results. Use it after a major reorganization to avoid stale entries. Clearing does not delete any skills or platform copies; it only resets the pending checklist.

## Read a write result

Write failures appear next to the affected items. Choose **View results** for the full list, including items no longer in the inventory. **Back to list** keeps your tab and selections. Hiding the summary does not dismiss the failures. The details show which step failed. Moving the old directory to a backup, placing the new version and restoring the backup are separate steps. An access denial alone does not identify an application using the directory. If Central was updated but a platform copy failed, check the copy status before overwriting anything.

The result counts successful, failed and skipped items separately. If an error or cancellation stops the batch early, the summary also shows how many items never started. Cancellation keeps the work already completed. A failed inventory read after a write does not undo that write. Choose **Read again** to load the inventory without repeating the write. If that fails, your result and choices stay in place. A pending repository sync waits for a successful read. If the source or the items have changed, check for updates again before syncing.

### Check file use on Windows

For a failed directory swap on the Local target, choose **Check file use** on the affected item or under **View results**. If the folder contents no longer match the failed operation, the check expires. The list shows the program name, process ID and location within the skill for open files or folders. It describes what is open now, not what caused the earlier failure. Access limits or a timeout can leave gaps.

Close the file or folder yourself, then choose **Check again**. An empty list does not mean the update succeeded. SkillPort never closes another program. Observations expire after 30 seconds. **Hide file use**, closing the dialog, switching targets or starting another operation clears the details. They are excluded from logs, exports and glass backgrounds.

## Retry a failed update

After releasing an open folder, choose **Recover and retry** or **Retry update** on that row. You can retry even if Windows found no program. To retry several ordinary updates, use **Select for retry** in the results and then **Retry selected**. Checkboxes in the inventory do not add items to a retry. Other failures stay available, but the new counts cover only this attempt.

If Central already has the new version, **Finish copies** or **Finish cleanup** completes the outstanding work without replacing it again. If the target, skill, source, content or recovery record has changed, check for updates again and resolve any conflicting operation separately. Don't remove backups or staging directories by hand.

If an earlier scan listed an update staging or backup folder as a skill, rescan with the Central folder accessible. This removes the spurious entry from the list without deleting the recovery files.

A failed force update needs a new confirmation. **Confirm overwrite again** identifies the skill and the effect on copies. Cancel to return without writing. For a mirror, **Preview full mirror again** shows the entire current plan, including deletions, before you decide.

## Force recovery actions

Update Center also exposes explicit recovery actions for cases where normal detection is suspected to be wrong.

- **Force update** overwrites selected tracked GitHub Central skills from their assigned remote source paths. It bypasses the snapshot cache and overwrites even when the local and remote content hashes are equal. Copy installations linked to those Central skills are refreshed.
- **Force mirror repository** is available for repository-scoped checks. It bypasses the snapshot cache, overwrites tracked skills, imports remote-added skills, deletes local tracked skills that are missing from the remote repository, and removes copy installations for those deleted skills.

Force mirror is destructive and never runs from startup, passive refresh, or normal apply. The dialog asks for confirmation before applying it.

## What's behind the scenes

- Core operations in `crates/skillport-core/src/operations/skill_update_inventory.rs` handle inventory requests.
- DB tables: `skill_update_inventory_runs`, `skill_update_inventory_entries`, and compatibility table `skill_repository_pending_additions`. New column: `skill_repositories.last_synced_at`.
- New backend enum `SkillUpdateStatus` replaces the previous status string constants.

## Where to go next

- Central library context and search syntax: [Central Skills](./central-skills).
- Where the per-platform writable copies live: [Platforms](./platforms).
- How GitHub repositories enter the central library in the first place: [GitHub Import](./github-import).

---

Last reviewed: 2026-12-22
