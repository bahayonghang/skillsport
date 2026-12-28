# SkillPort 2.5：技能卡片整卡点击、居中原生玻璃详情弹窗与底部悬浮批量栏

> 状态：SD-01 至 SD-04 已实施，维护者于 2026-12-28 确认手动验证无问题。SD-05 的证据及边界见 [DESIGN.md](../../../DESIGN.md#known-gaps)。后续弹窗取景以[全局磨砂契约](../update-recovery-modal-glass/spec.md)为准。
> GitHub 父 Spec Issue：[bahayonghang/skillsport#158](https://github.com/bahayonghang/skillsport/issues/158)
> 配套文档：[`tickets.md`](tickets.md)（5 张 Tracer-Bullet 工单）· [`DESIGN.md`](../../../DESIGN.md)（原生玻璃设计契约）· [`../2.4-update-center-glass-density/spec.md`](../2.4-update-center-glass-density/spec.md)（2.4 已验证的工作区退场 Mica 玻璃契约）· [`../../../reports/tickets-review/github-spec-158.md`](../../../reports/tickets-review/github-spec-158.md)（修前审阅报告，gitignored）
> 依据：两张 Windows 11 深色 Mica 实机截图（右侧不透明 `SKILL.md Preview` 抽屉、中央技能多选后底部空白）、2.4 候选 B 真机材质结论与 1.x Tauri 源码对照。

## Problem Statement

SkillPort 2.0–2.4 完成了原生 GPUI 迁移、中央技能网格卡片改版与更新中心原生 Mica 玻璃落地，但日常高频的「看详情 + 多选批装」主路径上仍存在四处明显的交互与视觉断层：

1. **点击整张技能卡片无法打开详情**：在中央技能页（以及其他技能列表/网格页）中，用户自然地点击整张卡片方框来查看 `SKILL.md` 详情，但当前普通左键点击卡片空白区只会切换键盘焦点，必须精准点中左上角标题文字或按回车才能弹出详情，大尺寸网格卡片的点击命中体验割裂。
2. **技能详情停留在右侧且出现双标题栏**：当前技能详情以右侧贴边抽屉展示，占用右半侧区域割裂阅读焦点；外层抽屉栏显示「SKILL.md Preview」加关闭按钮，内层正文顶部又绘制一套技能名与副标题页头，形成双标题栏浪费垂直空间。同时，详情双栏/单栏折叠按整个窗口宽度而非容器实宽判定，窗口较窄时容易挤压阅读区。
3. **技能详情完全没有毛玻璃效果**：右侧抽屉表面固定使用四链不透明的浮层实色填充，在 Windows 11 Mica 主题下呈现一块突兀的纯灰平板，与侧边栏、内容画布以及 2.4 更新中心的原生 Mica 玻璃观感不一致。
4. **选中卡片后缺失 1.x 底部悬浮批量操作条**：在 1.x Tauri 版本中，勾选至少一项中央技能后，列表底部会居中浮现胶囊形态的批量操作条（显示已选数量、主色批量安装、批量卸载、打标签、AI 建议直达入口、危险红批量删除与取消选择）。2.0 将批量操作移至筛选栏正下方作为平铺次级按钮行，既没有主次色彩层级、计数徽章与 AI 建议直达入口，用户在网格中下方勾选卡片时底部也一片空白，难以顺手完成批量安装。

## Solution

延续 2.0–2.4 的原生玻璃工作台基线：只使用操作系统原生 Mica / Mica Alt 材质，不引入元素级背景模糊，不修改或分叉 GPUI，保留四链不透明降级（`alpha == 1.0`）与 WCAG 2.2 AA 对比度门禁。

- **全站统一整卡点击打开详情**：所有提供详情视图的技能卡片场景（Central、Platform、Collections、Marketplace、Skills CLI、Obsidian）在 Grid 与 List 双视图下，普通左键点击卡片非控件区域均直接打开详情（包括 Obsidian 导入忙碌期间仍允许只读查看详情），并展示指针手势；已有选中项时普通单击仍打开详情且保持既有勾选不变。勾选框、`Ctrl`/`Shift` 多选（含命中卡片标题区域）、卡片内所有按钮（含禁用/忙碌态操作位）、快捷加标签按钮、平台安装圆点、全部三条路径的 `+N` 平台溢出徽章与更多菜单均独立响应并阻断冒泡。无详情的 Project 卡片保持现状。
- **共享技能详情升级为 1120 x 760（逻辑上限）居中原生玻璃弹窗**：Central、Collections、Platform 与已入中央库的 Obsidian 共用的技能详情入口，由右侧不透明抽屉改为居中固定高度、视口夹紧的模态弹窗，直接复用 2.4 真机选定的工作区退场 Mica 玻璃方案（候选 B：Mica 链隐藏标题栏以下工作区、遮罩 0.12、弹体 0.60、无内部压暗阴影、背景透出约 35% 且零重影，内部卡片改用按退场表面合成的 1 px 装饰描边；不透明链维持工作区与下层弹窗绘制及实心填充）。合并外层与内层双标题栏为单顶栏，直接呈现技能名、截断副标题、面向非只读中央技能的快捷「安装到平台」按钮（即便所有全局平台已装仍可点开以支持安装到项目目录；Central 库未就绪/投影/切换/变更中时短暂禁用并附提示）与关闭按钮，支持遮罩、`Esc` 与关闭按钮退出。独立历史页 `Route::Skill` 保持完整页形态不变。
- **中央技能页补回底部悬浮胶囊批量操作条**：移除当前位于筛选条下方的平铺批量行，在中央技能结果区底部居中浮现 1.x 风格批量操作栏。遵循原生玻璃无元素级模糊与无额外外阴影契约，采用 Layer 4 不透明浮层底色加 1 px 描边与顶部 1 px 镜面高光，杜绝滚动卡片文字穿透重影；浮条可见时为卡片列表底部追加安全留白，确保末行卡片可完整滚出不被遮挡。栏内提供已选计数胶囊（从原始 `accent-wash` 合成到 `flyout`）、主色批量安装、卸载、打标签、AI 建议（直达分类抽屉 AI 页；进行中 AI 标注任务时放行以查看/取消模式打开并优先呈现进度与取消按钮）、条件批量更新、危险红删除与清除选择。

## User Stories

1. As a user browsing Central Skills in Grid view, I want clicking anywhere on a skill card outside its inline controls to open the skill detail modal, so that I do not have to aim at the title text.
2. As a user browsing Central Skills in List view, I want clicking anywhere on a row outside its checkbox and action controls to open the skill detail modal, so that Grid and List interactions feel consistent.
3. As a user browsing Platform, Collections, Marketplace, Skills CLI, or Obsidian cards (including Obsidian cards currently busy importing), I want plain clicking a card body to open that page's read-only detail view in both Grid and List views, so that skill cards behave uniformly across the app.
4. As a user viewing Project skills, which have no detail view, I want plain clicking a card to keep activating focus without errors or unintended actions, so that non-detail scenarios stay safe.
5. As a user who has already checked several skills for a batch action, I want plain clicking another card body to open its detail modal while preserving my current multi-selection, so that I can inspect a skill before installing or deleting without losing my selections.
6. As a user selecting multiple skills, I want clicking a checkbox, `Ctrl+clicking`, or `Shift+clicking` anywhere on a card (including directly on its title text) to update selection without opening the detail modal, so that batch selection stays fast and accurate.
7. As a user interacting with controls inside a card, I want clicking the `+` install action, `...` more menu, disabled or busy action buttons, the `+` quick add-tag button, platform toggle circles (installed, uninstalled, locked, or busy), or any `+N` platform badge (enabled, disabled/missing primary action, or static strip) to run only that control and never also open the detail modal, so that inline actions never collide with whole-card opening.
8. As a keyboard user, I want arrow navigation, `Home`/`End`, `Space`, `Shift+Space`, `Enter`, `Ctrl+A`, `Esc`, and focus return after closing detail to keep working as before, so that keyboard workflows do not regress.
9. As a user opening skill detail from Central, Collections, Platform, or a Central-linked Obsidian skill, I want it to open as a centered modal dialog instead of a right-edge drawer, so that reading `SKILL.md` stays centered in my field of view.
10. As a user reading a wide Markdown table or long prompt in the detail modal, I want the modal to size up to a `1120 x 760 px` logical maximum and clamp cleanly to smaller viewports (such as `992 x 568` at `1024 x 640` logical), so that content has generous reading room without overflowing small windows.
11. As a user looking at the top of the detail modal, I want one merged header bar showing the skill name, brief description, quick install action, and close button instead of a redundant `"SKILL.md Preview"` bar stacked above a second page header, so that vertical space goes to content.
12. As a user opening or resizing the detail modal across the `800 px` clamped dialog width threshold (for example `831 px` vs `832 px` window width), I want the right inspector to fold into a fourth `Metadata` tab based on the dialog width rather than the full window width, so that the reading pane never gets squeezed.
13. As a user on Windows 11 with Mica enabled, I want the skill detail modal to pick up my desktop's Mica material tint with zero ghost text behind it, so that it matches the sidebar, pages, and Update Center.
14. As a user switching between light and dark themes or toggling Solid, High Contrast, or Reduce Transparency, I want the skill detail modal to keep all text legible (`>= 4.5:1`) across all four token chains and fall back cleanly to opaque surfaces when required, so that accessibility guarantees never break.
15. As a user inspecting cards inside the detail modal in dark opaque mode, I want the reader card and inspector section decorative outlines to stay distinct against the dialog fill, so that sections remain visually structured.
16. As a user closing the skill detail modal via the close button, `Esc`, or clicking the backdrop, I want my underlying page to return immediately at the exact same scroll position, multi-selection, and keyboard focus, so that I never lose my place.
17. As a user triggering an update confirmation from inside the skill detail modal under Mica, I want Update Center to step cleanly in front while hiding the detail modal beneath it, and return me to the detail modal with restored focus when Update Center closes (while opaque chains keep existing non-step-back painting), so that nested step-back modals never produce ghost text.
18. As a user opening a small confirmation or picker from inside the skill detail modal (uninstall platform, overwrite agent note, add to collections, or install dialog), I want the detail modal to stay visible behind that small dialog while the workspace remains stepped back under Mica, so that I keep context for the confirmation.
19. As a user switching deployment targets while the skill detail modal or any nested modal opened from it (including locked install/collection dialogs and nested platform editors) is open, I want all of them to unlock and close cleanly together, while same-target platform rescans do not disrupt unrelated write locks, so that stale target data cannot be mutated.
20. As a user inspecting any non-read-only Central skill from Central, Collections, Platform, or Obsidian, I want a quick "Install to Platform" button in the detail modal header that stays clearly disabled with a tooltip whenever Central's snapshot for that observed target is still loading, projecting, switching, mutating, or missing the row, so that clicking it never fails silently.
21. As a user whose Central skill is already installed on every enabled global platform, I want the header "Install to Platform" button to remain clickable, so that I can still install the skill into a local or remote project directory.
22. As a user inspecting a read-only skill or a standalone non-central platform skill, I want the header "Install to Platform" button to be hidden, so that unsupported actions are not offered.
23. As a user who finishes installing a skill from the detail modal's header install button, I want the open detail modal to reload on the matching active target so Installed platforms updates immediately and, on Local targets, Projects updates immediately (while SSH/WSL targets continue omitting local project reverse-index data), so that I see accurate target-isolated state.
24. As a user navigating via the standalone `Route::Skill` history route, I want the full-page reader with its back button and `980 px` layout to remain intact, so that direct route navigation does not break.
25. As a user selecting one or more skills in Central Skills, I want a centered floating capsule bulk action bar to appear at the bottom of the Central results area while the old top flat bulk row is removed, so that batch actions sit right where I am working without duplicate bars.
26. As a user scrolling through Central Skills while the bottom floating bulk bar is visible, I want the bar to stay opaque with crisp hairline contrast, zero outer shadow, and zero ghost text from scrolling cards underneath, so that its labels stay easy to read.
27. As a user scrolling to the very bottom of Central Skills while the floating bulk bar is open, I want extra bottom clearance in the list so that the last row of Grid cards or List rows can scroll completely above the bar, so that no card action or platform toggle is permanently blocked.
28. As a user using the bottom floating bulk bar, I want a clear visual hierarchy: selected count badge, primary emerald Install button, Uninstall, Categorize, direct AI suggest button, conditional Update button when selected skills have updates, destructive Delete button, and Clear selection, so that the main install action stands out immediately.
29. As a user clicking "AI suggest" on the bottom floating bulk bar, I want the Categorize drawer to open directly on its AI tab and load the AI profile, and if an AI tagging job is already running I want "AI suggest" to remain clickable in view/cancel mode so I can immediately inspect progress and cancel even while mutations are locked or profile loading is unavailable, so that AI tagging stays controllable at all times.
30. As a user on a narrow window (`760 x 480` or `1024 x 640` with Facets open) or at `80%` to `150%` font scale in English or Chinese, I want the bottom floating bulk bar to stay within the Central results column and wrap cleanly without clipping or overlapping the sidebars, so that every batch action stays reachable.

## Implementation Decisions

### 1. Whole-card click & event propagation isolation (shared card list, card renderer, button, menu, and Obsidian page boundaries)

- Plain left-click on a card root (neither `Shift` nor secondary `Ctrl`/`Cmd` modifier) activates focus on that card and, when the card's render model defines a `detail` action, immediately emits that `detail` action.
- `Shift+click` and secondary+click continue to extend or toggle multi-selection and activate focus without emitting `detail`.
- Unmodified left-click on the card title element emits `detail` once (retaining its link role, accessible name, and accent hover color). `Shift+click` or secondary+click directly on the card title must NOT emit `detail`; it routes through the list's selection and focus activation logic instead (respecting non-selectable rows).
- Plain left-click never mutates or clears existing multi-selection, even when one or more items are already selected.
- When a card model defines `detail`, the card root uses pointer cursor affordance in both Grid and List presentations.
- On the Obsidian page, guard only write actions (`Central`, `Platform`) with the busy check and allow read-only `VaultAction::Detail` to open even while a card is busy importing, keeping all six detail-capable scenarios uniform.
- Every nested control and non-detail control region inside a card must stop click propagation before it reaches the card root:
  - selection checkbox;
  - enabled action buttons and the quick `+` add-tag button;
  - disabled or busy action buttons (or their action slot containers, since disabled buttons do not attach a click listener);
  - the `More` overflow menu trigger;
  - all platform toggle buttons in the grid footer (installed, uninstalled, locked, and busy);
  - all three `+N` platform overflow badge paths (interactive badge when primary action is enabled, non-interactive badge when primary action is disabled or missing, and `+N` inside the static platform strip).
- `ProjectCard` has no `detail` action, so plain click only activates focus.
- Keyboard navigation (`Up`/`Down`/`Left`/`Right`/`Home`/`End`), selection (`Space`, `Shift+Space`, `Ctrl+A`, `Esc`), `Enter` to open detail, and focus return after modal dismissal remain unchanged.
- Same-turn contract sync: update `code_map.md` and `.trellis/spec/desktop/skill-card-scenarios.md` to record whole-card click and modifier behavior when this slice lands.

### 2. Centered Skill Detail modal shell & single merged header (dialog primitive, size tokens, and detail view boundaries)

- Extend the centered `Dialog` primitive with an opt-in custom/merged header mode (`fixed_height()` compatible) so a hosted view can render a single integrated top header bar while reusing all centered dialog mechanics: viewport clamping, `step_back()`, `dismiss_on_backdrop()`, top `1 px` specular highlight, border, focus trap, `Esc` dismissal, `lock_while`, and focus restoration. Existing `Dialog::new`, `Dialog::closable`, and `Dialog::fixed_height` callers keep their exact layout and Tab order.
- Introduce dedicated size tokens for the Skill Detail modal logical maximum: width `1120 px` and height `760 px`, registered in the design contract size mapping and verified by drift tests. Size clamping uses the shared viewport clamp formula (`728 x 408` at `760 x 480`, `992 x 568` at `1024 x 640`, `1120 x 760` at `1920 x 1080`).
- Switch both shared detail entry points (standard and platform-observed) from right-edge `Sheet` to centered fixed-height `Dialog` with `step_back()`, `dismiss_on_backdrop()`, and the merged header mode, preserving the `skill-detail` modal key and platform-rescan observation behavior.
- The single merged header bar (aligned to the `52 px` dialog header height with a `1 px` bottom divider) renders:
  - in Loading state: localized loading label + close `x` icon button;
  - in Failed state: localized preview fallback title + close `x` icon button (with Retry inside the body);
  - in Ready state: skill name (`Title` role, single-line truncated with tooltip), optional single-line truncated description subtitle (with tooltip), optional quick "Install to Platform" button on the right, and the close `x` icon button (keeping the `dialog-close` selector and localized accessible name).
- Remove the redundant `"SKILL.md Preview"` outer header strip from the modal presentation.
- In modal mode, the detail view fills the clamped modal width (removing the `980 px` inner max-width cap, which stays scoped to the standalone `Route::Skill` route) and evaluates the `800 px` split-column threshold against the **clamped dialog width** rather than the full window viewport width (so `831 px` window width clamps to `799 px < 800` and folds into the 4th `Metadata` tab, while `832 px` clamps to `800 px >= 800` and renders two columns, reacting live on resize). The left document area (tabs + Markdown / Raw Source / AI Explanation) and right `304 px` inspector scroll independently inside the fixed-height body.
- Standalone `Route::Skill` keeps its page header, back button, `980 px` reading width, and page borders unchanged.

### 3. Native Mica glass via 2.4 workspace step-back (detail view, overlay layer, and theme boundaries)

- The centered Skill Detail modal opts into the exact 2.4 Candidate B `step_back()` contract without changing any shared token values:
  - Under **Mica chains**, everything below the title bar steps back from painting while Skill Detail is open (staying mounted so scroll offsets, selections, and background tasks survive); title bar and toasts remain painted; scrim uses `step_back_scrim` (`0.12`), modal fill uses `step_back_surface` (`0.60`), and interior drop shadow is omitted (`step_back_shadow == None`), yielding ~35.2% backdrop share and zero ghost text.
  - Under **opaque, High Contrast, reduced-transparency, or unsupported OS chains**, `step_back_index` returns `None`: workspace painting, lower-modal painting, and solid opaque surfaces remain identical to existing opaque dialogs.
- Inside the modal presentation, the document reader surface and every inspector section card use decorative `surface_hairline(step_back_ground())` for their `1 px` outline instead of plain `border`. Contrast verification follows the repository's two-tier WCAG 2.2 AA rules: `>= 4.5:1` applies to all text roles (`ink`, `muted`, `accent-text`, `danger`, etc.) on the modal and internal `card-bg` surfaces (with `control-edge >= 3.0:1`), while decorative `surface_hairline(step_back_ground())` is verified separately for exact surface-composited RGB, `alpha == 1.0` in opaque chains, and clear separation above `step_back_ground()` (never subjected to the `4.5:1` text gate).
- Modal stacking relies on the existing topmost step-back index rule in the overlay layer, verified per chain:
  - Under **Mica chains**: opening Update Confirmation (`step_back()`) from inside Skill Detail hides Skill Detail (`index < topmost step_back`) and restores Skill Detail plus focus when Update Confirmation closes (the workspace stays hidden until Skill Detail itself closes); opening any non-step-back dialog from inside Skill Detail (uninstall platform confirmation, overwrite agent note confirmation, collection picker, or install dialog) keeps Skill Detail painted above the stepped-back workspace and restores focus to Skill Detail on close; closing Skill Detail immediately restores workspace painting, scroll offsets, multi-selection, and trigger focus with no whole-surface opacity fade.
  - Under **opaque chains**: workspace and lower modals stay painted throughout stacking, preserving existing opaque fallback behavior.
- Same-turn contract sync: update `DESIGN.md` (modal reading-width scope, size mapping, and adding Skill Detail alongside Update Center in the step-back dialog exception), `code_map.md`, and `.trellis/spec/desktop/` when this slice lands.

### 4. Header quick "Install to Platform" action & cross-page sync (detail view, Central model, and Central page boundaries)

- Show a compact primary "Install to Platform" button in the ready Skill Detail modal header whenever `skill.is_central && !skill.is_read_only`, regardless of whether the modal was opened from Central, Collections, Platform, or Obsidian, and even if every enabled global platform already has the skill installed (because the Install dialog's Project mode lets users install into local or remote project directories regardless of global installation status).
- Omit the button while loading/failed, for read-only skills, and for non-central standalone platform skills.
- Precondition gating (zero silent no-ops): the install request carries `(skill_id, observed_target)`. Keep the header button enabled only when the active target equals `observed_target`, no target switch is in progress, the Central library is live/loaded for `observed_target` and contains the matching skill row, Central is not projecting, and no Central mutation is running. Whenever Central is temporarily not ready (loading, projecting, switching, mutating, or row unavailable), disable the button with a clear localized tooltip explaining why.
- Clicking the button dispatches the target-scoped install request through the shared Central model boundary (mirroring the existing update-confirmation request path) handled by the retained Central page, opening the standard Install dialog (`central-manage`) for that single skill stacked above Skill Detail.
- Subscribe `SkillDetailView` to Central management completion events so that when a write finishes with `succeeded > 0` and `observed_target == active_target`, the open detail view reloads automatically: Installed platforms reflects new global installs on every target, and Projects reflects new project installs on `TargetKind::Local` targets (SSH and WSL targets intentionally return no reverse project index and continue omitting the Projects section to prevent cross-target leakage).
- Target-switch and rescan teardown ownership:
  - On a real `TargetModel` active-target change, each locked/nested dialog owns unlocking and closing itself (`central-manage` unlocks and closes itself along with nested `central-platforms` / `edit-platform`; `collection-picker` unlocks and closes itself), while `close_for_target_switch` closes `remove-install`, `overwrite-agent-note`, and `skill-detail`.
  - Distinguish real target changes from same-target Platform rescan observation loss (where `open_platform_drawer` closes `skill-detail` and detail-owned confirmations without breaking unrelated locked Central write ownership).

### 5. Central Skills bottom floating capsule bulk action dock (Central shell, card list, Categorize drawer, and theme boundaries)

- Remove the top inline bulk action row under the Central filter strip so there is only one bulk action surface.
- When `selection.len() >= 1` on a live Central library, render a bottom-centered floating dock anchored inside the Central results container (`bottom: 16 px`, horizontal inset `16 px`), centered horizontally over the cards viewport so it never overlaps the main sidebar or Facet sidebar.
- Surface and elevation follow the native-glass Layer 4 contract: opaque `flyout()` fill (`alpha == 1.0` across all four chains so scrolling cards underneath never bleed through as ghost text), `1 px` `border`, `1 px` top specular inner highlight (`dialog_top_highlight`), concentric rounded corners (`radius::DIALOG` / `radius::CARD` so wrapped narrow states stay clean), and **zero outer drop shadow** (keeping centered `Dialog` as the app's sole outer shadow). The dock stops pointer events so clicks on its padding do not fall through to cards underneath.
- Controls and hierarchy (left to right):
  1. Selected count pill (`accent-text`, `tabular-nums`, localized `bulkBarSelectedCount`), whose surface is derived by compositing the active mode's **raw** `accent_wash` over `self.flyout()` (via a dedicated token helper mirroring `surface_hairline`, NOT `opaque.accent_wash.over(flyout)` which would silently preserve the `content_bg` composite `#303E38` instead of `#36443E` in dark opaque mode);
  2. `1 px` vertical divider;
  3. Primary emerald Install button with icon (`bulkBarBatchInstall` with count);
  4. Secondary Uninstall button with icon (`bulkBarBatchUninstall`);
  5. Secondary Categorize button with icon (`bulkBarOpenCategorize`), opening the Categorize drawer on the `Manual` tab;
  6. Secondary AI suggest button with icon (`bulkBarOpenAiSuggest`), opening the Categorize drawer directly on the `AI` tab;
  7. Conditional Secondary Update button (`updateSelected` with count), shown only when at least one selected skill has an available update;
  8. Destructive Delete button with icon (`bulkBarBatchDelete` with count);
  9. `1 px` vertical divider + Ghost Clear button with icon (`bulkBarClearSelection` with accessible label `bulkBarClearSelectionLabel`).
- Active AI tagging job & locking contract:
  - While an AI tagging job (`Family::Ai`) is active (which holds `CentralModel::mutating()`), keep `AI suggest` enabled on the dock in **view/cancel mode** (while Install, Uninstall, Categorize, Update, and Delete stay disabled during any mutation or projection, and Clear stays enabled).
  - Allow the Categorize drawer opener to open directly onto the `AI` tab when `Family::Ai` is active even while `mutating()` is true (still blocking manual/AI write submissions while `mutating()`).
  - In `Tags::ai()`, render the active AI job progress bar, status summary, item list, and Cancel button **before** checking `self.profile` so live progress and cancellation remain visible regardless of whether `profile` is unloaded, deferred while `mutating()`, or failed to load. When no AI job is active and `mutating()` is false, opening on the `AI` tab loads `profile` immediately as usual.
- Allow the dock content to wrap cleanly within the results container width on narrow windows (`760 x 480`, `1024 x 640` with Facets open) and high font scales (`150%`) in both English and Chinese without clipping buttons off-screen.
- Extend `CardList` with an opt-in bottom scroll clearance height (applied by Central while the floating dock is visible) so the final row of Grid cards or List rows can always scroll completely above the floating dock.
- Keep existing `central-bulk-*` debug selectors stable and add dedicated selectors for the dock container, count pill, and AI suggest action.
- Same-turn contract sync: update `DESIGN.md` (Central bulk dock placement and Layer 4 contract), `code_map.md`, and `.trellis/spec/desktop/skill-card-scenarios.md` when this slice lands.

## Testing Decisions

Tests assert only user-observable behavior: rendered geometry, visible text, painted fills, modal stacks, focus restoration, and post-action state. No new test harness is introduced; all checks extend existing seams:

- **Shared `CardList` / `SkillCard` seam** (prior art: `ui_skill_card`, `central_page`, `central_grid_inline`, `platform_page`, `collections_page`, `marketplace_page`, `skills_cli_page`, `obsidian_page`, `skill_detail`):
  - Plain click on card/row body emits `Detail` in Grid and List across all 6 detail-capable scenarios (including busy Obsidian cards via a page-level test); `ProjectCard` emits nothing.
  - Plain click while multi-selection is non-empty opens detail and leaves the selected keys unchanged.
  - `Ctrl/Cmd+click` and `Shift+click` on the card body **and directly on `skill-card-name-<key>`** in both Grid and List update selection without emitting `Detail` (respecting non-selectable rows).
  - Checkbox, primary action, disabled/busy action slot, `+` add-tag button, `...` more menu trigger, platform toggle circles (installed/uninstalled/locked/busy), and **all three `+N` platform overflow badge paths** (tested with `>= 7` platforms: enabled primary action, disabled/missing primary action, and static platform strip) never emit `Detail`.
  - Keyboard navigation, `Space`, `Enter`, `Ctrl+A`, `Esc`, and focus restoration keep passing.
- **Dialog primitive & mounted shell step-back seam** (prior art: `ui_overlay`, `workspace_step_back`, `skill_detail`, `platform_page`, `collections_page`, `obsidian_page`):
  - Merged-header centered dialog clamps to `728 x 408` (`760 x 480`), `992 x 568` (`1024 x 640`), and `1120 x 760` (`1920 x 1080`), traps focus, closes via `x` / `Esc` / backdrop, and restores focus.
  - Only one header bar renders (no duplicate `"SKILL.md Preview"` chrome); discriminator viewports `831 px` (clamped `799`) and `832 px` (clamped `800`) prove the `800 px` split threshold uses clamped dialog width (including live resize across the threshold); `Route::Skill` stays unaffected.
  - Under Mica chains, opening Skill Detail stops painting workspace children while keeping title bar and toasts painted and painting `step_back_scrim` + `step_back_surface` (migrating the two conflicting Mica assertions in `workspace_step_back`); under opaque chains, workspace and lower-modal painting stays unchanged.
  - Stacking per chain: under Mica, Update Confirmation hides Skill Detail and restores it + focus on close (workspace stays hidden until Skill Detail closes); non-step-back confirmations and Install dialog keep Skill Detail painted above the stepped-back workspace; scroll offset and multi-selection survive opening and closing Skill Detail.
  - Header quick "Install to Platform" button: enabled for non-read-only Central skills across Central, Collections, Platform, and Obsidian when Central is ready for `observed_target` (including when all global platforms are installed); temporarily disabled with tooltip while projecting, target-switching, mutating, or missing the row; hidden for read-only and non-central skills; opens `central-manage` and refreshes Installed platforms (plus Projects on `TargetKind::Local`, while SSH/WSL continue omitting Projects); real `TargetModel` state switch closes `skill-detail`, `central-manage` (with nested platform drawer/editor), and `collection-picker` cleanly without conflating same-target Platform rescans.
- **Mounted Central bulk dock seam** (prior art: `central_page`, `central_management`, `central_transfers`, `central_updates`):
  - Selecting `>= 1` card mounts the bottom floating dock centered within the Central results column and removes the old top row; clearing selection hides it.
  - Dock stays inside the results column (never overlapping sidebar or Facet panel) and wraps without clipping at `760 x 480`, `1024 x 640` with Facets open, and `150%` font scale in both languages.
  - Scrolling to the bottom of a long Central list/grid while selected places the final card completely above the dock's top edge.
  - Dock padding click blocking is verified independently of `#159` by asserting underlying card active index, focus, and control events stay unchanged paired with a same-coordinate positive control after dismissing the dock (plus zero `Detail` opening after `#159` + `#162` merge).
  - Clicking Install, Uninstall, Categorize (Manual tab), AI suggest (AI tab with profile load, missing/failed profile handling, and active AI job view/cancel while `mutating()` is true), conditional Update, Delete, and Clear executes each full workflow.
- **Static design, drift, shadow & contrast seams** (prior art: `design_drift`, `contrast`, `style_guard`, `theme::tokens::tests`):
  - New size tokens (`DETAIL_DIALOG_W`, `DETAIL_DIALOG_H`, and bulk dock clearance tokens if added) match `DESIGN.md` with zero drift.
  - Token unit tests assert exact RGB equality for `surface_hairline(step_back_ground())` and the count pill surface (`raw accent_wash over flyout()`, e.g. `#36443E` in dark opaque) plus `alpha == 1.0` in opaque chains.
  - Four-chain WCAG 2.2 AA contrast suite covers all text roles (`>= 4.5:1`) and control edges (`>= 3.0:1`) on Skill Detail step-back surfaces (`card-bg` over `step_back_ground()`) and the bottom floating bulk dock (`flyout`, count pill, primary/secondary/destructive/ghost controls).
  - Dedicated floating-dock regression check verifies zero outer drop shadow (distinguishing outer shadows from inset focus rings and legal centered `Dialog` shadows), alongside `style_guard`.
- **Native Windows 11 visual verification** (final `ready-for-human` ticket): Windows 11 at 125% DPI, `{Light, Dark} x {Mica, Opaque} x {1280 x 800, 1920 x 1080, 2560 x 1440}` (verifying clamped logical sizes per viewport: `992 x 568` at `1280 x 800`, `1120 x 760` at `1920 x 1080` and `2560 x 1440`), EN/ZH, `80%` / `150%` font scale, recording OS build, maximized WorkingArea vs full screen, and `DWMWA_SYSTEMBACKDROP_TYPE` readback against the two original screenshots.

## Out of Scope

- Element-level backdrop blur, a forked or patched GPUI, blurring a captured workspace snapshot, or synthesized wallpaper tint.
- Converting Marketplace, Skills CLI, or non-central Obsidian preview drawers into centered modals.
- Opting `central-manage` (Install / Uninstall / Delete) or the Categorize drawer into `step_back()` (they keep workspace context visible).
- Adding a bottom floating bulk dock to Platform or Skills CLI pages (they keep their existing transfer rail and toolbar).
- Adding outer drop shadows to the bottom floating bulk dock or skill cards.
- Changing the standalone `Route::Skill` full-page layout.
- Adding remote (SSH/WSL) reverse project-index lookups or changing database schemas / core IPC contracts.
- Running a new real-device glass material prototype (2.4 UC-06 already selected Candidate B on real hardware).

## Further Notes

- `SD-01` (whole-card click) and `SD-04` (bottom floating bulk dock) are logically independent and runnable in Wave 1, though both make small, clean additions to the shared `CardList` boundary; merge cleanly if developed in parallel worktrees.
- Localized copy for the bottom floating bulk dock (`bulkBar*` keys) already exists in both `en.json` and `zh.json`; verify alignment and keep any new labels routed through both locale files.
- Each implementation ticket updates its own affected long-lived docs (`DESIGN.md`, `code_map.md`, `.trellis/spec/desktop/`) in the same turn per `AGENTS.md`; `#163` performs post-merge consistency verification and records real-device evidence.
- Keep every production Rust file under the 800-line cap, keep `just ci` green per ticket, and avoid U+2014 em dashes in UI copy and documentation.
