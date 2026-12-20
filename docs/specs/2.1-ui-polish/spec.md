# SkillPort 2.1：GPUI 界面视觉、排版、字体与滚动体验优化规格

> 状态：已确认，待实施（2026-12-16）
> GitHub 父 Spec Issue：[bahayonghang/skillsport#129](https://github.com/bahayonghang/skillsport/issues/129)
> 配套文档：[`tickets.md`](tickets.md)（7 张 Tracer-Bullet 工单）· [`DESIGN.md`](../../../DESIGN.md)（2.0 原生玻璃设计契约）· [`DESIGN-1.x-light-glass.md`](../../design/DESIGN-1.x-light-glass.md)（1.x 原版设计参考）

## Problem Statement

SkillPort 2.0 已完成向原生 GPUI 桌面端的迁移，但在 Windows 高分辨率与日常高频使用场景中，当前界面存在五项影响可用性与视觉质感的明显落差：

1. **设置页右侧存在大片空白，排版失衡**：Settings 详情列被固定为左对齐窄栏（980 px 上限），在 1920x1080、2560x1440 等宽屏显示器上右侧留下 30% 至 38% 的死白空洞；Appearance 及其他五个设置子页在宽屏下呈单列堆叠，空间利用率低、视觉重心偏左。
2. **字体设置无法浏览和选择系统已安装字体**：Appearance 的界面字体与回退字体目前仅为手动文本输入框配「Apply」与「Use system font」按钮，用户无法查看本机已安装字体列表并点选；同时后台仅使用 Win32 GDI 枚举做缺失校验，存在 31 字符截断、字重拆分假名以及与 GPUI 实际 DirectWrite / CoreText / Fontconfig 渲染解析不一致的风险。
3. **首页（Dashboard）滚动不丝滑，体感低于 60 fps**：在 Windows 上普通鼠标滚轮触发离散行步进时，首页直接单帧瞬移大段位移，缺少平滑插值过渡，体感呈低帧率跳格；同时滚动期间页面缺乏派生投影缓存与滚轮节流保护，重复触发全页重建、时间戳解析与图表重绘。
4. **中央技能界面（Central Skills）卡片布局与质感远逊于 1.x 原版**：当前网格卡片过窄过矮（260 px 最小宽、无列数上限导致宽屏塞入 5 列、112 px 固定高度、12 px 间距），标题与来源标签挤在同一行导致双双截断，描述仅 2 行，缺少独立标签行与底栏分隔线，底部仅以 16 px 单字母灰框代替真实平台品牌图标，且无法在卡片上直接切换平台安装态或快捷加标签；左侧 Facet 面板缺少独立圆角容器包裹，页头主次操作层级偏弱。
5. **首页（Dashboard）信息层级与布局未还原 1.x 原版设计**：原版 Tauri 1.x 首页将标题、内联扫描状态与三连操作整合在顶部，以 6 联大数字 StatTile 呈现 Work queues，以约 1.25 : 0.85 非对称双栏呈现 Readiness（独立评分瓷砖 + 4 条堆叠进度轨）与 Enabled platforms（真实圆形平台品牌图标 + 路径 + 进度条 + 计数 + 箭头），并配大号数字 Activity 头部与柔和圆角空态容器。当前 GPUI 首页将页头拆散、Work queues 退化为 4 个扁平按钮、缺失品牌图标与大数字层级。

## Solution

以 SkillPort 2.0 原生玻璃工作台（`style:native-glass`：Windows 11 Mica / Mica Alt + 无条件不透明降级 + 四链 WCAG 2.2 AA 对比度门禁）为材质基线，系统性吸收 Tauri 1.1.0 的成熟布局比例、大数字 StatTile、真实平台品牌图标与更温润的圆角阶梯（例如卡片 12 px、内嵌瓷砖 8 px、胶囊 999 px），在不引入元素级 CSS 模糊、合成渐变光斑或卡片外阴影光晕的前提下，一次性解决上述五项体验与质感问题：

- **设计契约与视觉基建统一升级**：在单一设计契约与 Rust token / 组件层登记借用的 1.x 布局与圆角属性，新增 `StatTile` 基础原语，引入 1.x 真实平台品牌图标（PNG 与 SVG 经 `AppAssets` 统一打包加载，未知平台保留回退图标），并同步用于侧边栏、Dashboard 与 Central 卡片。
- **可搜索系统字体选择器**：以 GPUI `TextSystem::all_font_names()` 为已安装字体真源（跨 Windows / macOS / Linux 均与实际渲染引擎严格一致），在 Windows 上补充 DirectWrite 双语（`en-US` 与本地化名称）别名索引；基于 `gpui-base::Combobox` 在 `ui` 层封装不透明、无阴影、支持虚拟滚动的 `FontPicker`，点选即刻生效，同时保留自定义名称输入、旧 GDI 名称兼容提示、一键恢复系统字体与中英数对照 Specimen 预览。
- **设置页宽屏自适应与六子页均衡重排**：移除 980 px 贴左死白，改为自适应居中容器（超宽屏上限约 1280 px 居中，中等屏流式展开），在内容区宽度 >= 1080 px 时启用平衡双列卡片网格或右侧常驻实时外观预览面板，在 < 1080 px 自动折回单列，在 <= 760 px 保持 52 px 图标 rail 收起与 < 120 px 标签换行规则；同步重排全部六个设置子页。
- **通用平滑滚轮与首页滚动性能优化**：在 `ui` 层构建 `SmoothScroll` 封装（绑定 `ScrollHandle` 与滚动条浮层），对离散指针滚轮事件施加 120 至 160 ms 阻尼平滑插值以呈现 60/120 Hz 流畅滚动，对触控板精确像素滚动直通零延迟，误差低于 0.5 px 时立即停止动画帧以严守空闲 0 帧红线，减动效模式下瞬切；同时缓存 Dashboard 派生视图投影与格式化时间戳，消除滚动期无效 CPU 重算与图表多余重绘。
- **Dashboard 首页还原原版布局与层级**：严格保留既有首页数据契约与独立面板重试能力，重建一体化顶部状态操作条、6 联大数字 StatTile 工作队列、1.25 : 0.85 非对称 Readiness 与带品牌图标的 Enabled platforms、大号 Activity 头部与柔和内嵌 Top tags / Logs / Skills CLI 面板。
- **Central Skills 卡片质感与内联快捷交互还原**：将网格卡片升级为最小宽 320 px、最多 4 列、20 px 间距、16 px 内边距、随字号缩放的宽松高度；确立四层卡片结构（勾选框 + 完整可读标题 + 悬停/聚焦操作；3 行描述；独立标签行与 `+` 快捷加标签入口；1 px 顶分隔底栏，左侧仓库色点与来源名，右侧可点击一键切换安装/卸载的圆形真实平台品牌图标）；将左侧 Facet 面板包裹在独立圆角表面容器内并强化「收起全部分组」与页头主次按钮层级，完整保留 List 视图、多选与键盘导航。

## User Stories

1. As a desktop user on a 1920x1080 or 2560x1440 monitor, I want the Settings page detail area to use horizontal space evenly without a wide dead band on the right, so that Settings feels cohesive with Dashboard and Central Skills.
2. As a desktop user in Settings Appearance on a wide screen, I want compact setting cards and live appearance preview to arrange into a balanced two-column layout, so that I can scan controls without long horizontal eye travel.
3. As a desktop user resizing the window to a narrow half-screen, I want Settings to collapse cleanly to a single column below 1080 px and to an icon-only rail below 760 px with no horizontal overflow or clipped titles, so that every setting remains usable at any window width.
4. As a desktop user across Connections, Platform Management, Integrations, Skill Sources, and Help & About, I want all six Settings sub-pages to share the same wide-screen balance and search-jump centering behavior, so that no sub-page feels cramped or lopsided.
5. As a user customizing interface or fallback typography, I want to open a searchable dropdown listing all installed system fonts instead of memorizing exact family names, so that I can browse and pick a font effortlessly.
6. As a bilingual Chinese and English user on Windows, I want to search installed fonts by either their English DirectWrite family name or their localized Chinese display name, so that I can find fonts regardless of app language.
7. As a user selecting a font from the picker, I want the choice to apply immediately and always render accurately in GPUI without silent fallback caused by GDI truncation or fake weight-split names, so that what I pick is what I see.
8. As a user with an existing saved custom or legacy GDI font name that cannot be resolved, I want a clear non-blocking warning and a one-click reset to the system font, so that I understand why the system fallback is active and can recover quickly.
9. As a user previewing typography changes, I want the Specimen preview to show English letters, Chinese characters, tabular numerals, and monospace code together, so that I can verify both interface and fallback fonts at once.
10. As a user with hundreds of installed fonts, I want the font picker popover to scroll smoothly using virtualization and full keyboard navigation (Up/Down/Home/End/Enter/Esc), so that opening or filtering the list never lags.
11. As a Windows mouse-wheel user scrolling Dashboard, I want vertical scrolling to glide smoothly at display refresh rate (60/120 Hz) with a visible scrollbar instead of jumping in coarse steps, so that browsing the home screen feels native and fluid.
12. As a laptop touchpad user, I want precise pixel scroll gestures to pass through immediately without double-smoothing or latency, so that touchpad scrolling stays crisp.
13. As a user with system Reduced Motion enabled, I want scroll interpolation to snap immediately to the target offset, so that the app respects my accessibility preferences.
14. As a battery-conscious desktop user, I want smooth scrolling to stop scheduling animation frames as soon as motion settles so idle windows emit zero frames over 60 seconds, so that SkillPort consumes no background GPU/CPU while idle.
15. As a power user viewing Central Skills in Grid mode, I want cards sized at 320 px minimum width (up to 4 columns) with generous padding and 20 px gaps, so that skill names are fully readable instead of truncating into ellipses.
16. As a power user scanning Central Skills cards, I want a clear four-layer card structure with 3-line descriptions, a dedicated tag row with a quick `+` tag trigger, and a separated footer showing repository color dot and source name, so that every card is effortless to parse.
17. As a multi-agent user managing skills across platforms, I want to see real recognizable platform brand icons (instead of single-letter gray squares) in Central cards, Dashboard platform rows, and the sidebar, so that I can identify Universal, Claude Code, Grok, Kiro, Cursor, Codex, and other agents at a glance.
18. As a power user on a Central Skills card, I want to click a circular platform icon in the card footer to toggle install or uninstall directly with clear installed/uninstalled/locked/in-flight states, so that I can distribute skills in one click just like 1.x.
19. As a Central Skills user filtering by Smart views, tags, or repositories, I want the left Facet panel enclosed in a clean rounded container with a clear Collapse/Expand all groups action and a well-structured page header, so that filters and results have clear visual separation.
20. As a Central Skills user preferring dense scanning, I want List mode, multi-selection, Shift/Ctrl ranges, keyboard navigation, and scenario type safety to continue working unchanged, so that improving Grid mode introduces zero regressions.
21. As a user opening Dashboard, I want the top header to combine the Dashboard title, live scan status and totals summary, and the three primary/secondary actions (Browse Central Skills as the single emerald primary CTA, Open Marketplace, Quick migrate) cleanly without wasted vertical rows, so that more data fits above the fold.
22. As a user reviewing library health on Dashboard, I want Work queues displayed as a 6-tile row of large tabular-number StatTiles (Central skills, Update available, AI review pending, Uncategorized skills, Unknown source, Sources) with semantic mint/lavender/neutral washes and concise helper hints, so that I can spot pending work instantly and jump straight to the matching Central filter.
23. As a user inspecting Readiness and Enabled platforms on Dashboard, I want a 1.25 : 0.85 asymmetric split showing an inset emerald Readiness score tile beside four stacked full-width factor rails on the left, and platform rows with real circular brand icons, install paths, progress bars, counts, and navigation chevrons on the right, so that Dashboard matches the clarity and polish of the 1.x design.
24. As a user inspecting recent activity and tags on Dashboard, I want the 14-day Activity card to show a prominent total operations count beside the date range over rounded emerald bars (with visible zero-day baselines) and Top tags / Recent logs / Skills CLI census panels to use consistent headers and soft rounded inner containers, so that every Dashboard block shares one cohesive craft level.
25. As a user switching between Light and Dark themes, Mica and Opaque fallbacks, or English and Chinese locales, I want every updated surface, badge, focus ring, and icon to preserve WCAG 2.2 AA contrast and complete i18n alignment, so that visual polish never sacrifices accessibility or localization.

## Implementation Decisions

### 1. Design Contract and Token Lockstep (`DESIGN.md` and `theme` boundary)
- Keep `style:native-glass` (Windows 11 Mica / Mica Alt + unconditional Opaque fallback) as the sole native material system. Do not introduce element-level `backdrop-filter`, synthesized gradient blobs, or outer drop shadows/glows on cards, menus, or tooltips.
- Record all borrowed 1.x visual attributes explicitly in `DESIGN.md` (card radius 12 px, inner tile radius 8 px, pill radius 999 px, 320 px / max 4 column / 20 px gap Central card metrics, 6-tile StatTile Dashboard hierarchy, real platform brand icons) before or in lockstep with Rust token changes so `design_drift`, `style_guard`, and 4-chain WCAG 2.2 AA `contrast` tests stay strictly green.
- Maintain Windows DirectWrite two-weight discipline (400 / 600 only, never 500) and global tabular numerals (`tnum`). All pixel dimensions, colors, radii, and font sizes remain exclusively inside the `theme` module boundary.

### 2. Shared UI Primitives and Platform Brand Assets (`ui` boundary)
- Add a reusable `StatTile` primitive in the `ui` layer supporting semantic tones (`accent` / `secondary` / `neutral`), leading icon, label, large `Display`-scale tabular-nums value, optional two-line helper hint, optional interactive hover/focus states, loading skeleton, and error placeholder without faking `0`.
- Bundle the 1.x real platform PNG icons and vector SVGs into desktop assets served through `AppAssets`, exposed via a single `PlatformIcon` component in `ui` (supporting circular badge framing, installed/uninstalled/locked visual states, and deterministic fallback glyph for custom or unknown agent IDs). Migrate Sidebar platform rows, Dashboard Enabled platforms, and Central SkillCard footers to consume `PlatformIcon`.

### 3. Installed Font Enumeration and Searchable Picker (`core` + `ui` + `settings` boundary)
- Source the authoritative installed-family list for desktop UI from GPUI's `TextSystem::all_font_names()`, guaranteeing every listed entry resolves cleanly in `resolve_font` + `get_font_for_id` across Windows, macOS, and Linux.
- On Windows, upgrade the system font catalog helper to query DirectWrite (`IDWriteFontCollection`, reusing the already pinned `windows` crate without introducing a duplicate dependency version) to pair each canonical family name with its localized aliases (`en-US`, `zh-CN`, etc.) so bilingual search matches either name while storing and applying a GPUI-resolvable family name.
- Build a reusable opaque, shadow-free, virtualized searchable combobox (`FontPicker` / `SearchableSelect`) in `ui` atop `gpui-base::Combobox` (respecting the `library-import` guard so pages never import `gpui_base` directly). Selecting an installed font applies immediately via `SettingsModel`; free-text custom entry remains supported with validation, legacy GDI name reconciliation feedback, one-click reset to system default, and an expanded bilingual Specimen preview.

### 4. Wide-Screen Settings Layout (`settings` + `theme/tokens` boundary)
- Replace the left-aligned 980 px ceiling on the Settings detail column with an adaptive centered layout (detail max width around 1280 px centered via auto horizontal margins on ultrawide viewports, filling fluidly below).
- Introduce a width-aware breakpoint (`>= 1080 px` detail width) allowing balanced two-column grouping for compact sibling setting cards (and an optional persistent right-side live Appearance preview/specimen column) while collapsing smoothly to single column below 1080 px.
- Preserve existing `< 760 px` 52 px icon-only category rail collapse, `< 120 px` trailing-control wrapping inside `SettingCard` / `SettingRow`, live search across closed expanders, and 1.8 s highlight centering across all six Settings sub-pages.

### 5. Smooth Scrolling and Dashboard Performance (`ui` + `dashboard` + `perf` boundary)
- Create a reusable `SmoothScroll` container in `ui` combining a persistent `ScrollHandle`, scrollbar overlay, and wheel-event smoothing controller:
  - Discrete pointer wheel `ScrollDelta::Lines` accumulates into a target offset and runs a short (~120 to 160 ms) exponentially damped animation loop synced to window animation frames.
  - Precise pixel deltas (`ScrollDelta::Pixels`, e.g. Windows DirectManipulation touchpad) bypass interpolation and apply immediately.
  - When `|target - current| < 0.5 px`, snap to target and stop scheduling animation frames so idle windows emit strictly 0 frames.
  - When `cx.reduce_motion()` is active, bypass interpolation and jump directly to target.
- Refactor `DashboardPage` to cache derived render projections (grouped platform targets, formatted scan/log timestamps, activity chart series and summary strings) keyed by model revision/language, eliminating per-scroll-frame `chrono` parsing, collection sorting, and chart data rebuilding. Guard `BarChart` hover re-derivation during active scroll sweeps.
- Extend `--perf-report` to record Dashboard scroll frame time (`p95 <= 8 ms`) and idle frame count (`0` frames over 60 s) so smoothness is verifiable by numbers rather than guesswork.

### 6. Dashboard Visual Restoration (`dashboard` boundary)
- Preserve all data ownership, target switching, independent panel task cancellation, and isolated panel retry semantics defined in the Dashboard data contract.
- Unify the top header bar with inline scan status chip, last-scan time, central/sources/agents totals, and right-aligned actions (single emerald primary CTA for Central Skills plus secondary Marketplace and Quick migrate actions), wrapping cleanly on narrow panes.
- Render Work queues as a 6-tile `StatTile` grid (`6` columns on wide, `3` on medium, `2` on narrow) combining `Central skills`, `Update available`, `AI review pending`, `Uncategorized skills`, `Unknown source`, and `Sources`, keeping click navigation to the exact Central filter queues without mutating state.
- Render the second row as a `1.25 : 0.85` asymmetric split (`wide` mode, stacking on narrow): left `Readiness` panel with an inset emerald score `StatTile` beside four stacked full-width factor rails and top-right status chip; right `Enabled platforms` panel with subtitle, `Manage >` trigger, circular `PlatformIcon`, platform name + path subtitle, inline progress bar, count, and chevron.
- Upgrade `Activity · last 14 days` (prominent `Display`-scale total ops beside date range, rounded emerald bars with visible zero-day baseline stub, opaque chart canvas) and `Top tags · Central` / `Recent logs` / Local `Skills CLI` census panels with uniform `PanelHeader` (title + subtitle + trailing action) and soft rounded inner wells.

### 7. Central Skills Card Texture and Inline Interactions (`skill_card` + `central` boundary)
- Update `SkillCard` Grid geometry to `>= 320 px` minimum card width, maximum 4 columns, `20 px` grid gap, `16 px` padding, and font-scale-proportional virtual row height (~216 to 240 px at 100% scale) so virtualized grid layout remains deterministic and jitter-free across 80% to 150% text scales.
- Restructure Grid card internal layout into four clean bands:
  1. Header: checkbox + full uncluttered skill title (no source chip competing in the title row) + hover/focus action triggers.
  2. Body: 3-line clamped description / AI summary with comfortable line height.
  3. Tag row: dedicated single-line tag chip strip plus a quick `+` tag trigger opening the existing tag assignment/creation flow for that skill.
  4. Footer (`1 px` top divider): left deterministic repository color dot + repository source label; right interactive circular `PlatformIcon` toggles displaying installed (emerald wash + border), uninstalled (subtle outline), locked/always-included (dashed accent border), and busy states, dispatching single-skill install/uninstall through existing Central management operations and reconciling strictly from read-back state.
- Enclose the Central left Facet panel inside a cohesive rounded card surface with a clear Collapse/Expand all groups action and refine the Central page header action hierarchy while keeping List view, multi-select, keyboard navigation, and `Scenario` compile-fail invariants intact.

## Testing Decisions

Tests should assert externally observable behavior (rendered geometry invariants, contrast ratios, state transitions, keyboard navigation, event dispatch, and measured frame timings) rather than internal widget tree details.

- **Static Design and Guard Seams** (prior art: `design_drift`, `style_guard`, `contrast`):
  - Assert lockstep equality between `DESIGN.md` frontmatter/tables and Rust `theme` tokens, 4-chain WCAG 2.2 AA contrast ratios (including any new card/tile/pill surface washes), zero banned literals/imports/shadows, and `AppAssets` loading every bundled platform icon asset.
- **Pure Logic and Component Seams** (prior art: `ui_skill_card`, `theme::motion`, `views::dashboard`, `views::settings`):
  - Pure unit tests for `SmoothScroll` damping, target clamping, settle-to-stop (< 0.5 px), pixel passthrough, and reduced-motion snap.
  - Pure unit tests for `SkillCard` grid column math (min 320 px, max 4 columns, font-scale row height), Central scenario compile-fail doctests, and DirectWrite/TextSystem bilingual font filtering and legacy GDI name reconciliation.
  - `#[gpui::test]` coverage for `FontPicker` (filter, keyboard navigation, selection apply, Escape cancel, focus return), `StatTile` states (normal, loading, unavailable), and `SkillCard` inline platform toggle & `+` tag action dispatch.
- **Mounted Page Integration Seams** (prior art: `dashboard`, `shell_settings`, `font_preference`, `central_page`, `central_management`):
  - Mounted `DashboardPage` tests verifying 6-tile Work queues routing, asymmetric split & narrow stacking, platform brand icon rows, independent panel retries, and cached projection invalidation on model/language updates.
  - Mounted `SettingsPage` tests verifying wide/medium/narrow breakpoints (2560 / 1920 / 1280 / 760 px), live font catalog display and instant application, custom fallback & reset, and closed-expander search jump across the updated layout.
  - Mounted `CentralPage` tests verifying upgraded Grid card interaction (inline platform toggle read-back reconciliation, quick `+` tag flow, Facet collapse/expand) and List mode non-regression.
- **Native Visual and Performance Verification Seam** (prior art: `--perf-report` and Windows pre-release check scripts):
  - Windows 11 125% DPI screenshot matrix across Light/Dark x Mica/Opaque x 1280x800 / 1920x1080 / 2560x1440 for Settings, Dashboard, and Central.
  - Measured Dashboard scroll frame time (`p95 <= 8 ms`) and 60-second idle frame count (`0` frames) via `--perf-report` and PresentMon.

## Out of Scope

- Reverting to Tauri / WebView2 or reintroducing CSS `backdrop-filter` / synthesized gradient blobs in GPUI.
- Adding outer drop shadows, colored glow borders, or non-native glass shaders (Acrylic / HyperGlass) over Mica.
- Exposing OLED Pure Black (`black`) theme in 2.1 settings UI.
- Adding new backend business capabilities unrelated to the five UI/layout/font/scroll/inline-card parity items.
- Automatically closing legacy 1.x GitHub issues `#71` to `#76` (only add cross-reference comments noting coverage under this 2.1 spec).

## Further Notes

- **Borrowed 1.x Attributes Audit (`design-atlas` restyle rule)**: When Ticket `UI-01` updates `DESIGN.md`, its customization header must list each attribute borrowed from 1.x (`docs/design/DESIGN-1.x-light-glass.md`): 12 px card / 8 px inner tile radii, 6-tile StatTile Dashboard grid, 1.25 : 0.85 Readiness/Platforms split, 320 px / max-4-col / 20 px-gap Central card geometry with footer divider, and real platform brand icon assets.
- **Engineering & Copy Hygiene**: Keep every Rust production file under the 800-line cap; route all new user-visible strings through both `en.json` and `zh.json`; keep credentials strictly inside `SecretStore`; avoid U+2014 em dashes in UI copy and spec/ticket artifacts.
- **Legacy 1.x Issue Continuity**: Open issues `#71` to `#76` targeted Tauri/WebView2 DirectWrite fonts and Settings 1440 px layout; they are cross-referenced to this 2.1 GPUI spec (`#129`) and its font/settings tickets (`#131`, `#133`, `#136`) without closing them automatically.
