# SkillPort 2.10：技能详情弹窗毛玻璃提透、Design Atlas 语义排版与检查器重构规格

> 状态：已通过两轮 Grilling、远端建单及 Codex（`gpt-6.3-astra` / `xhigh`）独立审阅修订（`TKR-01`–`TKR-15`），待实施（不绑定版本号升级，保持 2.1.0）
> GitHub 父票：[bahayonghang/skillsport#206](https://github.com/bahayonghang/skillsport/issues/206)（仅保留 `enhancement` 标签，不含 `ready-for-agent`）
> 审阅报告：`reports/tickets-review/github-spec-206.md`（修前快照，仓库本地忽略）
> 配套文档：[`tickets.md`](tickets.md)（6 张垂直切片工单）· [`DESIGN.md`](../../../DESIGN.md)（原生玻璃设计契约）· [`CONTEXT.md`](../../../CONTEXT.md)（领域上下文）· [架构决策 0001](../../adr/0001-stay-on-gpui.md) · [2.5 技能详情弹窗规格](../2.5-skill-detail-modal-bulk-dock/spec.md) · [全局磨砂弹窗规格](../update-recovery-modal-glass/spec.md) · [2.9 设置页与 Kubai Icons 规格](../2.9-settings-layout-kubai-icons-2.1/spec.md)
> 依据：Windows 11 深色 Mica 技能详情实机截图与像素采样、`dev` 分支 `54789a38` 基线源码核查、`design-atlas`（`style:native-glass`、`typography-system.md`、`information-hierarchy.md`、`desktop-materials.md`、`spacing-gestalt.md`）以及两轮 Grilling 决策。
> 设计来源：坚守 `DESIGN.md` 已有的 `style:native-glass` 原生玻璃工作台基线与 `emerald + lavender` 语义色体系；严格遵守 [架构决策 0001](../../adr/0001-stay-on-gpui.md) 的官方 `gpui*` 锁定策略，不魔改 GPUI 引擎。

## Problem Statement

在 Windows 11 深色 Mica 实机打开技能详情弹窗时，同时存在以下三类影响视觉通透度、阅读舒适度与信息效率的问题：

1. **毛玻璃观感偏实且 Markdown 表格封堵透光**：
   - 尽管提交 `54789a38` 已引入 `dialog_glass_surface`（深色 `rgba(0x161616, 0.74)` / 浅色 `rgba(0xFFFFFF, 0.76)`）与 `modal_card_surface`（深色 `rgba(0xFFFFFF, 0.05)` / 浅色 `rgba(0xFFFFFF, 0.36)`），但深色 Mica 链在 `DARK_GLASS_CEILING = 0x60` + `scrim 0.14` + `dialog_glass_surface 0.74` 三重叠压下有效透光仅剩 `22.4%`（浅色链 `22.1%`）；实机截图像素采样显示弹窗内仅余 `5–7/255` 色差（`#1B1716`–`#222021`），视觉近乎实色灰黑。
   - `gpui-base` Markdown 表格默认取 `cx.theme().tokens.colors.surface`，而 `crates/skillport-desktop/src/theme/kit.rs` 将其映射为 100% 不透明的 `flyout()`（深色 `#303030` / 浅色 `#FCFCFC`），直接把阅读区大片背景封死（截图表格底色实测 `#404040`，表头 `#262626`），进一步破坏磨砂玻璃连续感。
2. **Markdown 内容缺少排版层级与配色引导**：
   - `crates/skillport-desktop/src/ui/document.rs` 当前仅调用裸 `gpui_component::TextView::new(state)`，未配置任何自定义 `TextViewStyle`。
   - 各级标题均同为纯白无色彩或底线锚点；正文沿用紧致的 `13 px / 1.45` UI 字号，长文档与中英混排略显拥挤；内联代码复用极弱的 `hover` 灰底难以与正文区分；引用块仅有单薄灰线；宽表格无自适应横向滚动，4 列内容被迫折成极窄长条；代码块缺少复制入口，也不支持 GitHub Alerts（`[!NOTE]`、`[!TIP]`、`[!WARNING]`、`[!CAUTION]`、`[!IMPORTANT]`）。
3. **弹窗尺寸偏小与右侧检查器失衡**：
   - 当前详情弹窗逻辑上限 `1120 × 760 px`、右栏 `304 px`，在 1080p / 1440p 宽屏下四周留白过多，并挤压左栏 4 列宽表阅读空间。
   - 右侧检查器将完整原始 `Frontmatter` 排在首位，`frame::frontmatter` 直接通过 `serde_norway` 序列化数组为原始 `- item` 文本并重复输出超长 `description`，把高频可操作的「已安装平台」「元信息」「文件树」「合集」「项目」全部挤出首屏。
   - 检查器各区块标题缺少统一前置图标，且顶栏「安装到平台」按钮仍残留旧 `Glyph::Download`，尚未与 SkillPort 2.9 的 Kubai Icons `line` 体系统一。

## Solution

在保持 `style:native-glass` 原生玻璃工作台架构、四条主题链 WCAG 2.2 AA 对比度门禁、Windows DirectWrite `NORMAL (400)` / `SEMIBOLD (600)` 双字重约束、不透明链 `alpha == 1.0` 与零魔改 GPUI 引擎的前提下，围绕以下五个方向完成系统优化：

1. **全局居中弹窗毛玻璃配方提透与 Markdown 透明表面体系**：
   - 在四链 WCAG 2.2 AA 边界内采用「更深中性基色 + 更低不透明度」配方调透全局居中弹窗 `dialog_glass_surface` 与 `modal_card_surface`，适度放宽深/浅色极性钳制边界，让技能详情弹窗、更新中心及其他居中弹窗一致呈现清晰的磨砂玻璃透光（回退态 `dialog_surface` 维持高遮盖度保护不变）：
     - **深色 Mica**：`dialog_glass_surface = rgba(0x0E0E0E, 0.62)`、`DARK_GLASS_CEILING = 0x68`、`scrim = rgba(0x000000, 0.12)`、`modal_card_surface = rgba(0xFFFFFF, 0.04)`，有效透光由 `22.4%` 提升至 **`33.4%`**（相对提升约 `+49%`），最劣对比度仍 **`>= 4.63:1`**。
     - **浅色 Mica**：`dialog_glass_surface = rgba(0xFFFFFF, 0.64)`、`LIGHT_GLASS_FLOOR = 0xD0`、`scrim = rgba(0x000000, 0.06)`、`modal_card_surface = rgba(0xFFFFFF, 0.28)`，有效透光由 `22.1%` 提升至 **`33.8%`**（相对提升约 `+53%`），最劣对比度（含 `DangerGhost` 按压态）仍 **`>= 4.53:1`**。
   - 场景光栅化器 `platform/scene/raster.rs` 将 `GLASS_VIBRANCY` 由 `1.20` 调至 `1.30`，在极性安全钳制区间内更好地保留底层卡片与强调色色相，不突破对比度边界。
   - 新增一组 Markdown 语义表面令牌（表格、表头、代码块、内联代码底/边、引用块与 GitHub Alert 洗底），彻底解除 `flyout()` 100% 不透明表格封堵；不透明/高对比/减透明/Solid 链一律预合成 `alpha == 1.0`。
2. **Design Atlas `emerald + lavender` Markdown 语义排版与 `TextRole::Prose`**：
   - 在 `theme::typography` 与 `DESIGN.md` frontmatter 新增 `TextRole::Prose`（基准 `14 px` 随 `80%–150%` 缩放、行高 `1.6`、`NORMAL` 400、沿用用户已选 UI 字体链），代码/路径/ID 继续使用独立等宽链 `fonts().code`。
   - `ui::document` 迁移至已直接依赖的 `gpui_base::TextView` + `gpui_base::TextViewStyle`（不魔改 GPUI，自动继承 `gpui-component` 已安装的 tree-sitter 语法高亮，保留既有禁图与仅放行 `http/https` 外链的安全边界），全部样式/色值/尺寸集中在 `src/theme/`（如新增 `src/theme/markdown.rs`），严守 `tests/style_guard.rs` 零例外。
   - 确立清晰克制的 `emerald + lavender` 语义层级：H1 `ink` 600 + 底部 `1 px divider`；H2 祖母绿 `accent-text` 600 作章节锚点；H3 `ink` 600；H4–H6 `muted` 600；段落间距 `0.85 rem`；内联代码等宽 + 薰衣草 `secondary-text` + 深色 `rgba(0x6A58D6, 0.18)` / 浅色 `rgba(0x7C6CE0, 0.11)` 轻胶囊与 `1 px` 细边（避免深色表头内叠跌破 AA）；引用块 `3 px` 祖母绿 `accent` 左竖线 + 半透洗底；表格启用 `overflow_x: scroll` 自适应横向滚动、半透基底、分层表头与悬停行；代码块提供复制按钮与瞬态「已复制」反馈（无持续定时器，符合 `60 s` 空闲帧 `<= 1` 与 `DA15` 光标规则）；通过 `MarkdownExtensions::block_surface` 支持 `[!NOTE]`、`[!TIP]`、`[!WARNING]`、`[!CAUTION]`、`[!IMPORTANT]` 五类 GitHub Alerts。
3. **详情弹窗尺寸放大与阅读容器留白升级**：
   - `DETAIL_DIALOG_W` 由 `1120 px` 放大至 **`1320 px`**，`DETAIL_DIALOG_H` 由 `760 px` 放大至 **`860 px`**，`DETAIL_ASIDE` 由 `304 px` 加宽至 **`336 px`**（均落在 4 px 栅格并登记于 `DESIGN.md` frontmatter `size:` 与 `tests/design_drift.rs`）。
   - 小窗继续复用 `clamp_dialog_size` 自动夹紧，双栏折叠阈值保持按夹紧后弹窗实宽 `>= 800 px` 判定（`< 800 px` 时 `SkillDetailView` 将右栏折叠为第 4 个 `Metadata` 标签页 `tab == 3`，`ProjectPreview` 因无 `AI Explanation` 折叠为第 3 个 `Metadata` 标签页 `tab == 2`）。
   - 保留左侧阅读区独立半透明卡片（`modal_card_surface` + `1 px surface_hairline(dialog_ground())` + `radius::CARD`），将阅读卡片内边距由 `16 px` 扩至 `24 px`（`spacing::XL`），兼顾磨砂透光、清晰衬底与宽表格舒适度。
4. **右侧检查器优先级重排、结构化折叠 Frontmatter 与 Kubai Icons 统一**：
   - 顶栏保留单行标题 + 单行截断摘要（悬停 tooltip 显示完整文本）+ 右侧 Kubai `line` 图标版「安装到平台」主按钮与关闭按钮。
   - `SkillDetailView` 右栏重排为：**已安装平台 → 元信息（仓库/来源路径/标签/可折叠技术细节）→ 文件树 → 合集 → 项目（Local 专属）→ Frontmatter**；`ProjectPreview` 保持自身「位置 → 平台 → 文件树 → Frontmatter」只读顺序。
   - 重构 `frame::frontmatter`：默认折叠（视图持有 `frontmatter_open: bool`，带 `expanded` 无障碍状态、切换按钮与剩余字段计数提示）；过滤与顶栏/元信息重复的 `name`、`description`（及已回退合并为 `description` 的同名源字段）；`tags` 在 `SkillDetailView` 已有 `skill.tags` 时去重（若 `skill.tags` 为空或处于无 Metadata 卡片的 `ProjectPreview` 则保留）；所有 YAML 数组字段渲染为自动换行的 `Badge` 胶囊而非原始 `- item` 文本；过滤后无剩余字段且非损坏 YAML 时自动隐藏整张 Frontmatter 卡片；YAML 解析损坏时仍保留卡片并显示降级提示与等宽原始块。
   - 所有检查器区块标题统一前置 Kubai `line` `Outline`（`1.5` 线宽）语义图标，顶栏「安装到平台」按钮由旧 `Glyph::Download` 迁至 `KubaiIcon::Download`（并按需注册 `Copy` / `Check` 等新增所需图标，禁止调用 `kubai_icons::line::ALL`）；`Route::Skill` 独立历史页同步共享新阅读排版与检查器结构。
5. **非中央库只读预览弹窗对齐**：
   - `Marketplace`（`shell/marketplace/detail.rs`）与 `Obsidian`（`shell/obsidian/panel.rs`）预览弹窗继承新尺寸上限（宽度 `DETAIL_DIALOG_W` / 高度 `DETAIL_DIALOG_H` 夹紧）与 `modal_card_surface` + `surface_hairline(dialog_ground())` 阅读卡片层差，同时保留各自原有操作按钮、关闭策略和目标代次失效逻辑，不强改业务结构。

## User Stories

### 毛玻璃提透与表面层级

1. 作为在 Windows 11 深色 Mica 下打开技能详情弹窗的用户，我希望弹窗外壳与左侧阅读卡片能够清晰透出后方模糊工作区的色块层次，不再呈现接近纯黑不透明的平板。
2. 作为在 Windows 11 浅色 Mica 下使用弹窗的用户，我希望浅色玻璃透光同步提升至与深色对等的通透度，同时保持正文、标签与危险操作按钮清晰易读。
3. 作为打开更新中心或其他居中弹窗的用户，我希望全局居中弹窗共享同一套升级后的毛玻璃配方与回退保护，视觉表现前后一致。
4. 作为在 Markdown 文档中阅读多列表格的用户，我希望表格不再被 100% 不透明底色封死，而是采用轻半透明玻璃表面并保持表头与行间层次清晰。
5. 作为在实色（`solid`）、高对比度、系统关闭透明或非 Windows 环境下使用的用户，我希望所有新增玻璃与 Markdown 表面自动预合成至 `alpha == 1.0` 且满足四链 WCAG 2.2 AA 对比度门禁。
6. 作为在模糊帧尚未就绪或受限回退时打开弹窗的用户，我希望弹窗继续使用高遮盖保护面 `dialog_surface`，杜绝清晰字影穿透或对比度跌破 AA。

### Design Atlas Markdown 排版与阅读体验

7. 作为阅读长篇 `SKILL.md` 的用户，我希望正文采用 `14 px / 1.6`（`TextRole::Prose`，随 `80%–150%` 缩放）的舒适阅读节奏，代码、路径与 ID 保持等宽字体链，中英混排呼吸感良好。
8. 作为快速扫描技能文档结构的用户，我希望 H1（`ink` 600 + `1 px divider` 底线）、H2（祖母绿 `accent-text` 600）、H3（`ink` 600）与 H4–H6（`muted` 600）视觉层级鲜明，无需借助第三种彩色标题即可定位章节。
9. 作为查看参数说明与命令示例的用户，我希望内联代码呈现为等宽 + 薰衣草 `secondary-text` + 半透细边胶囊，即使出现在深色表头内也依然清晰达到 `>= 4.5:1`。
10. 作为阅读规范引用与重点说明的用户，我希望普通引用块拥有祖母绿 `3 px` 左竖线与柔和半透洗底，GitHub Alerts（`[!NOTE]` / `[!TIP]` / `[!WARNING]` / `[!CAUTION]` / `[!IMPORTANT]`）按各自语义色清晰区分。
11. 作为阅读宽表格的用户，我希望表格支持自适应横向滚动（空间充裕时舒展排布，空间不足时适度换行并允许横向滚动），不再把 4 列表格压成每行两三个字的窄柱。
12. 作为复用技能中脚本或提示词片段的用户，我希望围栏代码块右上角提供一键复制按钮与瞬态已复制反馈（无持续重绘动画，不破坏 `60 s` 空闲零帧预算）。
13. 作为通过 `Skills CLI`、`Rules` 或 `AI Explanation` 查看文档的用户，我希望共享 `DocumentReader` 的排版与安全过滤（禁图、仅放行 `http/https` 外链、保留 tree-sitter 语法高亮）自然惠及所有文档视图。

### 弹窗尺寸、检查器重排与图标统一

14. 作为在 1080p / 1440p / 2560p 显示器上查阅技能详情的用户，我希望弹窗逻辑上限放大至 `1320 × 860 px`（右栏 `336 px`），左侧阅读卡片内边距放宽至 `24 px`，宽表格与长正文阅读更舒展。
15. 作为在小窗口（如 `760 × 480` 或 `1024 × 640`）打开详情的用户，我希望弹窗按 `clamp_dialog_size` 自动夹紧留出安全边距，并在夹紧实宽 `< 800 px` 时自动将右侧检查器折叠为 `Metadata` 标签页（`SkillDetailView` 第 4 项，`ProjectPreview` 第 3 项）。
16. 作为打开技能详情弹窗进行管理的用户，我希望右侧检查器首屏优先展示「已安装平台」与「元信息（仓库/来源路径/标签/可折叠技术细节）」，随后依次为「文件树」「合集」「项目（仅 Local）」「Frontmatter」，不再被超长原始 Frontmatter 霸占首屏。
17. 作为查看 `Frontmatter` 的用户，我希望它默认折叠并显示剩余字段数量；展开后不再重复显示与顶栏/元信息相同的 `name`、`description`（含已合并源字段）或已有 `tags`，所有 YAML 数组渲染为换行 `Badge` 胶囊，无额外字段时自动隐藏整张卡片，YAML 损坏时则保留卡片并给出等宽原始回退。
18. 作为在 SkillPort 2.9 之后使用桌面端的用户，我希望详情顶栏「安装到平台」按钮及右侧检查器各区块标题统一采用 Kubai `line` `Outline`（`1.5` 线宽）图标，风格与全局侧边栏和设置页一致。
19. 作为通过独立历史路由 `Route::Skill` 查看技能的用户，我希望页面同步获得升级后的 Markdown 阅读排版、区块图标与检查器优先级排序（保留页面头与返回按钮）。
20. 作为在 `Marketplace` 或 `Obsidian` 打开只读预览弹窗的用户，我希望弹窗继承新尺寸上限与 `modal_card_surface` 阅读卡片层差，同时原有按钮、关闭策略与目标代次失效逻辑不受破坏。

### 可访问性、回归与 Windows 真机验收

21. 作为键盘与屏幕阅读器用户，我希望折叠 `Frontmatter` 按钮暴露正确的 `expanded` 状态、代码块复制按钮键盘可达并有可访问标签、表格横向滚动与焦点恢复行为稳定，且严格遵守 `DA15` 光标策略（仅 `ExternalLink` 与 Markdown 外链显示手型光标，普通按钮不误用手型）。
22. 作为负责维护发布的工程师，我希望在 Windows 11 Release 隔离环境下通过 Track A/B 真机验收，用实测截图对比旧版死黑截图、确认 `60 s` 空闲帧 `displayed_frames <= 1`、验证四链对比度与双语高缩放无溢出，并将实测结论回写 `DESIGN.md` Known Gaps。

## Implementation Decisions

### D1. 全局居中弹窗毛玻璃配方与 Markdown 表面令牌（`theme/tokens.rs`、`platform/scene/raster.rs`）

全部色值字面量严格集中在 `src/theme/tokens.rs`（遵守 `tests/style_guard.rs` `color-literal` 规则），不新增 `ALLOW` 例外。

| 令牌 / 常量 | 现值（`54789a38`） | 目标值（2.10） | 不透明链（`alpha == 1.0`） |
| --- | --- | --- | --- |
| `LIGHT_GLASS_FLOOR` | `0xB8` (`184`) | **`0xD0`** (`208`) | 不适用 |
| `DARK_GLASS_CEILING` | `0x60` (`96`) | **`0x68`** (`104`) | 不适用 |
| `GLASS_VIBRANCY` (`raster.rs`) | `1.20` | **`1.30`** | 不适用 |
| `scrim()`（浅 / 深） | `0x000000 @ 0.08` / `0.14` | **`0.06`** / **`0.12`** | 保持轻压暗半透明遮罩不变 |
| `dialog_glass_surface()`（浅 / 深） | `0xFFFFFF @ 0.76` / `0x161616 @ 0.74` | **`0xFFFFFF @ 0.64`** / **`0x0E0E0E @ 0.62`** | `flyout()` |
| `dialog_surface()`（回退态） | `0xFFFFFF @ 0.92` / `0x161616 @ 0.91` | **保持不变**（保护瞬态与受限回退） | `flyout()` |
| `modal_card_surface()`（浅 / 深） | `0xFFFFFF @ 0.36` / `0xFFFFFF @ 0.05` | **`0xFFFFFF @ 0.28`** / **`0xFFFFFF @ 0.04`** | `card_bg` |
| `markdown_table_surface()`（浅 / 深） | 无（旧为不透明 `flyout()`） | `0xFFFFFF @ 0.24` / `0x000000 @ 0.16` | 预合成至 `card_bg` |
| `markdown_table_head_surface()`（浅 / 深） | 无 | `0x000000 @ 0.03` / `0xFFFFFF @ 0.04` | 预合成至 `markdown_table_surface()` |
| `markdown_code_surface()`（浅 / 深） | 无 | `0x000000 @ 0.03` / `0x000000 @ 0.22` | 预合成至 `card_bg` |
| `markdown_inline_code_surface()`（浅 / 深） | 无（旧为极弱 `hover`） | `0x7C6CE0 @ 0.11` / `0x6A58D6 @ 0.18` | 预合成至 `card_bg` |
| `markdown_inline_code_border()`（浅 / 深） | 无 | `0x7C6CE0 @ 0.24` / `0xA79BFF @ 0.26` | 预合成至 `card_bg` |
| `markdown_blockquote_surface()`（浅 / 深） | 无 | `0x0E6B47 @ 0.07` / `0x62D9A6 @ 0.07` | 预合成至 `card_bg` |
| `markdown_alert_surface(tone)` | 无 | 基于对应语义 wash（`info` / `accent` / `warning` / `danger` / `secondary`）低透洗底（约 `0.07–0.12`） | 预合成至 `card_bg` |

- **数学验算基线（与 `tests/contrast.rs` 同口径）**：
  - 按仓库 `Tint::over`（逐层 `floor(x + 0.5)`）复算：
    - 深色 Mica 有效透光 `(1 - 0.12) * (1 - 0.62) = 33.4%`（对比旧值 `22.4%`）；最亮钳制底 `0x686868` → `scrim #5C5C5C` → `dlg = #2C2C2C` → `card = #343434` → `md_tbl = #2C2C2C` → `md_th = #343434` / `md_code = #292929`；单层 `card` 叠 `accent_wash` 为 `#3A4842`（`muted` = `4.63:1`）；回退态 `dialog_surface`（极端白底 `0xFFFFFF` → `dlg = #282828`、`modal_card_surface` = `#313131`）下 `muted/hover = 4.92:1`、`muted/accent_wash = 4.86:1`；注意窄窗折叠 `Metadata` 标签页必须消除外层重复 `modal_card_surface`（否则双层 `#3C3C3C` 叠 `accent_wash` `#414F49` 会使 `muted` 跌至 `4.15:1`）。
    - 浅色 Mica 有效透光 `(1 - 0.06) * (1 - 0.64) = 33.8%`（对比旧值 `22.1%`）；最暗钳制底 `0xD0D0D0` → `scrim #C4C4C4` → `dlg = #EAEAEA` → `card = #F0F0F0` → `md_tbl = #F4F4F4` → `md_th = #EDEDED` / `md_code = #E9E9E9`；`DangerGhost` 按压态在 `dlg` 上为 `#E4D4D8`（`danger` = `4.53:1`）。
  - 注意：`DARK_GLASS_CEILING = 0x68` / `LIGHT_GLASS_FLOOR = 0xD0` 必须在 `src/platform/scene/tests.rs` 与 `tests/contrast.rs` 中共享同一个令牌常量，防止光栅化钳制与对比度测试漂移。
  - 若实施时 `tests/contrast.rs` 发现任一额外组合（例如回退态或极值表头）出现边缘跌破 `4.5:1`，只允许收紧该表面透明度或在 `theme::tokens` 内微调中性基色，禁止放宽对比度门槛。

### D2. `TextRole::Prose`、`src/theme/markdown.rs` 与 `gpui_base::TextView` 迁移

- **新增字号角色 `TextRole::Prose`**：
  - `src/theme/typography.rs` 的 `TextRole` 新增 `Prose`（`name() = "prose"`），同步登记到 `DESIGN.md` frontmatter `typography.prose`（并由 `tests/design_drift.rs` 的 `text_roles_match_the_frontmatter_typography` 守卫）。
  - 参数：`fontSize: 14px`（随 `FontScale` `80%–150%` 等比缩放）、`lineHeight: 1.6`、`fontWeight: 400`（`REGULAR`），沿用 `FontChains` 的 `Slot::Ui`（尊重用户自定义 UI 字体族与回退链，并保留 `tnum` 与中文优先 `Microsoft YaHei UI` 回退顺序）。
  - `src/theme/typography.rs` 是唯一允许调用 `text_size(` / `font_family` 的模块；代码、路径与 ID 继续使用 `TextRole::Code`（`fonts().code`）。
- **样式构建集中于 `src/theme/markdown.rs`**：
  - 在 `src/theme/` 下新增 `markdown.rs`（遵守 `style_guard.rs` 对 `gpui_base` / `px(` / `rems(` / `color-literal` 的路径白名单），集中构建 `gpui_base::TextViewStyle` 与 `MarkdownExtensions`。
  - **标题阶梯（遵守 Windows `400` / `600` 双字重）**：
    - `H1`：`TextRole::Display` 尺寸阶梯（随缩放）、`SEMIBOLD (600)`、`tokens.ink`、底部 `1 px` `tokens.divider` 与适当下内边距（`spacing::SM`），作为文档主标题锚点。
    - `H2`：`TextRole::Section` 尺寸阶梯、`SEMIBOLD (600)`、祖母绿 **`tokens.accent_text`** 作为章节视觉锚点，拉开顶部间距形成段落节奏。
    - `H3`：`TextRole::Title` 尺寸阶梯、`SEMIBOLD (600)`、`tokens.ink`（不再引入第三种彩色标题，靠字号与间距分层）。
    - `H4–H6`：`TextRole::Prose` / `Body` 阶梯、`SEMIBOLD (600)`、`tokens.muted`。
  - **段落与列表**：段落间距 `0.85 rem`（经 `theme/markdown.rs` 常量定义）；列表标记色取 `tokens.muted`（不抢正文焦点）。
  - **内联代码**：使用 `fonts().code`（`TextRole::Code`）、前景 `tokens.secondary_text`（薰衣草）、背景 `tokens.markdown_inline_code_surface()`、细边 `1 px` `tokens.markdown_inline_code_border()`、圆角 `radius::CHECK`（`4 px`）、轻水平内边距。
  - **引用块**：`3 px` 左侧竖线 `tokens.accent`、`tokens.markdown_blockquote_surface()` 半透洗底、圆角 `radius::WELL`（或左侧直角右侧圆角 / `radius::CONTROL` 保持一致克制）、宽松内边距与 `tokens.muted` 或 `tokens.ink` 可读文字。
  - **表格**：通过 `gpui_base::TextViewStyle` 的 `table` / `table_head` / `table_cell` / `with_table_background` / `with_table_row_hover` 配置：
    - `table_background = Some(tokens.markdown_table_surface().into())`（彻底覆盖不透明 `flyout()` 默认值）。
    - `table_head` 使用 `tokens.markdown_table_head_surface()` + `tokens.ink` `SEMIBOLD`（600）+ 底部 `1 px` `tokens.divider`。
    - `table` 设置 `overflow.x = Some(Overflow::Scroll)` 启用 `gpui-base` 原生自适应横向滚动：空间充裕时按内容列宽铺开，略窄时自动换行，低于最小列宽后横向滚动而不压成窄柱。
    - `table_row_hover` 使用 `tokens.hover`；表边框用 `tokens.surface_hairline(tokens.dialog_ground())` 或 `tokens.border`。
  - **代码块与复制按钮**：
    - `code_block` 背景使用 `tokens.markdown_code_surface()`、圆角 `radius::WELL`、细边 `1 px` `tokens.surface_hairline(...)`。
    - `ui::document` 通过 `TextView::code_block_actions` 在代码块右上角挂载紧凑图标按钮（Kubai `Copy`，点击写入系统剪贴板后瞬态切换为 `Check` + 已复制提示）；禁止使用后台轮询或重复动画，仅在点击触发的一次性定时 task 后复位，守住 `60 s` 空闲帧 `<= 1`；不加 `.cursor_pointer()`（遵守 `DA15`）。
    - 保留 tree-sitter 语法高亮：迁移至 `gpui_base::TextView` 后，核实 `gpui_component` 初始化安装的 `gpui_base::TextViewDefaults` 全局 highlighter 自动生效（必要时在 `document.rs` 测试断言高亮 runs 非空）。
  - **GitHub Alerts（5 类）**：
    - 使用 `gpui_base::MarkdownExtensions::block_surface` 分别注册 `note`（`info_text` / `info`）、`tip`（`accent_text` / `accent`）、`warning`（`warning_text`）、`caution`（`danger`）、`important`（`secondary_text` / `secondary`），渲染统一 `3 px` 左竖线 + 半透 `markdown_alert_surface` + 语义标题行（Kubai `line` 图标 + 本地化标题），不改变原始选中与复制文本契约。
    - 仅启用 `block_surface`，保持 `raw_html` 与图片拦截安全策略（`image_source` 恒返回空自定义源、`link` 仅放行 `http://` 与 `https://`）。
    - **重要**：由于 `MarkdownExtensions` 需挂在 `TextView` 构建时并保持 `parser_revision` 稳定（避免每帧重解析），在 `theme/markdown.rs` 中固定 `parser_revision` 常量。
  - **零引擎改动**：不修改或升级 `Cargo.toml` 中 `gpui =0.3.0`、`gpui-base =1.1.0`、`gpui-component =1.1.0`、`gpui-kit =1.1.0` 的锁定版本。

### D3. 详情弹窗尺寸放大、视口夹紧与阅读卡片留白

- 更新 `crates/skillport-desktop/src/theme/tokens/size.rs` 与 `DESIGN.md` frontmatter `size:`：
  - `DETAIL_DIALOG_W`：`1120 px` → **`1320 px`**（4 px 栅格：`1320 % 4 == 0`）
  - `DETAIL_DIALOG_H`：`760 px` → **`860 px`**（4 px 栅格：`860 % 4 == 0`）
  - `DETAIL_ASIDE`：`304 px` → **`336 px`**（4 px 栅格：`336 % 4 == 0`；在 `DESIGN.md` frontmatter `size:` 新增 `detail-aside: 336px`，并在 `tests/design_drift.rs` 的 `sizes` 数组补充第 12 项 `("detail-aside", size::DETAIL_ASIDE)`；同时排查 `shell/marketplace.rs`、`shell/marketplace/wizard/body.rs`、`shell/projects/overview.rs` 等复用调用点，确认加宽 `32 px` 无窄窗回归，若某处有独立需求则拆分常量）。
- 视口夹紧矩阵（沿用 `clamp_dialog_size`：`max_w = (vw - 32).max(320)`，`max_h = (vh - 40 - 32).max(180)`）：

| 窗口逻辑视口 | 夹紧后弹窗尺寸 | 左栏约宽（含 `24×2` 边距与 `16` 栏距） | 双栏 / 折叠 |
| --- | --- | --- | --- |
| `760 × 480` | `728 × 408` | `680` | 折叠为 `Metadata`（`SkillDetailView` 第 4 项 / `ProjectPreview` 第 3 项） |
| `831 × 640` | `799 × 568` | `751` | 折叠（临界判别点 `< 800`） |
| `832 × 640` | `800 × 568` | `400` | 双栏（临界判别点 `>= 800`） |
| `1024 × 640` | `992 × 568` | `592` | 双栏 |
| `1280 × 800` | `1248 × 728` | `848` | 双栏 |
| `1920 × 1080` | `1320 × 860` | `920` | 双栏（达到上限） |
| `2560 × 1440` | `1320 × 860` | `920` | 双栏（达到上限） |

- 左栏阅读区保留独立半透明卡片（`modal_card_surface` + `1 px surface_hairline(dialog_ground())` + `radius::CARD`），内边距由 `spacing::LG`（`16 px`）扩至 **`spacing::XL`（`24 px`）**；`Route::Skill` 独立历史页同步保持阅读卡片与 `24 px` 内边距（独立页继续保留 `980 px` 阅读上限或维持其原有居中容器边界）。

### D4. 右侧检查器优先级重排、结构化折叠 Frontmatter 与 Kubai Icons 统一

- **顶栏**：保持单条基准最小高度 `52 px`（`.min_h(size::DIALOG_HEADER_H)`）合并顶栏（`frame::header`），允许 `150%` 字号与双行标题+摘要自然撑高不裁切：左侧单行标题（`Title` 600，`ink`）+ 单行截断摘要（`Meta`，`muted`，悬停 tooltip 显示全文）；右侧「安装到平台」主按钮（`KubaiIcon::Download` 替代旧 `Glyph::Download`）+ 关闭按钮。
- **右栏顺序**：
  - `SkillDetailView`（弹窗与 `Route::Skill` 独立页共用 `inspector()`）：
    1. **已安装平台**（`platforms`）
    2. **元信息**（`metadata`：仓库、GitHub 链接、来源路径、标签、可折叠技术细节、分配仓库/标签下拉）
    3. **文件树**（`file_tree`）
    4. **合集**（`collections`）
    5. **项目**（`projects`，仅 Local 目标有值时显示）
    6. **Frontmatter**（`frame::frontmatter`，默认折叠）
  - `ProjectPreview`（项目自带只读技能）：保持「位置 → 平台 → 文件树 → Frontmatter（默认折叠）」顺序。
- **结构化折叠 `Frontmatter` 契约**：
  - 在 `SkillDetailView` 与 `ProjectPreview` 各自持有 `frontmatter_open: bool`（默认 `false`）。
  - 字段过滤与去重规则：
    - 按显示值去重：`SkillDocument`（`src/views/skill_document.rs`）记录 `description_source: Option<String>`（若 `description` 来自 `description_zh` / `description_en` 回退）；仅当 YAML `name` 的修剪值等于实际渲染顶栏 `title` 时隐藏 `name`；仅当 YAML `description` 的修剪值等于实际渲染顶栏 `subtitle` 时隐藏 `description`（及对应的 `description_source` 键，若有），摘要缺失或取值不同时保留。
    - `tags` 按条目去重：在 `SkillDetailView` 中扣除已在 `Metadata`（`skill.tags`）渲染的标签名（去首尾空白匹配），仅当零个未展示标签剩余时隐藏 `tags` 行，存在差集则继续以 `Badge` 胶囊渲染差集；在无 `Metadata` 卡片的 `ProjectPreview` 中保留全部 YAML `tags` 并渲染为 `Badge`。
  - 字段渲染规则：
    - 标量字符串 / 数字 / 布尔值使用 `TextRole::Body` / `TextRole::Code` 清晰键值排版。
    - YAML 数组（`Value::Array`）渲染为自动换行的 `Badge` 胶囊组（若元素为嵌套对象则回退单行 `serde_norway` 摘要），不再输出 `- item1\n- item2` 原始列表文本。
    - 嵌套映射（`Value::Object`）使用紧凑缩进键值或等宽块呈现。
  - 显隐与容错：
    - 非损坏 YAML 且过滤后剩余字段为空时，**隐藏整张 Frontmatter 卡片**（不留空壳）。
    - 折叠态显示标题 + Kubai 图标 + 剩余字段数提示（`detail.frontmatterItems`，如 `3 项`）+ chevron 展开/收起按钮（暴露 `expanded` 无障碍状态）。
    - YAML 解析损坏（`document.malformed == true`）时始终显示卡片，默认折叠（或保留降级提示与原始等宽 YAML 供排查；折叠按钮仍可直接展开查看原文，不隐藏诊断信息）。
- **Kubai `line` `Outline`（`1.5` 线宽）图标统一映射**：
  - 顶栏安装按钮：`KubaiIcon::Download`（检查 `Glyph::Download` 在全仓其余未迁移页是否仍被引用，无引用时不在本规格范围外强制删除，有引用则保留）。
  - 区块头图标（通过 `frame::section_with_icon` 或扩展 `frame::section` 传入 `KubaiIcon`，均使用 `16 px` `Outline`、`tokens.muted` 或 `tokens.ink`）：
    - 已安装平台：`KubaiIcon::LayoutGrid`
    - 元信息：`KubaiIcon::Info`
    - 文件树：`KubaiIcon::FolderOpen`
    - 合集：`KubaiIcon::Layers`
    - 项目：`KubaiIcon::FolderSearch`（或按需注册 `FolderGit2` / `Boxes`，优先复用已有图标避免无谓膨胀）
    - Frontmatter：`KubaiIcon::FileText`
    - 位置（`ProjectPreview`）：`KubaiIcon::Pin`（复用已注册项）
    - 代码块复制/已复制与 5 类 Alert 图标：按需在 `ui::kubai_icon::define_kubai_icons!` 补充具名函数（如 `Copy`、`Check`、`TriangleAlert`、`OctagonAlert`、`CircleAlert`、`Lightbulb` 等），严禁引用 `kubai_icons::line::ALL`。
  - 双语文案：任何新增或调整的可见文案（如「复制」「已复制」「Note/Tip/Warning/Caution/Important」Alert 标题、Frontmatter 展开/收起 aria label）必须同时更新 `crates/skillport-desktop/assets/locales/en.json` 与 `zh.json`。

### D5. 入口范围与复用边界

- **共享受益**：`ui::DocumentReader`（`preview` + `explanation_markdown`）升级后，`SkillDetailView`、`ProjectPreview`、`Route::Skill`、`Marketplace`、`Obsidian`、`Skills CLI`、`Rules` 自动获得统一的 Markdown 排版、透明表格、内联代码胶囊、代码块复制与 GitHub Alerts。
- **聚焦重构**：`SkillDetailView`（弹窗与 `Route::Skill`）与 `ProjectPreview` 完成尺寸放大、检查器重排、结构化折叠 Frontmatter 与 Kubai 图标统一。
- **对齐继承**：`shell/marketplace/detail.rs`（已用 `fixed_height()`）将宽度升至 `size::DETAIL_DIALOG_W`（高度保持 `size::DETAIL_DIALOG_H`）；`shell/obsidian/panel.rs` 的 `Page::document` 增补 `.fixed_height()`（配 `size::DETAIL_DIALOG_W` / `size::DETAIL_DIALOG_H`），并将 `Document::render` 改为弹性纵列（把 `vault-markdown` 原硬编码 `size::LIST_ROW * 7` = `280 px` 改为 `.flex_1().min_h_0()`）。两者阅读区均补充 `modal_card_surface` + `surface_hairline(dialog_ground())` 层差并保留各自原有交互、按钮、重试与 `epoch` 关闭策略。
- **保持现状**：`Skills CLI`、`Rules`、`Update Center` 的业务布局不重写（更新中心仅自动继承 D1 全局毛玻璃提透配方）。

## Testing Decisions

复用仓库既有测试接缝，遵循先红后绿 TDD，仅断言可观测几何、绘制颜色、状态切换、对比度与可访问性，不新增独立测试框架：

1. **毛玻璃令牌、光栅化与四链对比度接缝**：
   - `crates/skillport-desktop/src/theme/tokens/tests.rs`：断言新 `dialog_glass_surface`、`modal_card_surface` 及全部 `markdown_*` 表面令牌在 Mica 链下的半透明属性、在不透明链下 `alpha == 1.0` 且精确预合成。
   - `crates/skillport-desktop/src/platform/scene/tests.rs` 与 `tests/overlay.rs`：断言 `LIGHT_GLASS_FLOOR = 0xD0`、`DARK_GLASS_CEILING = 0x68`、`GLASS_VIBRANCY = 1.30` 及就绪态/回退态表面切换无回归。
   - `crates/skillport-desktop/tests/contrast.rs`：在四链（`{light, dark} × {mica, opaque}`）中纳入玻璃就绪态单层 `modal_card_surface` + 全部新 Markdown 表面（`md_tbl`、`md_th`、`md_code`、`md_bq`、5 类 `md_alert`、表头内叠薰衣草内联代码、`Secondary` 全状态、`DangerGhost` 按压态），同时在回退态分支补测 `dialog_surface + modal_card_surface`（匹配详情弹窗实际回退渲染），断言文字 `>= 4.5:1`、控件边与焦点 `>= 3.0:1`。
   - `crates/skillport-desktop/tests/design_drift.rs` & `tests/style_guard.rs`：校验 `TextRole::Prose`、`DETAIL_DIALOG_W = 1320`、`DETAIL_DIALOG_H = 860`、第 12 项 `DETAIL_ASIDE = 336` 与 `DESIGN.md` 零漂移；显式断言 `ALLOW.is_empty()`（现有 `style_guard` 本身不拒绝匹配违规的新增 `ALLOW` 条目），校验零 `color-literal` / `px-literal` / `text-size` / `cursor-pointer` / `outer-shadow` 违规。
2. **Typography、`theme/markdown.rs` 与 `DocumentReader` 接缝**：
   - `src/theme/typography.rs` 单测：`TextRole::Prose` 在 `80% / 100% / 150%` 缩放下尺寸精确（`11.2 / 14 / 21 px`），行高 `1.6`，字重 `NORMAL (400)`，带 `tnum` 与中文优先回退链。
   - `src/theme/markdown.rs` / `src/ui/document.rs` 测试：校验 H1–H6 色彩/字号/底线、段落间距 `0.85 rem`、表格 `table_background` 非不透明 `flyout()` 且启用 `overflow_x: scroll`、内联代码薰衣草胶囊与细边、引用块左竖线、5 类 GitHub Alert 块面注册与 `parser_revision` 稳定、代码块复制按钮写入剪贴板并切换瞬态反馈、tree-sitter 语法高亮保留以及图片/非 HTTP 链接安全拦截。
3. **详情弹窗几何、检查器顺序与 Frontmatter 接缝**：
   - `crates/skillport-desktop/tests/skill_detail.rs`：
     - 夹紧尺寸验证：`760×480` → `728×408`、`831×640` → `799×568`（折叠 4 标签）、`832×640` → `800×568`（双栏）、`1280×800` → `1248×728`、`1920×1080` → `1320×860`。
     - 右栏顺序断言：`已安装平台` Y 坐标 `< 元信息 < 文件树 < 合集 < 项目 < Frontmatter`。
     - Frontmatter 状态断言：默认折叠且暴露 `expanded == false` 与计数；点击展开后 `expanded == true`；重复的 `name`/`description`/`tags` 被过滤；额外数组字段（如 `allowed-tools`）渲染为 `Badge` 胶囊且不含 `- ` 原始前缀；仅含重复字段时整卡不渲染；损坏 YAML 时保留卡片并可展开查看原始等宽文本。
     - 顶栏与区块头 Kubai 图标加载断言（`AppAssets` 正常服务，零缺失回退空白）。
     - `Route::Skill` 独立页同步断言检查器顺序与新阅读排版。
   - `crates/skillport-desktop/tests/projects_page/detail.rs`：确认 `ProjectPreview` 保留「位置 → 平台 → 文件树 → Frontmatter」顺序，Frontmatter 默认折叠、保留 `tags`（因无 Metadata 卡片）且数组渲染为 `Badge`，弹窗夹紧遵循 `1320 × 860`。
   - `Marketplace` 与 `Obsidian` 既有测试（`marketplace_page`、`obsidian_page`）：验证预览弹窗新尺寸夹紧与基础卡片层差，原有操作、关闭锁与目标代次失效逻辑不回退。
4. **Windows 11 Release 双轨真机验收（`DG-06`，`ready-for-human`）**：
   - Track A（无焦点截图 + `UIAutomationClient`）仅核对可访问名称、`expanded` 状态与复制按钮语义（Windows 上 GPUI AccessKit 对非文本控件的 UIA `HasKeyboardFocus` 返回空列表，见 `DESIGN.md` Known Gaps 2.3 UC-05）；
   - Track B（前景无遮挡实机 Mica）覆盖 `{Light, Dark} × {Mica, Opaque} × {1280×800, 1920×1080, 2560×1440}`、`125% / 150%` DPI、`80% / 100% / 150%` 字号与 EN/ZH 双语，实测真实 `Tab` / `Shift+Tab` 焦点圈限、键盘激活及关闭后焦点恢复（配合 `tests/skill_detail.rs` 焦点句柄断言）；
   - 可复现对照样本与基线：准备固定隔离验收技能（含 4 列宽表及表头内联代码、5 类 GitHub Alerts、围栏代码块、长 `description`、`tags` 及非重复 YAML 数组 `allowed-tools` + `category` / `version`），优先从 `54789a38` 用同一隔离样本重拍基线对照图；若未重编 `54789a38` 则在 `DESIGN.md` Known Gaps 单列前后像素差为 `未验证` 并注明签收条件；同时验证 `Opaque` 下弹体/卡片/`markdown_*` 为 `alpha == 1.0`（单列 `scrim` 保持半透明例外），静置 `60 s` 空闲帧 `displayed_frames <= 1`、`DA15` 光标策略无回退。

## Out of Scope

- 不升级、替换或魔改 `gpui`、`gpui-base`、`gpui-component`、`gpui-kit` 锁定版本（严守 [架构决策 0001](../../adr/0001-stay-on-gpui.md)）。
- 不引入 HyperGlass、Acrylic 窗口材质或开放 OLED 纯黑（`theme = "black"`）UI 选项。
- 不升级项目版本号（保持 `2.1.0`），不编写版本同步、CHANGELOG 或 `release-notes` 变更。
- 不修改后端 SQLite schema、`skillport-core` 领域服务、IPC 契约或 `SecretStore`。
- 不重写 `Skills CLI`、`Rules`、`Update Center` 的业务布局（仅自动共享全局毛玻璃提透或 `DocumentReader` 升级）。
- 不强制删除仍被其他未迁移页面引用的旧 `Glyph::Download` 等 Lucide 资源。
- 不自动创建 git tag、不自动推送远端分支、不发布 GitHub Release；在维护者审阅本 Spec 与 Tickets 前不创建远程 GitHub Issues。

## Further Notes

- **Design Atlas 门禁覆盖**：`DA1`、`DA2`、`DA3`、`DA4`、`DA9`、`DA10`、`DA14`、`DA15`、`40`、`41`、`49a`，以及 `typography-system.md`、`information-hierarchy.md`、`desktop-materials.md`、`spacing-gestalt.md`。
- **工程约束**：生产 Rust 文件严格保持 `<= 800` 行上限（物理行数口径，与 SkillPort 2.9 一致）；Windows DirectWrite 严格使用 `NORMAL (400)` / `SEMIBOLD (600)` 双字重（严禁 `FontWeight::MEDIUM`）；中文与英文文案禁止使用 U+2014 长破折号。
- **跨调用点复核提醒**：`size::DETAIL_ASIDE` 当前被 `views/detail/frame.rs`、`shell/marketplace.rs`、`shell/marketplace/detail.rs`、`shell/marketplace/wizard/body.rs` 与 `shell/projects/overview.rs` 共用；实施 `DG-03` 时逐一确认加宽至 `336 px` 在窄窗无挤压溢出，必要时仅对非详情页保留独立宽常量。
- **后续交付提醒**：`theme::markdown`（`TextViewStyle`、Alerts、复制按钮与禁图/外链钩子）仅适用于 `DocumentReader::preview` 与 `explanation_markdown`；`DocumentReader::source`（及 `markdown_editor` / `body_editor`）保持独立只读/编辑 `Editor`（`Entity<EditorState>`）、原文逐字复制、行号与既有 Markdown/YAML 语法高亮回归测试。
