# SkillPort 2.10：技能详情弹窗毛玻璃提透、Design Atlas 语义排版与检查器重构工单

> [本地 Spec](spec.md) · GitHub 父票：[#206](https://github.com/bahayonghang/skillsport/issues/206)（仅 `enhancement` 标签，不含 `ready-for-agent`） · [DESIGN.md](../../../DESIGN.md) · [CONTEXT.md](../../../CONTEXT.md) · [架构决策 0001](../../adr/0001-stay-on-gpui.md) · [2.5 技能详情弹窗规格](../2.5-skill-detail-modal-bulk-dock/spec.md) · [2.9 设置页与 Kubai Icons 规格](../2.9-settings-layout-kubai-icons-2.1/spec.md)。拆分已通过两轮 Grilling、远端建单及 Codex（`gpt-6.3-astra` / `xhigh`）独立审阅修订（`TKR-01`–`TKR-15`），审阅报告 `reports/tickets-review/github-spec-206.md`（修前快照，仓库本地忽略），不绑定版本号升级（保持 `2.1.0`）。状态以各票为准。

## 拆分与依赖

| ID | 完成后能看到的结果 | 用户故事 | Blocked by | 分流标签 | GitHub Issue |
| --- | --- | --- | --- | --- | --- |
| DG-01 | 全局居中弹窗毛玻璃配方提透（深 `0.62` / 浅 `0.64`、钳制 `0x68` / `0xD0`、鲜明度 `1.30`）、新增 Markdown 透明表面令牌并通过四链 WCAG 2.2 AA 对比度与场景测试 | 1–6 | 无 | `ready-for-agent` | [#207](https://github.com/bahayonghang/skillsport/issues/207) |
| DG-02 | 新增 `TextRole::Prose`（`14 px / 1.6`）、`src/theme/markdown.rs` 与 `gpui_base::TextView` 升级（语义标题、薰衣草内联代码胶囊、透明自适应宽表、代码块复制、5 类 GitHub Alerts） | 7–13、21 | DG-01 | `ready-for-agent` | [#208](https://github.com/bahayonghang/skillsport/issues/208) |
| DG-03 | 详情弹窗放大至 `1320 × 860 px`（右栏 `336 px`、左阅读卡 `24 px` 内边距），右栏按优先级重排，Frontmatter 默认折叠/去重/数组转 Badge/空卡隐藏/损坏降级，统一 Kubai `line` 图标并同步 `Route::Skill` 与 `ProjectPreview` | 14–19、21 | DG-02 | `ready-for-agent` | [#209](https://github.com/bahayonghang/skillsport/issues/209) |
| DG-04 | `Marketplace` 与 `Obsidian` 只读预览弹窗对齐新尺寸上限（`1320 × 860 px` 夹紧，`Obsidian` 启用 `fixed_height()` 与弹性阅读区）与 `modal_card_surface` + `surface_hairline(dialog_ground())` 层差，保持原交互与目标隔离不变 | 20 | DG-02、DG-03 | `ready-for-agent` | [#210](https://github.com/bahayonghang/skillsport/issues/210) |
| DG-05 | 同步 `DESIGN.md`、`code_map.md`、桌面契约与中英文 locale，完成全量 `just ci`、`design_catalog.py validate`（如环境具备）与静态守卫收口（不升级版本、不打 tag、不推送） | 5、14–21 | DG-03、DG-04 | `ready-for-agent` | [#211](https://github.com/bahayonghang/skillsport/issues/211) |
| DG-06 | Windows 11 Release Track A/B 真机验收（深浅色 × Mica/不透明、多视口/DPI/字号、与旧死黑截图对比、60 s 空闲帧预算、`DA15` 光标策略），回写 `DESIGN.md` Known Gaps | 22 | DG-05 | `ready-for-human` | [#212](https://github.com/bahayonghang/skillsport/issues/212) |

**依赖波前结构**：Wave 1：`DG-01`（[#207](https://github.com/bahayonghang/skillsport/issues/207)）→ Wave 2：`DG-02`（[#208](https://github.com/bahayonghang/skillsport/issues/208)）→ Wave 3：`DG-03`（[#209](https://github.com/bahayonghang/skillsport/issues/209)）→ Wave 4：`DG-04`（[#210](https://github.com/bahayonghang/skillsport/issues/210)，依赖 `DG-02`、`DG-03` 共享尺寸常量）→ Wave 5：`DG-05`（[#211](https://github.com/bahayonghang/skillsport/issues/211)，依赖 `DG-03`、`DG-04`）→ Wave 6：`DG-06`（[#212](https://github.com/bahayonghang/skillsport/issues/212)，`ready-for-human`，依赖 `DG-05`）。

**共同完成条件**：先为将要改变的行为补一条会失败的测试，再改生产代码。从仓库根目录运行各票列出的定向测试，最后运行 `just ci`，如实报告跳过或未验证的项目。可见文案同时更新 `crates/skillport-desktop/assets/locales/{en,zh}.json`。现有用例与新契约冲突时，迁移被废止的数值/顺序断言并保留原有行为守卫，不删除测试。改变了既有契约时，在同一票中更新 `DESIGN.md`、桌面契约与 `code_map.md` 的对应表述。严守生产 Rust 文件 800 行上限与 Windows `400` / `600` 双字重约束，不魔改 GPUI 引擎，不使用 U+2014 长破折号，不升级版本号（保持 `2.1.0`）。

## DG-01：全局居中弹窗毛玻璃配方提透与 Markdown 透明表面令牌

**What to build:** 全局居中弹窗（包括技能详情弹窗与更新中心等）在 Windows 11 Mica 链下的有效透光率由 `~22%` 提升至 **`33.4%`（深色）/ `33.8%`（浅色）**，模糊底图色度保真由 `1.20` 提升至 `1.30`，同时保留高遮盖回退态 `dialog_surface` 防字影穿透；新增一组专为 Markdown 表格、表头、代码块、内联代码、引用块与 GitHub Alerts 服务的半透明表面令牌，在不透明/高对比/减透明/Solid 链下恒为 `alpha == 1.0` 且全量通过四链 WCAG 2.2 AA 对比度门禁。

**Blocked by:** 无，可独立开始。

**GitHub Issue:** [#207](https://github.com/bahayonghang/skillsport/issues/207)

### Acceptance criteria

- [ ] 先补充会失败的测试：在 `src/theme/tokens/tests.rs` 断言新 `dialog_glass_surface`、`modal_card_surface` 及全部 `markdown_*` 表面令牌在 Mica 链下呈半透明、在不透明链下 `alpha == 1.0` 且精确预合成；在 `src/platform/scene/tests.rs` 断言 `LIGHT_GLASS_FLOOR = 0xD0`、`DARK_GLASS_CEILING = 0x68`；在 `tests/contrast.rs` 覆盖新表面组合与表头内叠薰衣草内联代码。
- [ ] 更新 `src/theme/tokens.rs`（集中持有全部色值字面量，遵守 `style_guard.rs` 零 `ALLOW` 例外）：
  - `LIGHT_GLASS_FLOOR = 0xD0`（原 `0xB8`），`DARK_GLASS_CEILING = 0x68`（原 `0x60`）；
  - `scrim()`：浅色 `rgba(0x000000, 0.06)` / 深色 `rgba(0x000000, 0.12)`；
  - `dialog_glass_surface()`：浅色 `rgba(0xFFFFFF, 0.64)` / 深色 `rgba(0x0E0E0E, 0.62)`；不透明链返回 `flyout()`；
  - `modal_card_surface()`：浅色 `rgba(0xFFFFFF, 0.28)` / 深色 `rgba(0xFFFFFF, 0.04)`；不透明链返回 `card_bg`；
  - 保持 `dialog_surface()`（浅色 `0.92` / 深色 `0.91`）作为模糊瞬态/受限回退保护面不变。
- [ ] 在 `src/theme/tokens.rs` 新增 Markdown 表面令牌方法：
  - `markdown_table_surface()`（浅 `rgba(0xFFFFFF, 0.24)` / 深 `rgba(0x000000, 0.16)`，不透明预合成至 `card_bg`）；
  - `markdown_table_head_surface()`（浅 `rgba(0x000000, 0.03)` / 深 `rgba(0xFFFFFF, 0.04)`，不透明预合成至 `markdown_table_surface()`）；
  - `markdown_code_surface()`（浅 `rgba(0x000000, 0.03)` / 深 `rgba(0x000000, 0.22)`，不透明预合成至 `card_bg`）；
  - `markdown_inline_code_surface()`（浅 `rgba(0x7C6CE0, 0.11)` / 深 `rgba(0x6A58D6, 0.18)`，不透明预合成至 `card_bg`）；
  - `markdown_inline_code_border()`（浅 `rgba(0x7C6CE0, 0.24)` / 深 `rgba(0xA79BFF, 0.26)`，不透明预合成至 `card_bg`）；
  - `markdown_blockquote_surface()`（浅 `rgba(0x0E6B47, 0.07)` / 深 `rgba(0x62D9A6, 0.07)`，不透明预合成至 `card_bg`）；
  - `markdown_alert_surface(tone)`（支持 `info` / `accent` / `warning` / `danger` / `secondary` 五语义低透洗底，不透明预合成至 `card_bg`）。
- [ ] 更新 `src/platform/scene/raster.rs` 中 `GLASS_VIBRANCY` 由 `1.20` 至 `1.30`，确认不触发钳制越界或暗边伪影。
- [ ] 扩展 `tests/contrast.rs` 四链（`{light, dark} × {mica, opaque}`）门禁覆盖玻璃就绪态 `dlg`、单层 `card`（`modal_card_surface`）、`md_tbl`、`md_th`、`md_code`、`md_bq`、5 类 `md_alert`、表头内叠薰衣草内联代码、`Secondary` 全状态与 `DangerGhost` 按压态，并在回退态分支补测 `dialog_surface + modal_card_surface`（匹配详情卡片实际回退绘制）；全部文字/内联代码 `>= 4.5:1`，控件边/焦点 `>= 3.0:1`。同时确认 `tests/style_guard.rs` 的 `ALLOW` 保持空切片 `&[]`（可增补 `ALLOW.is_empty()` 断言）。若遇边缘组合未过门禁，仅收紧透明度，不放宽对比度门槛。
- [ ] 同步更新 `tests/design_drift.rs` 的不透明链断言（涵盖新增 `markdown_*` 方法）及 `src/platform/scene/tests/overlay.rs` 就绪态/回退态断言。

**验证入口：** `cargo test -p skillport-desktop --locked --lib theme::tokens::tests`, `cargo test -p skillport-desktop --locked --lib platform::scene::tests`, `cargo test -p skillport-desktop --locked --test contrast --test design_drift --test style_guard`, `just ci`。

## DG-02：`TextRole::Prose`、Design Atlas Markdown 样式层与 `gpui_base::TextView` 升级

**What to build:** 所有通过 `DocumentReader`（含 `explanation_markdown`）呈现的 Markdown 文档升级为基于 `emerald + lavender` 双语义色的出版级阅读排版：新增 `14 px / 1.6` 正文阅读角色 `TextRole::Prose`，H1 带底线、H2 祖母绿、H3 清晰层级、内联代码薰衣草轻胶囊、引用块祖母绿左竖线、表格解除不透明封底并支持自适应横向滚动、代码块右上角提供一键复制按钮与瞬态已复制反馈、原生支持五类 GitHub Alerts，同时保留 tree-sitter 语法高亮与禁图/外链白名单安全策略。

**Blocked by:** DG-01（[#207](https://github.com/bahayonghang/skillsport/issues/207)）。

**GitHub Issue:** [#208](https://github.com/bahayonghang/skillsport/issues/208)

### Acceptance criteria

- [ ] 先补充会失败的测试：
  - `src/theme/typography.rs`：`TextRole::Prose` 在 `80% / 100% / 150%` 缩放下分别为 `11.2 / 14 / 21 px`，行高 `1.6`，字重 `NORMAL (400)`，带 `tnum` 与中文优先回退链；
  - `src/theme/markdown.rs` 与 `src/ui/document.rs`：校验 H1–H6 字号/色值/底线、段落间距 `0.85 rem`、表格 `table_background` 取 `markdown_table_surface()`（非不透明 `flyout()`）且 `overflow.x == Scroll`、内联代码薰衣草底/边与等宽字体、引用块 `3 px` 左竖线、5 类 Alert 块面注册与稳定 `parser_revision`、代码块复制按钮写入剪贴板与瞬态已复制反馈、tree-sitter 高亮 runs 非空、图片拦截及仅放行 `http://` / `https://` 外链。
- [ ] 在 `src/theme/typography.rs` 新增 `TextRole::Prose`（`name() = "prose"`、`14 px`、`lineHeight: 1.6`、`REGULAR (400)`、`Slot::Ui`），并同步登记 `DESIGN.md` frontmatter `typography.prose` 使 `tests/design_drift.rs` 通过。
- [ ] 新增 `src/theme/markdown.rs`（遵守 `style_guard.rs` 对 `px(`/`rems(`/`color-literal`/`gpui_base` 的路径约束），集中构造 `gpui_base::TextViewStyle` 与 `gpui_base::MarkdownExtensions`：
  - 标题阶梯：H1 `ink` 600 + `1 px divider` 底线；H2 祖母绿 `accent-text` 600；H3 `ink` 600；H4–H6 `muted` 600；
  - 段落间距 `0.85 rem`，列表标记 `muted`；
  - 内联代码：等宽 `fonts().code` + `secondary_text` + `markdown_inline_code_surface()` + `1 px markdown_inline_code_border()` + `radius::CHECK`；
  - 引用块：`3 px` `accent` 左竖线 + `markdown_blockquote_surface()` 半透洗底；
  - 表格：`with_table_background(markdown_table_surface())`、`table_head` 取 `markdown_table_head_surface()` + `ink` `SEMIBOLD`、`overflow.x = Some(Overflow::Scroll)`、`with_table_row_hover(hover)`；
  - 代码块：`markdown_code_surface()` + `radius::WELL` + `1 px` 细边；
  - 5 类 GitHub Alerts（`note`、`tip`、`warning`、`caution`、`important`）：通过 `block_surface` 注册，配固定 `parser_revision` 避免每帧重解析，保留原文选中与复制语义；不开启 `raw_html`。
- [ ] 在 `src/ui/kubai_icon.rs` 按需补充代码块复制/已复制及 Alert 语义图标具名函数（如 `Copy`、`Check`、`Lightbulb`、`TriangleAlert`、`OctagonAlert`），禁止调用 `kubai_icons::line::ALL`；并在 `src/ui/icon.rs` 的 Kubai 单测中补充新增图标的路径往返与 SVG 加载断言（确认匹配测试数非零）；同时确认 `tests/style_guard.rs` 的 `ALLOW` 保持空切片 `&[]`。
- [ ] 更新 `src/ui/document.rs` 切换至 `gpui_base::TextView` + `theme::markdown`，保留 `DocumentReader` 缓存键、禁图钩子、`http/https` 链接白名单与 `TextViewDefaults` 全局 tree-sitter 高亮；通过 `code_block_actions` 提供复制按钮与瞬态已复制反馈（无持续定时器，不加 `.cursor_pointer()` 遵守 `DA15`）。
- [ ] 同步在 `crates/skillport-desktop/assets/locales/{en,zh}.json` 添加代码块复制/已复制与 5 类 Alert 标题文案键（禁止 U+2014 长破折号）。

**验证入口：** `cargo test -p skillport-desktop --locked --lib theme::typography`, `cargo test -p skillport-desktop --locked --lib theme::markdown`, `cargo test -p skillport-desktop --locked --lib ui::document`, `cargo test -p skillport-desktop --locked --lib ui::icon`, `cargo test -p skillport-desktop --locked --test design_drift --test style_guard --test contrast`, `just ci`。

## DG-03：详情弹窗放大、检查器优先级重排、结构化折叠 Frontmatter 与 Kubai 图标统一

**What to build:** 共享技能详情弹窗（`SkillDetailView` 与 `ProjectPreview`）逻辑上限放大至 **`1320 × 860 px`**、右栏加宽至 **`336 px`**、左栏阅读卡内边距扩至 **`24 px`**；右栏把高频的「已安装平台」与「元信息」抬到首屏，将 `Frontmatter` 移至底部并改为默认折叠、过滤重复字段、YAML 数组渲染为 `Badge` 胶囊、无剩余字段自动隐藏、解析损坏仍可展开排查；顶栏安装按钮与各区块头统一换装 Kubai `line` `Outline` 图标；`Route::Skill` 独立页同步对齐。

**Blocked by:** DG-02（[#208](https://github.com/bahayonghang/skillsport/issues/208)）。

**GitHub Issue:** [#209](https://github.com/bahayonghang/skillsport/issues/209)

### Acceptance criteria

- [ ] 先补充会失败的测试：
  - `tests/skill_detail.rs`：覆盖夹紧尺寸矩阵（`760×480` → `728×408`、`831×640` → `799×568` 折叠第 4 项 `Metadata`、`832×640` → `800×568` 双栏、`1280×800` → `1248×728`、`1920×1080` → `1320×860`）、高缩放 `150%` 双行顶栏无纵向裁切、折叠 `Metadata` 标签页无双层 `modal_card_surface`、右栏垂直顺序（`已安装平台 < 元信息 < 文件树 < 合集 < 项目 < Frontmatter`）、`Frontmatter` 默认折叠（`expanded == false` + 字段数）、点击展开后 `expanded == true`、按显示值去重（含部分重合 `tags` 保留差集、差异/缺失摘要保留 `description`、双语 `description_zh`/`description_en` 回退源键）、额外数组字段（如 `allowed-tools`）渲染为 `Badge` 无 `- ` 前缀、空剩余字段自动隐藏整卡、损坏 YAML 保留卡片并可展开查看等宽原文、顶栏与区块头 Kubai 图标可加载且 `Route::Skill` 顺序与排版同步；
  - `tests/projects_page/detail.rs`：`ProjectPreview` 保留「位置 → 平台 → 文件树 → Frontmatter」顺序，`< 800 px`（如 `831` vs `832 px`）折叠为第 3 项 `Metadata`（`tab == 2`，无 `AI Explanation`）且无双层 `modal_card_surface`，Frontmatter 默认折叠、保留 `tags`（因无 `Metadata` 卡）且数组转 `Badge`，弹窗夹紧至 `1320 × 860`。
- [ ] 更新 `src/theme/tokens/size.rs`：`DETAIL_DIALOG_W = 1320 px`、`DETAIL_DIALOG_H = 860 px`、`DETAIL_ASIDE = 336 px`；同步在 `DESIGN.md` frontmatter `size:` 新增 `detail-aside: 336px` 并在 `tests/design_drift.rs` 的 `size_tokens_match_the_frontmatter` 补充第 12 项 `("detail-aside", size::DETAIL_ASIDE)` 映射（保留键数与 4 px 栅格断言）；复核其余引用 `DETAIL_ASIDE` 的调用点（`shell/marketplace.rs`、`shell/marketplace/wizard/body.rs`、`shell/projects/overview.rs`），确认无窄窗溢出或挤压。
- [ ] 更新 `src/views/detail/frame.rs`：
  - 合并顶栏保持 `.min_h(size::DIALOG_HEADER_H)`（`52 px` 基准最小高度），允许 `150%` 字号与双行内容自然增高不裁切；
  - 左栏阅读卡片保持 `modal_card_surface()` + `1 px surface_hairline(dialog_ground())` + `radius::CARD`，内边距由 `spacing::LG`（`16 px`）扩至 `spacing::XL`（`24 px`）；当处于窄窗折叠 `Metadata` 标签页时移除外层 `reader` 的重复 `modal_card_surface()` 卡片框与描边，直接让检查器各 `section` 落在弹窗玻璃面，消除嵌套卡片及深色双叠 `4.15:1` 反例；
  - 扩展区块头 `section`（或新增 `section_with_icon`）前置 `16 px` Kubai `line` `Outline` 图标；
  - 同步在 `src/views/skill_document.rs` 为 `SkillDocument` 记录 `description_source: Option<String>`，并重构 `frontmatter(...)` 按显示值去重：仅当修剪值等于实际渲染顶栏 `title` / `subtitle` 时隐藏 `name` / `description`（及 `description_source` 键），`tags` 仅扣除已在 `Metadata`（`skill.tags`）渲染的条目并保留差集；`Value::Array` 渲染为自动换行 `Badge` 胶囊（嵌套对象回退单行摘要），非损坏且剩余为空时返回 `None` 隐藏整卡；损坏 YAML 始终返回卡片并支持展开查看等宽原始块；折叠按钮暴露 `expanded` 无障碍状态与剩余字段数文案。
- [ ] 更新 `src/views/detail.rs`：
  - 顶栏「安装到平台」按钮由旧 `Glyph::Download` 迁至 `KubaiIcon::Download`；
  - `inspector()` 顺序调整为：`platforms` → `metadata` → `file_tree` → `collections` → `projects`（Local）→ `frontmatter`；
  - `SkillDetailView` 持有 `frontmatter_open: bool`（默认 `false`），与 `Route::Skill` 独立页共用。
- [ ] 更新 `src/views/detail/{platforms,metadata,files}.rs` 与 `src/views/detail/project.rs` 接入各自区块头语义 Kubai 图标（`LayoutGrid`、`Info`、`FolderOpen`、`Layers`、`FolderSearch`、`FileText`、`Pin`），`ProjectPreview` 持有独立 `frontmatter_open: bool`（默认 `false`）并保持「位置 → 平台 → 文件树 → Frontmatter」顺序。
- [ ] 若新增展开/收起 aria label 等文案，同步更新 `crates/skillport-desktop/assets/locales/{en,zh}.json`。

**验证入口：** `cargo test -p skillport-desktop --locked --test skill_detail`, `cargo test -p skillport-desktop --locked --test projects_page`, `cargo test -p skillport-desktop --locked --test design_drift --test style_guard --test contrast`, `just ci`。

## DG-04：`Marketplace` 与 `Obsidian` 只读预览弹窗尺寸及卡片层差对齐

**What to build:** `Marketplace` 与 `Obsidian` 的只读预览弹窗继承 `1320 × 860 px` 逻辑上限（随视口夹紧）与 `modal_card_surface` + `surface_hairline(dialog_ground())` 阅读卡片层差，配合 `DG-02` 的共享 `DocumentReader` 升级获得统一通透观感，同时完整保留各自原有操作按钮、关闭策略、目标代次失效逻辑。

**Blocked by:** DG-02（[#208](https://github.com/bahayonghang/skillsport/issues/208)）、DG-03（[#209](https://github.com/bahayonghang/skillsport/issues/209)）。

**GitHub Issue:** [#210](https://github.com/bahayonghang/skillsport/issues/210)

### Acceptance criteria

- [ ] 先补充会失败的测试：在既有 `marketplace_page` / `obsidian_page` 测试接缝中验证预览弹窗宽度/高度夹紧使用 `DETAIL_DIALOG_W` / `DETAIL_DIALOG_H`（如 `1920×1080` 下 `1320×860`），阅读容器使用 `modal_card_surface()` 与 `surface_hairline(dialog_ground())`，并保留原关闭/重试/安装/目标切换失效行为。
- [ ] 更新 `src/shell/marketplace/detail.rs`：将弹窗宽度由 `size::DETAIL_W` 迁至 `size::DETAIL_DIALOG_W`（高度保持 `size::DETAIL_DIALOG_H`），为阅读容器与右侧元数据区补齐 `modal_card_surface()`、`1 px surface_hairline(dialog_ground())`、`radius::CARD` 与舒适内边距（不强改其业务按钮与文件列表结构）。
- [ ] 更新 `src/shell/obsidian/panel.rs`：在 `Page::document` 增补 `.fixed_height()` 并配 `.width(size::DETAIL_DIALOG_W).max_height(size::DETAIL_DIALOG_H)`（复用 `Dialog` 统一视口夹紧），将 `Document::render` 改为弹性纵列（`.size_full().flex().flex_col().min_h_0()`），用 `.flex_1().min_h_0()` 替换 `vault-markdown` 原硬编码 `size::LIST_ROW * 7`（`280 px`）固定高；为阅读容器补齐 `modal_card_surface()`、`1 px surface_hairline(dialog_ground())`、`radius::CARD` 与 `spacing::XL` 内边距，并补测试断言 `1920×1080` 下实际高度 `860 px`、可滚动、重试与 `epoch` 变化自动关闭。
- [ ] 核查 `Marketplace` / `Obsidian` 在窄窗（`760×480`、`1024×640`）与 `80%–150%` 字号下无横向溢出、操作可达。

**验证入口：** `cargo test -p skillport-desktop --locked --test marketplace_page --test obsidian_page`, `cargo test -p skillport-desktop --locked --test style_guard --test contrast`, `just ci`。

## DG-05：长期契约文档同步与 `just ci` 收口

**What to build:** 在 `DG-03` 与 `DG-04` 合流后，完整同步 `DESIGN.md`、`code_map.md` 与桌面端长期契约，确认静态守卫、对比度、漂移校验、文档校验与全量 `just ci` 全部绿灯，确保不残留与源码冲突的 `1120 × 760`、`0.74/0.76`、`304 px`、`Frontmatter 居首` 或 `Glyph::Download` 过期表述（不升级版本号、不打 tag、不推送）。

**Blocked by:** DG-03（[#209](https://github.com/bahayonghang/skillsport/issues/209)）、DG-04（[#210](https://github.com/bahayonghang/skillsport/issues/210)）。

**GitHub Issue:** [#211](https://github.com/bahayonghang/skillsport/issues/211)

### Acceptance criteria

- [ ] 同步更新 `DESIGN.md`：
  - frontmatter `colors` / `typography.prose` / `size` 与代码 100% 一致；
  - 全局磨砂段落更新为 `dialog_glass_surface`（浅 `0.64` / 深 `0.62`）、`LIGHT_GLASS_FLOOR = 0xD0`、`DARK_GLASS_CEILING = 0x68`、`GLASS_VIBRANCY = 1.30`、`scrim`（浅 `0.06` / 深 `0.12`）、`modal_card_surface`（浅 `0.28` / 深 `0.04`）及全部 `markdown_*` 表面契约；
  - `Layout` 与详情弹窗段落更新为 `1320 × 860 px`、`DETAIL_ASIDE = 336 px`、`24 px` 阅读卡内边距、检查器顺序、结构化折叠 Frontmatter 及 `emerald + lavender` Markdown 排版规则；
  - 注明 `DG-06` Windows 11 Track A/B 待真机复验项（写入 Known Gaps）。
- [ ] 同步更新 `.trellis/spec/desktop/boundaries.md`（若提及详情/Markdown 边界）、`code_map.md`（登记 `src/theme/markdown.rs` 与详情模块结构变化）及受影响的中文/英文文档。
- [ ] 核查全部修改的生产 Rust 文件均 `<= 800` 行（物理行数口径，与父规格及 2.9 一致），确认 `tests/style_guard.rs` 的 `ALLOW` 为空切片 `&[]`，无 U+2014 长破折号，无硬编码含用户名路径，无 `Cargo.toml` 版本号变更（保持 `2.1.0`）。
- [ ] 运行全量 `just ci` 达 0 error；环境具备 `design-atlas` 时补充运行 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .` 并要求 0 error（缺失时明确标为未验证并移交 `DG-06` 补跑）。
- [ ] 严格遵守边界：**不修改版本号、不创建 git tag、不自动推送远端分支、不发布 GitHub Release**。

**验证入口：** `just ci`；如环境具备 `design-atlas`，补充 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .`。

## DG-06：Windows 11 Release 双轨真机视觉验收（Track A/B）与收口

**What to build:** 维护者在 Windows 11 Release 构建与独立隔离数据目录下完成 Track A（无焦点截图 + `UIAutomationClient`）与 Track B（前景无遮挡 Mica 视觉、旧版死黑截图同场景对比、`60 s` 空闲帧预算、`DA15` 光标策略），逐项确认毛玻璃提透、Markdown 排版/表格/代码复制/Alerts、弹窗尺寸、检查器首屏优先级与 Frontmatter 折叠去重效果，并将实测数据与未验证项回写 `DESIGN.md` Known Gaps。

**Blocked by:** DG-05（[#211](https://github.com/bahayonghang/skillsport/issues/211)）。

**GitHub Issue:** [#212](https://github.com/bahayonghang/skillsport/issues/212)

### Acceptance criteria

- [ ] 使用 Windows 11 Release 构建与独立隔离数据目录启动，记录系统构建号与 `DWMWA_SYSTEMBACKDROP_TYPE` 读回值。
- [ ] 在 `125%` DPI（并抽查 `150%` DPI）下覆盖 `{Light, Dark} × {Mica, Opaque} × {1280×800, 1920×1080, 2560×1440}`、`80% / 100% / 150%` 字号与 EN/ZH 双语：
  - 确认浅/深 Mica 弹窗透光明显提升（深色不再近乎纯黑死平板），表格/代码块无不透明灰块封底；
  - 确认 `Opaque` / 高对比 / 系统关闭透明下弹体、卡片及新增 `markdown_*` 表面 `alpha == 1.0`（单列 `scrim` 保持半透明例外，浅 `0.06` / 深 `0.12`，保留工作区可见性）且文字/焦点对比度清晰；
  - 确认弹窗尺寸夹紧符合 `1248×728`（`1280×800`）与 `1320×860`（`1920×1080`、`2560×1440`），无溢出遮挡。
- [ ] 准备可复现隔离验收样本技能（含 4 列宽表及表头内联代码、5 类 GitHub Alerts、围栏代码块、长 `description`、`tags` 及非重复 YAML 数组 `allowed-tools` + `category` / `version`），优先从 `54789a38` 用同一样本重拍对照基线（若未重编 `54789a38` 则在 `DESIGN.md` Known Gaps 单列前后对照为 `未验证` 并写明签收条件）：确认 H1 底线、H2 祖母绿、H3 层级、薰衣草内联代码胶囊（含表头内）、引用块、5 类 Alerts、代码块复制反馈及自适应横向滚动表格表现正常；确认右侧检查器首屏立即可见「已安装平台」与「元信息」，Frontmatter 默认折叠、去重且剩余数组（`allowed-tools`）呈现为 `Badge` 胶囊。
- [ ] 验证 `Marketplace` 与 `Obsidian` 预览弹窗及 `Route::Skill` 独立页视觉一致性；验证更新中心共享提透后仍无字影穿透与对比度问题。
- [ ] Track A（无焦点 `UIAutomationClient`）验证 `Frontmatter` 折叠 `expanded` 状态与代码块复制按钮可访问名称（Windows 上 GPUI AccessKit 对非文本控件 `HasKeyboardFocus` 返回空列表，见 `DESIGN.md` Known Gaps 2.3 UC-05）；Track B（前景窗口）验证真实 `Tab`/`Shift+Tab` 焦点圈限、键盘激活与关闭后焦点恢复（配合 `tests/skill_detail.rs` 焦点句柄断言）、`DA15` 光标策略（仅外链显示手型）及静置 `60 s` 空闲帧预算 `displayed_frames <= 1`；若 `DG-05` 延期 `design_catalog.py validate --root .`，在本票补跑并确认 0 error。
- [ ] 将全部实测数据、截图对照结论与未验证项如实写入 `DESIGN.md` Known Gaps，获维护者签收后收口。

**验证入口：** Windows 11 真机 Track A / Track B 操作记录、前后截图对比、`design_catalog.py validate`（若 `DG-05` 延期）与 `DESIGN.md` Known Gaps 更新。
