# SkillPort 2.5：技能卡片整卡点击、居中原生玻璃详情弹窗与底部悬浮批量栏

> 状态：已确认并发布到 GitHub（2026-12-22，经两轮 Grilling、测试接缝与工单拆分确认）
> GitHub 父 Spec Issue：[bahayonghang/skillsport#158](https://github.com/bahayonghang/skillsport/issues/158)
> 配套文档：[`tickets.md`](tickets.md)（5 张 Tracer-Bullet 工单）· [`DESIGN.md`](../../../DESIGN.md)（原生玻璃设计契约）· [`../2.4-update-center-glass-density/spec.md`](../2.4-update-center-glass-density/spec.md)（2.4 已验证的工作区退场 Mica 玻璃契约）
> 依据：两张 Windows 11 深色 Mica 实机截图（右侧不透明 `SKILL.md Preview` 抽屉、中央技能多选后底部空白）、2.4 候选 B 真机材质结论与 1.x Tauri 源码对照。

## Problem Statement

SkillPort 2.0–2.4 完成了原生 GPUI 迁移、中央技能网格卡片改版与更新中心原生 Mica 玻璃落地，但日常高频的「看详情 + 多选批装」主路径上仍存在四处明显的交互与视觉断层：

1. **点击整张技能卡片无法打开详情**：在中央技能页（以及其他技能列表/网格页）中，用户自然地点击整张卡片方框来查看 `SKILL.md` 详情，但当前普通左键点击卡片空白区只会切换键盘焦点，必须精准点中左上角标题文字或按回车才能弹出详情，大尺寸网格卡片的点击命中体验割裂。
2. **技能详情停留在右侧且出现双标题栏**：当前技能详情以右侧贴边抽屉展示，占用右半侧区域割裂阅读焦点；外层抽屉栏显示「SKILL.md Preview」加关闭按钮，内层正文顶部又绘制一套技能名与副标题页头，形成双标题栏浪费垂直空间。同时，详情双栏/单栏折叠按整个窗口宽度而非容器实宽判定，窗口较窄时容易挤压阅读区。
3. **技能详情完全没有毛玻璃效果**：右侧抽屉表面固定使用四链不透明的浮层实色填充，在 Windows 11 Mica 主题下呈现一块突兀的纯灰平板，与侧边栏、内容画布以及 2.4 更新中心的原生 Mica 玻璃观感不一致。
4. **选中卡片后缺失 1.x 底部悬浮批量操作条**：在 1.x Tauri 版本中，勾选至少一项中央技能后，列表底部会居中浮现胶囊形态的批量操作条（显示已选数量、主色批量安装、批量卸载、打标签、AI 建议直达入口、危险红批量删除与取消选择）。2.0 将批量操作移至筛选栏正下方作为平铺次级按钮行，既没有主次色彩层级、计数徽章与 AI 建议直达入口，用户在网格中下方勾选卡片时底部也一片空白，难以顺手完成批量安装。

## Solution

延续 2.0–2.4 的原生玻璃工作台基线：只使用操作系统原生 Mica / Mica Alt 材质，不引入元素级背景模糊，不修改或分叉 GPUI，保留四链不透明降级（`alpha == 1.0`）与 WCAG 2.2 AA 对比度门禁。

- **全站统一整卡点击打开详情**：所有提供详情视图的技能卡片场景（Central、Platform、Collections、Marketplace、Skills CLI、Obsidian）在 Grid 与 List 双视图下，普通左键点击卡片非控件区域均直接打开详情，并展示指针手势；已有选中项时普通单击仍打开详情且保持既有勾选不变。勾选框、`Ctrl`/`Shift` 多选、卡片内所有按钮（含禁用/忙碌态操作位）、快捷加标签按钮、平台安装圆点、`+N` 徽章与更多菜单均独立响应并阻断冒泡。无详情的 Project 卡片保持现状。
- **共享技能详情升级为 1120 x 760 居中原生玻璃弹窗**：Central、Collections、Platform 与已入中央库的 Obsidian 共用的技能详情入口，由右侧不透明抽屉改为居中固定高度、视口夹紧的模态弹窗，直接复用 2.4 真机选定的工作区退场 Mica 玻璃方案（候选 B：遮罩 0.12、弹体 0.60、无内部压暗阴影、背景透出约 35% 且零重影，内部卡片改用按表面合成的 1 px 描边，不透明链保持实心）。合并外层与内层双标题栏为单顶栏，直接呈现技能名、截断副标题、面向非只读中央技能的快捷「安装到平台」按钮（即便所有全局平台已装仍可点开以支持安装到项目目录）与关闭按钮，支持遮罩、`Esc` 与关闭按钮退出。独立历史页 `Route::Skill` 保持完整页形态不变。
- **中央技能页补回底部悬浮胶囊批量操作条**：移除当前位于筛选条下方的平铺批量行，在中央技能结果区底部居中浮现 1.x 风格批量操作栏。遵循原生玻璃无元素级模糊与无额外外阴影契约，采用 Layer 4 不透明浮层底色加 1 px 描边与顶部 1 px 镜面高光，杜绝滚动卡片文字穿透重影；浮条可见时为卡片列表底部追加安全留白，确保末行卡片可完整滚出不被遮挡。栏内提供已选计数胶囊、主色批量安装、卸载、打标签、AI 建议（直达分类抽屉 AI 页）、条件批量更新、危险红删除与清除选择。

## User Stories

1. As a user browsing Central Skills in Grid view, I want clicking anywhere on a skill card outside its inline controls to open the skill detail modal, so that I do not have to aim at the title text.
2. As a user browsing Central Skills in List view, I want clicking anywhere on a row outside its checkbox and action controls to open the skill detail modal, so that Grid and List interactions feel consistent.
3. As a user browsing Platform, Collections, Marketplace, Skills CLI, or Obsidian cards, I want plain clicking a card body to open that page's detail view in both Grid and List views, so that skill cards behave uniformly across the app.
4. As a user viewing Project skills, which have no detail view, I want plain clicking a card to keep activating focus without errors or unintended actions, so that non-detail scenarios stay safe.
5. As a user who has already checked several skills for a batch action, I want plain clicking another card body to open its detail modal while preserving my current multi-selection, so that I can inspect a skill before installing or deleting without losing my selections.
6. As a user selecting multiple skills, I want clicking a checkbox, `Ctrl+clicking`, or `Shift+clicking` a card to update selection without opening the detail modal, so that batch selection stays fast and accurate.
7. As a user interacting with controls inside a card, I want clicking the `+` install action, `...` more menu, disabled or busy action buttons, the `+` quick add-tag button, platform toggle circles (installed, uninstalled, locked, or busy), or the `+N` platform badge to run only that control and never also open the detail modal, so that inline actions never collide with whole-card opening.
8. As a keyboard user, I want arrow navigation, `Home`/`End`, `Space`, `Shift+Space`, `Enter`, `Ctrl+A`, `Esc`, and focus return after closing detail to keep working as before, so that keyboard workflows do not regress.
9. As a user opening skill detail from Central, Collections, Platform, or a Central-linked Obsidian skill, I want it to open as a centered modal dialog instead of a right-edge drawer, so that reading `SKILL.md` stays centered in my field of view.
10. As a user reading a wide Markdown table or long prompt in the detail modal, I want the modal to size up to `1120 x 760 px` and clamp cleanly to smaller viewports, so that content has generous reading room without overflowing small windows.
11. As a user looking at the top of the detail modal, I want one merged header bar showing the skill name, brief description, quick install action, and close button instead of a redundant `"SKILL.md Preview"` bar stacked above a second page header, so that vertical space goes to content.
12. As a user opening the detail modal on a narrow window where the clamped dialog width drops below `800 px`, I want the right inspector to fold into a fourth `Metadata` tab based on the dialog width rather than the full window width, so that the reading pane never gets squeezed.
13. As a user on Windows 11 with Mica enabled, I want the skill detail modal to pick up my desktop's Mica material tint with zero ghost text behind it, so that it matches the sidebar, pages, and Update Center.
14. As a user switching between light and dark themes or toggling Solid, High Contrast, or Reduce Transparency, I want the skill detail modal to stay legible across all four token chains and fall back cleanly to opaque surfaces when required, so that accessibility guarantees never break.
15. As a user inspecting cards inside the detail modal in dark opaque mode, I want the reader card and inspector section outlines to remain clearly visible against the dialog fill, so that sections stay visually structured.
16. As a user closing the skill detail modal via the close button, `Esc`, or clicking the backdrop, I want my underlying page to return immediately at the exact same scroll position, multi-selection, and keyboard focus, so that I never lose my place.
17. As a user triggering an update confirmation from inside the skill detail modal, I want Update Center to step cleanly in front while hiding the detail modal beneath it, and return me to the detail modal with restored focus when Update Center closes, so that nested step-back modals never produce ghost text.
18. As a user opening a small confirmation or picker from inside the skill detail modal (uninstall platform, overwrite agent note, add to collections, or install dialog), I want the detail modal to stay visible behind that small dialog while the workspace remains stepped back, so that I keep context for the confirmation.
19. As a user switching deployment targets while the skill detail modal or any nested modal opened from it is open, I want all of them to close together cleanly, so that stale target data cannot be mutated.
20. As a user inspecting any non-read-only Central skill from Central, Collections, Platform, or Obsidian, I want a quick "Install to Platform" button in the detail modal header, so that I can launch the full platform/project install dialog without closing detail first.
21. As a user whose Central skill is already installed on every enabled global platform, I want the header "Install to Platform" button to remain clickable, so that I can still install the skill into a local or remote project directory.
22. As a user inspecting a read-only skill or a standalone non-central platform skill, I want the header "Install to Platform" button to be hidden, so that unsupported actions are not offered.
23. As a user who finishes installing a skill from the detail modal's header install button, I want the open detail modal's Installed platforms and Projects sections to refresh automatically, so that I immediately see the new installation state.
24. As a user navigating via the standalone `Route::Skill` history route, I want the full-page reader with its back button and `980 px` layout to remain intact, so that direct route navigation does not break.
25. As a user selecting one or more skills in Central Skills, I want a centered floating capsule bulk action bar to appear at the bottom of the Central results area while the old top flat bulk row is removed, so that batch actions sit right where I am working without duplicate bars.
26. As a user scrolling through Central Skills while the bottom floating bulk bar is visible, I want the bar to stay opaque with crisp hairline contrast and zero ghost text from scrolling cards underneath, so that its labels stay easy to read.
27. As a user scrolling to the very bottom of Central Skills while the floating bulk bar is open, I want extra bottom clearance in the list so that the last row of Grid cards or List rows can scroll completely above the bar, so that no card action or platform toggle is permanently blocked.
28. As a user using the bottom floating bulk bar, I want a clear visual hierarchy: selected count badge, primary emerald Install button, Uninstall, Categorize, direct AI suggest button, conditional Update button when selected skills have updates, destructive Delete button, and Clear selection, so that the main install action stands out immediately.
29. As a user clicking "AI suggest" on the bottom floating bulk bar, I want the Categorize drawer to open directly on its AI tab and load the AI profile (or show an active AI job's progress and cancel control), so that AI tagging selected skills takes one click instead of two.
30. As a user on a narrow window (`760 x 480` or `1024 x 640` with Facets open) or at `80%` to `150%` font scale in English or Chinese, I want the bottom floating bulk bar to stay within the Central results column and wrap cleanly without clipping or overlapping the sidebars, so that every batch action stays reachable.

## Implementation Decisions

### 1. Whole-card click & event propagation isolation (shared card list, card renderer, button, and menu boundaries)

- Plain left-click on a card root (neither `Shift` nor secondary `Ctrl`/`Cmd` modifier) activates focus on that card and, when the card's render model defines a `detail` action, immediately emits that `detail` action.
- `Shift+click` and secondary+click continue to extend or toggle multi-selection and activate focus without emitting `detail`.
- Plain left-click never mutates or clears existing multi-selection, even when one or more items are already selected.
- When a card model defines `detail`, the card root uses pointer cursor affordance in both Grid and List presentations. The card title retains its link role, accessible name, and accent hover color; because clicking the title stops propagation before emitting `detail`, clicking the title emits `detail` once rather than twice.
- Every nested control and non-detail control region inside a card must stop click propagation before it reaches the card root:
  - selection checkbox;
  - enabled action buttons and the quick `+` add-tag button;
  - disabled or busy action buttons (or their action slot containers, since disabled buttons do not attach a click listener);
  - the `More` overflow menu trigger;
  - all platform toggle buttons in the grid footer (installed, uninstalled, locked, and busy) and the `+N` platform overflow badge.
- `ProjectCard` has no `detail` action, so plain click only activates focus.
- Keyboard navigation (`Up`/`Down`/`Left`/`Right`/`Home`/`End`), selection (`Space`, `Shift+Space`, `Ctrl+A`, `Esc`), `Enter` to open detail, and focus return after modal dismissal remain unchanged.

### 2. Centered Skill Detail modal shell & single merged header (dialog primitive, size tokens, and detail view boundaries)

- Extend the centered `Dialog` primitive with an opt-in custom/merged header mode (`fixed_height()` compatible) so a hosted view can render a single integrated top header bar while reusing all centered dialog mechanics: viewport clamping, `step_back()`, `dismiss_on_backdrop()`, top `1 px` specular highlight, border, focus trap, `Esc` dismissal, `lock_while`, and focus restoration. Existing `Dialog::new`, `Dialog::closable`, and `Dialog::fixed_height` callers keep their exact layout and Tab order.
- Introduce dedicated size tokens for the Skill Detail modal: width `1120 px` and height `760 px`, registered in the design contract size mapping and verified by drift tests. Size clamping uses the shared viewport clamp formula (`728 x 408` at `760 x 480`, `992 x 568` at `1024 x 640`, `1120 x 760` at `1920 x 1080`).
- Switch both shared detail entry points (standard and platform-observed) from right-edge `Sheet` to centered fixed-height `Dialog` with `step_back()`, `dismiss_on_backdrop()`, and the merged header mode, preserving the `skill-detail` modal key and platform-rescan observation behavior.
- The single merged header bar (aligned to the `52 px` dialog header height with a `1 px` bottom divider) renders:
  - in Loading state: localized loading label + close `x` icon button;
  - in Failed state: localized preview fallback title + close `x` icon button (with Retry inside the body);
  - in Ready state: skill name (`Title` role, single-line truncated with tooltip), optional single-line truncated description subtitle (with tooltip), optional quick "Install to Platform" button on the right, and the close `x` icon button (keeping the `dialog-close` selector and localized accessible name).
- Remove the redundant `"SKILL.md Preview"` outer header strip from the modal presentation.
- In modal mode, the detail view fills the clamped modal width (removing the `980 px` inner max-width cap, which stays scoped to the standalone `Route::Skill` route) and evaluates the `800 px` split-column threshold against the clamped dialog width rather than the full window viewport width. The left document area (tabs + Markdown / Raw Source / AI Explanation) and right `304 px` inspector scroll independently inside the fixed-height body.
- Standalone `Route::Skill` keeps its page header, back button, `980 px` reading width, and page borders unchanged.

### 3. Native Mica glass via 2.4 workspace step-back (detail view, overlay layer, and theme boundaries)

- The centered Skill Detail modal opts into the exact 2.4 Candidate B `step_back()` contract without changing any shared token values:
  - Under Mica chains, everything below the title bar steps back from painting while Skill Detail is open (staying mounted so scroll offsets, selections, and background tasks survive); title bar and toasts remain painted; scrim uses `step_back_scrim` (`0.12`), modal fill uses `step_back_surface` (`0.60`), and interior drop shadow is omitted (`step_back_shadow == None`), yielding ~35.2% backdrop share and zero ghost text.
  - Under opaque, High Contrast, reduced-transparency, or unsupported OS chains, workspace painting and solid opaque surfaces remain identical to existing opaque dialogs.
- Inside the modal presentation, the document reader surface and every inspector section card use `surface_hairline(step_back_ground())` for their `1 px` outline instead of plain `border`, ensuring clear card boundaries in dark opaque mode while meeting `>= 4.5:1` contrast across all four token chains.
- Modal stacking relies on the existing topmost step-back index rule in the overlay layer:
  - Opening Update Confirmation (`step_back()`) from inside Skill Detail hides Skill Detail (`index < topmost step_back`) and restores Skill Detail plus focus when Update Confirmation closes;
  - Opening any non-step-back dialog from inside Skill Detail (uninstall platform confirmation, overwrite agent note confirmation, collection picker, or install dialog) keeps Skill Detail painted above the stepped-back workspace and restores focus to Skill Detail on close;
  - Closing Skill Detail immediately restores workspace painting, scroll offsets, multi-selection, and trigger focus with no whole-surface opacity fade.
- Update the design contract's step-back exception clause to document Skill Detail modal alongside Update Center as opt-in step-back dialogs.

### 4. Header quick "Install to Platform" action & cross-page sync (detail view, Central model, and Central page boundaries)

- Show a compact primary "Install to Platform" button in the ready Skill Detail modal header whenever `skill.is_central && !skill.is_read_only`, regardless of whether the modal was opened from Central, Collections, Platform, or Obsidian, and even if every enabled global platform already has the skill installed (so installing into a project directory remains directly accessible).
- Omit the button while loading/failed, for read-only skills, and for non-central standalone platform skills. Disable it while a Central mutation is already running.
- Clicking the button dispatches an install-request event through the shared Central model boundary (mirroring the existing update-confirmation request path) handled by the retained Central page, opening the standard Install dialog (`central-manage`) for that single skill on the active target stacked above Skill Detail.
- Subscribe `SkillDetailView` to Central management completion events so that when a write finishes with `succeeded > 0`, the open detail view automatically reloads and reflects updated Installed platforms and Projects.
- Extend target-switch teardown (`close_for_target_switch`) so switching targets closes `central-manage` and the collection picker in addition to existing detail confirmations and `skill-detail`.

### 5. Central Skills bottom floating capsule bulk action dock (Central shell, card list, Categorize drawer, and theme boundaries)

- Remove the top inline bulk action row under the Central filter strip so there is only one bulk action surface.
- When `selection.len() >= 1` on a live Central library, render a bottom-centered floating dock anchored inside the Central results container (`bottom: 16 px`, horizontal inset `16 px`), centered horizontally over the cards viewport so it never overlaps the main sidebar or Facet sidebar.
- Surface and elevation follow the native-glass Layer 4 contract: opaque `flyout()` fill (`alpha == 1.0` across all four chains so scrolling cards underneath never bleed through as ghost text), `1 px` `border`, `1 px` top specular inner highlight (`dialog_top_highlight`), rounded pill/dialog geometry (`radius::DIALOG` / `radius::CARD` so wrapped narrow states keep clean concentric corners), and **zero outer drop shadow** (keeping centered `Dialog` as the app's sole outer shadow). The dock stops pointer events so clicks on its padding do not fall through to cards underneath.
- Controls and hierarchy (left to right):
  1. Selected count pill (`accent-wash` pre-composited onto `flyout` so opaque/Mica both stay `alpha == 1.0` without double-darkening + `accent-text`, `tabular-nums`, localized `bulkBarSelectedCount`);
  2. `1 px` vertical divider;
  3. Primary emerald Install button with icon (`bulkBarBatchInstall` with count);
  4. Secondary Uninstall button with icon (`bulkBarBatchUninstall`);
  5. Secondary Categorize button with icon (`bulkBarOpenCategorize`), opening the Categorize drawer on the `Manual` tab;
  6. Secondary AI suggest button with icon (`bulkBarOpenAiSuggest`), opening the Categorize drawer directly on the `AI` tab and immediately loading the AI profile (or showing live AI tagging progress and Cancel if an AI job is already active);
  7. Conditional Secondary Update button (`updateSelected` with count), shown only when at least one selected skill has an available update;
  8. Destructive Delete button with icon (`bulkBarBatchDelete` with count);
  9. `1 px` vertical divider + Ghost Clear button with icon (`bulkBarClearSelection` with accessible label `bulkBarClearSelectionLabel`).
- Mutating dock buttons disable while projection or a Central mutation is running; Clear remains enabled.
- Allow the dock content to wrap cleanly within the results container width on narrow windows (`760 x 480`, `1024 x 640` with Facets open) and high font scales (`150%`) in both English and Chinese without clipping buttons off-screen.
- Extend `CardList` with an opt-in bottom scroll clearance height (applied by Central while the floating dock is visible) so the final row of Grid cards or List rows can always scroll completely above the floating dock.
- Keep existing `central-bulk-*` debug selectors stable and add dedicated selectors for the dock container, count pill, and AI suggest action.

## Testing Decisions

Tests assert only user-observable behavior: rendered geometry, visible text, painted fills, modal stacks, focus restoration, and post-action state. No new test harness is introduced; all checks extend existing seams:

- **Shared `CardList` / `SkillCard` seam** (prior art: `ui_skill_card`, `central_page`, `central_grid_inline`, `platform_page`, `collections_page`, `marketplace_page`, `skills_cli_page`, `obsidian_page`, `skill_detail`):
  - Plain click on card/row body emits `Detail` in Grid and List across all 6 detail-capable scenarios; `ProjectCard` emits nothing.
  - Plain click while multi-selection is non-empty opens detail and leaves the selected keys unchanged.
  - Checkbox, `Ctrl+click`, `Shift+click`, primary action, disabled/busy action slot, `+` add-tag button, `...` more menu trigger, platform toggle circles (installed/uninstalled/locked/busy), and `+N` badge never emit `Detail`.
  - Keyboard navigation, `Space`, `Enter`, `Ctrl+A`, `Esc`, and focus restoration keep passing.
- **Dialog primitive & mounted shell step-back seam** (prior art: `ui_overlay`, `workspace_step_back`, `skill_detail`, `platform_page`, `collections_page`, `obsidian_page`):
  - Merged-header centered dialog clamps to `728 x 408` (`760 x 480`), `992 x 568` (`1024 x 640`), and `1120 x 760` (`1920 x 1080`), traps focus, closes via `x` / `Esc` / backdrop, and restores focus.
  - Only one header bar renders (no duplicate `"SKILL.md Preview"` chrome), split layout switches to the 4th `Metadata` tab when clamped dialog width `< 800 px`, and `Route::Skill` stays unaffected.
  - Under Mica chains, opening Skill Detail stops painting workspace children while keeping title bar and toasts painted and painting `step_back_scrim` + `step_back_surface` (not opaque `flyout` or shared `scrim`); under opaque chains, workspace painting stays unchanged.
  - Stacking: Update Confirmation opened from Skill Detail hides Skill Detail and restores it + focus on close; small confirmations and Install dialog opened from Skill Detail keep Skill Detail visible above the stepped-back workspace; scroll offset and multi-selection survive opening and closing Skill Detail.
  - Header quick "Install to Platform" button appears for non-read-only Central skills across Central, Collections, Platform, and Obsidian (including when all global platforms are installed), hides for read-only and non-central skills, opens `central-manage`, refreshes detail after successful install, and closes together with Skill Detail on target switch.
- **Mounted Central bulk dock seam** (prior art: `central_page`, `central_management`, `central_transfers`, `central_updates`):
  - Selecting `>= 1` card mounts the bottom floating dock centered within the Central results column and removes the old top row; clearing selection hides it.
  - Dock stays inside the results column (never overlapping sidebar or Facet panel) and wraps without clipping at `760 x 480`, `1024 x 640` with Facets open, and `150%` font scale in both languages.
  - Scrolling to the bottom of a long Central list/grid while selected places the final card completely above the dock's top edge.
  - Clicking Install, Uninstall, Categorize (Manual tab), AI suggest (AI tab with immediate profile load or active job progress), conditional Update, Delete, and Clear executes each full workflow.
- **Static design, drift & contrast seams** (prior art: `design_drift`, `contrast`, `style_guard`, `theme::tokens::tests`):
  - New size tokens (`DETAIL_DIALOG_W`, `DETAIL_DIALOG_H`, and bulk dock clearance tokens if added) match `DESIGN.md` with zero drift.
  - Four-chain WCAG 2.2 AA contrast suite covers Skill Detail step-back surfaces (`card-bg` + `surface_hairline(step_back_ground())`) and the bottom floating bulk dock (`flyout` surface, count pill `accent-wash` over `flyout`, primary/secondary/destructive/ghost controls) `>= 4.5:1`.
  - `style_guard` passes with no raw color/pixel literals and no unauthorized outer shadows.
- **Native Windows 11 visual verification** (final `ready-for-human` ticket): Windows 11 at 125% DPI, `{Light, Dark} x {Mica, Opaque} x {1280 x 800, 1920 x 1080, 2560 x 1440}`, EN/ZH, `80%` / `150%` font scale, recording OS build and `DWMWA_SYSTEMBACKDROP_TYPE` readback and directly comparing against the two original screenshots.

## Out of Scope

- Element-level backdrop blur, a forked or patched GPUI, blurring a captured workspace snapshot, or synthesized wallpaper tint.
- Converting Marketplace, Skills CLI, or non-central Obsidian preview drawers into centered modals.
- Opting `central-manage` (Install / Uninstall / Delete) or the Categorize drawer into `step_back()` (they keep workspace context visible).
- Adding a bottom floating bulk dock to Platform or Skills CLI pages (they keep their existing transfer rail and toolbar).
- Adding outer drop shadows to the bottom floating bulk dock or skill cards.
- Changing the standalone `Route::Skill` full-page layout.
- Running a new real-device glass material prototype (2.4 UC-06 already selected Candidate B on real hardware).
- Changing database schemas, persistence formats, or core IPC contracts.

## Further Notes

- `SD-01` (whole-card click) and `SD-04` (bottom floating bulk dock) are logically independent and runnable in Wave 1, though both make small, clean additions to the shared `CardList` boundary; merge cleanly if developed in parallel worktrees.
- Localized copy for the bottom floating bulk dock (`bulkBar*` keys) already exists in both `en.json` and `zh.json`; verify alignment and keep any new labels routed through both locale files.
- Keep every production Rust file under the 800-line cap, keep `just ci` green per ticket, and avoid U+2014 em dashes in UI copy and documentation.
