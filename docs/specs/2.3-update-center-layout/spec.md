# SkillPort 2.3：更新中心工作台尺寸、固定操作底栏与库存行信息架构优化规格

> 状态：已确认，已按 tickets-review 修订，待实施（2026-12-21）
> GitHub 父 Spec Issue：[bahayonghang/skillsport#144](https://github.com/bahayonghang/skillsport/issues/144)
> 配套文档：[`tickets.md`](tickets.md)（5 张 Tracer-Bullet 工单）· [`DESIGN.md`](../../../DESIGN.md)（原生玻璃设计契约）· [`../2.2-central-sidebar-polish/spec.md`](../2.2-central-sidebar-polish/spec.md)（2.2 已落地的居中更新中心弹窗）
> 参考基线：`release/1.x` 分支 Tauri 原版 `UpdateCenterDialog` / `UpdateCenterToolbar` / `UpdateCenterFooter` / `UpdatableTabPanel` / `SourceMeta`

## Problem Statement

2.2 已把更新中心从右侧抽屉迁到居中原生玻璃 `Dialog`，但这个弹窗对实际库存来说太小，内容排不开。在 Windows 125% DPI 真机上打开更新中心库存审阅时，可以看到五类问题：

1. **弹窗太窄，分桶 Tab 换行**：弹窗宽度固定为 820 px，而 Tauri 1.x 原版是 1024 px（`sm:max-w-5xl`）。常规库存的 8 个计数 Tab（Updates / Added / Removed / Failed / Duplicates / Leftovers / Orphans / Unsupported）在 820 px 下放不进一行，`Unsupported` 被挤到第二行，Tab 条读起来像两段。
2. **列表高度写死，切换分桶时弹窗高度会跳**：库存虚拟列表的高度是「行高 × min(行数, 6)」，最多 336 px，不随视口变化。大窗口下只能看到约 5 行，周围却留着大片空白；切到行数不同的分桶时，整个弹窗高度跟着变化，弹窗位置也会跳。
3. **库存行信息含义不清**：Updates 行右侧按钮的文案是字段名「Repository >」，不是仓库名；第二行只显示 `source_path`，仓库根目录的技能只显示一个「.」。看不到仓库名、来源 URL 和 Hash 变化。1.x 用 `SourceMeta` 在技能名下方给出「仓库 / 路径 / URL / Hash」标签行。
4. **主操作随列表一起滚走**：「全选 / 取消全选」「强制更新 (N)」「已选 N 项」「应用所选 (N)」都放在可滚动的 body 里，列表一长就要滚到底才能看到和提交。1.x 用固定在弹窗底部的 `DialogFooter`。
5. **顶部工具栏零散**：「上次刷新」直接输出 RFC3339 原文（例如 `2026-12-21T10:49:12.618168200+00:00`，UTC 且带纳秒）；「重置无远程来源的技能」作为孤立的幽灵按钮单独占一行，脱离了它实际作用的 Unsupported 分桶；「清空库存」作为幽灵按钮紧挨着「刷新」，和主流程挤在一起。

## Solution

坚持 2.0 到 2.2 的原生玻璃工作台基线（`style:native-glass`，Mica / Mica Alt 加四链不透明降级与 WCAG 2.2 AA 门禁，不魔改 GPUI，不加元素级模糊和卡片外阴影），参考 1.x 原版的尺寸和信息架构，把更新中心改成真正的工作台弹窗：

- **工作台尺寸与列表填满**：更新中心弹窗宽度上限改为 1024 px，并按视口收窄；高度固定为视口可用高度（有上限），在整个打开期间保持稳定。头栏、工具栏、分桶 Tab、分桶上下文操作和底部操作区是固定区，库存列表占满二者之间的剩余高度并在内部虚拟滚动，切换分桶时弹窗尺寸不变。`Dialog` 原语为此新增显式启用的「固定高度 + 由 body 自行管理滚动」模式，默认行为不变。
- **固定操作底栏**：更新中心自己的固定底栏始终显示在弹窗底部。库存审阅时左侧放次级操作（全选 / 取消全选、强制更新 (N)、强制镜像、常规库存下的清空库存），右侧放「已选 N 项」和唯一主按钮「应用所选 (N)」。确认更新、进度、重置预览和各审批子面板也把各自的操作放在同一底栏里。
- **库存行信息标签**：库存行统一加高到 72 px。第一行是选择控件、技能名和右侧操作，第二行是参考 1.x `SourceMeta` 的中性标签行，显示仓库名、路径、URL、Hash（本地 → 远程短哈希）。缺失的字段不显示；路径为 `.` 或为空时显示「仓库根目录」；长内容单行截断并提供 tooltip。Updates 行的「Repository >」改为「来源详情 >」，与它打开的只读来源详情面板一致，并且只在库存审阅中显示。
- **工具栏收成一行**：工具栏只保留「范围 | 模式 | 刷新」，右侧是本地化的「上次刷新」时间。「重置无远程来源的技能」移到 Unsupported 分桶的上下文操作区（同 1.x），重置本身仍作用于整个目标；「清空库存」移到固定底栏左侧。

## User Stories

1. As a Central Skills user opening Update Center on a 1920x1080 or 2560x1440 display, I want the dialog to use a 1.x-sized workbench width of up to 1024 px, so that inventory rows, tabs, and actions have room to breathe.
2. As a user on a 1280x800 @ 125% DPI laptop (1024x640 logical px), I want the dialog to shrink to the viewport minus the safety margin without horizontal scroll or clipped controls, so that the wider dialog never breaks small screens.
3. As a user on the 760x480 minimum window, I want the dialog (728x408) to keep its header, footer, and at least one fully visible inventory row reachable, so that I can still finish an update on the smallest supported window.
4. As a user reviewing a regular inventory, I want all 8 bucket tabs to fit on one line at 100% font scale in both English and Chinese when the viewport is at least 1024 logical px wide, so that the tab strip reads as one control.
5. As a user at 150% font scale or on a narrow window, I want the bucket tabs to wrap cleanly without overlapping counts or clipping labels, so that large text stays readable.
6. As a user switching between buckets with different row counts, I want the dialog size and position to stay fixed, so that the controls I am about to click never jump.
7. As a user with a large inventory, I want the inventory list to fill all remaining dialog height and scroll internally, so that a tall window shows more rows instead of empty space (once the final layout lands: at least 1 full row at 760x480, 3 at 1024x640, and 6 at 1920x1080 in the Updates bucket).
8. As a user scrolling a long inventory list, I want the header, toolbar, bucket tabs, and per-bucket controls to stay put, so that I never lose context about which bucket I am in.
9. As a user selecting updates, I want Select all / Deselect all, Force update (N), Force mirror, and (in a regular inventory only) Clear inventory pinned on the left of a fixed footer, so that bulk actions are always one click away without exposing maintenance actions in Platform scans or repository sync previews.
10. As a user ready to commit, I want the selected count and the sole primary Apply selected (N) button pinned on the right of the fixed footer, so that I can apply without scrolling to the end of the list.
11. As a user confirming updates from a skill card or bulk selection, I want the confirmation list's selection toggle and primary confirm button pinned in the same footer, plus a Skip action only when the confirmation was queued ahead of a repository sync, so that confirmation feels the same as inventory review.
12. As a user inside an approval, force, mirror, cleanup, clear, or source-details sub-pane, I want that pane's existing actions pinned in the footer with at most one primary decision (destructive confirmations stay destructive, read-only details only offer Done), so that every pane has one predictable place for its decisions.
13. As a user while a mutation is running, I want the pinned footer to block duplicate submissions and closing under the existing commit lock while still letting me cancel a running job, so that I cannot start a second mutation mid-commit but can still stop one.
14. As a user scanning the Updates bucket, I want each row to show the skill name with a neutral meta chip line below it (Repository, Path, URL, Hash), so that I can tell where each update comes from without opening details.
15. As a user looking at a skill that lives at a repository root, I want the path chip to read "Repository root" instead of a bare ".", so that the path is meaningful.
16. As a user, I want chips for missing fields (no URL, no hash) to be omitted rather than shown empty, so that rows stay clean.
17. As a user reading long repository names, paths, or URLs, I want chips to truncate on one line with a tooltip showing the full value, so that rows keep a fixed height and nothing overlaps.
18. As a user, I want the Hash chip to show short local and remote hashes (local → remote), so that I can see that the remote content really changed.
19. As a user reviewing Removed (missing), Added, and Skipped rows, I want the same chip language (repository and path, plus URL and hash where the data has them), while a Removed row whose delete preview is unavailable keeps showing that reason instead of chips, so that every bucket reads consistently and disabled actions stay explained.
20. As a user, I want the Updates row action to read "Source details >" instead of "Repository >" and to appear only in inventory review (not in the quick confirmation flow, where it never opened anything), so that the button says what it opens and always works.
21. As a user, I want the toolbar to be a single row with Scope, Mode, Refresh, and a right-aligned "Last refreshed" time in my local timezone and a short readable format, so that the header is compact and the time is readable.
22. As a user, I want the raw timestamp to remain available as a fallback when it cannot be parsed, so that I never see an empty label.
23. As a user dealing with skills that have no remote source, I want "Reset skills without a remote source" to appear inside the Unsupported bucket's controls when that bucket has rows, with the preview stating that the reset covers the whole target, so that the action sits next to the skills it affects without hiding its real scope.
24. As a user, I want Clear inventory moved off the toolbar into the footer's secondary group, so that a destructive maintenance action does not sit beside Refresh.
25. As a user switching Light and Dark modes, Mica and Opaque fallbacks, English and Chinese locales, and 80% to 150% font scales, I want the larger dialog, pinned footer, chips, and toolbar to keep WCAG 2.2 AA contrast, zero text overlap, and full bilingual i18n alignment.
26. As a keyboard user, I want Tab order to run header close button, toolbar, bucket tabs, per-bucket controls, list, then footer, and focus to return to the triggering control on close, so that the new layout stays fully keyboard accessible.

## Implementation Decisions

### 1. Dialog primitive: fixed-height, body-managed layout (`ui` dialog boundary)

- Scroll ownership today, which must stay unchanged: a plain `Dialog::new` (no closable header) renders title, text, body, and footer directly on the content-height surface with **no** outer body scroll; the 2.2 closable dialog renders a header bar, an outer `dialog-body` region with `overflow_y_scroll`, and a footer strip.
- Add a third, **opt-in** layout mode on top of the closable dialog. In this mode the surface height is fixed to `min(cap, viewport available height)` instead of following content, and the body region becomes a non-scrolling flex column. The hosted view owns its fixed strips, its flexible scroll region, and its pinned action region.
- Focus trap, `Esc`, backdrop-dismiss opt-in, `lock_while`, and focus restoration behave exactly as today in all three modes. `lock_while` keeps disabling only the header close button and dismissal; buttons inside the hosted view are guarded by the view itself (see decision 4).
- Viewport available height keeps the current formula `max(viewport height - title bar 40 - safety margin 32, min 180)`; width keeps `max(viewport width - 32, min 320)`.

### 2. Update Center sizing tokens (`theme` size boundary and `DESIGN.md`)

- Raise the Update Center width token from 820 px to **1024 px** (matching 1.x `sm:max-w-5xl`), still clamped by the shared viewport rule.
- Add an Update Center height cap token of **760 px** (4px grid).
- Expected dialog sizes from the shared formula: **728x408** at a 760x480 viewport, **992x568** at 1024x640, **1024x760** at 1920x1080. Mounted tests compute these from the same clamp instead of hard-coding a separate value.
- Add an Update Center action region height token of **64 px** (16 px vertical padding around a 32 px control) so the space left for the inventory list is predictable before and after the footer content changes.
- Add an Update Center inventory row height token of **72 px**. It applies only to the inventory virtual list; the reset preview and failure-detail lists keep their 56 px rows.
- `design_drift` does not read size tokens today. Add a separate size mapping to the `DESIGN.md` frontmatter (without changing the key counts of the existing spacing and radius maps) and a new drift test that compares it with the Rust size tokens. UC-01 registers width, height cap, and action region height; UC-03 adds the row height.

### 3. Update Center frame anatomy (Central updates boundary)

- Update Center opens in the new fixed-height, body-managed mode for all four entry points (Check updates, Update Center inventory, update confirmation, Platform cleanup scan). The frame is the same for every phase (check form, progress, reset preview, inventory, confirmation, sub-panes), so the dialog never resizes when switching phase or bucket.
- Vertical anatomy inside the body: fixed top strips (result summary when present, toolbar, last-refreshed and scope notes, bucket tabs, per-bucket controls, preview errors) → flexible region that takes all remaining height → fixed-height action region at the bottom. UC-01 creates the action region and moves the actions that currently follow the inventory list into it unchanged; UC-02 then reorganizes its contents. The inventory list fills the space between the top strips and the action region in both stages, so the same geometry assertion holds before and after UC-02.
- Shorter phases (check form, progress, reset preview) top-align inside the flexible region, which scrolls when their content is taller than the space.
- Result report coexisting with the inventory: the report summary line and its expand toggle are a fixed top strip. When failure details are expanded, they replace the inventory list inside the flexible region (scrolling internally) until collapsed; the action region stays reachable. This keeps the 408 px minimum dialog usable.
- The inventory list no longer uses the `min(rows, 6)` height. It keeps scroll reset on bucket change, virtualization, and the existing `update-inventory-list` test hook.
- Visible-row lower bounds apply to the final layout (after UC-02, UC-03, and UC-04): in the Updates bucket at least 1 fully visible 72 px row at 760x480, 3 at 1024x640, and 6 at 1920x1080. They are asserted once in the integration ticket (UC-05) after all wave-2 tickets merge, because the 6-row bound depends on the single-row toolbar from UC-04.

### 4. Action region and footer contents (Central updates boundary)

- Footer content is derived from the current runtime state (`busy`, `reset` preview, `check`, `confirm`, `queued`, active pane), not from the entry point that opened the dialog:
  - **Inventory list pane**: left group has Select all / Deselect all (Updates bucket), Force update (N), Force mirror (when the scope allows it), and Clear inventory; right group has the "N selected" note and the sole primary Apply selected (N). Clear inventory keeps its current visibility rule: only in a regular inventory, never in a Platform scan scope or a repository sync preview.
  - **Confirmation** (`confirm == true`): selection toggle on the left and primary Confirm update (N) on the right; Skip (`defer-updates`) appears only while a confirmation is queued ahead of a repository sync (`queued` is set). After Skip, the queued inventory review resumes with its normal footer.
  - **Progress** (`busy`): the running job's Cancel (`update-stop`) moves into the footer and stays enabled by task status (running) even while the commit lock is active.
  - **Reset preview**: Cancel (`cancel-reset`) and Confirm (`confirm-reset`) move into the footer.
  - **Approval / force / mirror / cleanup / clear sub-panes**: their existing back and confirm buttons move into the footer with unchanged behavior; destructive confirmations keep their destructive style and count as that pane's single primary decision.
  - **Source-details sub-pane**: read-only; only its existing Done (`done-edit`) moves into the footer. No confirm action is added.
  - **Check form**: Start check stays the sole primary in the footer; the default-mode preference row from 2.2 stays in the body.
- Each pane has at most one primary decision action.
- Commit lock: while `lock_while` is active, the view blocks every action that would start another mutation and the dialog blocks closing (header close, `Esc`, backdrop); Cancel for a running job is the only exception.
- Existing debug selectors (`toggle-selection`, `force-update`, `force-mirror`, `clear-inventory`, `apply-decisions`, `confirm-update`, `defer-updates`, `approve-decisions`, `cancel-decisions`, `update-stop`, `cancel-reset`, `confirm-reset`, `done-edit`) are preserved so mounted tests migrate by geometry assertions only.
- Per-bucket contextual controls (Removed keep-all / delete-all, Failed retry-all, Duplicates / Leftovers select and cleanup-all, Unsupported reset) stay in the fixed per-bucket control strip above the list, not in the footer.

### 5. Inventory row information architecture (Central updates boundary)

- Inventory rows use a dedicated fixed-row sizer at 72 px. The reset preview and failure-detail lists get their own 56 px sizer instead of sharing the inventory one.
- Line 1: selection control (where applicable), skill name (truncating), right-aligned row action.
- Line 2: a single-line neutral meta chip strip rendered by a small reusable presentation helper (label text plus value, neutral surface tokens, no hue coding, matching 1.x `SourceMeta` intent). Chips:
  - **Repository**: the existing repository-label lookup with its current semantics unchanged: no repository id shows the localized "Unknown repository"; an id that matches no known repository (or has an empty name) shows the raw id. The shared lookup, the scope label, and the source-details pane keep their behavior.
  - **Path**: `source_path`, with `.` or empty rendered as a new localized "Repository root" label.
  - **URL**: `source_url` from the skill state or diagnostics, when present.
  - **Hash**: short (7-char) local and remote hashes joined by an arrow, from diagnostics or the state's last and latest remote hashes, when present.
- Per bucket: Updates and Removed show all four where available; Added and Skipped show Repository and Path; Failed keeps the repository id plus the failure message; Orphans and Unsupported keep their current secondary text.
- A Removed row whose delete preview is unavailable keeps its current behavior: both actions disabled and line 2 shows the existing "delete preview unavailable" message instead of chips.
- Chips never wrap. The strip shrinks URL first, then Path, then Repository; each truncated chip carries a tooltip with the full value.
- The Updates row action label changes from "Repository" to "Source details", keeping the `update-source-{i}` selector and the read-only source-details pane. It renders only in inventory review; the confirmation flow hides it (today it renders there but opens nothing).

### 6. Toolbar and last-refreshed time (Central updates boundary)

- Toolbar becomes one row: Scope select, Mode select, Refresh button, and a right-aligned muted "Last refreshed" note. At narrow widths the note wraps under the controls instead of overlapping them.
- A pure formatter converts the inventory `generated_at` RFC3339 timestamp to the local timezone in a short `YYYY-MM-DD HH:mm` form (same `chrono::Local` approach already used elsewhere on desktop), returning the raw string when parsing fails.
- "Reset skills without a remote source" moves into the Unsupported bucket's per-bucket control strip. Its visibility depends on the bucket (Unsupported selected and non-empty, plus the current availability rules: regular inventory, not a Platform scope or repository sync preview), but the reset itself stays target-wide and independent of inventory filters, exactly as today. The preview copy states that it covers the whole target. The `preview-reset` selector is preserved.
- Clear inventory moves to the footer left group with its current visibility rule (see decision 4).
- New visible copy (Repository root, Source details, reset scope note, any adjusted labels) goes through both English and Chinese locale files.

## Testing Decisions

Tests assert externally observable behavior: rendered geometry from `debug_bounds`, non-overlap and pinning invariants, label text, and state transitions. They do not assert internal widget trees.

- **Dialog primitive seam** (prior art: `ui_overlay`):
  - A plain `Dialog::new` and the 2.2 closable dialog keep their geometry, scroll ownership, Tab order, and lock behavior unchanged.
  - The new fixed-height, body-managed mode yields a surface whose height equals `min(cap, available)` at several viewport heights, whose body does not scroll by itself, and whose focus trap, `Esc`, `lock_while`, and focus restoration still behave correctly.
- **Pure logic unit tests** (prior art: `views::central::updates::tests`, desktop time formatting tests in logs and dashboard):
  - Last-refreshed formatter: valid RFC3339 with nanoseconds and offsets, invalid input fallback.
  - Meta chip derivation: which chips appear per bucket, the `.` and empty path to "Repository root" mapping, short-hash formatting, and repository fallback for missing id, dangling id, and empty name.
- **Mounted Update Center seam** (prior art: `central_updates`, `platform_page`):
  - At 760x480, 1024x640, and 1920x1080: the dialog is centered, does not overflow, and measures 728x408, 992x568, and 1024x760.
  - Switching buckets with different row counts leaves `modal-surface` bounds unchanged.
  - The inventory list's bottom edge meets the action region's top edge, before and after the footer reorganization.
  - After scrolling the list, toolbar, tabs, and action region bounds are unchanged; `apply-decisions` stays visible inside the surface.
  - Tab single-line check uses a fixed regular-inventory fixture with multi-digit counts (Updates 128, Leftovers 58, Unsupported 12, every other bucket two digits). At 1024 logical width and 100% font scale, all 8 tabs and their count pills share one row in both English and Chinese.
  - Result report with at least 4 failures plus a successfully reloaded inventory: expanding replaces the list with the failure details, collapsing restores it, and the action region stays reachable at 760x480.
  - Footer per state: plain confirmation has no Skip; a confirmation queued before a repository sync has Skip; after Skip the inventory footer returns; progress Cancel stays enabled during the lock while other actions and closing are blocked; reset preview Cancel/Confirm live in the footer.
  - Clear inventory appears in the footer only for a regular inventory, with cancel and confirm paths covered, and is absent in a Platform scan and a repository sync preview.
  - Chips render for an Updates fixture with repository, root path, URL, and hashes; missing fields render no chip; a Removed row without a delete preview shows the unavailable message; the row action reads "Source details" in inventory review and is absent in the confirmation flow.
  - Multi-row reset preview and failure list still scroll to their last item with their 56 px rows.
  - `preview-reset` appears only after selecting a non-empty Unsupported bucket; the preview still lists target-wide skills that have no visible row (the existing `reset-beta` assertion); later reset tests select the Unsupported bucket first. The toolbar row contains no reset or clear buttons.
  - Final-layout visible-row lower bounds (1 / 3 / 6 rows) are asserted in UC-05 after all wave-2 tickets merge, using a regular inventory fixture with at least 20 Updates rows and counting rows whose bounds lie fully inside the list's visible area.
  - Existing confirmation, approval, cleanup, mirror, lock, target-switch, and focus-restoration assertions keep passing after migration.
- **Static design seams** (prior art: `design_drift`, `style_guard`, `contrast`): a new size drift test compares the `DESIGN.md` size mapping with the Rust size tokens; chip surfaces and footer text pass the four-chain WCAG 2.2 AA contrast suite.
- **Native visual verification** (prior art: 2.2 UI-06 and `DESIGN.md` real-device records): Windows 11 125% DPI screenshots at 1280x800, 1920x1080, and 2560x1440 for Light/Dark x Mica/Opaque, EN/ZH, and 80%/150% font scale, recording the OS build and the `DWMWA_SYSTEMBACKDROP_TYPE` readback (2 Mica, 1 solid) for every sample; forced opaque fallbacks count only toward opaque coverage.

## Out of Scope

- Changing `skillport-core` update-check business logic, inventory data shapes, SQLite schema, or repository sync protocols. All chip data comes from fields that already exist.
- Turning Update Center into a separate OS window, a full-screen page, or a resizable dialog.
- Redesigning the check-mode radio cards, default-mode preference semantics, or bucket tab ARIA behavior already delivered in 2.2 beyond the geometry changes above.
- Changing other dialogs' sizes or the default `Dialog` layout.
- Variable-height inventory rows or expandable row details.

## Further Notes

- The 1.x reference lives on the `release/1.x` branch; use it for proportions and information architecture only. Keep 2.x native-glass tokens, typography (400 and 600 weights only, tabular numerals), and the single-primary-CTA rule.
- Keep every production Rust file under the 800-line cap. The Update Center inventory module is already near 500 lines, so the chip helper and footer composition should live in their own sibling modules.
- Avoid U+2014 em dashes in UI copy and in these docs.
