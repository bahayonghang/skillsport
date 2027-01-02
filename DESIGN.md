---
version: alpha
name: SkillPort 2.0 · 原生玻璃工作台 (Native Glass)
description: "SkillPort 2.1（GPUI）的设计契约：Windows 11 Mica / Mica Alt 原生玻璃 + 不透明降级，emerald 主色与薰衣草辅助语义色，中性半透明表面、1 px 发丝线、4/6/8/12 px 同心圆角、无卡片阴影；面向重度用户的高密度技能工作台。基于 style:native-glass，经六组 WCAG 2.2 AA 对比度门禁。"
colors:
  window-bg: "#F3F3F3"
  content-bg: "rgba(255,255,255,0.50)"
  tile-bg: "rgba(255,255,255,0.65)"
  card-bg: "rgba(255,255,255,0.75)"
  bar-bg: "rgba(255,255,255,0.70)"
  hover: "rgba(0,0,0,0.04)"
  pressed: "rgba(0,0,0,0.08)"
  selection: "rgba(14,107,71,0.12)"
  border: "rgba(0,0,0,0.08)"
  divider: "rgba(0,0,0,0.06)"
  control-edge: "rgba(0,0,0,0.52)"
  ink: "#1A1A1A"
  muted: "#595959"
  accent: "#0E6B47"
  accent-text: "#0B5C3C"
  on-accent: "#FFFFFF"
  danger: "#B91C1C"
  danger-wash: "rgba(194,86,111,0.12)"
  accent-wash: "rgba(14,107,71,0.12)"
  control-bg: "rgba(0,0,0,0.03)"
  secondary: "#6A58D6"
  secondary-text: "#5442BE"
  secondary-wash: "rgba(124,108,224,0.12)"
  warning-text: "#7A4F0A"
  warning-wash: "rgba(183,134,42,0.14)"
  info-text: "#1F5F82"
  info-wash: "rgba(58,143,183,0.12)"
  window-bg-dark: "#202020"
  content-bg-dark: "rgba(255,255,255,0.04)"
  tile-bg-dark: "rgba(255,255,255,0.06)"
  card-bg-dark: "rgba(255,255,255,0.07)"
  bar-bg-dark: "rgba(38,38,38,0.70)"
  hover-dark: "rgba(255,255,255,0.08)"
  pressed-dark: "rgba(255,255,255,0.05)"
  selection-dark: "rgba(98,217,166,0.18)"
  border-dark: "rgba(255,255,255,0.09)"
  divider-dark: "rgba(255,255,255,0.07)"
  control-edge-dark: "rgba(255,255,255,0.55)"
  ink-dark: "#F3F3F3"
  muted-dark: "#B4B4B4"
  accent-dark: "#62D9A6"
  accent-text-dark: "#78E1B4"
  on-accent-dark: "#101418"
  danger-dark: "#FF99A4"
  danger-wash-dark: "rgba(255,143,163,0.12)"
  accent-wash-dark: "rgba(98,217,166,0.12)"
  control-bg-dark: "rgba(255,255,255,0.09)"
  secondary-dark: "#A79BFF"
  secondary-text-dark: "#B9AEFF"
  secondary-wash-dark: "rgba(167,155,255,0.14)"
  warning-text-dark: "#F0C06A"
  warning-wash-dark: "rgba(240,192,106,0.12)"
  info-text-dark: "#8CCBE8"
  info-wash-dark: "rgba(124,196,228,0.12)"
  window-bg-oled: "#000000"
  content-bg-oled: "#0B0B0B"
  tile-bg-oled: "#121212"
  card-bg-oled: "#161616"
  bar-bg-oled: "#0A0A0A"
  hover-oled: "#1E1E1E"
  pressed-oled: "#141414"
  selection-oled: "#1B3027"
  border-oled: "#262626"
  divider-oled: "#1F1F1F"
  control-edge-oled: "#8A8A8A"
  ink-oled: "#F5F5F5"
  muted-oled: "#ADADAD"
  accent-oled: "#62D9A6"
  accent-text-oled: "#78E1B4"
  on-accent-oled: "#101418"
  danger-oled: "#FF99A4"
typography:
  display:
    fontFamily: '"Segoe UI Variable Display", "SF Pro Display", "PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
    fontSize: 24px
    fontWeight: 600
    lineHeight: 1.25
  section:
    fontFamily: '"Segoe UI Variable Display", "SF Pro Display", "PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
    fontSize: 20px
    fontWeight: 600
    lineHeight: 1.3
  title:
    fontFamily: '"Segoe UI Variable Text", "SF Pro Text", "PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
    fontSize: 15px
    fontWeight: 600
    lineHeight: 1.4
  prose:
    fontFamily: '"Segoe UI Variable Text", "SF Pro Text", "PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.6
  body:
    fontFamily: '"Segoe UI Variable Text", "SF Pro Text", "PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
    fontSize: 13px
    fontWeight: 400
    lineHeight: 1.45
  meta:
    fontFamily: '"Segoe UI Variable Text", "SF Pro Text", "PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
    fontSize: 12px
    fontWeight: 400
    lineHeight: 1.4
  code:
    fontFamily: '"Cascadia Mono", "SF Mono", Consolas, ui-monospace, monospace'
    fontSize: 12px
    fontWeight: 400
    lineHeight: 1.5
rounded:
  check: 4px
  tooltip: 4px
  control: 6px
  well: 8px
  card: 12px
  menu: 8px
  dialog: 12px
  pill: 999px
spacing:
  xs: 4px
  sm: 8px
  md: 12px
  lg: 16px
  xl: 24px
  2xl: 32px
  page: 24px
size:
  import-dialog-w: 600px
  import-workspace-h: 720px
  update-dialog-w: 1024px
  update-dialog-compact-h: 480px
  update-dialog-max-h: 760px
  update-action-bar-h: 64px
  update-inventory-row-h: 72px
  update-progress-row-h: 40px
  detail-dialog-w: 1320px
  detail-dialog-h: 860px
  detail-aside: 336px
  bulk-dock-clearance: 96px
---
<!-- design-atlas: entry=style:native-glass; source=first-party; license=MIT -->
<!-- palette: emerald; reason: explicit --palette emerald -->
<!-- customized: SkillPort 2.2 (2026-12-21): 在 2.1 原生玻璃工作台基线（style:native-glass + emerald/薰衣草扩展 token + 同心圆角阶梯 + 6 格 StatTile + 1.25:0.85 双栏 + 320 px Central Grid 卡片 + 真实平台品牌图标）上，升级 2.2 中央技能页与双侧边栏契约: (1) 侧栏行水平内距规整至 4px 栅格 (12 px = spacing.md) 与格式塔组距阶梯 (组内 4 px / 组间 16 px); (2) 四区主侧栏 (Zone 2 固定主导航、Zone 3 独立滚动平台/项目、Zone 4 底部 1 px 分隔线锚定 Settings，严格 < 760 px 收起为 52 px rail) 与次级页内 Facet 侧栏层级解耦 (无 3 px 左竖条、退居次级表面、1 px 树引导线 0.24 alpha、非零待办胶囊独立预合成防暗色双叠跌破 AA); (3) 修订模态遮罩与居中玻璃模态契约: 共享 flyout / chart_canvas 恒为 alpha == 1.0，Mica 链 scrim 为真半透明暗化层 (Opaque/高对比/减透明恒 alpha == 1.0)，居中 Dialog 使用独立 dialog_surface + 1 px 顶部镜面内高光 dialog_top_highlight，支持显式启用关闭头栏与视口最大高度夹紧滚动; (4) 固化全局主侧栏、Central 页头与 Smart views 跨区域唯一语义图标清单。替换前的 1.x Light Glass 契约见 docs/design/DESIGN-1.x-light-glass.md。 -->

## Overview

SkillPort 2.0 是 GPUI 原生桌面应用，服务同时使用多个 AI 编程 agent 的重度用户：一眼看清每个技能装在哪些平台，一次操作分发到位。界面「工具消失在任务里」：材质交给系统（Windows 11 Mica / Mica Alt），层级靠中性半透明表面、1 px 发丝线和字号阶梯，个性只来自 emerald 主色与薰衣草辅助色两个固定语义的强调色。明暗只换 token 值；系统高对比度、关闭透明效果、Windows 10、macOS、Linux 与用户选择 `solid` 时一律切换到不透明 token。产品语境见 `PRODUCT.md`，2.0 迁移规格见 `docs/specs/2.0-gpui/spec.md`。

原生玻璃工作台（`style:native-glass`）is a cross-platform native desktop design language built around OS-owned System Backdrops (Windows 11 Mica, Mica Alt, and Acrylic; Windows 10 layered fallback; macOS 26+ `NSGlassEffectView` and macOS 13–15 `NSVisualEffectView`), opt-in real-time frosted/refractive **HyperGlass**, and unconditional opaque overrides for High Contrast, Reduce Transparency, Linux, and OLED Pure Black (`theme = "black"`). Unlike Web **Synthesized Glass** (`style:airy-glass`), it paints no tinted gradient field or radial blobs; depth comes from neutral translucent surface washes, crisp 1 px hairlines, small desktop radii (`6 px` / `8 px`), and a `3 px` left-edge joined accent selection indicator.

## Colourway

The `native-glass` Colourway Dial fixes 17 canonical token roles across three appearance modes (Light, Dark, OLED Pure Black) and two surface states (translucent-reference composited over `#F3F3F3` / `#202020`, and opaque-fallback at `alpha == 1.0`). It ships six curated chromatic accent presets (`fluent-blue`, `terracotta`, `emerald`, `violet`, `rose`, `graphite`) plus `hue:<0-359>` accent derivation shaded separately for light and dark/OLED grounds.

<!-- palette:begin colourway -->
Colourway: `emerald` (祖母绿 · Emerald / Emerald) — Light translucent-reference (composited over `#F3F3F3`).

- Available presets: `fluent-blue`, `terracotta`, `emerald`, `violet`, `rose`, `graphite`, or `hue:<0-359>`.

| Role | Value |
| --- | --- |
| `window-bg` | `#F3F3F3` |
| `content-bg` | `rgba(255,255,255,0.50)` |
| `tile-bg` | `rgba(255,255,255,0.65)` |
| `card-bg` | `rgba(255,255,255,0.75)` |
| `bar-bg` | `rgba(255,255,255,0.70)` |
| `hover` | `rgba(0,0,0,0.04)` |
| `pressed` | `rgba(0,0,0,0.08)` |
| `selection` | `rgba(14,107,71,0.12)` |
| `border` | `rgba(0,0,0,0.08)` |
| `divider` | `rgba(0,0,0,0.06)` |
| `control-edge` | `rgba(0,0,0,0.52)` |
| `ink` | `#1A1A1A` |
| `muted` | `#595959` |
| `accent` | `#0E6B47` |
| `accent-text` | `#0B5C3C` |
| `on-accent` | `#FFFFFF` |
| `danger` | `#B91C1C` |
<!-- palette:end colourway -->

<!-- palette:begin colourway-dark -->
Dark translucent-reference of `emerald` (祖母绿 · Emerald / Emerald) (composited over `#202020`).

| Role | Value |
| --- | --- |
| `window-bg` | `#202020` |
| `content-bg` | `rgba(255,255,255,0.04)` |
| `tile-bg` | `rgba(255,255,255,0.06)` |
| `card-bg` | `rgba(255,255,255,0.07)` |
| `bar-bg` | `rgba(38,38,38,0.70)` |
| `hover` | `rgba(255,255,255,0.08)` |
| `pressed` | `rgba(255,255,255,0.05)` |
| `selection` | `rgba(98,217,166,0.18)` |
| `border` | `rgba(255,255,255,0.09)` |
| `divider` | `rgba(255,255,255,0.07)` |
| `control-edge` | `rgba(255,255,255,0.55)` |
| `ink` | `#F3F3F3` |
| `muted` | `#B4B4B4` |
| `accent` | `#62D9A6` |
| `accent-text` | `#78E1B4` |
| `on-accent` | `#101418` |
| `danger` | `#FF99A4` |
<!-- palette:end colourway-dark -->

<!-- palette:begin colourway-oled -->
OLED Pure Black (`#000000`, `alpha == 1.0`) of `emerald` (祖母绿 · Emerald / Emerald).

| Role | Value |
| --- | --- |
| `window-bg` | `#000000` |
| `content-bg` | `#0B0B0B` |
| `tile-bg` | `#121212` |
| `card-bg` | `#161616` |
| `bar-bg` | `#0A0A0A` |
| `hover` | `#1E1E1E` |
| `pressed` | `#141414` |
| `selection` | `#1B3027` |
| `border` | `#262626` |
| `divider` | `#1F1F1F` |
| `control-edge` | `#8A8A8A` |
| `ink` | `#F5F5F5` |
| `muted` | `#ADADAD` |
| `accent` | `#62D9A6` |
| `accent-text` | `#78E1B4` |
| `on-accent` | `#101418` |
| `danger` | `#FF99A4` |
<!-- palette:end colourway-oled -->

<!-- palette:begin colourway-opaque -->
Opaque fallback groups (`alpha == 1.0`) for `emerald` (祖母绿 · Emerald / Emerald).

| Role | Light Opaque | Dark Opaque | OLED Pure Black |
| --- | --- | --- | --- |
| `window-bg` | `#F3F3F3` | `#202020` | `#000000` |
| `content-bg` | `#F9F9F9` | `#292929` | `#0B0B0B` |
| `tile-bg` | `#FBFBFB` | `#2D2D2D` | `#121212` |
| `card-bg` | `#FCFCFC` | `#303030` | `#161616` |
| `bar-bg` | `#FBFBFB` | `#242424` | `#0A0A0A` |
| `hover` | `#E9E9E9` | `#323232` | `#1E1E1E` |
| `pressed` | `#E0E0E0` | `#2B2B2B` | `#141414` |
| `selection` | `#DDE8E4` | `#334940` | `#1B3027` |
| `border` | `#E0E0E0` | `#343434` | `#262626` |
| `divider` | `#E4E4E4` | `#303030` | `#1F1F1F` |
| `control-edge` | `#757575` | `#9B9B9B` | `#8A8A8A` |
| `ink` | `#1A1A1A` | `#F3F3F3` | `#F5F5F5` |
| `muted` | `#595959` | `#B4B4B4` | `#ADADAD` |
| `accent` | `#0E6B47` | `#62D9A6` | `#62D9A6` |
| `accent-text` | `#0B5C3C` | `#78E1B4` | `#78E1B4` |
| `on-accent` | `#FFFFFF` | `#101418` | `#101418` |
| `danger` | `#B91C1C` | `#FF99A4` | `#FF99A4` |
<!-- palette:end colourway-opaque -->

Switch colourways with `apply style:native-glass --force --palette <preset|hue:N>` or export CSS custom properties with `palette style:native-glass --palette <preset|hue:N> --format css`. Do not edit dial values by hand.

## Colors

- **Surface stack (5 roles)**: `{colors.window-bg}` (opaque reference / inactive backing), `{colors.content-bg}` (main scrollable canvas), `{colors.tile-bg}` (home Quick Access tiles and navigation entries), `{colors.card-bg}` (64 px setting cards and expanders), and `{colors.bar-bg}` (title/tab/address/command bars with a readable **Surface Wash** floor).
- **Interactive state & lines (6 roles)**: `{colors.hover}`, `{colors.pressed}`, `{colors.selection}`, decorative `{colors.border}` and `{colors.divider}` (exempt from 3:1), and gated `{colors.control-edge}` (`>= 3.0:1` for enabled inputs, checkboxes, radios, and switch tracks).
- **Text & semantic roles (6 roles)**: `{colors.ink}`, `{colors.muted}`, `{colors.accent}` (primary fill & focus ring `>= 3.0:1`), `{colors.accent-text}` (`>= 4.5:1` across every interactive surface), `{colors.on-accent}` (`>= 4.5:1` on `{colors.accent}`), and `{colors.danger}` (`>= 4.5:1` across primary surfaces).
- **OLED Pure Black (`theme = "black"`) & opaque fallback**: All 17 tokens resolve to solid `#RRGGBB` values (`alpha == 1.0`) anchored on `#000000` (OLED) or pre-composited over `#F3F3F3` / `#202020` (Light / Dark opaque).

- **SkillPort 语义扩展**：`{colors.secondary}` / `{colors.secondary-text}` / `{colors.secondary-wash}`（薰衣草：输出、次要数据系列、Skills CLI 来源）、`{colors.warning-text}` / `{colors.warning-wash}`（可更新、待处理、冲突）、`{colors.info-text}` / `{colors.info-wash}`（提示、只读来源）、`{colors.danger-wash}`、`{colors.accent-wash}`（已安装、完成）。emerald `accent` 固定表示「主操作 / 已安装 / 选中」，薰衣草只承担次要数据，两者都不得成为唯一信息载体——状态一律配图标或文字。

## Typography

- Prefer host OS native variable sans stacks (`Segoe UI Variable`, `SF Pro`, system CJK fallbacks) with tabular numerals (`tnum`) enabled on counters, metrics, and slider readouts.
- On Windows stock DirectWrite, use `NORMAL` (400) and `SEMIBOLD` (600) only; avoid `500` on mixed Latin/CJK chains.
- **SkillPort 字号阶梯（6 级，rem = 13 px）**：`meta` 12 / `body` 13 / `prose` 14 / `title` 15 / `section` 20 / `display` 24。通用行高 1.4（`code` 1.5），Markdown 阅读正文 `prose`（14 px、`1.6` 行高、字重 400、`Slot::Ui`）仅供 `ui/document.rs` 驱动的 `gpui_base::TextView` 预览使用，根元素全局开启 `tnum`。相邻两级在同一容器内必须靠字号比 ≥ 1.25、`ink` 对 `muted` 或独占首行来区分，字重只做强化。
- **Markdown 语义排版（`theme/markdown.rs`）**：集中构建 `gpui_base::TextViewStyle` 与 `MarkdownExtensions`（稳定 `PARSER_REVISION = 1`、`raw_html(false)`、`0.85 rem` 块间距）。主强调使用 emerald（3 px 普通引用块左竖条、`[!TIP]` 提示块与链接），次强调使用 lavender（行内代码胶囊与 `[!IMPORTANT]` 提示块），五类 GitHub Alert（`NOTE`/`TIP`/`WARNING`/`CAUTION`/`IMPORTANT`）经 `block_surface` 渲染并配 `ui::KubaiIcon` 图标，宽表覆盖库默认不透明底色并启用 `Overflow::Scroll` 横向滚动，代码块动作栏提供复制/已复制状态切换且不修改共享 `DocumentReader::source` 只读 `Editor` 边界。
- **字体链（Windows）**：界面 `Segoe UI Variable Text` → `Segoe UI` → `Microsoft YaHei UI` → `Segoe UI Symbol`；`display` / `section` 优先 `Segoe UI Variable Display`；代码、路径、ID 用 `Cascadia Mono` → `Cascadia Code` → `Consolas`。`FontFallbacks` 显式声明中文优先 `Microsoft YaHei UI`（排在 `Yu Gothic UI` 之前），并用 `resolve_font` + `get_font_for_id` 校验实际解析到的字体族。
- **不内嵌字体**：2.0 不再随包分发 Geist / Inter / JetBrains Mono / Instrument Serif。字体偏好保留「系统 / 自定义字体族 + 回退字体 + 缩放 80%–150%」；1.x 的 `geist` / `inter` / `jetbrains` / `serif` 预设迁移为 `system`。
- 等宽字体只用于代码、路径与 ID；技能名、描述、标签一律用界面字体。

## Layout

- Pair transparent chrome bars (`40 px` / compact `32 px` title/tab strip, `48 px` / compact `40 px` address row, `44 px` / compact `38 px` command bar) with a Settings top chrome of a single-row `56 px` `PageHeader` (inline `260–320 px` search on the right, stacking below title when narrow) plus a min-`44 px` wrapping 3-tab underline `Segmented::tabs` strip (`General & Appearance`, `Skills & Platforms`, `Connections & Integrations`), and a scrolling detail column sharing a unified centered `1120 px` outer frame (including `24 px × 2` page padding, yielding `1072 px` card inner width and `<= 2 px` right-edge alignment between `Search settings` and full-width cards; outer `settings-detail` scroll viewport stays full-width to the canvas right edge so the native scrollbar hugs the window edge; `>= 1080 px` enables balanced 2-column grids and side-by-side preview panes). Relative to `desktop-shell-settings.md` §2, SkillPort intentionally omits a nested secondary Settings left rail because the app already has a persistent `232 px` global workbench sidebar; removing the inner rail eliminates both the dual-sidebar vacuum gutter and duplicate `3 px` left accent bars. Single-section containers (`about`, `remote-targets`) unwrap redundant outer `SettingExpander` shells into non-collapsible section headers + balanced 2-column peer cards while preserving catalog search anchors, breadcrumbs, and silent compatibility with legacy `settings_sections_collapsed_v2` keys.
- Full cross-stack shell, setting card wrapping, whole-row expander, live search highlight, Appearance controls, and Home Quick Setup / Quick Access specifications live in the design-atlas skill reference `references/desktop-shell-settings.md`（技能目录内，不在本仓库）。
- **间距节奏**：页面内边距 `{spacing.page}`（24 px），区块间距 `{spacing.xl}`（24 px），卡片内边距 `{spacing.lg}`（16 px），行内元素间距 `{spacing.sm}`（8 px）；只用 4 的倍数。内容列最大宽度：列表/表格页不设上限（`min-width: 0`），独立详情历史页（`Route::Skill`）阅读区上限 980 px，共享技能详情居中弹窗逻辑上限 1320 x 860 px（`size::DETAIL_DIALOG_W` / `DETAIL_DIALOG_H`，随视口夹紧、移除内层 980 px 宽上限，右栏 `size::DETAIL_ASIDE = 336 px`，阅读卡内边距 `24 px` / `{spacing.xl}`，双栏 800 px 折叠阈值按夹紧后的弹窗实宽判定；检查器顺序固定为 Platforms -> Metadata -> Files -> Collections -> Projects -> Frontmatter；结构化 `Frontmatter` 默认折叠、按值去重、数组渲染 `Badge` 胶囊、解析失败回退原文块，仅剩重复字段时隐藏卡片；窄窗折叠 `Metadata` 标签页移除外层重复 `modal_card_surface`；`Marketplace` 只读预览弹窗对齐至 `1320 x 860 px`、`DETAIL_ASIDE` 右栏与 `modal_card_surface` + `surface_hairline(dialog_ground())` 卡片层差；`Obsidian` 只读文档弹窗为单列 `1320 x 860 px`（启用 `fixed_height()` 与弹性 `vault-reader-card` 卡片层差，不含 `DETAIL_ASIDE` 右栏）），设置页 `PageHeader`、三分区 `Segmented::tabs` 与详情列共享统一居中 `1120 px` 外框（含左右各 `24 px` 页边距，卡片内宽上限 `1072 px`，`Search settings` 右缘与全宽卡片右缘对齐 `<= 2 px`，外层 `settings-detail` 滚动视口保持铺满画布右缘；外框宽 ≥ 1080 px 时启用双栏卡片与左右并排实时预览：`Window material` 拍平为标准 `SettingCard` 与 `Text size` 等高配对并在描述区一体展示说明、生效材质与强制不透明原因，`Fonts` 右侧预览栏宽 `288 px`，`About` 保持 `2 + 2 + 1` 对称，`Scan Directories` 独立占满 `1072 px` 内宽；平台开关网采用互斥断点 `<= 760` 1 列 / `761..1079` 2 列 / `>= 1080` 3 列）。

## App Shell

- **表面层级**：Layer 0 窗口材质（Mica / Mica Alt，或不透明 `window-bg`）→ Layer 1 标题栏与侧边栏（透明，直接坐在材质上）→ Layer 2 内容画布 `content-bg`（左侧 1 px `divider` 与侧边栏分隔）→ Layer 3 `card-bg` / `tile-bg` 卡片 → Layer 4 玻璃浮层（菜单、下拉、字体选择、tooltip、toast、底部批量操作栏）。窗口材质由系统提供，控件不重复模糊。所有浮层在不透明链使用实色。
- **添加技能**：GitHub 和 ZIP 各用一行图标、标题和下方说明，远程目标保留 ZIP 禁用原因。GitHub 导入使用居中毛玻璃弹窗；输入阶段宽 600 px，高度随内容，预览、确认与结果展开至 980 × 720 px 上限。各阶段均按视口夹紧，原地切换，不重建会话。
- **标题栏（40 px，自绘）**：左起依次为侧栏收起按钮（`Ctrl+B`）、应用标识、目标切换器（Local / SSH / WSL，显示连接状态点 + 文字）；中部为全局搜索 / 命令面板触发器（`Ctrl+K`，宽 320–480 px，占位文字 `muted`）；右侧为明暗切换与 46×32 px 原生标题按钮（`WindowControlArea::Min/Max/Close`，保留 Snap Layouts）。其余空白全部标记为 `WindowControlArea::Drag`，标题按钮下方保留连续拖拽条；标题栏视图禁止 `.cached(...)`。
- **页面头（Page Header）**：位于内容画布顶部，高 56 px：`section` 字号标题 + 可选 `meta` 副标题 + 右侧主操作（最多 1 个 `accent` 填充按钮 + 若干次要按钮）。页面级工具栏（搜索、筛选、视图切换）放在页面头下方 44 px 命令条，宽度不足时按「完整标签 → 短标签 → 图标 + tooltip → 溢出菜单」逐级降级，依据的是内容区实测宽度而非窗口宽度。平台页没有主操作：页头是 Facet 开关、视图切换、「清理」菜单与刷新，宽度不足时「清理」先收成图标，再连同视图切换与刷新收进「更多」。项目页的主操作是「从中央库安装」：宽度不足时返回、视图切换与重新扫描收进「更多」，仍放不下时主操作收成主色图标按钮；Facet 开关、主操作与「更多」始终保留。三个页面的多选批量操作不再放在筛选条下方平铺行，改为在结果区视口底部居中悬浮（`bottom: 16 px`，左右内缩 `16 px`，仅相对本页结果区居中、不覆盖主侧边栏或展开的 Facet 面板，窄窗与 `150%` 字号自动换行不裁切）。
- **图标体系（Kubai Icons `line`）**：桌面壳层、设置页主卡/区段、技能详情与项目预览检查器区块头、详情合并顶栏安装操作（`Download`）以及 Markdown 代码复制/Alert 提示图标统一采用精确锁定的 `kubai-icons = "=0.39.0"`（MIT，Rust 1.82+）`line` 家族、24×24 网格与 `1.5` 光学线宽；禁止调用 `kubai_icons::line::ALL` 以保持按需裁剪。通过 GPUI `svg()` alpha-mask 管线渲染 `Outline`（常态）与 `LineDuo`（全局侧边栏选中态），遮罩颜色编码常量集中定义于 `src/theme/tokens.rs`（`KUBAI_MASK_INK = "#000000"`、`KUBAI_MASK_LIGHT = "rgba(0,0,0,0.42)"`、`KUBAI_MASK_FILL = "rgba(0,0,0,0.20)"`、`KUBAI_MASK_BADGE = "#000000"`），由 `text_color` 在全部四条主题链统一着色且零额外纹理缓存 / 空闲零帧。WCAG 2.2 AA 识别门禁由 100% alpha 主描边与 `3 px` 左缘强调竖条承担，42% alpha `LineDuo` 柔填仅作装饰性层次（不要求独立达到 `3:1`）。保留不迁移：真实平台品牌图标（`PlatformIcon`）、项目字母 `Monogram`、OS 原生窗口最小化/最大化/还原/关闭按钮及底层微控件符号（chevron、勾、spinner、关闭 `×` 等）。随源码与全部 Windows/Unix 分发包保留 `THIRD-PARTY-NOTICES.txt`（覆盖 `kubai-icons` MIT 版权、Lucide/Feather 派生声明及 Go 字体轮廓声明）。

## Sidebar

- **几何与收起边界**：默认 232 px，可拖拽 200–320 px（8 px 命中条，悬停/聚焦显示 2 px `accent` 线，方向键可调宽）；严格遵循 `< 760 px` 自动收起契约（`760 px` 保持展开态，`759 px` 或手动 `Ctrl+B` 收起为 `52 px` 仅图标 rail）。rail 内仅居中渲染 `32 px` 图标槽，保留可访问名称与 flat tooltip，不在图标条内挤压文字或数字。宽度与展开状态持久化到设置（窄窗临时展开不污染持久化偏好）。
- **四区工作台架构**（自上而下，组内间距 `4 px` / `spacing.xs`，同区组间留白 `16 px` / `spacing.lg`，Zone 2 与 Zone 3 之间新增 `1 px` `divider` 与更大区段留白 `zone2_to_zone3`，形成 `intra-group < sibling-group < zone separation` 格式塔阶梯）：
  - **Zone 2（固定主导航区）**：由 `scroll_layout` 根据窗口可用高度与当前字号动态判定（纳入 Zone 2/3 分隔线与 Zone 4 Ballast 实际高度预算），空间充足时（如 `720 px @ 100%`、`900 px @ 150%`）稳固不随动态列表滚走；极矮视口或高字号缩放导致空间不足时（如 `480/600/640 px @ 100%`、`720 px @ 150%`）自动退回整体滚动，保障全部入口与底部区永不被裁切。
    1. **库**：Dashboard、Central Skills（非零数量）、Collections（非零数量）
    2. **来源**：Marketplace、Skills CLI、Obsidian
    3. **洞察**：Rules、Usage、Skill Audit、Operation Logs
  - **Zone 3（独立滚动动态上下文区）**：位于 `1 px` Zone 2/3 分隔线下方、`flex_1 min_h_0 overflow_y_scroll` 独立滚动容器内。
    4. **平台**（可折叠分区）：各 agent 平台（非零数量；可隐藏 0 技能平台；Universal Agents 成组显示）
    5. **项目**（可折叠分区，分区标题链接到项目列表页）：置顶在前，使用双向排序图标（`ArrowUpDown`）切换排序；扫描中的项目在数量位显示加载指示
  - **Zone 4（底部固定锚区）**：顶部配 `1 px` `divider` 分隔线，依次锚定真实运行时 **Ballast 状态条**（`ui::BallastBar` / `shell::ballast`）与 `Settings`，在矮屏与高字号下不被裁切。
    - **Ballast 状态条契约**：常驻 2 行紧凑可点击运行态卡片，严格绑定 `AppShell` 已观察的真实模型（零后台轮询、零伪造数据 `46a`、零装饰中点 `63`、`<= 2` 层半透明叠加，Opaque 链强制 `alpha == 1.0`，四链文字与边界满足 WCAG 2.2 AA）。按确定性优先级展示并跳转：(1) 应用更新（`Available` / `Downloading` 含未知总大小降级 / `HandedOff`）→ `Route::Settings` 更新区；(2) 当前目标不可达 / 检查中 / 切换中 → `Route::Settings` 目标区；(3) 项目扫描中 → 单项目直达 `Route::Project(id)`，多项目跳至 `Route::Projects`；(4) 平台全局刷新中 → `Route::Dashboard`；(5) 常态版本与当前目标就绪态 → `Route::Settings`。在 `52 px` 图标 rail 下自动收起文本卡为居中 `32×32 px` 状态指示槽并保留可访问名称与 flat tooltip；Ballast 永不绘制 `3 px` 左缘强调竖条（点击跳转到 `Route::Settings` 后仍由 `Settings` 行独占全窗口唯一 `3 px` 竖条）。
  - 分组与折叠标题统一使用 sentence-case `meta` 12 px `Semibold` `muted`（不使用全大写等宽字体）；`Platforms` 与 `Projects` 的折叠展开箭头保持完全一致的对齐位置（整行或独立按钮可点，chevron 旋转只用 transform）。
- **导航行**：高 32 px，圆角 `{rounded.control}`，左右内边距规整至 4px 栅格 `12 px`（`spacing.md`），18 px 单色线性图标（平台行使用真实平台品牌图标 `PlatformIcon`，项目行使用 `18 px` 字母徽标且与上方线性图标/平台图标严格对齐左缘轨道与垂直光学中心，内部 `monogram_text` 独立定寸避免 `80%–150%` 缩放溢出）+ `body` 标签（单行截断，全名进 tooltip）+ 右侧数量（`meta`、`muted`、`tnum`，不用徽章底色；传入 `NavRow` 前统一将符合隐藏条件的被动库存 `0` 计数归一化为 `None`，确保展开态与 `52 px` rail tooltip / 可访问名称均无 `0` 噪点，同时保留扫描中加载指示）。未选中行图标柔化为 `muted` 并在悬停时提亮至 `ink`。
- **状态**：hover = `{colors.hover}`；pressed = `{colors.pressed}`；选中 = `{colors.selection}` 底 + 全局唯一的左缘 `3 px` `accent` 竖条（上下各内缩 8 px，胶囊端）+ 标签 `ink` 600 + 图标与数量 `accent-text`；键盘焦点 = 2 px `accent` 内嵌环（`state::ring`），即时出现、不做动画。52 px rail 选中项保留 `3 px` 左缘竖条、`selection` 底色与 `accent-text` 图标强调。
- **加载**：首次扫描时平台分区显示 3 行骨架（固定 32 px 行高，不跳动）；后台刷新只在分区标题右侧显示小型旋转指示，不清空列表。
- **次级页内 Facet 侧边栏**：Central Skills、平台页与项目页已采用。框架由 `ui::FacetPanel` 与 `shell::facet_panel::FacetPanelState` 统一提供：顶栏「折叠/展开全部」与固定按钮、独立滚动区、右侧分隔线、四链底色，以及展开规则（本次会话的手动开合优先，其次是已固定或窗口宽度 `>= 1400 px`；点固定按钮会清除本页的手动开合；手动开合按页保存，固定偏好各页共用）。页面只提供分组与行。
  - **表面与焦点解耦**：退居次级工作台面板层级（`content-bg` 配右侧 `1 px` `divider`，宽约 212–220 px，默认 `216 px`），不再套用与右侧技能卡片平级的 `card-bg` 白色卡片框；所有 Facet 行**不绘制** `3 px` 左缘竖条（该指示条由全局主侧边栏独占），局部筛选激活态改用圆角柔底（`accent-wash` + 柔和强调细描边 `facet_active_border` + `accent-text` 图标与 600 字重），未激活仓库筛选时「全部仓库」保持中性克制态。
  - **仓库树引导线**：GitHub 仓库呈三级树（`GitHub` 子标 -> `owner` 折叠行含右对齐计数 -> 缩进仓库子行配 `1 px` 竖向树引导线、剥离匹配 `owner/` 前缀的短名与同源 `repo_color_index` 确定性色点）；Local 仓库呈两级列表，不虚构 `owner`。树引导线在 Mica 链使用 `0.20–0.28` alpha（实现取 `0.24`），在 Opaque 链预合成至 `content-bg` 保持 `alpha == 1.0`。
  - **Badge-Count Decoupling（计数与待办徽章解耦）**：被动库存总数维持右对齐无底色 `tabular-nums`；非零可操作队列（可更新 `warning-wash`/`warning-text`、AI 审阅队列 `secondary-wash`/`secondary-text`）升格为圆角语义胶囊徽章，其底色须独立预合成到 Facet 面板底色（`content-bg` over `window-bg`，四链恒为 `alpha == 1.0`），禁止与行激活洗底做透明双叠（防止暗色激活态对比度跌破 4.5:1），数量为 `0` 时退回低调灰字。
- **跨区域唯一语义图标清单**：全局主侧栏固定入口与 Central Smart views 固定入口严禁撞车，均统一采用 `ui::KubaiIcon`（`kubai-icons = "=0.39.0"` `line` 家族，`Outline` 常态 / `LineDuo` 全局侧栏选中态，24×24 网格与 `1.5` 线宽）并受自动化单测守卫：Dashboard (`LayoutDashboard`)、Central (`Blocks`)、Collections (`Layers`)、Marketplace (`Store`)、Skills CLI (`Terminal`)、Obsidian (`Gem`)、Rules (`FileText`)、Usage (`ChartColumn`)、Skill Audit (`Stethoscope`)、Operation Logs (`Scroll`)、Settings (`Settings`)；Central Smart views 依次为 All skills (`Library`)、Uncategorized (`FolderSearch`)、Updates available (`CircleArrowUp`)、AI review queue (`Sparkles`)；高频操作映射为 Update Center (`Package`)、Check updates (`CloudDownload`)、Projects sort (`ArrowUpDown`)、Platforms/Projects 菜单触发 (`MoreHorizontal`)、Facet Collapse/Expand all (`ChevronsDownUp` / `ChevronsUpDown`)、Pin/Unpin (`Pin` / `PinOff`)。`ui::SHELL_GLYPHS` 仅保留尚未迁移的页面仍引用的 18 项旧 Lucide 条目，壳层及设置页的 20 项零引用旧 Lucide 图标已全部退役清理。

## Skill List & Cards

- **一个组件**：全应用只有一个 `SkillCard`，场景用显式 enum 声明（central / platform / project / marketplace / skills-cli / collection / obsidian），每个场景只暴露自己的合法字段与操作；两种呈现：`List` 与 `Grid`。每个页面只记住用户在该页选过的呈现；没有选过（或存储值非法）的页面跟随中央技能页当前的选择，跟随时不写入自己的设置。中央技能页也没有选择时，市场用 `Grid`，其余页面用 `List`。
- **List 行（40 px）**：`[勾选框 16] [名称 body 600 + 来源 + 只读标记 + 单行描述 meta muted，同一行，描述截断] [场景声明的列] [操作区]`。中央技能页以外的卡片（List 与 Grid），悬停名称或描述用 tooltip 显示全文，AI 摘要先注明是摘要。可选列有：标签（最多 2 个 + "+N"）、平台安装点（每个已安装平台一个 6 px 圆点 + tooltip 列出平台名，超过 6 个显示数字）、状态（图标 + 文字，如「可更新」warning-text）、近 30 天调用次数、全部记录的排名与累计次数。中央技能页有标签、安装点和状态，Skills CLI 有安装点和状态，项目有安装点，市场有标签，Obsidian 有状态，平台有两组调用信息，合集没有可选列。场景未声明的列不占位，同一列表的行无论有无取值都按列对齐，操作区按本列表最多的按钮数预留。宽度不足以给名称留出 200 px（随字号缩放）时，整个列表依次收起标签、近 30 天调用、安装点、排名和状态。中央技能页沿用固定列宽，单列宽度下有状态的行显示状态，其余显示安装点，不要求对齐。操作区默认只显示主操作的图标按钮，其余在 hover / focus-within / 选中时出现，宽度预留不跳动。行间 1 px `divider`，行 hover = `hover`，多选连续行左缘 3 px 竖条拼接（首行上圆、末行下圆、中间直角）。
- **Grid 卡片（最小宽 320 px，最多 4 列，列间距 20 px，auto-fill）**：`card-bg` + 1 px `border` + `{rounded.card}`（12 px），无阴影；内边距 16 px，四段式结构：头部为勾选框 + 完整可读名称（`title` 15 px 600，单行截断，不塞来源或状态 chip）+ 操作区（次要操作收进「更多」菜单）；正文为最多 3 行描述或 AI 摘要；独立标签行为单行状态徽章、元信息/标签 chip 与尾部快捷 `+` 加标签按钮；页脚带 1 px `divider` 分割线，左侧显示仓库颜色圆点与来源名称，右侧显示圆形 `PlatformIcon` 平台安装切换条（最多 6 个 + "+N"，始终包含目标呈虚线 `accent` 锁定态）。项目页的 Central 技能使用同一切换条，一个安装位置一个开关，“+N”打开列出全部位置的弹窗。位置被其他内容占用时呈虚线 `border` 且不可用，等待写入或扫描时整个开关减淡到 50%，两者都保留在 Tab 顺序中，用提示和可访问名称说明原因。项目自带技能没有开关。项目页分“已安装”和“中央技能库中尚未安装”两组，后者的卡片用同一切换条直接安装。平台页的卡片没有仓库时左侧显示来源类别，右侧改为两组调用信息，不放平台开关。hover 只换底色为 `card-bg` 叠 `hover`，不位移、不放大、不加阴影。
- **分组**：标题行与 List 行同高，含折叠箭头、名称与数量，列表与网格共用同一滚动。没有卡片的组可在标题下放一行弱化说明（最多一个操作），用于筛选后为空、加载中和读取失败。数量未知时标题不写数字。整页空态只在所有组都没有内容时使用。
- **Dashboard 概览与工作队列**：顶部使用 6 格 `StatTile` 工作队列（圆角 `{rounded.well}` 8 px，语义洗底 `accent-wash` / `secondary-wash` / `tile-bg`，数值用 `Display` + `ink` + `tnum`）。名称占满可用宽度并换行，数字行底部对齐，图标靠右。说明通过悬停提示和可访问描述提供。下方 Readiness 与 Platforms 双栏在宽屏下采用 `1.25 : 0.85` 比例。
- **状态与徽章**：已安装 / 完成用 `accent-wash` + `accent-text`；可更新 / 冲突用 `warning-wash` + `warning-text`；错误用 `danger-wash` + `danger`；只读 / 插件来源用 `info-wash` + `info-text`；Skills CLI 来源用 `secondary-wash` + `secondary-text`。徽章最小高 20 px（随字号缩放自适应增高）、`{rounded.check}`、`meta` 字号、必须带文字。
- **空态 / 加载 / 错误**：列表加载用固定行高骨架；空态给一句原因 + 一个可执行动作（如「扫描平台」「从市场导入」）；错误态说明发生了什么与重试入口，不用插画占位。
- **调用信息（平台卡片）**：`meta` 字号，近 30 天为「N× · 30d」，全部记录为「#排名 · 累计次数」，排名是默认排序的依据。tooltip 与可访问名称写明各自的统计范围。有记录用 `ink`；已加载但没有记录时用 `muted` 显示「— · 30d」与「无记录」，不写 0；尚未加载时不显示。
- **密度**：只保留 List / Grid 两种，不再提供 comfortable / compact / default 三档。

## Theme & Material Settings

- **主题**：`theme` = `system`（默认）/ `light` / `dark`。OLED 纯黑（`black`）的 token 已随本文件生成；2.0 未开放该选项，2.1.0 继续保留 `-oled` token，暂不开放 `black` UI 选项。
- **窗口材质**：`backdrop` = `mica`（默认）/ `mica_alt` / `solid`。只在 Windows 11 build ≥ 22621 显示 Mica 选项；不提供 Acrylic 与 HyperGlass。1.x 的 `window_material_v1`：`mica` → `mica`，`off` → `solid`。
- **强制不透明**（优先级从高到低）：系统高对比度 → 应用内 `solid` → 跟随系统且系统关闭透明效果 → Windows build < 22621 / Windows 10 → macOS / Linux（2.0 一律不透明）。不透明时使用 `opaque()` 预合成 token，根节点绘制实心 `window-bg`。
- **明暗同步**：在首帧前、每次系统外观回调、每次窗口激活、每次设置变化时写入 `DWMWA_USE_IMMERSIVE_DARK_MODE`，保证应用固定主题时 Mica 色调不被系统覆盖。
- **图表与数据区**：绘图区域在 Mica 与不透明下都用不透明 `card-bg`（opaque 值），不让壁纸透进数据。

## Motion

- 时长：微交互 120 ms，面板 / 下拉展开 180 ms，页面切换不做动画；缓动 `ease-out`，不使用回弹。
- 只动画 opacity、颜色、transform；下拉用裁剪或高度过渡，不做整面 opacity 淡出（Mica 上有白闪风险）。
- 启动时读取 `SPI_GETCLIENTAREAANIMATION`，并在窗口激活和 `WM_SETTINGCHANGE` 时重读，写入 `cx.set_reduce_motion(...)`；减动效时所有动画直接到终态。焦点指示永不动画。
- 空闲时不得存在重复动画或定时 `cx.notify()`；加载指示只在确有进行中的任务时存在。

## Elevation & Depth

- Use neutral surface washes and 1 px hairlines rather than outer drop shadows on translucent cards, menus, or tooltips.
- Full cross-platform capability stratification (Windows 11, Windows 10 layered fallback, macOS 26+, macOS 13–15, Linux, accessibility/OLED overrides) and opt-in **HyperGlass** (**Optical Lens** & **Liquid Control**) architecture live in `references/desktop-materials.md`.

## Accessibility

Every preset and derived `hue:<0-359>` colourway must pass unrounded WCAG 2.2 AA contrast gates across all six groups (`{light, dark, oled} x {translucent-reference, opaque-fallback}`), plus `alpha == 1.0` enforcement on OLED and opaque fallback groups.

<!-- palette:begin contrast -->
Light translucent-reference contrast (composited over `#F3F3F3`):

| ID | 前景 | 背景 | 比值 | 门槛 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `ink-window-bg` | `#1A1A1A` | `#F3F3F3` | 15.68 | 4.5 | 正文/标题,窗口参考底 |
| `ink-content-bg` | `#1A1A1A` | `#F9F9F9` | 16.53 | 4.5 | 正文/标题,内容画布 |
| `ink-tile-bg` | `#1A1A1A` | `#FBFBFB` | 16.82 | 4.5 | 正文/标题,瓷砖/入口面 |
| `ink-card-bg` | `#1A1A1A` | `#FCFCFC` | 16.96 | 4.5 | 正文/标题,设置卡片面 |
| `ink-bar-bg` | `#1A1A1A` | `#FBFBFB` | 16.82 | 4.5 | 正文/标题,顶栏/命令栏 |
| `ink-hover` | `#1A1A1A` | `#E9E9E9` | 14.34 | 4.5 | 正文/标题,悬停态 |
| `ink-pressed` | `#1A1A1A` | `#E0E0E0` | 13.18 | 4.5 | 正文/标题,按压态 |
| `ink-selection` | `#1A1A1A` | `#DDE8E4` | 13.87 | 4.5 | 正文/标题,选中态 |
| `muted-window-bg` | `#595959` | `#F3F3F3` | 6.31 | 4.5 | 次要文字,窗口参考底 |
| `muted-content-bg` | `#595959` | `#F9F9F9` | 6.65 | 4.5 | 次要文字,内容画布 |
| `muted-tile-bg` | `#595959` | `#FBFBFB` | 6.77 | 4.5 | 次要文字,瓷砖/入口面 |
| `muted-card-bg` | `#595959` | `#FCFCFC` | 6.83 | 4.5 | 次要文字,设置卡片面 |
| `muted-bar-bg` | `#595959` | `#FBFBFB` | 6.77 | 4.5 | 次要文字,顶栏/命令栏 |
| `muted-hover` | `#595959` | `#E9E9E9` | 5.77 | 4.5 | 次要文字,悬停态 |
| `muted-pressed` | `#595959` | `#E0E0E0` | 5.31 | 4.5 | 次要文字,按压态 |
| `muted-selection` | `#595959` | `#DDE8E4` | 5.58 | 4.5 | 次要文字,选中态 |
| `accent-text-window-bg` | `#0B5C3C` | `#F3F3F3` | 7.25 | 4.5 | 强调链接/文字,窗口参考底 |
| `accent-text-content-bg` | `#0B5C3C` | `#F9F9F9` | 7.64 | 4.5 | 强调链接/文字,内容画布 |
| `accent-text-tile-bg` | `#0B5C3C` | `#FBFBFB` | 7.77 | 4.5 | 强调链接/文字,瓷砖/入口面 |
| `accent-text-card-bg` | `#0B5C3C` | `#FCFCFC` | 7.84 | 4.5 | 强调链接/文字,设置卡片面 |
| `accent-text-bar-bg` | `#0B5C3C` | `#FBFBFB` | 7.77 | 4.5 | 强调链接/文字,顶栏/命令栏 |
| `accent-text-hover` | `#0B5C3C` | `#E9E9E9` | 6.63 | 4.5 | 强调链接/文字,悬停态 |
| `accent-text-pressed` | `#0B5C3C` | `#E0E0E0` | 6.09 | 4.5 | 强调链接/文字,按压态 |
| `accent-text-selection` | `#0B5C3C` | `#DDE8E4` | 6.41 | 4.5 | 强调链接/文字,选中态 |
| `on-accent-accent` | `#FFFFFF` | `#0E6B47` | 6.54 | 4.5 | 主按钮/强调块前景字 |
| `danger-window-bg` | `#B91C1C` | `#F3F3F3` | 5.83 | 4.5 | 危险/报错文字,窗口参考底 |
| `danger-content-bg` | `#B91C1C` | `#F9F9F9` | 6.15 | 4.5 | 危险/报错文字,内容画布 |
| `danger-tile-bg` | `#B91C1C` | `#FBFBFB` | 6.25 | 4.5 | 危险/报错文字,瓷砖/入口面 |
| `danger-card-bg` | `#B91C1C` | `#FCFCFC` | 6.31 | 4.5 | 危险/报错文字,设置卡片面 |
| `danger-bar-bg` | `#B91C1C` | `#FBFBFB` | 6.25 | 4.5 | 危险/报错文字,顶栏/命令栏 |
| `control-edge-window-bg` | `#757575` | `#F3F3F3` | 4.15 | 3 | 控件边界,窗口参考底 |
| `control-edge-content-bg` | `#787878` | `#F9F9F9` | 4.19 | 3 | 控件边界,内容画布 |
| `control-edge-tile-bg` | `#787878` | `#FBFBFB` | 4.27 | 3 | 控件边界,瓷砖/入口面 |
| `control-edge-card-bg` | `#797979` | `#FCFCFC` | 4.24 | 3 | 控件边界,设置卡片面 |
| `control-edge-bar-bg` | `#787878` | `#FBFBFB` | 4.27 | 3 | 控件边界,顶栏/命令栏 |
| `control-edge-hover` | `#707070` | `#E9E9E9` | 4.08 | 3 | 控件边界,悬停态 |
| `control-edge-pressed` | `#6C6C6C` | `#E0E0E0` | 3.98 | 3 | 控件边界,按压态 |
| `accent-focus-window-bg` | `#0E6B47` | `#F3F3F3` | 5.89 | 3 | 焦点环/选中指示,窗口参考底 |
| `accent-focus-content-bg` | `#0E6B47` | `#F9F9F9` | 6.21 | 3 | 焦点环/选中指示,内容画布 |
| `accent-focus-tile-bg` | `#0E6B47` | `#FBFBFB` | 6.32 | 3 | 焦点环/选中指示,瓷砖/入口面 |
| `accent-focus-card-bg` | `#0E6B47` | `#FCFCFC` | 6.37 | 3 | 焦点环/选中指示,设置卡片面 |
| `accent-focus-bar-bg` | `#0E6B47` | `#FBFBFB` | 6.32 | 3 | 焦点环/选中指示,顶栏/命令栏 |
| `border-window-bg` | `#E0E0E0` | `#F3F3F3` | 1.19 | 只报告 | 装饰边框,只报告,窗口参考底 |
| `border-card-bg` | `#E8E8E8` | `#FCFCFC` | 1.19 | 只报告 | 装饰边框,只报告,设置卡片面 |
| `divider-window-bg` | `#E4E4E4` | `#F3F3F3` | 1.15 | 只报告 | 装饰分割线,只报告,窗口参考底 |
| `divider-card-bg` | `#EDEDED` | `#FCFCFC` | 1.14 | 只报告 | 装饰分割线,只报告,设置卡片面 |
<!-- palette:end contrast -->

<!-- palette:begin contrast-dark -->
Dark translucent-reference contrast (composited over `#202020`):

| ID | 前景 | 背景 | 比值 | 门槛 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `ink-window-bg` | `#F3F3F3` | `#202020` | 14.68 | 4.5 | 正文/标题,窗口参考底 |
| `ink-content-bg` | `#F3F3F3` | `#292929` | 13.11 | 4.5 | 正文/标题,内容画布 |
| `ink-tile-bg` | `#F3F3F3` | `#2D2D2D` | 12.41 | 4.5 | 正文/标题,瓷砖/入口面 |
| `ink-card-bg` | `#F3F3F3` | `#303030` | 11.89 | 4.5 | 正文/标题,设置卡片面 |
| `ink-bar-bg` | `#F3F3F3` | `#242424` | 13.99 | 4.5 | 正文/标题,顶栏/命令栏 |
| `ink-hover` | `#F3F3F3` | `#323232` | 11.55 | 4.5 | 正文/标题,悬停态 |
| `ink-pressed` | `#F3F3F3` | `#2B2B2B` | 12.76 | 4.5 | 正文/标题,按压态 |
| `ink-selection` | `#F3F3F3` | `#334940` | 8.73 | 4.5 | 正文/标题,选中态 |
| `muted-window-bg` | `#B4B4B4` | `#202020` | 7.86 | 4.5 | 次要文字,窗口参考底 |
| `muted-content-bg` | `#B4B4B4` | `#292929` | 7.02 | 4.5 | 次要文字,内容画布 |
| `muted-tile-bg` | `#B4B4B4` | `#2D2D2D` | 6.64 | 4.5 | 次要文字,瓷砖/入口面 |
| `muted-card-bg` | `#B4B4B4` | `#303030` | 6.37 | 4.5 | 次要文字,设置卡片面 |
| `muted-bar-bg` | `#B4B4B4` | `#242424` | 7.49 | 4.5 | 次要文字,顶栏/命令栏 |
| `muted-hover` | `#B4B4B4` | `#323232` | 6.18 | 4.5 | 次要文字,悬停态 |
| `muted-pressed` | `#B4B4B4` | `#2B2B2B` | 6.83 | 4.5 | 次要文字,按压态 |
| `muted-selection` | `#B4B4B4` | `#334940` | 4.67 | 4.5 | 次要文字,选中态 |
| `accent-text-window-bg` | `#78E1B4` | `#202020` | 10.26 | 4.5 | 强调链接/文字,窗口参考底 |
| `accent-text-content-bg` | `#78E1B4` | `#292929` | 9.16 | 4.5 | 强调链接/文字,内容画布 |
| `accent-text-tile-bg` | `#78E1B4` | `#2D2D2D` | 8.67 | 4.5 | 强调链接/文字,瓷砖/入口面 |
| `accent-text-card-bg` | `#78E1B4` | `#303030` | 8.31 | 4.5 | 强调链接/文字,设置卡片面 |
| `accent-text-bar-bg` | `#78E1B4` | `#242424` | 9.78 | 4.5 | 强调链接/文字,顶栏/命令栏 |
| `accent-text-hover` | `#78E1B4` | `#323232` | 8.08 | 4.5 | 强调链接/文字,悬停态 |
| `accent-text-pressed` | `#78E1B4` | `#2B2B2B` | 8.92 | 4.5 | 强调链接/文字,按压态 |
| `accent-text-selection` | `#78E1B4` | `#334940` | 6.10 | 4.5 | 强调链接/文字,选中态 |
| `on-accent-accent` | `#101418` | `#62D9A6` | 10.57 | 4.5 | 主按钮/强调块前景字 |
| `danger-window-bg` | `#FF99A4` | `#202020` | 8.03 | 4.5 | 危险/报错文字,窗口参考底 |
| `danger-content-bg` | `#FF99A4` | `#292929` | 7.17 | 4.5 | 危险/报错文字,内容画布 |
| `danger-tile-bg` | `#FF99A4` | `#2D2D2D` | 6.78 | 4.5 | 危险/报错文字,瓷砖/入口面 |
| `danger-card-bg` | `#FF99A4` | `#303030` | 6.50 | 4.5 | 危险/报错文字,设置卡片面 |
| `danger-bar-bg` | `#FF99A4` | `#242424` | 7.65 | 4.5 | 危险/报错文字,顶栏/命令栏 |
| `control-edge-window-bg` | `#9B9B9B` | `#202020` | 5.86 | 3 | 控件边界,窗口参考底 |
| `control-edge-content-bg` | `#9F9F9F` | `#292929` | 5.50 | 3 | 控件边界,内容画布 |
| `control-edge-tile-bg` | `#A1A1A1` | `#2D2D2D` | 5.33 | 3 | 控件边界,瓷砖/入口面 |
| `control-edge-card-bg` | `#A2A2A2` | `#303030` | 5.17 | 3 | 控件边界,设置卡片面 |
| `control-edge-bar-bg` | `#9C9C9C` | `#242424` | 5.65 | 3 | 控件边界,顶栏/命令栏 |
| `control-edge-hover` | `#A3A3A3` | `#323232` | 5.08 | 3 | 控件边界,悬停态 |
| `control-edge-pressed` | `#A0A0A0` | `#2B2B2B` | 5.41 | 3 | 控件边界,按压态 |
| `accent-focus-window-bg` | `#62D9A6` | `#202020` | 9.31 | 3 | 焦点环/选中指示,窗口参考底 |
| `accent-focus-content-bg` | `#62D9A6` | `#292929` | 8.31 | 3 | 焦点环/选中指示,内容画布 |
| `accent-focus-tile-bg` | `#62D9A6` | `#2D2D2D` | 7.87 | 3 | 焦点环/选中指示,瓷砖/入口面 |
| `accent-focus-card-bg` | `#62D9A6` | `#303030` | 7.54 | 3 | 焦点环/选中指示,设置卡片面 |
| `accent-focus-bar-bg` | `#62D9A6` | `#242424` | 8.87 | 3 | 焦点环/选中指示,顶栏/命令栏 |
| `border-window-bg` | `#343434` | `#202020` | 1.31 | 只报告 | 装饰边框,只报告,窗口参考底 |
| `border-card-bg` | `#434343` | `#303030` | 1.33 | 只报告 | 装饰边框,只报告,设置卡片面 |
| `divider-window-bg` | `#303030` | `#202020` | 1.23 | 只报告 | 装饰分割线,只报告,窗口参考底 |
| `divider-card-bg` | `#3E3E3E` | `#303030` | 1.23 | 只报告 | 装饰分割线,只报告,设置卡片面 |
<!-- palette:end contrast-dark -->

<!-- palette:begin contrast-oled -->
OLED Pure Black (`#000000`, `alpha == 1.0`) contrast:

| ID | 前景 | 背景 | 比值 | 门槛 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `ink-window-bg` | `#F5F5F5` | `#000000` | 19.26 | 4.5 | 正文/标题,窗口参考底 |
| `ink-content-bg` | `#F5F5F5` | `#0B0B0B` | 18.05 | 4.5 | 正文/标题,内容画布 |
| `ink-tile-bg` | `#F5F5F5` | `#121212` | 17.18 | 4.5 | 正文/标题,瓷砖/入口面 |
| `ink-card-bg` | `#F5F5F5` | `#161616` | 16.60 | 4.5 | 正文/标题,设置卡片面 |
| `ink-bar-bg` | `#F5F5F5` | `#0A0A0A` | 18.16 | 4.5 | 正文/标题,顶栏/命令栏 |
| `ink-hover` | `#F5F5F5` | `#1E1E1E` | 15.29 | 4.5 | 正文/标题,悬停态 |
| `ink-pressed` | `#F5F5F5` | `#141414` | 16.90 | 4.5 | 正文/标题,按压态 |
| `ink-selection` | `#F5F5F5` | `#1B3027` | 12.85 | 4.5 | 正文/标题,选中态 |
| `muted-window-bg` | `#ADADAD` | `#000000` | 9.36 | 4.5 | 次要文字,窗口参考底 |
| `muted-content-bg` | `#ADADAD` | `#0B0B0B` | 8.77 | 4.5 | 次要文字,内容画布 |
| `muted-tile-bg` | `#ADADAD` | `#121212` | 8.35 | 4.5 | 次要文字,瓷砖/入口面 |
| `muted-card-bg` | `#ADADAD` | `#161616` | 8.06 | 4.5 | 次要文字,设置卡片面 |
| `muted-bar-bg` | `#ADADAD` | `#0A0A0A` | 8.82 | 4.5 | 次要文字,顶栏/命令栏 |
| `muted-hover` | `#ADADAD` | `#1E1E1E` | 7.43 | 4.5 | 次要文字,悬停态 |
| `muted-pressed` | `#ADADAD` | `#141414` | 8.21 | 4.5 | 次要文字,按压态 |
| `muted-selection` | `#ADADAD` | `#1B3027` | 6.24 | 4.5 | 次要文字,选中态 |
| `accent-text-window-bg` | `#78E1B4` | `#000000` | 13.23 | 4.5 | 强调链接/文字,窗口参考底 |
| `accent-text-content-bg` | `#78E1B4` | `#0B0B0B` | 12.40 | 4.5 | 强调链接/文字,内容画布 |
| `accent-text-tile-bg` | `#78E1B4` | `#121212` | 11.80 | 4.5 | 强调链接/文字,瓷砖/入口面 |
| `accent-text-card-bg` | `#78E1B4` | `#161616` | 11.40 | 4.5 | 强调链接/文字,设置卡片面 |
| `accent-text-bar-bg` | `#78E1B4` | `#0A0A0A` | 12.47 | 4.5 | 强调链接/文字,顶栏/命令栏 |
| `accent-text-hover` | `#78E1B4` | `#1E1E1E` | 10.50 | 4.5 | 强调链接/文字,悬停态 |
| `accent-text-pressed` | `#78E1B4` | `#141414` | 11.60 | 4.5 | 强调链接/文字,按压态 |
| `accent-text-selection` | `#78E1B4` | `#1B3027` | 8.83 | 4.5 | 强调链接/文字,选中态 |
| `on-accent-accent` | `#101418` | `#62D9A6` | 10.57 | 4.5 | 主按钮/强调块前景字 |
| `danger-window-bg` | `#FF99A4` | `#000000` | 10.34 | 4.5 | 危险/报错文字,窗口参考底 |
| `danger-content-bg` | `#FF99A4` | `#0B0B0B` | 9.70 | 4.5 | 危险/报错文字,内容画布 |
| `danger-tile-bg` | `#FF99A4` | `#121212` | 9.23 | 4.5 | 危险/报错文字,瓷砖/入口面 |
| `danger-card-bg` | `#FF99A4` | `#161616` | 8.91 | 4.5 | 危险/报错文字,设置卡片面 |
| `danger-bar-bg` | `#FF99A4` | `#0A0A0A` | 9.75 | 4.5 | 危险/报错文字,顶栏/命令栏 |
| `control-edge-window-bg` | `#8A8A8A` | `#000000` | 6.08 | 3 | 控件边界,窗口参考底 |
| `control-edge-content-bg` | `#8A8A8A` | `#0B0B0B` | 5.70 | 3 | 控件边界,内容画布 |
| `control-edge-tile-bg` | `#8A8A8A` | `#121212` | 5.43 | 3 | 控件边界,瓷砖/入口面 |
| `control-edge-card-bg` | `#8A8A8A` | `#161616` | 5.24 | 3 | 控件边界,设置卡片面 |
| `control-edge-bar-bg` | `#8A8A8A` | `#0A0A0A` | 5.73 | 3 | 控件边界,顶栏/命令栏 |
| `control-edge-hover` | `#8A8A8A` | `#1E1E1E` | 4.83 | 3 | 控件边界,悬停态 |
| `control-edge-pressed` | `#8A8A8A` | `#141414` | 5.34 | 3 | 控件边界,按压态 |
| `accent-focus-window-bg` | `#62D9A6` | `#000000` | 12.00 | 3 | 焦点环/选中指示,窗口参考底 |
| `accent-focus-content-bg` | `#62D9A6` | `#0B0B0B` | 11.24 | 3 | 焦点环/选中指示,内容画布 |
| `accent-focus-tile-bg` | `#62D9A6` | `#121212` | 10.70 | 3 | 焦点环/选中指示,瓷砖/入口面 |
| `accent-focus-card-bg` | `#62D9A6` | `#161616` | 10.34 | 3 | 焦点环/选中指示,设置卡片面 |
| `accent-focus-bar-bg` | `#62D9A6` | `#0A0A0A` | 11.31 | 3 | 焦点环/选中指示,顶栏/命令栏 |
| `border-window-bg` | `#262626` | `#000000` | 1.39 | 只报告 | 装饰边框,只报告,窗口参考底 |
| `border-card-bg` | `#262626` | `#161616` | 1.20 | 只报告 | 装饰边框,只报告,设置卡片面 |
| `divider-window-bg` | `#1F1F1F` | `#000000` | 1.27 | 只报告 | 装饰分割线,只报告,窗口参考底 |
| `divider-card-bg` | `#1F1F1F` | `#161616` | 1.10 | 只报告 | 装饰分割线,只报告,设置卡片面 |
<!-- palette:end contrast-oled -->

<!-- palette:begin contrast-opaque -->
Opaque fallback — Light (`alpha == 1.0`):

| ID | 前景 | 背景 | 比值 | 门槛 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `ink-window-bg` | `#1A1A1A` | `#F3F3F3` | 15.68 | 4.5 | 正文/标题,窗口参考底 |
| `ink-content-bg` | `#1A1A1A` | `#F9F9F9` | 16.53 | 4.5 | 正文/标题,内容画布 |
| `ink-tile-bg` | `#1A1A1A` | `#FBFBFB` | 16.82 | 4.5 | 正文/标题,瓷砖/入口面 |
| `ink-card-bg` | `#1A1A1A` | `#FCFCFC` | 16.96 | 4.5 | 正文/标题,设置卡片面 |
| `ink-bar-bg` | `#1A1A1A` | `#FBFBFB` | 16.82 | 4.5 | 正文/标题,顶栏/命令栏 |
| `ink-hover` | `#1A1A1A` | `#E9E9E9` | 14.34 | 4.5 | 正文/标题,悬停态 |
| `ink-pressed` | `#1A1A1A` | `#E0E0E0` | 13.18 | 4.5 | 正文/标题,按压态 |
| `ink-selection` | `#1A1A1A` | `#DDE8E4` | 13.87 | 4.5 | 正文/标题,选中态 |
| `muted-window-bg` | `#595959` | `#F3F3F3` | 6.31 | 4.5 | 次要文字,窗口参考底 |
| `muted-content-bg` | `#595959` | `#F9F9F9` | 6.65 | 4.5 | 次要文字,内容画布 |
| `muted-tile-bg` | `#595959` | `#FBFBFB` | 6.77 | 4.5 | 次要文字,瓷砖/入口面 |
| `muted-card-bg` | `#595959` | `#FCFCFC` | 6.83 | 4.5 | 次要文字,设置卡片面 |
| `muted-bar-bg` | `#595959` | `#FBFBFB` | 6.77 | 4.5 | 次要文字,顶栏/命令栏 |
| `muted-hover` | `#595959` | `#E9E9E9` | 5.77 | 4.5 | 次要文字,悬停态 |
| `muted-pressed` | `#595959` | `#E0E0E0` | 5.31 | 4.5 | 次要文字,按压态 |
| `muted-selection` | `#595959` | `#DDE8E4` | 5.58 | 4.5 | 次要文字,选中态 |
| `accent-text-window-bg` | `#0B5C3C` | `#F3F3F3` | 7.25 | 4.5 | 强调链接/文字,窗口参考底 |
| `accent-text-content-bg` | `#0B5C3C` | `#F9F9F9` | 7.64 | 4.5 | 强调链接/文字,内容画布 |
| `accent-text-tile-bg` | `#0B5C3C` | `#FBFBFB` | 7.77 | 4.5 | 强调链接/文字,瓷砖/入口面 |
| `accent-text-card-bg` | `#0B5C3C` | `#FCFCFC` | 7.84 | 4.5 | 强调链接/文字,设置卡片面 |
| `accent-text-bar-bg` | `#0B5C3C` | `#FBFBFB` | 7.77 | 4.5 | 强调链接/文字,顶栏/命令栏 |
| `accent-text-hover` | `#0B5C3C` | `#E9E9E9` | 6.63 | 4.5 | 强调链接/文字,悬停态 |
| `accent-text-pressed` | `#0B5C3C` | `#E0E0E0` | 6.09 | 4.5 | 强调链接/文字,按压态 |
| `accent-text-selection` | `#0B5C3C` | `#DDE8E4` | 6.41 | 4.5 | 强调链接/文字,选中态 |
| `on-accent-accent` | `#FFFFFF` | `#0E6B47` | 6.54 | 4.5 | 主按钮/强调块前景字 |
| `danger-window-bg` | `#B91C1C` | `#F3F3F3` | 5.83 | 4.5 | 危险/报错文字,窗口参考底 |
| `danger-content-bg` | `#B91C1C` | `#F9F9F9` | 6.15 | 4.5 | 危险/报错文字,内容画布 |
| `danger-tile-bg` | `#B91C1C` | `#FBFBFB` | 6.25 | 4.5 | 危险/报错文字,瓷砖/入口面 |
| `danger-card-bg` | `#B91C1C` | `#FCFCFC` | 6.31 | 4.5 | 危险/报错文字,设置卡片面 |
| `danger-bar-bg` | `#B91C1C` | `#FBFBFB` | 6.25 | 4.5 | 危险/报错文字,顶栏/命令栏 |
| `control-edge-window-bg` | `#757575` | `#F3F3F3` | 4.15 | 3 | 控件边界,窗口参考底 |
| `control-edge-content-bg` | `#757575` | `#F9F9F9` | 4.38 | 3 | 控件边界,内容画布 |
| `control-edge-tile-bg` | `#757575` | `#FBFBFB` | 4.45 | 3 | 控件边界,瓷砖/入口面 |
| `control-edge-card-bg` | `#757575` | `#FCFCFC` | 4.49 | 3 | 控件边界,设置卡片面 |
| `control-edge-bar-bg` | `#757575` | `#FBFBFB` | 4.45 | 3 | 控件边界,顶栏/命令栏 |
| `control-edge-hover` | `#757575` | `#E9E9E9` | 3.80 | 3 | 控件边界,悬停态 |
| `control-edge-pressed` | `#757575` | `#E0E0E0` | 3.49 | 3 | 控件边界,按压态 |
| `accent-focus-window-bg` | `#0E6B47` | `#F3F3F3` | 5.89 | 3 | 焦点环/选中指示,窗口参考底 |
| `accent-focus-content-bg` | `#0E6B47` | `#F9F9F9` | 6.21 | 3 | 焦点环/选中指示,内容画布 |
| `accent-focus-tile-bg` | `#0E6B47` | `#FBFBFB` | 6.32 | 3 | 焦点环/选中指示,瓷砖/入口面 |
| `accent-focus-card-bg` | `#0E6B47` | `#FCFCFC` | 6.37 | 3 | 焦点环/选中指示,设置卡片面 |
| `accent-focus-bar-bg` | `#0E6B47` | `#FBFBFB` | 6.32 | 3 | 焦点环/选中指示,顶栏/命令栏 |
| `border-window-bg` | `#E0E0E0` | `#F3F3F3` | 1.19 | 只报告 | 装饰边框,只报告,窗口参考底 |
| `border-card-bg` | `#E0E0E0` | `#FCFCFC` | 1.29 | 只报告 | 装饰边框,只报告,设置卡片面 |
| `divider-window-bg` | `#E4E4E4` | `#F3F3F3` | 1.15 | 只报告 | 装饰分割线,只报告,窗口参考底 |
| `divider-card-bg` | `#E4E4E4` | `#FCFCFC` | 1.24 | 只报告 | 装饰分割线,只报告,设置卡片面 |

Opaque fallback — Dark (`alpha == 1.0`):

| ID | 前景 | 背景 | 比值 | 门槛 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `ink-window-bg` | `#F3F3F3` | `#202020` | 14.68 | 4.5 | 正文/标题,窗口参考底 |
| `ink-content-bg` | `#F3F3F3` | `#292929` | 13.11 | 4.5 | 正文/标题,内容画布 |
| `ink-tile-bg` | `#F3F3F3` | `#2D2D2D` | 12.41 | 4.5 | 正文/标题,瓷砖/入口面 |
| `ink-card-bg` | `#F3F3F3` | `#303030` | 11.89 | 4.5 | 正文/标题,设置卡片面 |
| `ink-bar-bg` | `#F3F3F3` | `#242424` | 13.99 | 4.5 | 正文/标题,顶栏/命令栏 |
| `ink-hover` | `#F3F3F3` | `#323232` | 11.55 | 4.5 | 正文/标题,悬停态 |
| `ink-pressed` | `#F3F3F3` | `#2B2B2B` | 12.76 | 4.5 | 正文/标题,按压态 |
| `ink-selection` | `#F3F3F3` | `#334940` | 8.73 | 4.5 | 正文/标题,选中态 |
| `muted-window-bg` | `#B4B4B4` | `#202020` | 7.86 | 4.5 | 次要文字,窗口参考底 |
| `muted-content-bg` | `#B4B4B4` | `#292929` | 7.02 | 4.5 | 次要文字,内容画布 |
| `muted-tile-bg` | `#B4B4B4` | `#2D2D2D` | 6.64 | 4.5 | 次要文字,瓷砖/入口面 |
| `muted-card-bg` | `#B4B4B4` | `#303030` | 6.37 | 4.5 | 次要文字,设置卡片面 |
| `muted-bar-bg` | `#B4B4B4` | `#242424` | 7.49 | 4.5 | 次要文字,顶栏/命令栏 |
| `muted-hover` | `#B4B4B4` | `#323232` | 6.18 | 4.5 | 次要文字,悬停态 |
| `muted-pressed` | `#B4B4B4` | `#2B2B2B` | 6.83 | 4.5 | 次要文字,按压态 |
| `muted-selection` | `#B4B4B4` | `#334940` | 4.67 | 4.5 | 次要文字,选中态 |
| `accent-text-window-bg` | `#78E1B4` | `#202020` | 10.26 | 4.5 | 强调链接/文字,窗口参考底 |
| `accent-text-content-bg` | `#78E1B4` | `#292929` | 9.16 | 4.5 | 强调链接/文字,内容画布 |
| `accent-text-tile-bg` | `#78E1B4` | `#2D2D2D` | 8.67 | 4.5 | 强调链接/文字,瓷砖/入口面 |
| `accent-text-card-bg` | `#78E1B4` | `#303030` | 8.31 | 4.5 | 强调链接/文字,设置卡片面 |
| `accent-text-bar-bg` | `#78E1B4` | `#242424` | 9.78 | 4.5 | 强调链接/文字,顶栏/命令栏 |
| `accent-text-hover` | `#78E1B4` | `#323232` | 8.08 | 4.5 | 强调链接/文字,悬停态 |
| `accent-text-pressed` | `#78E1B4` | `#2B2B2B` | 8.92 | 4.5 | 强调链接/文字,按压态 |
| `accent-text-selection` | `#78E1B4` | `#334940` | 6.10 | 4.5 | 强调链接/文字,选中态 |
| `on-accent-accent` | `#101418` | `#62D9A6` | 10.57 | 4.5 | 主按钮/强调块前景字 |
| `danger-window-bg` | `#FF99A4` | `#202020` | 8.03 | 4.5 | 危险/报错文字,窗口参考底 |
| `danger-content-bg` | `#FF99A4` | `#292929` | 7.17 | 4.5 | 危险/报错文字,内容画布 |
| `danger-tile-bg` | `#FF99A4` | `#2D2D2D` | 6.78 | 4.5 | 危险/报错文字,瓷砖/入口面 |
| `danger-card-bg` | `#FF99A4` | `#303030` | 6.50 | 4.5 | 危险/报错文字,设置卡片面 |
| `danger-bar-bg` | `#FF99A4` | `#242424` | 7.65 | 4.5 | 危险/报错文字,顶栏/命令栏 |
| `control-edge-window-bg` | `#9B9B9B` | `#202020` | 5.86 | 3 | 控件边界,窗口参考底 |
| `control-edge-content-bg` | `#9B9B9B` | `#292929` | 5.23 | 3 | 控件边界,内容画布 |
| `control-edge-tile-bg` | `#9B9B9B` | `#2D2D2D` | 4.96 | 3 | 控件边界,瓷砖/入口面 |
| `control-edge-card-bg` | `#9B9B9B` | `#303030` | 4.75 | 3 | 控件边界,设置卡片面 |
| `control-edge-bar-bg` | `#9B9B9B` | `#242424` | 5.58 | 3 | 控件边界,顶栏/命令栏 |
| `control-edge-hover` | `#9B9B9B` | `#323232` | 4.61 | 3 | 控件边界,悬停态 |
| `control-edge-pressed` | `#9B9B9B` | `#2B2B2B` | 5.09 | 3 | 控件边界,按压态 |
| `accent-focus-window-bg` | `#62D9A6` | `#202020` | 9.31 | 3 | 焦点环/选中指示,窗口参考底 |
| `accent-focus-content-bg` | `#62D9A6` | `#292929` | 8.31 | 3 | 焦点环/选中指示,内容画布 |
| `accent-focus-tile-bg` | `#62D9A6` | `#2D2D2D` | 7.87 | 3 | 焦点环/选中指示,瓷砖/入口面 |
| `accent-focus-card-bg` | `#62D9A6` | `#303030` | 7.54 | 3 | 焦点环/选中指示,设置卡片面 |
| `accent-focus-bar-bg` | `#62D9A6` | `#242424` | 8.87 | 3 | 焦点环/选中指示,顶栏/命令栏 |
| `border-window-bg` | `#343434` | `#202020` | 1.31 | 只报告 | 装饰边框,只报告,窗口参考底 |
| `border-card-bg` | `#343434` | `#303030` | 1.06 | 只报告 | 装饰边框,只报告,设置卡片面 |
| `divider-window-bg` | `#303030` | `#202020` | 1.23 | 只报告 | 装饰分割线,只报告,窗口参考底 |
| `divider-card-bg` | `#303030` | `#303030` | 1.00 | 只报告 | 装饰分割线,只报告,设置卡片面 |

Opaque fallback — OLED Pure Black (`alpha == 1.0`):

| ID | 前景 | 背景 | 比值 | 门槛 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `ink-window-bg` | `#F5F5F5` | `#000000` | 19.26 | 4.5 | 正文/标题,窗口参考底 |
| `ink-content-bg` | `#F5F5F5` | `#0B0B0B` | 18.05 | 4.5 | 正文/标题,内容画布 |
| `ink-tile-bg` | `#F5F5F5` | `#121212` | 17.18 | 4.5 | 正文/标题,瓷砖/入口面 |
| `ink-card-bg` | `#F5F5F5` | `#161616` | 16.60 | 4.5 | 正文/标题,设置卡片面 |
| `ink-bar-bg` | `#F5F5F5` | `#0A0A0A` | 18.16 | 4.5 | 正文/标题,顶栏/命令栏 |
| `ink-hover` | `#F5F5F5` | `#1E1E1E` | 15.29 | 4.5 | 正文/标题,悬停态 |
| `ink-pressed` | `#F5F5F5` | `#141414` | 16.90 | 4.5 | 正文/标题,按压态 |
| `ink-selection` | `#F5F5F5` | `#1B3027` | 12.85 | 4.5 | 正文/标题,选中态 |
| `muted-window-bg` | `#ADADAD` | `#000000` | 9.36 | 4.5 | 次要文字,窗口参考底 |
| `muted-content-bg` | `#ADADAD` | `#0B0B0B` | 8.77 | 4.5 | 次要文字,内容画布 |
| `muted-tile-bg` | `#ADADAD` | `#121212` | 8.35 | 4.5 | 次要文字,瓷砖/入口面 |
| `muted-card-bg` | `#ADADAD` | `#161616` | 8.06 | 4.5 | 次要文字,设置卡片面 |
| `muted-bar-bg` | `#ADADAD` | `#0A0A0A` | 8.82 | 4.5 | 次要文字,顶栏/命令栏 |
| `muted-hover` | `#ADADAD` | `#1E1E1E` | 7.43 | 4.5 | 次要文字,悬停态 |
| `muted-pressed` | `#ADADAD` | `#141414` | 8.21 | 4.5 | 次要文字,按压态 |
| `muted-selection` | `#ADADAD` | `#1B3027` | 6.24 | 4.5 | 次要文字,选中态 |
| `accent-text-window-bg` | `#78E1B4` | `#000000` | 13.23 | 4.5 | 强调链接/文字,窗口参考底 |
| `accent-text-content-bg` | `#78E1B4` | `#0B0B0B` | 12.40 | 4.5 | 强调链接/文字,内容画布 |
| `accent-text-tile-bg` | `#78E1B4` | `#121212` | 11.80 | 4.5 | 强调链接/文字,瓷砖/入口面 |
| `accent-text-card-bg` | `#78E1B4` | `#161616` | 11.40 | 4.5 | 强调链接/文字,设置卡片面 |
| `accent-text-bar-bg` | `#78E1B4` | `#0A0A0A` | 12.47 | 4.5 | 强调链接/文字,顶栏/命令栏 |
| `accent-text-hover` | `#78E1B4` | `#1E1E1E` | 10.50 | 4.5 | 强调链接/文字,悬停态 |
| `accent-text-pressed` | `#78E1B4` | `#141414` | 11.60 | 4.5 | 强调链接/文字,按压态 |
| `accent-text-selection` | `#78E1B4` | `#1B3027` | 8.83 | 4.5 | 强调链接/文字,选中态 |
| `on-accent-accent` | `#101418` | `#62D9A6` | 10.57 | 4.5 | 主按钮/强调块前景字 |
| `danger-window-bg` | `#FF99A4` | `#000000` | 10.34 | 4.5 | 危险/报错文字,窗口参考底 |
| `danger-content-bg` | `#FF99A4` | `#0B0B0B` | 9.70 | 4.5 | 危险/报错文字,内容画布 |
| `danger-tile-bg` | `#FF99A4` | `#121212` | 9.23 | 4.5 | 危险/报错文字,瓷砖/入口面 |
| `danger-card-bg` | `#FF99A4` | `#161616` | 8.91 | 4.5 | 危险/报错文字,设置卡片面 |
| `danger-bar-bg` | `#FF99A4` | `#0A0A0A` | 9.75 | 4.5 | 危险/报错文字,顶栏/命令栏 |
| `control-edge-window-bg` | `#8A8A8A` | `#000000` | 6.08 | 3 | 控件边界,窗口参考底 |
| `control-edge-content-bg` | `#8A8A8A` | `#0B0B0B` | 5.70 | 3 | 控件边界,内容画布 |
| `control-edge-tile-bg` | `#8A8A8A` | `#121212` | 5.43 | 3 | 控件边界,瓷砖/入口面 |
| `control-edge-card-bg` | `#8A8A8A` | `#161616` | 5.24 | 3 | 控件边界,设置卡片面 |
| `control-edge-bar-bg` | `#8A8A8A` | `#0A0A0A` | 5.73 | 3 | 控件边界,顶栏/命令栏 |
| `control-edge-hover` | `#8A8A8A` | `#1E1E1E` | 4.83 | 3 | 控件边界,悬停态 |
| `control-edge-pressed` | `#8A8A8A` | `#141414` | 5.34 | 3 | 控件边界,按压态 |
| `accent-focus-window-bg` | `#62D9A6` | `#000000` | 12.00 | 3 | 焦点环/选中指示,窗口参考底 |
| `accent-focus-content-bg` | `#62D9A6` | `#0B0B0B` | 11.24 | 3 | 焦点环/选中指示,内容画布 |
| `accent-focus-tile-bg` | `#62D9A6` | `#121212` | 10.70 | 3 | 焦点环/选中指示,瓷砖/入口面 |
| `accent-focus-card-bg` | `#62D9A6` | `#161616` | 10.34 | 3 | 焦点环/选中指示,设置卡片面 |
| `accent-focus-bar-bg` | `#62D9A6` | `#0A0A0A` | 11.31 | 3 | 焦点环/选中指示,顶栏/命令栏 |
| `border-window-bg` | `#262626` | `#000000` | 1.39 | 只报告 | 装饰边框,只报告,窗口参考底 |
| `border-card-bg` | `#262626` | `#161616` | 1.20 | 只报告 | 装饰边框,只报告,设置卡片面 |
| `divider-window-bg` | `#1F1F1F` | `#000000` | 1.27 | 只报告 | 装饰分割线,只报告,窗口参考底 |
| `divider-card-bg` | `#1F1F1F` | `#161616` | 1.10 | 只报告 | 装饰分割线,只报告,设置卡片面 |
<!-- palette:end contrast-opaque -->

## SkillPort 扩展 token

下列 token 是对 `style:native-glass` emerald 配色的项目扩展（不属于配色盘管理的 hex，可手工维护）。对比度为 2026-12-08 实测值：前景对所有交互表面（`window-bg` / `content-bg` / `tile-bg` / `card-bg` / `bar-bg` / `hover` / `pressed` / `selection` 的合成值）取最小值；wash 上的文字按 wash 合成到 `content-bg` / `card-bg` / `tile-bg` 后取最小值。

| Token | Light | Dark | 用途 | 最低对比度（Light / Dark / OLED 参考） | 门槛 |
| --- | --- | --- | --- | --- | --- |
| `secondary` | `#6A58D6` | `#A79BFF` | 次要数据系列、指示点 | 4.00 / 4.05 / 5.86 | 3.0 |
| `secondary-text` | `#5442BE` | `#B9AEFF` | 薰衣草文字 | 5.49 / 4.87 / 7.05 | 4.5 |
| `secondary-wash` | `rgba(124,108,224,0.12)` | `rgba(167,155,255,0.14)` | 薰衣草浅底；其上 `secondary-text` | 5.99 / 5.17 / 7.18 | 4.5 |
| `warning-text` | `#7A4F0A` | `#F0C06A` | 可更新、冲突、待处理 | 5.39 / 5.74 / 8.31 | 4.5 |
| `warning-wash` | `rgba(183,134,42,0.14)` | `rgba(240,192,106,0.12)` | 琥珀浅底；其上 `warning-text` | 5.90 / 5.99 / 8.43 | 4.5 |
| `info-text` | `#1F5F82` | `#8CCBE8` | 只读来源、提示 | 5.27 / 5.45 / 7.89 | 4.5 |
| `info-wash` | `rgba(58,143,183,0.12)` | `rgba(124,196,228,0.12)` | 天蓝浅底；其上 `info-text` | 5.80 / 5.79 / 8.13 | 4.5 |
| `danger-wash` | `rgba(194,86,111,0.12)` | `rgba(255,143,163,0.12)` | 错误浅底；其上 `danger` | 5.28 / 5.23 / 7.24 | 4.5 |
| `accent-wash` | `rgba(14,107,71,0.12)` | `rgba(98,217,166,0.12)` | 已安装 / 完成浅底；其上 `accent-text` | 6.41 / 6.44 / — | 4.5 |
| `control-bg` | `rgba(0,0,0,0.03)` | `rgba(255,255,255,0.09)` | 共享 `Secondary` 按钮独立中性控件面色（不透明链预合成到 `card-bg`，浅 `#F4F4F4` / 深 `#434343`）；配 `surface_hairline(control-bg)` 细描边 | 15.8 / 8.92 / —（`ink`） | 4.5 |

- 不透明模式下，wash 必须预合成到其所在父表面后再参与渲染（`alpha == 1.0`），不得在半透明卡片上再叠半透明 wash 造成双重变暗。
- 实现时这些 token 与 17 个规范 role 同住唯一的 Rust token 模块，并进入「浅色/深色 × Mica 参考/不透明」四链对比度测试。
- 图表系列顺序：`accent` → `secondary` → `info-text` → `warning-text` → `danger`；系列除颜色外须有图例文字或形状区分。
- 活动图中没有调用的格子用 0.08 的 `ink` 合成到 `chart_canvas`，不用 `hover`：不透明链的 `hover` 按 `window-bg` 预合成，深色下与图表底色几乎相同。四链中它与底色、与有调用的第一档的对比度都不低于 1.15。

## Do's and Don'ts

### Do

- Stratify material pickers honestly by host OS capability and hide unsupported options.
- Force opaque `Solid` (`alpha == 1.0`) unconditionally under High Contrast, Reduce Transparency, OLED Pure Black, Linux, and any backdrop or capture error.
- Keep `control-edge` (`>= 3.0:1`) distinct from decorative `border` and `divider` hairlines.
- Keep popups, menus, and secondary windows opaque on Windows 10 (`build < 22621`).
- Honor reduced-motion settings for **Optical Lens** glides and **Liquid Control** capsule morphs.
- 所有颜色、字号、圆角、间距只从唯一的 Rust token / typography 模块读取；页面不直接引用 gpui-component 组件，而是经过项目自己的 `ui` 封装层。
- 菜单、下拉与字体选择器使用 `popup_surface`，tooltip、toast 和批量栏使用遮盖度更高的 `notice_surface`；均为 1 px 描边、零外阴影。图表画布 `chart_canvas` 和预合成基底 `flyout` 四链恒不透明；底部悬浮胶囊批量操作条（共用部件 `ui::BulkDock`，中央技能页、平台页与项目页已采用；页面只提供已选数量与操作，「清除选择」由部件绘制）同属 Layer 4 浮层（`notice_surface()` 抑制滚动卡片重影、1 px 细边、顶部 1 px 镜面内高光 `dialog_top_highlight`、`{rounded.dialog}` 同心圆角、零外阴影 `.shadow_none()`、阻断指针穿透），已选计数胶囊经 `Tokens::flyout_accent_pill()` 从当前明暗模式的原始 `accent-wash` 合成到 `flyout()`（深色不透明 `#36443E`，浅色不透明 `#DFEBE6`，四链 `alpha == 1.0`），可见时由 `CardList` 追加显式底部滚动留白（基础下限 `size.bulk-dock-clearance = 96px`，换行增高时自适应增长）并同步在无模态打开时抬升右下角 toast 避免遮挡操作按钮（弹窗打开时归零，关闭后恢复）。这些非模态浮层不触发背景取景。
- 更新中心使用 `height_from()`，宽度上限 1024 px，标题区 52 px，底栏固定 64 px。表单、运行中的写入进度、纯摘要和无清单错误取 480 px，运行中的检查与重查取 760 px。新清单、确认和重置预览按实际首屏列表定高：不超过 3 项取 480 px，4 项起取 760 px。计数不含说明行，不看其他标签。加载和准备预览保持上档，首次为紧凑档。切换标签、选择、展开结果与进出子面板不改档，检查失败恢复保留清单的档位。尺寸按标题栏下的可用空间夹紧。确认应用子面板由顶部决策摘要卡（含分段分类计数带，数值使用 `Section` + `NORMAL (400)` + `tnum`）与中间弹性全量变更虚拟列表（覆盖更新、新增、保留、删除与清理，按风险降序排列；纯清空确认采用居中结构化确认卡）组成；写入进度页在 480 px 紧凑档内采用执行进度主卡 + 3 格分段计数带（`Succeeded` / `Skipped` / `Failed`）+ 真实观测活动流卡 + 底栏锁态说明与 `DangerSoft` 停止按钮；平台冗余/残留行采用双行布局（第 1 行 `semibold` 技能名 + `PlatformIcon` 与真实平台显示名胶囊，第 2 行副本数与截断路径元信息，右侧选择按钮随选中数在 `Ghost` 与 `DangerSoft` 间切换），并同步统一弹窗内所有平台名展示与顶部语义结果横幅。常规虚拟行高 72 px，检查失败与行内写入失败按可用宽度和字体测量，原因完整换行。结果区独立滚动，返回清单保留标签与选择；小窗正文可滚动，底栏始终可达。
- 写入失败行并列提供当前可用的重试、结果和占用入口，宽度不足时换行。重试选择与清单勾选分开。强制失败的「重新确认覆盖」使用共享居中弹窗，保留父窗原行与选择；占用详情不进入底图，取消后回到原行。原批量强制确认仍在更新中心内部，镜像需重新预览完整计划。
- 日志高级筛选、快捷键、平台管理和其他阻断操作统一使用居中 `Dialog`，不在右侧展开。标题栏下方四边至少留 16 px。弹体使用 12 px 圆角、1 px `dialog_border`（Mica 链浅色 `rgba(0,0,0,0.14)` / 深色 `rgba(255,255,255,0.16)`，不透明链取 `surface_hairline(window_bg)` 且 `alpha == 1.0`）和顶部 1 px 镜面内高光 `dialog_top_highlight`（Mica 链浅色 `rgba(255,255,255,0.90)` / 深色 `rgba(255,255,255,0.18)`，不透明链预合成至 `dialog_surface` 且 `alpha == 1.0`），不加外阴影。Mica 链下弹体分为两态：模糊就绪态使用通透磨砂表层 `dialog_glass_surface`（浅色 `rgba(255,255,255,0.64)` / 深色 `rgba(14,14,14,0.62)`），采样瞬态或取景受限回退态保持高遮盖保护面 `dialog_surface`（浅色 `0.92` / 深色 `0.91`）以防清晰字影穿透与无钳制极端底色跌破 AA；不透明/高对比/减透明/Solid 链均恒为 `flyout()`（`alpha == 1.0`）。`closable()` 提供关闭按钮和可滚动正文，固定高度工作台自管正文滚动。技能详情用 `merged_header()` 合并为最小高 52 px 的顶栏（150% 字号及双行标题/摘要允许自然增高，避免裁切）。关闭锁与点击空白处关闭的规则按原入口保留。
- 在支持透明效果的 Windows 11 Mica 和 Mica Alt 窗口中，叠层从本窗标题栏下的工作区和下层弹窗取得干净画面，先排除凭据、占用详情和临时浮层，再合成、`12 lp` 高斯模糊、色彩保真增强（`GLASS_VIBRANCY = 1.30x`）、极性安全动态范围钳制（浅色 `>= 0xD0 (208)` / 深色 `<= 0x68 (104)`）与轻度压暗 `scrim`（浅色 `rgba(0,0,0,0.06)` / 深色 `rgba(0,0,0,0.12)`，全链含不透明链维持半透明例外）各一次。离屏模糊画布以预乘半透明基底起底（浅色 `0.42` / 深色 `0.48`）以保持标题栏以下 Windows 11 Mica 壁纸色调连续，并在模糊就绪后暂停底层工作区重复提交 GPU 绘制以消除清晰重影（保留布局、滚动、选择与焦点恢复）。最上层与标题栏保持清晰，只有栈顶弹窗接收业务输入。尺寸、DPI、字号、主题、材质、目标或栈变化时弃用旧画面；前景进度不触发重采。末层关闭即释放底图，恢复原焦点、选择和滚动位置。高对比度、关透明、纯色及不支持的平台用实色弹体，不取景。取景受限时保留页面和轻遮罩，不以壁纸代替工作区。
- 弹窗内的菜单或下拉先响应 Esc 和点外操作，不连带关闭弹窗。新弹窗覆盖父窗时，取消父窗已显示或正在等待的提示。关闭通知不改变当前输入焦点。退层时先回原触发控件；控件已消失则把焦点放回仍可操作的顶层或页面。
- 弹窗内的列表区与内容卡片表面使用专属轻透表面 `modal_card_surface`（Mica 链浅色 `rgba(255,255,255,0.28)` / 深色 `rgba(255,255,255,0.04)`，不透明链维持 `card-bg` 且 `alpha == 1.0`），避免用高不透明度 `card-bg` 盖死玻璃外壳（更新中心列表区用 `{rounded.well}` + 1 px 描边、行内只保留 `divider` 分隔线且空状态在同一表面内居中；技能详情、`Marketplace` 与 `Obsidian` 弹窗阅读卡片及右侧信息区块卡片用 `{rounded.card}` + 1 px 描边）。Markdown 预览内部表面统一派生于 `src/theme/tokens/markdown.rs`（零颜色字面量）：`markdown_table_surface`（浅 `0xFFFFFF @ 0.24` / 深 `0x000000 @ 0.16`）、`markdown_table_head_surface`（浅 `0x000000 @ 0.03` / 深 `0xFFFFFF @ 0.04`）、`markdown_code_surface`（浅 `0x000000 @ 0.03` / 深 `0x000000 @ 0.22`）、`markdown_inline_code_surface`（浅 `0x7C6CE0 @ 0.11` / 深 `0x6A58D6 @ 0.18`）、`markdown_inline_code_border`（浅 `0x7C6CE0 @ 0.24` / 深 `0xA79BFF @ 0.26`）、`markdown_blockquote_surface`（浅 `0x0E6B47 @ 0.07` / 深 `0x62D9A6 @ 0.07`）、`markdown_alert_surface(MarkdownAlertTone)`（`info_wash @ 0.09` / `accent_wash @ 0.08` / `warning_wash @ 0.10` / `danger_wash @ 0.09` / `secondary_wash @ 0.09`）；Mica 链轻透透底，不透明链全部预合成至 `alpha == 1.0`。描边取 `Tokens::surface_hairline(surface)`，按所在表面合成（弹窗传基于 `dialog_glass_surface` 的 `dialog_ground()`，非弹窗 `DocumentReader::preview_inline` 传 `card_bg`）；共享的 `border` 按 `window-bg` 合成，在深色不透明链的弹窗上几乎看不见。
- 长列表（技能、日志、导入预览、用量表）一律虚拟化，行高固定，加载用同高骨架。行宽由共用组件 `ui::virtual_list` 保证：每行至少与列表可视区同宽，页面不必声明，行尾操作因此靠右对齐。需要横向滚动的表格在行上用 `w` 或 `min_w` 声明更宽的行。行内容放不下时不会撑宽列表，长文字要在行内单行截断。
- 数据表（技能使用页的“调用排名”和“未使用”）：表头高 32 px，固定在列表上方，`meta` + `muted`。行高 40 px，随字号增高，一行只放一行文字，行间用 1 px `divider`。每列的表头与内容共用同一宽度和对齐，数字右对齐，数量带千位分隔符，序号不带。主数值用 `ink` 加粗，其余数值和序号用 `meta` + `muted`。可排序的表头是按钮，当前列用 `ink`、加粗并带方向箭头。只有名称列伸缩，其余列宽取自 token 并随字号缩放。固定列里长度不定的名称（用户自定义的平台）单行截断，完整内容写进悬停提示。行没有点击动作时不加悬停底色和手形光标。宽度不足时按表声明的次序收起整列，内容移到悬停提示，不压窄列，也不裁切数值。比例条高 6 px，`accent` 填充在 `pressed` 轨道上，旁边必须有它表示的数字。
- **技能体检页（Skill Audit，Local-only）**：顶部 56 px `PageHeader`（含「归档记录」「导出报告」次要操作与主色「重新体检」按钮）下方依次为单条 4 格分段预算摘要条（Segmented KPI Strip：`card-bg` + 1 px `border` + `{rounded.card}`，内部 3 条 1 px 竖向 `divider` 均分，零嵌套卡片与外阴影；数值用 `Display` + `NORMAL (400)` + `tnum`；第 4 格暂存时实时显示后端净变化，常态展示 8 KB 预算与扫描提示，严禁主观健康分）、Agent 作用域条（按合并 Universal 后的真实常驻估算呈现胶囊，超过 `8,000 B` 宿上限时附 `Tone::Danger` 的 `> 8 KB` 截断风险徽章与可完整纳入数 tooltip）、6 类确定性诊断筛选条与可折叠全局指令摘要卡。左侧虚拟表（复用 32 px 表头与随字号增高的固定行高）选中检查行采用 `accent-wash`（而非在 `card-bg` 上叠加 `selection`，避免深色链 `muted` 跌破 `4.5:1`）；右侧检查器的 Top 5 大文件占比条（高 6 px、`{rounded.pill}`）采用 `pressed` 预合成至 `chart_canvas()` 的实体轨道 + `accent` 填充。底部悬浮暂存优化栏（`StagingDock`）复用 Layer 4 `ui::BulkDockFrame::standalone`（`notice_surface()` + 1 px `popup_edge()` + 顶部 `dialog_top_highlight` + 四链 `alpha == 1.0` 的 `flyout_accent_pill()` 计数胶囊，阻断穿透、追加虚拟表底部留白并抬升右下角 toast）。5 组审阅执行弹窗（`780 × 680 px`）与技能归档历史弹窗（`760 × 600 px`）复用居中毛玻璃 `ui::Dialog`（模糊就绪 `dialog_glass_surface` / 回退 `dialog_surface` / 不透明链 `flyout()`，内部卡片统一使用 `modal_card_surface()` + `Tokens::surface_hairline(dialog_ground())` + `{rounded.well}`）。不透明链下 Skill Audit 新增实体数据底面（分段 KPI 卡、表格与检查器卡片底面、占比条轨道与填充、`StagingDock` 底面与计数胶囊、不透明弹窗面板与内部卡）强制 `alpha == 1.0`，同时保留共享 `scrim()`（`0 < alpha < 1`）与透明按钮（`Tint::TRANSPARENT`）既有例外。
- 交互控件都要有显式 `.id(...)`、角色与可访问名称；图标按钮必须有 tooltip 与可访问名称。
- **共享按钮语义与 DA15 光标契约**：`ui::Button`、`ui::IconButton` 与页头 `ui::GlyphIconButton` 共用 `ui::button_palette`（九种变体：`Primary` / `Secondary` / `Ghost` / `Destructive` / `DangerGhost` / `ExternalLink` / `AccentSoft` / `WarningSoft` / `DangerSoft`），均保持无外阴影、2 px 即时内嵌焦点环与四链 WCAG 2.2 AA（`>= 4.5:1`）。`Secondary` 采用区别于 `card-bg` 的独立中性面色 `{colors.control-bg}` 配 `surface_hairline(control-bg)` 细描边（不强加 `3:1` 粗 `control-edge`）；禁用态回退至内收的 `control_disabled` / `control_disabled_border` 与 `muted` 文字，与可用态一眼可分。`AccentSoft` / `WarningSoft` / `DangerSoft` 分别派生自既有 `{colors.accent-wash}` / `{colors.warning-wash}` / `{colors.danger-wash}` 与 `0.24` alpha 细描边（不透明链预合成至 `card-bg` 保持 `alpha == 1.0`），用于刷新/重试、强覆写警示与删除清理/中止等柔和语义操作，不抢占单视口唯一的实心 `Primary` / `Destructive` 主按钮焦点（`F4` / `DA10`）。`DangerGhost` 用于行内或低频破坏性操作（`danger` 文字 + `danger-wash` 悬停/按压底色，且均保留二次确认弹窗）；`ExternalLink`（独立隔离在 `src/ui/external_link.rs`）用于打开外部浏览器链接，采用 `accent-text` + 单色外链图标 + `Role::Link` + 全应用唯一允许的手型光标（禁用时退回默认箭头）。只读状态（如已激活目标的 `Active`、凭据存储状态的 `Saved`）拍平为语义或元信息徽章（`Role::Status`），不绘制为禁用按钮，也不与危险操作混排。应用内其他按钮、卡片、折叠头、列表行与选择器一律保持桌面默认箭头光标，并由 `tests/style_guard.rs` 的 `cursor-pointer` 规则静态守卫。

### Don't

- Never paint a synthesized gradient blob field or CSS `backdrop-filter` mimic inside GPUI when OS **System Backdrop** is available.
- Never show non-functional placeholder **HyperGlass** sliders on operating systems that cannot honor them.
- Never fork or patch upstream GPUI merely for visual glass polish.
- Never let pure `#000000` or `#FFFFFF` leak into component rules outside `:root` / `:root[data-theme=...]` token blocks in Web/Tauri builds.
- 不在 token 模块之外写颜色字面量（hex、`hsla(` 数值、`white()` / `black()` 等命名颜色）；不在 typography 模块之外调用 `text_size(`。
- 不使用 `FontWeight::MEDIUM`（500）；不使用 gpui-component 自带阴影的 `.dropdown_menu(...)` 与 `Button::tooltip("...")`。
- 不给卡片、菜单、tooltip 加外阴影；不用渐变、光斑、发光描边或大面积高光装饰。
- 不复用同一图标表示两个不同入口；状态不只靠颜色表达。
- 不把标题栏视图包进 `.cached(...)`（会丢失标题按钮命中测试与 Snap Layouts）。
- 不在 `src/ui/external_link.rs` 以外的生产代码中调用 `.cursor_pointer()` 或 `CursorStyle::PointingHand`（`style_guard` `cursor-pointer` 规则强制防回退）。

## Responsive Behavior

- Stack the Settings `PageHeader` inline search below the title when measured space beside the title falls below `260 px`, and wrap the 3-section `Segmented::tabs` strip onto multiple lines without clipping on narrow widths.
- Wrap setting-card trailing controls onto their own row whenever remaining label width falls below `120 px`.
- Switch toolbar/title strips into compact density metrics (`32 px` / `40 px` / `38 px`) on compact windows.
- 技能使用页的断点按内容宽度算，即窗口宽减侧栏再减左右各 24 px 页边距：
  - 940 px 及以上：列表右侧有一栏，放活动图和最近调用，打开的统计详情占用这一栏。栏宽为内容宽度的 28%，限制在 360–520 px。
  - 940 px 以下：没有右栏，“活动”成为第三个标签，不显示数量。列表、活动和详情轮流占用同一块位置。内容宽度 744 px 及以上时，活动图与最近调用、详情的数据与项目分布左右并排，更窄时上下排列。
  - 标签与筛选放不下一行时换行，不缩小、不裁切。
- 数据表变窄时逐列收起，技能名在 100% 字号下至少留 200 px，放不下时先收起下一列。收起的内容在行的悬停提示里，当前排序列收起后排序不变。
  - “调用排名”：会话、项目、比例条、状态、最近使用、序号。技能、调用次数和“打开”始终保留。
  - “未使用”：累计调用、状态、来源、最近使用。技能、“打开”和“解除链接”始终保留。
- 技能体检页（Skill Audit）复用技能使用页的内容宽断点（`940 px`）与右侧检查器栏宽规则（`28%`，夹紧 `360–520 px`）：`>= 940 px` 左右并排表格与检查器，`< 940 px` 切为单栏并在返回列表时恢复原滚动位置与键盘焦点。表格变窄时在 100% 字号下为技能名至少留 `188 px`，依次收起「可见性、挂载方式、正文、闲置、问题」，始终保留「勾选框、技能、常驻、磁盘」；收起列进入行 tooltip 且不影响当前排序。

## Known Gaps

- **2.10 技能详情弹窗毛玻璃提透、Design Atlas 语义排版与检查器重构（DG-06，2026-12-30）**：维护者确认本机验证无问题，同意关闭 [#212](https://github.com/bahayonghang/skillsport/issues/212) 和父规格 [#206](https://github.com/bahayonghang/skillsport/issues/206)。实现票 [#207](https://github.com/bahayonghang/skillsport/issues/207) 至 [#211](https://github.com/bahayonghang/skillsport/issues/211) 已合入本地 `dev` 合并提交 `0bad1818`（包含 `55613929`、`e1b917f1`、`02d07e2b`、`e2f6a046`、`d2ba1603`、`15a04a9c` 与评审返修 `9637b173`）；`design_catalog.py validate --root .` 通过（`0 error(s), 1 warning(s)`，仅既有 `> 64 KB` 非阻断体积提示），返修前完整 `just ci`（`s202`）退出 0（708.5s），返修后 `clippy -D warnings` 与受影响/关联测试套件全部通过（`s203` 中 `settings_wide_layout::search_jump_...` 并发波动随即单独复跑 1/1 通过，并补跑 `rules_page`、`shell_palette`、`shell_settings`、`shell_sidebar`、`skill_detail`、`skills_cli_page`、`workspace_step_back` 全部通过）。
  - 维护者未随签收提供 `100% / 125% / 150%` DPI 或 `80% / 100% / 150%` 字号逐格截图、系统构建号与 DWM 读回数值、Track A `UIAutomationClient` 快照、Track B 前景 Mica 像素采样与键盘焦点日志、PresentMon `60 s` 空闲帧 `displayed_frames <= 1` 日志、不透明链逐面像素读回或相对基线 `54789a38` 的同样本对照图；上述未附带数值与视觉样本仍记为未记录/未验证，不据此回填或虚构真机遥测矩阵。

- **2.9 设置页中轴精修、Kubai Icons 与 2.1.0 升级（SK-06，2026-12-29）**：维护者确认真机验证无问题，同意关闭 [#205](https://github.com/bahayonghang/skillsport/issues/205) 和父规格 [#199](https://github.com/bahayonghang/skillsport/issues/199)。自动化门禁已于 `4d732406`（合入 `dev` 提交 `246e598d`）通过全量 `just ci`、`just audit`（`0 blocking advisories`）、102 项打包/版本 Node 单测及 `design_catalog.py validate --root .`（`0 error(s), 1 warning(s)`，仅既有 `> 64 KB` 非阻断体积提示）。
  - 维护者未随签收提供 125% / 150% DPI 逐格截图、系统构建号与 DWM 读回数值、Track A `UIAutomationClient` 快照、Track B 前景 Mica 像素采样、PresentMon 60 s 空闲帧日志、`VERSIONINFO` / `smoke-identity.json` 本地安装包实测体积与解包记录或 macOS/Linux 包内 `THIRD-PARTY-NOTICES.txt` 运行时校验；上述未附带数值样本仍记为未记录，不据此回填或虚构真机遥测矩阵。

- **2.8 设置页、主侧边栏与按钮控件优化（SS-08，2026-12-29）**：维护者确认真机验证无问题，同意关闭 [#198](https://github.com/bahayonghang/skillsport/issues/198) 和父规格 [#190](https://github.com/bahayonghang/skillsport/issues/190)。自动化门禁已于 `6648fa4d`（合入 `dev` 提交 `b21fca2f`）通过全量 `just ci`（含 `style_guard`、`design_drift`、`contrast`、`settings_wide_layout`、`shell_settings`、`shell_sidebar` 与全 workspace clippy/测试）及 `design_catalog.py validate --root .`（`0 error(s), 1 warning(s)`，仅既有 `> 64 KB` 非阻断体积提示）。
  - 维护者未随签收提供 125% / 150% DPI 逐格截图、系统构建号与 DWM 读回数值、Track A `UIAutomationClient` 快照、Track B 前景 Mica 像素采样或 PresentMon 60 s 空闲帧日志；上述未附带数值样本仍记为未记录，不据此回填或虚构真机遥测矩阵。

- **2.5 技能详情与批量栏（SD-05，2026-12-28）**：维护者确认手动验证无问题，同意关闭 [#163](https://github.com/bahayonghang/skillsport/issues/163) 和父规格 [#158](https://github.com/bahayonghang/skillsport/issues/158)。[合并回归记录](https://github.com/bahayonghang/skillsport/issues/163#issuecomment-7956334330)覆盖整卡点击、内部控件隔离、详情顶栏安装、浮栏空白防穿透及末行留白。
  - [后续同窗磨砂复验](docs/specs/update-recovery-modal-glass/tickets.md)使用 `809655b9` 的 Windows 11 x64 Release，系统构建 26300。120 DPI 下亮暗 Mica 的 DWM 读回为 2，Mica Alt 为 4，纯色为 1；详情进入确认后退层，父窗恢复清晰。安装、管理、新增三层跨 120 和 144 DPI 后保留安装选项。当前弹窗取景规则替代早期仅以壁纸退场的预期。
  - 维护者未随签收提供原 2.5 视觉矩阵逐格的窗口尺寸、壁纸和 DWM 读数；上列实测仅代表实际采样组合，不据此填补历史矩阵。

- **OLED 纯黑**：`-oled` token 与对比度表随 `apply` 生成并保留；2.0 未开放该选项，2.1.0 继续保留 `-oled` token，暂不开放 `black` UI 选项。
- **未提供的材质**：Acrylic、HyperGlass（Optical Lens / Liquid Control）不在 2.0 范围；macOS 与 Linux 在 2.0 一律不透明。
- **引擎版本**：SkillPort 自 2.7 起锁定官方 `gpui =0.3.0` 与 gpui-kit v1.1.0。2.7 UP-02 / UP-09 已在 Windows 11 build 26300 上完成新版本实机复验（见下方条目）；更早的 W0-06 至 2.6 条目保留为对应版本历史记录。design-atlas 中标为 run 的 GPUI 做法锚定在 gpui-kit v0.12.0 / `gpui-pre =0.3.15`。W0-06 骨架（`crates/skillport-desktop`）在 Windows 11 build 26300、深色、125% DPI 下的历史复验结果：
  - **Mica 根插件**：run（2.7 已在新版本前台复验）。`MaterialRootPlugin` 在 Mica 下透明、不透明时绘制 `window-bg`。前台窗口读回 `DWMWA_SYSTEMBACKDROP_TYPE = 2`、`DWMWA_USE_IMMERSIVE_DARK_MODE = 1`，标题栏一行 1050 个采样点有 7 种颜色。不透明回退（debug 构建 `SKILLPORT_DEBUG_OS_BUILD=22000`）下同一行只有 `#202020` 一种颜色；GPUI 的 Opaque 分支不写 backdrop 属性，读回值为 0（DWM 默认）。
  - **无阴影菜单**：run（2.7 已在新版本复验）。`Popover::new(..).appearance(false)` 加自绘 `shadow_none()` 内容，边缘像素从背景直接到 1 px 边框再到 flyout 底色，没有光晕过渡。
  - **扁平 tooltip**：run（2.7 已对照源码与新版本复验）。`Tooltip::new(..).shadow_none()` 有效（gpui-component 1.1.0 源码仍在 `shadow_md()` 之后才应用调用方样式）；`Button::tooltip(..)` 仍带默认阴影，不得使用。
  - **字重 400/600**：单元测试与 2.7 新版本截图目视成立（标题 600、列表 400）；未测量实际解析到的字体文件。
  - **`.cached` 标题栏**：源码复核仍成立，gpui 0.3.0 的 `reuse_prepaint` / `reuse_paint` 不回放 `window_control_hitboxes`。未缓存的标题栏在 2.7 新版本上复测 `WM_NCHITTEST` 与旧版逐点一致，返回 2 / 8 / 9 / 20（拖动 / 最小化 / 最大化 / 关闭），内容区返回 1；缓存版本未实测。
  - **历史未验证**：100% DPI、真实高对比度、真实关闭透明效果、非活动窗口的平色、Windows 10（浅色模式与 150% DPI 已在 2.7 补测）。
  - **W1-03 运行时切换**（同一主机，debug 构建，隔离数据目录；历史记录）：浅 / 深 × Mica / Mica Alt / 纯色无需重启，前台读回 `DWMWA_SYSTEMBACKDROP_TYPE` 依次为 2 / 4 / 1（纯色时应用写入 `DWMSBT_NONE`），`DWMWA_USE_IMMERSIVE_DARK_MODE` 与应用模式一致；纯色时标题栏一行只有一种颜色（浅 `#F3F3F3`、深 `#202020`）。固定深色时模拟系统切换（先按 GPUI 的做法写入系统值 0），应用随后写回 1，标题栏采样与切换前逐像素相同；深色系统上固定浅色读回 0。高对比度与关闭透明效果在应用内模拟（不改系统设置）后变为不透明。真实系统开关下的行为仍未验证。
  - **2.7 UP-01 升级前后对比（2026-12-25，Windows 11 build 26300，125% DPI、Balanced 电源、后台窗口、系统动效关闭，CPU 占用 7–9%，同一份 `20261209` 种子样本，两版 Release 交替测量，1 预热 + 5 轮，中位数，括号内为范围）**：旧版为 `8f1c5158`，新版为 `b57b71fb`。
    - 首页首帧 `364.22 ms`（`338.18–367.58`）变为 `328.54 ms`（`323.96–354.26`），预算 `<= 350 ms`。旧版在另一次单独测量中为 `326.88 ms`，首帧受运行时刻影响，不能据此认为新版更快。
    - 首页滚动 p95 `2.10 ms`（`1.94–2.26`）变为 `2.04 ms`（`1.93–2.11`）；1 万个中央技能 List 滚动 p95 `4.96 ms`（`4.53–5.18`）变为 `4.85 ms`（`4.69–5.08`），预算 `<= 8 ms`。
    - 1 万个中央技能的命令面板搜索 p95 `42.92 ms`（`42.59–45.34`）变为 `42.25 ms`（`42.00–43.67`），预算 `<= 50 ms`。
    - 静置 60 秒的重绘帧：旧版 5 轮均为 `0`，新版 3 轮为 `0 / 4 / 0`，中位数都是 `0`。
    - smoke 身份的 NSIS 安装包由 `23,954,061` 字节变为 `24,075,936` 字节，预算 `25,000,000` 字节。
    - 未测：前台窗口、高性能电源计划、PresentMon（Grid 滚动数值见下方 `rc2` 复测）。
  - **2.7 UP-02 与 UP-09 真机复验（2026-12-25，Windows 11 build 26300，125% DPI / `dpi=120` 与 150% DPI / `dpi=144`，Release 构建 `rc2` = `eb4e8213`，隔离样本）**：
    - **前台 Mica 与升级对照（UP-02）**：官方 `windows_check.py --phase visual --foreground` 四组探针（61 个 UIA 节点）4/4 `PASS`，前台读回 `DWMWA_SYSTEMBACKDROP_TYPE = 2`（Mica）与 `1`（不透明）、`DWMWA_USE_IMMERSIVE_DARK_MODE = 0 / 1`。升级前（`8f1c5158`）对升级后（`b57b71fb`）在 125%（不透明与 Mica）及 150% DPI 下浅/深各 22 张逐像素对照，静态页面全部差异 0，使用页行高按设备像素取整差 ≤1 px，滚轮改为到边缘后带动外层；`rc1`（`22c7c9c7`）对 `rc2`（`eb4e8213`）44 张全应用巡检（含使用页 5 组视图）及 108 张矩阵重叠图页头以下像素差异全为 0。标题栏 `WM_NCHITTEST`（拖动/最小化/最大化代码 9/关闭）与升级前逐点一致；详情弹窗、使用页与更新中心（120 条样本）嵌套滚动正常；smoke 身份 NSIS 覆盖安装→启动→卸载退出码全 0，产物哈希一致，用户数据与真实目录不变。
    - **技能使用页矩阵、流程与受影响页面（UP-09）**：在 125% DPI 采集 `{Light, Dark} × {Mica, Opaque}` × 中英文 × `80% / 100% / 150%` 字号 × `760×640 / 1100×700 / 1440×900 / 2048×1000 / 2560×1200` 共 153 张截图（含全部 45 组详情截图，Mica 读回 `2`、不透明读回 `1`，逻辑客户区与目标尺寸 0 px 误差），16 个拼图子画面经抽查无裁切、重叠或溢出，间距层级、调用次数单一焦点、千位分隔符与 Token 单位、完整时间、深色比例条与无阴影浮层均通过。`flow_188.py` 16/16 全过（切换平台与标签、排名/未使用排序与反向、数据源 8 平台菜单、30/60/90 天计数、从排名和最近调用开合详情、解除链接并核对磁盘移除 `.claude/Another-loose-one`、开着详情往返跨过 1220 px 断点、刷新更新扫描时间）。`#182` 受影响的其余页面与升级后改版前（`up180`）对照差异为 0，仅“添加技能”弹窗长描述由硬切断变为省略号结尾。
    - **`rc2` vs `base` 最终性能与空闲基准（Balanced 电源、后台窗口、125% DPI、`motion=false`，1 预热 + 5 轮，主机 CPU 13.4–47.2%）**：冷启动首帧 `403.43 → 378.52 ms`（两版受后台与负载影响高于 350 ms 参考线，新版更低）、首页滚动 p95 `2.21 → 1.92 ms`（`<= 8 ms`）、1 万中央技能 List 滚动 p95 `5.44 → 5.10 ms`（`<= 8 ms`）、Grid 滚动 p95 `5.50 → 5.31 ms`（`<= 8 ms`）、1 万中央技能搜索 p95 `43.70 → 44.83 ms`（`<= 50 ms`，第 4 轮 40.1% CPU 下有一次 `58.31 ms`）；单窗口串行 3 轮 60 秒空闲帧 `0 / 0 / 27`（中位数 `0`）。
    - **剩余未验证缺口**：125% 与 150% DPI 微软拼音人工打字（含组字失焦提交）、真实鼠标触发贴靠布局弹出/标题栏拖动与双击/鼠标拖动跨断点、弹窗与菜单动画目视、真机纯键盘遍历与焦点环目视（后台窗口读不到焦点，由挂载测试覆盖）、读屏软件试听、资源管理器中 smoke 安装包图标目视、SSH/WSL 远程目标实机切换、市场联网预览/导入与 Obsidian 非空仓实机截图、技能使用页自身帧时测量（现有 `--perf-*` 不支持本页）、PresentMon、前台性能与高性能电源计划、开启系统动效（`motion=true`）、真实系统高对比度与关闭透明开关及 Windows 10。用户已于 2026-12-25 确认按推荐方案收口并合入本地 `dev`。
  - **2.1 UI-07 真机复验（旧版本，2026-12-20，Windows 11 build 26300，125% DPI / `dpi=120`，Release 构建，隔离样本）**：
    - **125% DPI 视觉矩阵与交互**：完成浅/深色 × Mica/不透明 × 1280×800 / 1920×1080 / 2560×1440 覆盖 Settings 六子页、Dashboard、Central Skills（Grid/List、Facet 展开与收起）、150% 字号缩放（`font_scale_v1=1.5`）及键盘 Tab 2 px emerald 内嵌焦点环复验；官方 `windows_check.py --phase visual` 四组探针（61 个 UIA 节点）4/4 通过，前台读回 `DWMWA_SYSTEMBACKDROP_TYPE = 2`（Mica，标题栏浅 6–7 色 / 深 16–17 色）与 `1`（纯色），`DWMWA_USE_IMMERSIVE_DARK_MODE = 0 / 1`。中文 `FontPicker` 实测输入 `微软雅黑` 即时命中 `Microsoft YaHei`，回车即刻生效更新 Specimen 并持久化至 SQLite，下拉浮层 1 px 描边无外阴影。期间实机检出并修复 5 项缺陷（Readiness 因子轨纵轴塌陷、1280 窄窗工具栏重叠与页头副标题硬裁切、4 列卡片状态胶囊挤残标题、150% 字号下 Band 3 标签下伸部与状态胶囊截断均已补齐自动化回归测试，`AI Tag rate limit` 格式塔间距与字体重置按钮对齐经真机补采确认 0 px 对齐），全部补采通过。
    - **`--perf-report` 性能基准（1 预热 + 5 正式轮，非激活干净静置 + 前台 240 Hz 对比）**：Dashboard 滚动 CPU `p95` 中位数 `2.24 ms`（前台 240 Hz 实测 `1.85 ms`，预算 `<= 8 ms`）、Dashboard 60 s 静置空闲帧中位数 `0`（5 正式轮 `0 / 0 / 0 / 8 / 0`，预算 `0`）、Central 10k List 滚动 `4.01 ms`（`<= 8 ms`）、Central 10k Grid 滚动 `4.42 ms`（`<= 8 ms`）、Central 10k 搜索 `45.53 ms`（前台实测 `15.97 ms`，`<= 50 ms`）、5k 样本 `WorkingSetPrivate` 峰值 `87.2 MiB`（`<= 200 MiB`）。
    - **剩余未验证缺口**：本机未安装 PresentMon，ETW 级 `idle_frames_upper` 与 `first_present_ms` 尚未采集；本机系统动效开关处于关闭状态（`motion=false`，执行减动效瞬切路径），开启系统动效后的 `SmoothScroll` 连续滚轮插值观感仍待开启系统动效的真机复验；本机电源计划为 Balanced（非 High Performance 参考计划）；100% / 150% 系统 DPI、真实系统高对比度/关闭透明开关、非活动窗口 Mica 平色与 Windows 10 仍待补充真机复验。
  - **2.2 UI-06 真机复验（旧版本，2026-12-21，Windows 11 build 26300，125% DPI / `dpi=120`，Release 构建，隔离样本，commit `7c330713`，`dirty=false`）**：
    - **125% DPI 视觉矩阵与反模板复核**：官方 `windows_check.py --phase visual --foreground` 四组探针（61 个 UIA 节点）4/4 `PASS`，前台读回 `DWMWA_SYSTEMBACKDROP_TYPE = 2`（Mica）与 `1`（纯色）、`DWMWA_USE_IMMERSIVE_DARK_MODE = 0 / 1`。完成 19 组真机截图矩阵覆盖 `{Light, Dark} x {Mica, Opaque} x {1280x800, 1920x1080, 2560x1440}`、中英文双语与 `80%` / `150%` 字号缩放，并在 `1280x800 @ 125% DPI` 下显式采集展开 Facet 中栏与真实 Win32 `Ctrl+B` 收起至 `52 px` 图标轨（实测 `290 px -> 65 px` 物理像素，保留居中 `32x32` 逻辑槽与 `3 px` 左缘主色竖条）。真机像素核验确认：更新中心居中弹窗误差 `<= 1 px`，Light/Dark Mica 遮罩透出暗化工作台且无实心灰墙，Dark Solid 遮罩与弹体 100% 均匀不透明（`unique_colors=1`），八桶分栏单行无换行，Check updates 单选卡与默认偏好行分离清晰；最左主侧边栏 `Platforms`/`Projects` 折叠箭头严格同列对齐、`1 px` 底部分隔锚定 `Settings`；中间 Facet 面板退居次级无白框且无 `3 px` 绿竖条冲突，Dark Mica 激活态琥珀胶囊 `6.57:1`、薰衣草胶囊 `5.67:1`，GitHub 三级树 `1 px` 引导线与剥离 `owner/` 短名及 Local 两级列表清晰，悬停 `...` 浮层 0 px 标签抖动，弹窗关闭后 `Tab` 焦点环（`2 px` emerald）对比度 `6.20:1`。期间实机检出并修复 `SkillCard` 未分配来源回退文案误用等宽字体（Gate `64`，commit `7c330713`）并补采复验通过；11 项 `design-atlas` 人工检查门禁（`DA4`、`DA8`、`DA9`、`DA10`、`DA12`、`F4`、Gate `40`/`41`/`49a`/`64`/`67`）全部 `PASS`。
    - **`--perf-report` 性能基准（1 预热 + 5 正式轮，Balanced 电源计划非激活干净静置 + 前台 240 Hz 对照）**：
      - Dashboard 滚动 `p95` 中位数 `2.14 ms`（5 正式轮 `1.90 / 2.03 / 2.42 / 2.35 / 2.14 ms`，预热 `2.17 ms`，预算 `<= 8 ms`，较 2.1 基线 `2.24 ms` 下降 `0.10 ms`）；
      - Dashboard 60 s 静置空闲帧中位数 `0`（5 正式轮 `0 / 19 / 0 / 0 / 0`，预热 `0`，预算 `0`）；
      - Central 5k 60 s 静置空闲帧中位数 `0`（5 正式轮 `0 / 0 / 0 / 0 / 0`，预热 `4`，预算 `0`）；
      - Central 10k List 滚动 `p95` 中位数 `5.32 ms`（`dashboard` 阶段：`5.01 / 5.89 / 5.51 / 5.19 / 5.32 ms`）/ `5.46 ms`（`perf` 阶段：`4.99 / 5.46 / 5.84 / 6.16 / 5.02 ms`）（预算 `<= 8 ms`，较 2.1 基线 `4.01 ms` 变动 `+1.31/+1.45 ms`，零超标）；
      - Central 10k Grid 滚动 `p95` 中位数 `5.67 ms`（`5.84 / 5.84 / 5.55 / 5.33 / 5.67 ms`，预算 `<= 8 ms`，较 2.1 基线 `4.42 ms` 变动 `+1.25 ms`，零超标）；
      - Central 10k 搜索 `p95` 中位数：后台非激活 `47.06 ms`（`dashboard` 阶段）/ `43.75 ms`（`perf` 阶段）（预算 `<= 50 ms`，2.1 后台基线 `45.53 ms`），前台 240 Hz 实测 `15.34 ms`（2.1 前台基线 `15.97 ms`，下降 `0.63 ms`）；
      - 5k 样本 `WorkingSetPrivate` 中位数 `64.2 MiB`、峰值 `65.9 MiB`（5 正式轮 `64.2 / 63.5 / 64.2 / 65.9 / 64.1 MiB`，预算 `<= 200 MiB`，较 2.1 峰值 `87.2 MiB` 下降 `21.3 MiB`）；`interactive_ms` 中位数 `76.17 ms`（预算 `<= 800 ms`）；
      - Balanced 非激活态冷启动 `first_paint_ms` 中位数 `397.77 ms`（`420.79 / 398.78 / 380.47 / 397.77 / 346.08 ms`，预热 `668.17 ms`，超出 350 ms 参考预算，耗时位于 `gpui-run` 前系统与 SQLite 初始化；前台激活单次实测 `346.26 ms <= 350 ms`）。
    - **剩余未验证缺口**：本机未安装 PresentMon（ETW 级 `first_present_ms` 与 `idle_frames_upper` 未采集）；系统动效关闭（`motion=false`）；电源计划为 Balanced 而非 High Performance；100% / 150% 系统 DPI、真实系统高对比度与关闭透明开关、非活动窗口 Mica 平色与 Windows 10 仍待后续环境补充复验。
  - **2.3 UC-05 更新中心工作台真机复验（旧版本，2026-12-21，Windows 11 build 26300，125% DPI / `dpi=120`，Release 构建，隔离 `--perf-fixture` 样本）**：
    - **125% DPI 视觉矩阵与 DWM 读回**：官方 `windows_check.py --phase visual --foreground` 四组探针（61 UIA 节点）4/4 `PASS`。在隔离 128 技能 + 多位数更新中心夹具（`Updates 128`、`Removed 16`、`Failed 11`、`Unsupported 12` 等）上完成 20 组实机截图覆盖 `{Light, Dark} x {Mica, Opaque} x {1280x800, 1920x1080, 2560x1440(WorkingArea 2542x1371)}`、精确 `1280x800` 逻辑客户区（`1600x1000` 物理 px）、中英文双语与 `80%` / `150%` 字号缩放；全部 13 组 Mica 样本前台读回 `DWMWA_SYSTEMBACKDROP_TYPE = 2`（无强制降级），全部 7 组纯色样本读回 `DWMWA_SYSTEMBACKDROP_TYPE = 1`，明暗属性 `DWMWA_USE_IMMERSIVE_DARK_MODE = 0 / 1` 一致。实测弹窗逻辑尺寸在 `1024x640` 逻辑视口（`1280x800` 物理）为 `992x568`（展示 5 条完整 72 px 行）、在 `1280x800` 逻辑视口（`1600x1000` 物理）为 `1024x728`、在 `1536x864`（`1920x1080` 物理）与 `2033.6x1096.8`（2560x1440 WorkingArea）为 `1024x760`（展示 7 条完整 72 px 行），与共享夹紧公式误差为 0 px。
    - **五项原始问题消解与动态/键盘复核**：1024 逻辑 px 及以上 100% EN/ZH、80% EN/ZH 与 150% ZH 下 8 个常规分桶 Tab 实测 `tabs_y_spread_px = 0` 单行无换行（150% EN 在 `1024x640` 逻辑下整齐折为两行无重叠）；滚轮滚动 128 行列表至中部（`skill-update-016..023`）时 64 px 底栏纵坐标位移 `0 px`；方向键 `Right`/`End`/`Home` 切换至 `Unsupported 12` 时弹窗高度/顶边/底栏位移均为 `0 px` 且「重置无远程来源的技能」仅在 Unsupported 上下文操作条出现；行 0 根路径 `.` 显示 `Repository root` / `仓库根目录`、操作文案为 `Source details >` / `来源详情 >`、缺失字段零空标签、长仓库/路径/URL 单行截断干净；单行工具栏右对齐本地化 `YYYY-MM-DD HH:mm` 时间且无清空/重置按钮；真机实拍截图确认 `Tab` 键在弹窗内呈现清晰 2 px emerald 焦点环（`beta-sparse-manual`）且 `Esc` 关闭弹窗后焦点环准确回落至页头 `Update Center` 入口按钮（注：Windows 上 GPUI AccessKit 对非文本控件的 UIA `HasKeyboardFocus` 探针读回为空列表，6 区域 `Tab` 循环与焦点句柄恢复同步由 `tests/central_updates.rs` 与 `tests/ui_overlay.rs` 自动化覆盖）。
    - **剩余未验证缺口**：本机显示器物理分辨率为 `2560x1440` @ 125% DPI（系统任务栏占底 60 px，WorkingArea 为 `2560x1380`），因此 `2560x1440` 档位以无任务栏遮挡的最大化 WorkingArea（`2542x1371` 物理 / `2033.6x1096.8` 逻辑，弹窗已达 `1024x760` 上限）采集；100% / 150% 系统 DPI、真实系统高对比度/关闭透明开关、系统动效开启、非活动窗口 Mica 平色与 Windows 10 仍待后续环境补充复验。
  - **2.4 UC-12 更新中心玻璃材质与两档高度真机复验（旧版本，2026-12-22，Windows 11 build 26300.10253，125% DPI / `dpi=120`，Release 构建，隔离 `--perf-fixture` 样本，commit `062e9708`，`dirty=false`）**：
    - **125% DPI 视觉矩阵与 DWM 读回**：官方 `windows_check.py --phase visual --foreground` 四组探针（61 个 UIA 节点）4/4 `PASS`。采集 `{Light, Dark} x {Mica, Opaque} x {1280x800, 1920x1080, 2560x1440}` 共 12 组、另有 8 组中英文与 `80%` / `150%` 字号检查点，每组覆盖检查表单、检查进度、短库存、长库存、单项确认、写入前确认与结果摘要。Mica 样本前台读回 `DWMWA_SYSTEMBACKDROP_TYPE = 2`（无强制降级），不透明样本读回 `1`。`2560x1440` 档用最大化的工作区代替整屏（`2560x1380` 物理 / `2048x1104` 逻辑）。弹窗逻辑尺寸：紧凑档在 `1280x800` 物理窗口为 `992x480`，其余为 `1024x480`；工作台档分别为 `992x568`（完整显示 4 行 72 px 库存行，下限为 3 行，比 2.3 记录的 5 行少 1 行）与 `1024x760`（7 行）。
    - **原始问题对照（与 `c663e474` 同数据、同尺寸、同壁纸）**：弹窗空白区相邻像素的最大亮度差由 `4–15` 降为 `0–1`，看不到重影，从技能详情抽屉打开的更新确认同样如此；检查表单与进度由 `1024x760` 改为 `1024x480`；两个仓库已失败时旧版仍显示 `0 / 6`，新版显示 `2 / 6`；短哈希由 `sha256- → sha256-` 改为 `e3779b9 → e377aee` 一类的摘要；底栏说明由「9 selected」改为「4 updates, 5 additions」，与主按钮 `(9)` 一致。用 6 个公开仓库联网检查时，计数在约 24 秒内从 `0 / 6` 逐个前进到 `5 / 6`，随后显示 12 项更新。
    - **对比度、键盘与锁定**：按 `1920x1080` Mica 截图的实际底色计算，正文、弱化、错误与强调文字在弹窗和列表表面上的最低对比度为 `5.51:1`。两档高度下连续 16 次 `Tab` 的像素变化都在弹窗内；`Right` / `End` / `Left` / `Home` 切换分桶时弹窗尺寸不变，8 个分桶保持一行。`Esc`、关闭按钮与遮罩都能关闭弹窗；关闭后页面与打开前逐像素一致（含滚动位置与选择），按 `Enter` 可从触发按钮再次打开。写入期间 `Esc`、遮罩与关闭按钮无效，`update-stop` 可停止并给出摘要。非活动窗口的浅色与深色样本均清晰可读。
    - **剩余未验证缺口**：真机壁纸只有同一主题的两张深色图（`ThemeB/img25` 与 `img27`），最终构建没有中性壁纸样本，`img27` 的浅色样本只有单项确认；中性与高饱和壁纸只在 UC-06 原型上以相同的材质数值采集过。100% / 150% 系统 DPI、真实系统高对比度与关闭透明开关、系统动效开启和 Windows 10 仍待补充。
  - **2.6 PP-09 平台页与项目页真机复验（旧版本，2026-12-24，Windows 11 build 26300，125% DPI / `dpi=120`，Release 构建，隔离 `--perf-fixture` 样本，commit `a2c8ab70`）**：
    - **视觉矩阵与 DWM 读回**：中央技能页、平台页、项目页各采集 `{Light, Dark} x {Mica, Opaque} x {1280x800, 1920x1080, 最大化}` 共 36 张，另有中英文 × `80%` / `150%` × List（浅色）/ Grid（深色）与英文 100% 共 27 张，全部用最终构建重拍。逻辑客户区读回 `1280x800`、`1920x1080` 与 `2048x1104`；最大化代替 `2560x1440` 档，物理屏幕为该尺寸，任务栏占 60 px。Mica 样本前台读回 `DWMWA_SYSTEMBACKDROP_TYPE = 2`，不透明样本读回 `1`，`DWMWA_USE_IMMERSIVE_DARK_MODE = 0 / 1` 与主题一致。
    - **与两张原始截图对照**：平台页首屏为“可管理 28”，与侧栏 28 相同，35 个只读插件在另一标签；List 右侧依次是近 30 天次数、排名与累计次数、操作，没有空列。项目页中装到两个位置的技能只有一张卡片；装了 0 到 4 个技能的项目首屏由“中央技能库中尚未安装”补满，可直接安装。
    - **流程与磁盘核对**：在另一份样本上走完切换标签、筛选、跨标签搜索、扫描重复、批量中转、共享目录安装与移除、从未安装区安装、批量安装（2 技能 × 3 位置）与批量移除、停用平台后重新扫描、打开并关闭详情；独立副本、自带技能和隐藏平台的移除分别验证确认与取消。每步读回目录与数据库记录。页面打开时把链接换成真实文件夹再点开关，操作被拒绝，文件与记录保留；位置已被占用时开关不可用并说明原因。
    - **键盘与读屏**：`Tab` 焦点环在侧栏、页头、命令条、菜单、分组标题与列表上可见；平台页和项目页的列表都用方向键移动、`Space` 选中、`Enter` 打开详情、`Esc` 关闭后回到原卡片。悬浮栏不遮挡弹窗与末行。
    - **人工清单**：间距层级（分组标题、卡片与页脚沿用 4 px 阶梯，三页外框一致）、单一视觉焦点（平台页无主色按钮，项目页只有“从中央库安装”）、数字含义（次数带“近 30 天”，排名带 `#`，无记录时显示“无记录”并弱化）、侧栏结构（与中央技能页相同，筛选面板为次级且只有一个激活项）均通过。
    - **实机检出并修复**：中文 150% 字号 Grid 页脚的来源标签被硬裁切；Grid 最后一行不满时卡片比上方各列宽，中央技能页同样受影响；弹窗与页面说明文字对读屏软件没有名称。三处都补了回归测试。
    - **`--perf-page` 性能（1 预热 + 5 轮，后台窗口，Balanced 电源，10,000 个中央技能、10,000 个平台安装、200 个项目安装，p95 中位数，括号内为范围）**：平台页滚动 List `4.12 ms`（`3.73–4.30`）、Grid `3.74 ms`（`3.53–4.16`）；项目页滚动 List `3.23 ms`（`2.87–3.42`）、Grid `3.78 ms`（`3.63–4.08`），预算 `<= 8 ms`。平台页搜索 List `47.58 ms`（`46.12–53.42`）、Grid `46.88 ms`（`43.73–57.30`）；项目页搜索 List `46.24 ms`（`43.26–52.59`）、Grid `40.74 ms`（`40.23–41.77`），预算 `<= 50 ms`。测量期间机器有其他编译负载。两页的搜索数值不能代表常态，以下面“平台页搜索”和“项目页搜索”两条为准。
    - **中央技能页的页内搜索（已处理，2026-12-24）**：首次测量 p95 中位数 `54.19 ms`，超过 50 ms；与改版前的 `6df1c4c6` 交替测量结果相同（`79.5 ms` / `78.9 ms`），不是改版引入。原因有两处：25 ms 防抖受 Windows 约 15.6 ms 计时粒度影响，实际约 30 ms；匹配很多时，10,000 张卡片逐张复制平台名称，后台整理再用 10–14 ms。后台窗口按上一帧起算每 33.3 ms 最多画一帧，结果超过约 35 ms 才就绪就要多等一帧，因此样本集中在约 40 ms 和约 75 ms 两处。现在防抖为 10 ms（一个计时周期内），平台名称由所有卡片共用。同一样本、同一机器（125% DPI、Balanced 电源、后台窗口，有其他编译任务，每轮平均 CPU 占用 30–85%）与修改前的 `b4ad48c8` 交替测量，1 预热 + 5 轮：List `77.13 ms`（`76.12–77.42`）降到 `44.19 ms`（`42.73–77.84`），Grid `75.28 ms`（`73.92–76.28`）降到 `42.73 ms`（`41.74–44.52`），预算 `<= 50 ms`。List 有一轮超出，该轮 CPU 占用 85%。输入到结果就绪（不含等待绘制）的 p95 由约 `47 ms` 降到约 `28 ms`。
    - **平台页搜索（已处理，2026-12-24）**：同一原因也让平台页超出预算，改前在 CPU 占用约 22% 时仍要约 75 ms，验收时的 `47 ms` 不能代表常态。平台页与中央技能页现在共用 10 ms 防抖。与 `b4ad48c8` 交替测量，1 预热 + 5 轮：List `74.94 ms`（`74.19–76.35`）降到 `43.50 ms`（`42.71–44.42`），Grid `73.14 ms`（`71.41–76.37`）降到 `41.00 ms`（`40.00–42.83`），每轮平均 CPU 占用 16–57%。同一次测量中，中央技能页 List 为 `43.85 ms`（`43.34–70.54`）、Grid 为 `43.09 ms`（`42.11–44.94`）；List 有一轮超出，该轮 CPU 占用 57%。
    - **项目页搜索（已处理，2026-12-24）**：项目页也受 25 ms 防抖影响，只是错过下一帧的轮次较少，5 轮测量的中位数会时而达标。与 `b4ad48c8` 交替测量，1 预热 + 10 轮，每轮平均 CPU 占用 11–73%：改前 List 中位数 `61.63 ms`（`40.47–71.02`，6 轮超出），Grid `54.20 ms`（`39.66–69.98`，5 轮超出）。项目详情页、项目列表和安装对话框改用同一个 10 ms 防抖后，List `41.18 ms`（`40.10–43.05`），Grid `41.15 ms`（`39.65–42.13`），20 轮均在 50 ms 内。三页现在共用 `shell::SEARCH_DEBOUNCE`。
    - **剩余未验证缺口**：前台搜索耗时、空闲机器和高性能电源计划下的数值未测。“扫描已删除”需要访问 GitHub，实机未走，只由挂载测试覆盖。键盘没有在实机上走完全部写入流程，批量安装、移除与确认弹窗的键盘操作由挂载测试覆盖。读屏软件本身没有试听，只检查了 UIA 名称。SSH / WSL 目标、100% / 150% 系统 DPI、真实系统高对比度与关闭透明开关、系统动效开启、非活动窗口的 Mica 平色和 Windows 10 未验证。用户已于 2026-12-24 查看真机截图并确认观感。
- **Mica 下的对比度**：Mica 采样壁纸，构建期无法确定背景；对比度以「Mica 参考链（合成到 `#F3F3F3` / `#202020`）+ 不透明链」两条 token 链门禁，真实壁纸下的抽样属于发布前人工检查。
- **1.x 品牌连续性**：1.x 的薄荷到薰衣草渐变 canvas、Geist 字体与 18-20 px 超大圆角不再使用；薄荷识别度由 emerald 主色延续，并在 2.1 中吸收柔和同心圆角（`card: 12px` / `well: 8px` / `dialog: 12px`）、6 格 `StatTile` 工作队列、`1.25 : 0.85` 首页双栏、320 px 宽松 Grid 卡片与真实平台品牌图标。1.x 契约原文见 `docs/design/DESIGN-1.x-light-glass.md`。
- Offline HTML preview (`assets/reference/native-glass/index.html`) approximates native OS backdrop blur using browser CSS for interactive inspection only; real Windows 10, macOS 26 / 13–15, Tauri, and live **HyperGlass** GPU pipelines require host-side verification per `references/desktop-materials.md`.
