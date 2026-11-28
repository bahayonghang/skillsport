# Settings 页面结构约定

> 建立于 2026-07-12（任务 07-12-theme-default-fonts）；2026-11（Spec #64）完成顶栏水平导航、左对齐工作区与全六页统一卡片语法升级。目标是维持紧凑、可扫描的产品设置界面，同时保持各业务 section 的行为边界。

## 页面层级

- `SettingsView` 采用垂直弹性壳体，消除桌面双侧栏空槽与 `mx-auto` 居中空隙：
  - 顶部为非滚动 header 块（`data-settings-header`，页面 gutter `px-4 lg:px-6`），直接落在 canvas 上，不添加通用 Settings banner；内部左对齐并约束在 `max-w-[1440px]` 流体宽度内。
  - `PageHeader` 渲染当前页面唯一的 `h1`（`font-display`），并通过可选堆叠 `description` 槽位将页面说明（及 legacy 回退提示）直接置于 `<h1>` 正下方（行宽 ≤ 74ch），不把说明推至右侧 `meta` 边缘。
  - `SettingsSideNav` 紧接 `PageHeader` 下方，是一块 L2 `glass-panel rounded-card` 水平胶囊导航容器（`w-fit max-w-full overflow-x-auto`），在紧凑窗口平滑横向滚动；item 为 `min-h-[40px]`、`whitespace-nowrap` 单行胶囊按钮，active 用 `tint-primary border-primary-stroke text-primary-text` 并带 `aria-current="page"`，按压使用 `active:translate-y-px` + `motion-reduce:transition-none`（无 `scale-[0.96]` 抖动）。因位于非滚动顶栏，不占用 `.glass-sticky` 白名单。
- 顶部 header 块下方为独立可滚动容器 `div[data-settings-scroll-container]`（非 `<main>`，避免在 `AppShell` 的 `<main>` 内嵌套第二地标），内部左对齐约束在 `max-w-[1440px]`。
- `activePageId` 变化时必须将 `data-settings-scroll-container` 的 `scrollTop` 归零，不能把上一页的滚动位置带到下一页。只有显式 legacy hash（如 `#remote-targets-section`）或 `section=remote-targets` query 才在归零后调用 `scrollIntoView`；普通 `/settings/connections` 不自动跳过页面标题。
- 全六页统一使用连续标题层级：`h1`（PageHeader）→ `h2`（顶层设置卡片/分组/About 摘要）→ `h3`（子分组/字体角色/平台可见性分类/About 子卡），禁止跳级。多 section 页面统一使用 `space-y-4`（16px）垂直节奏；每个顶层区块是 L2 `glass-panel rounded-card`，内部块使用同心 `rounded-inner` / `rounded-control`，禁止玻璃套玻璃。

## Shared Section 契约

`src/components/settings/SettingsSection.tsx` 是可折叠设置区的共享容器：

```ts
interface SettingsSectionProps {
  sectionId: string;
  title: string;
  description?: string;
  icon?: ReactNode;
  action?: ReactNode;
  children: ReactNode;
}
```

- 标题渲染为 `<h2>`（`font-heading text-base font-semibold`），折叠状态继续写入 `settings.sectionCollapsed.v1`，并保留 `aria-controls`、`aria-expanded` 与 hidden content。
- `SettingsSection` 的 `<section>` 自带 `glass-panel rounded-card px-5 py-4`。section 内部的子块用 `rounded-inner bg-accent`（无描边），行用 `rounded-control bg-input-surface`，分割线用 `border-border`；信息框用 tint（`bg-warning-tint` / `bg-destructive-tint` / `bg-primary-tint`）。禁止 per-section gradient、glow、`blur-*` orb、decorative bar、`border-l-2` 色条、`opacity-*` 透明前景降淡、原始字符三角/中点拼接，以及 section 内再套 `glass-panel`。
- 状态 chip（存储方式、凭据、目标类型等）用 `Badge` + `BadgeTone`，tone 由 `src/lib/statusTone.ts` 或 section 内的 `*Tone()` helper 给出，不手写颜色 class。
- 路径、URL、命令、仓库地址用 `font-mono`（行内用 `text-ui-meta`）；说明文字不用 mono。
- 非 Appearance 页面调整布局时，不得顺带改变事件流、表单标签关联或 store/IPC 调用边界。

## Appearance 结构

- 固定按 Theme、Language、Font size（i18n `densityGroup` = 字号）、Typography 分组；每组采用与全设置页一致的顶栏标题 L2 `glass-panel rounded-card` 卡片语法（icon + `<h2>` + description 在上，控件在下；非折叠；保留 `data-settings-section="appearance"` 与 `aria-labelledby` 区域语义），不再使用 `10-12rem` 左侧说明栏分轨。
- Theme 组：宽屏采用 `lg:grid-cols-[minmax(0,3fr)_minmax(18rem,2fr)]` 共享平衡度量排布两张主题预览卡（`ThemePreviewCard`，`button[aria-pressed][data-theme-preview]`，可访问名称只取主题名）与 `WindowMaterialSetting`（同心 `rounded-inner bg-accent` + `>= 40×40px` Switch 热区）。预览卡内部用 `data-theme={flavor}` 子树和 token 渐变绘制，不用 `.glass-canvas`（Mica 透明时会被挖空）；切换只调 `setFlavor`。窗口材质只从 store 读取。
- Language 与 Font size 在桌面宽屏以 `lg:grid-cols-2` 并排显示，消除空旷全宽卡片；在 `900×600` 等紧凑窗口自动垂直堆叠。
- Typography 保持全宽，顶部提供 Light/Dark segmented editor，默认当前主题 mode；按钮以可见“当前”文字标明 active mode，切换 editor 不得切换 Theme flavor。
- Display 与 Body（`<h3>` 子标题）各自提供 Primary、Chinese Fallback、按需 Custom 输入和混排 specimen；宽屏 `xl:grid-cols-2` 并排、窄屏堆叠。内部 auto-fit 网格必须保留 `minmax(min(14rem,100%),1fr)`，防止 1280/900 宽度下 select 溢出 section。
- Segmented 控件统一为胶囊轨道 `rounded-pill bg-accent p-0.5`，选中项 `border-primary-stroke bg-primary-tint text-primary-text`，并带 `aria-pressed` 与 `min-h-[40px]`。
- active mode 编辑实时应用；inactive mode 只更新其 setting 与 specimen。specimen 必须复用字体边界的安全解析结果。
- Flavor、accent、language、font、scale 的业务语义继续由原 store/API 负责，视觉组件不新增第二套状态模型。

## 其他设置子页布局约定

- **Connections & Sync**：已配置 Local / SSH / WSL 目标列表与隔离提示保持全宽；Add SSH Target 与 Add WSL Distribution 创建卡片在 `>= xl` 宽屏以 `xl:grid-cols-2` 并排呈现、窄屏堆叠，子卡标题为 `<h3>`，两表单始终独立可见。
- **Platform Management**：Custom Platforms 与 Platform Visibility 共享 `space-y-4`（16px）节奏；可见性搜索框约束在 `max-w-md`；非 Universal 平台行按 `grid-cols-1 md:grid-cols-2 xl:grid-cols-3` 响应式排列，Universal Agents 复合行保持 `col-span-full` 跨全宽；分组展开/折叠控件满足 `>= 40×40px` 热区与清晰焦点环，分组标题为 `<h3>`。
- **Integrations & Keys**：GitHub PAT 在宽屏将只写凭据输入/操作与状态/限额说明以 `xl:grid-cols-2` 均衡分栏，反馈详情不使用 `opacity-*` 透明降淡；AI Provider 切换胶囊与区域/协议控件满足 `min-h-[40px]` 热区，API Key 凭据块与运行时配置块在 `>= xl` 并排（`xl:grid-cols-2`）、内部标题为 `<h3>`。
- **Skill Sources**：内置扫描目录展开按钮使用 Lucide `ChevronDown` / `ChevronRight` 图标与 `min-h-[40px]` 热区，禁止原始 `▾`/`▸` 字符、`·` 中点拼接与 `opacity-60` 降淡；内置目录项按 `md:grid-cols-2 xl:grid-cols-3` 响应式网格排列且路径使用 `break-all` 不截断。
- **Help & About**：外层 L2 玻璃容器统一 `rounded-card`（与其余设置页一致），标题遵循 `h1`（PageHeader）→ `h2`（SkillPort 摘要）→ `h3`（应用更新 / 诊断信息 / 技术栈 / 帮助资源子卡）；更新下载进度条使用 GPU 合成 `transform: scaleX(...)` + `origin-left` + `transition-transform` + `motion-reduce:transition-none`（禁止 `transition-[width]`），保留完整 `progressbar` ARIA 语义；不展示装饰性 `Release Cockpit` 眉标，直接呈现事实更新状态、版本、通道与平台元数据。

## Tests Required

- `SettingsView.test.tsx`、`GlassPrimitives.test.tsx` 与 `src/test/components/settings/` 专项组件测试锁定：单一 `h1`、无嵌套 `<main>`、顶栏水平导航与 40px 热区、`PageHeader` 堆叠 `description` 兼容、连续 `h1 → h2 → h3` 标题、section 折叠持久化、Appearance/Connections/Platforms/Integrations/Skill Sources/About 响应式结构、进度条 `scaleX` 动画、切页 scrollTop 归零、legacy anchor 滚动与业务行为。
- 契约与静态门禁：`glassSurfaceContract.test.ts`、`typographyContract.test.ts`、`themeContrast.test.ts`、`i18nLocales.test.ts`、`frontendArchitectureContract.test.ts` 与 `design-atlas` `slop_check`（Settings 范围 `0 FAIL / 0 REFLEX`）。
- 视觉矩阵检查 `900×600`、`1280×800`、`1440×900`、`1920×1080` × Glass Light / Glass Dark × 中 / 英，覆盖全部六个设置子页；自动化工具不可用时必须明确记录未验证项，不得声明通过。
- 浏览器 fixture 下 `set_setting` 是 no-op：字体与字号的实时应用可在浏览器验证，跨 reload 持久化只能在 Tauri 运行时验证；主题 flavor 走 `localStorage`，可在浏览器验证 reload 持久化。

## Wrong vs Correct

```tsx
// Wrong: 嵌套 <main>、桌面第二竖栏、mx-auto 居中空隙、section 内套 glass-panel、width 进度条动画
<main><div className="mx-auto"><SettingsSection ...><div className="glass-panel rounded-card">...</div></SettingsSection></div></main>
<div className="transition-[width]" style={{ width: `${percent}%` }} />

// Correct: 非滚动顶栏 + 独立 div 滚动容器 + 顶层 glass-panel rounded-card + 同心 rounded-inner + scaleX 进度条
<div data-settings-scroll-container="" className="flex-1 overflow-auto">
  <div className="w-full max-w-[1440px]">
    <SettingsSection sectionId="github-pat" title={title}>
      <div className="rounded-inner bg-accent p-3">...</div>
    </SettingsSection>
  </div>
</div>
<div className="w-full origin-left transition-transform motion-reduce:transition-none" style={{ transform: `scaleX(${ratio})` }} />
```
