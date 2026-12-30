# SkillPort 2.9（v2.1.0）：设置页中轴排版精修、Kubai Icons 图标体系升级与 2.1.0 版本升级规格

> 状态：已通过两轮 Grilling、工单拆分核定及 Codex（`gpt-6.3-astra` / `xhigh`）独立审阅修订（`TKR-01`–`TKR-13`），待实施
> GitHub 父票：[bahayonghang/skillsport#199](https://github.com/bahayonghang/skillsport/issues/199)（仅保留 `enhancement` 标签，不含 `ready-for-agent`）
> 配套文档：[tickets.md](tickets.md)（6 张垂直切片工单）· [DESIGN.md](../../../DESIGN.md)（原生玻璃设计契约）· [CONTEXT.md](../../../CONTEXT.md)（领域上下文）· [架构决策 0001](../../adr/0001-stay-on-gpui.md)
> 审阅报告：`reports/tickets-review/github-spec-199.md`（修前快照，仓库本地忽略）
> 依据：Windows 11 浅色 Mica 设置页实机截图、当前 `dev` 分支 GPUI 桌面端源码核查、`design-atlas`（含 `references/effects/icons.md`、`references/desktop-shell-settings.md`、`references/spacing-gestalt.md`）以及两轮 Grilling 与审阅修订决策。
> 设计来源：坚守 `DESIGN.md` 已有的 `style:native-glass` 原生玻璃工作台外观，按 `design-atlas` 改版流程增量修订；保持 `docs/adr/0001-stay-on-gpui.md` 的官方 `gpui*` 精确锁定策略不变。

## Problem Statement

用户在 Windows 11 桌面端打开当前设置页与日常工作台时，遇到以下三类问题：

1. **设置页中段存在明显矩形空白坑且宽屏右缘割裂**：
   - 宽屏（如 1920 px）下，详情区左对齐并硬封顶 `1440 px`，而顶部 `PageHeader`（含右侧 `Search settings` 搜索框）与 `Segmented::tabs` 底线铺满整个内容区，导致页面右侧出现整条空白带且右上角搜索框与下方卡片右缘错位，低密度单卡（如 `Version`、`Updates`、`Fonts` 控件行）内部左右两端拉得过远。
   - 在 `General & Appearance` 分区，单行 `Text size` 卡片与默认展开的多行 `Window material` 折叠卡按顶部对齐并排，导致 `Text size` 下方凭空留出约 130 px 的空白坑；在 `Skills & Platforms` 分区，`Central update check mode` 单行卡片与默认展开的 `Scan Directories` 折叠卡并排，存在同样的矩形空洞。
2. **侧边栏、设置页与壳层图标体系待升级且存在同页语义复用**：
   - 当前侧边栏固定导航、设置页与壳层高频图标基于默认 Lucide 集合，部分设置区段在同一分区内直接复用同一个 Tab 图标（例如 `Scan Directories` / `Custom Platforms` / `Platform Visibility` 复用同一图标，`Remote Targets` / `GitHub PAT` / `AI Provider` 复用同一图标），视觉识别度不足。
   - 结合 `design-atlas` 的图标选型指导，需要引入统一的 **Kubai Icons** `line` 体系并保持单套图标家族一致（避免与 Lucide 混用导致线宽和轮廓风格割裂），同时不能破坏 GPUI 0.3.0 的原生渲染管线、四条主题链 WCAG 2.2 AA 对比度与 60 s 空闲零帧预算。
3. **项目版本号仍停留在 `2.0.0`**：
   - 清单元数据、桌面端关于页、侧边栏 Ballast、Windows 可执行文件 `VERSIONINFO` 以及双语变更日志 / 发布说明尚未升级到 `2.1.0`。

## Solution

在坚守 `style:native-glass` 原生玻璃工作台基线（Windows 11 Mica / Mica Alt + 高对比度、减透明与不支持系统无条件不透明降级 `alpha == 1.0` + 四链 WCAG 2.2 AA 对比度门禁 + Windows DirectWrite `400` / `600` 双字重约束，不魔改 GPUI 引擎、不改动 `gpui*` 锁定版本）的前提下，分三条主线交付 SkillPort 2.9（目标版本 `2.1.0`）：

- **设置页统一 `1120 px` 居中外框中轴与零空洞排版精修**：
  - 将页头（`Settings` 标题 + 右侧 `Search settings` 内联搜索框）、3 分区下划线 Tabs 栏与可滚动详情列统一收敛到**含左右各 `24 px` 页内边距的 `1120 px` 居中外框上限**（卡片实际可用内宽封顶 `1072 px`），外层滚动视口保持贴合画布全宽；视口不足 `1120 px` 时铺满可用宽度并继续按外框宽度计算 `760 / 1080 px` 互斥响应式断点（`<= 760 px` 1 列 / `761..1079 px` 2 列 / `>= 1080 px` 3 列）。
  - 将 `Window material` 拍平为标准 `SettingCard`（宽屏/宽度充足时单行右侧放材质下拉，窄窗标签剩余 `< 120 px` 时遵循标准 `SettingCard` 换行契约；描述区一体展示说明与当前生效材质及强制不透明原因），与 `Text size` 等高配对；保留旧 ID 别名归一（`backdrop`、`backdrop-status` → `appearance-material`）与全部材质关键词（`mica`、`mica_alt`、`solid`、`window_material_v1`、`high contrast`、`transparency`），停止写入已失效折叠键并静默容错历史键值。
  - 将 `Central update check mode` 与 `Scan Directories` 拆开，改为前者居上、后者独立占满内容列内宽（宽屏 `1072 px`），消除中段空白坑。
  - `Fonts` 宽屏实时预览栏从 `320 px` 收紧到 `280–300 px`；`About`（`SkillPort`）保留 `2 + 2 + 1` 对称布局（`Version` + `Introduction`、`Data folder` + `Repository`、`Updates` 全宽），依托 `1120 px` 中轴自然紧致化。
- **全壳层与设置页统一迁移至 Kubai Icons `line` 体系（1.5 光学线宽）**：
  - 引入精确锁定的 MIT 许可 Rust crate `kubai-icons = "=0.39.0"`（依赖极简、仅包含被调用的图标函数），在仓库根目录补充 `THIRD-PARTY-NOTICES.txt`（覆盖 MIT 版权与 Go 字体轮廓），并打包进 Windows 便携 ZIP、NSIS/MSI 安装目录及登记于 macOS/Linux `cargo-packager.json`。
  - 利用 GPUI 0.3.0 原生 `svg()` alpha-mask 管线，在主题 token 模块集中定义遮罩编码常量（不违反 `style_guard` 的 `color-literal` 门禁），零额外纹理缓存原生渲染 `Outline`（常态）与 `LineDuo`（全局侧边栏选中态：100% alpha 主描边与 `3 px` 左缘竖条承担 AA 识别门禁，42% alpha 柔填仅作装饰性层次），维持 60 s 空闲零帧。
  - 统一替换全局主侧边栏固定入口（含选中态 `LineDuo`）、侧栏/Ballast/标题栏非原生窗口控制图标、Central Smart views 与页头/Facet 高频壳层图标，以及设置页 **14 个固定带图标主卡、折叠卡与区段标题**（逐一分配唯一语义图标，消除同分区图标重复；`SettingRowCard` 子卡保持无图标）；保留真实平台品牌图标、项目字母 `Monogram`、OS 原生窗口控制按钮与底层微控件符号。
- **版本号升级至 `2.1.0`、打包合规验收与长期契约同步**：
  - 通过仓库既有版本同步机制将 `package.json`、`Cargo.toml` 及 `Cargo.lock` 全部工作区成员同步升至 `2.1.0`，自动驱动桌面关于页、侧栏 Ballast 与 Windows `VERSIONINFO`。
  - 补齐 `CHANGELOG.md`、`CHANGELOG.zh.md` 与双语 `release-notes/2.1.0.md`，同步修订 `DESIGN.md`（含 OLED 纯黑延期至 `2.1.0` 仍不开放选项的说明）与 `design_drift.rs` 注释、桌面端设置与边界契约及 `code_map.md`（不自动打 tag 或发布 GitHub Release）；并在 Windows 真机验收中纳入 `smoke-identity.json` 本地 NSIS/MSI/ZIP 打包与隔离冒烟（含 `THIRD-PARTY-NOTICES.txt` 与 `25,000,000` 字节 NSIS 预算）。

## User Stories

### 设置页统一中轴与消除空白坑

1. 作为在宽屏显示器（1440 px / 1920 px / 2560 px）上打开设置页的用户，我希望页头（含 `Search settings`）、Tabs 栏与下方卡片共用 `1120 px` 居中外框中轴（内卡宽 `1072 px`），以便消除右侧整条空白带且让右上角搜索框与卡片右缘严格对齐。
2. 作为在标准或窄屏窗口（760 px / 1024 px / 1280 px 含侧栏）下使用设置页的用户，我希望设置页在可用宽度不超过 `1120 px` 时铺满可用空间且不额外浪费两侧留白，以便在有限宽度下保留舒适阅读空间。
3. 作为在 `General & Appearance` 查看 `Text size` 与 `Window material` 的用户，我希望两张卡片在宽屏下等高并排呈现，不再在 `Text size` 下方出现约 130 px 的矩形空白坑。
4. 作为调整窗口材质或在强制不透明环境下（Windows 10、高对比度、关闭透明、非 Windows）使用的用户，我希望在拍平后的 `Window material` 卡片宽屏右侧直接选择材质、窄窗/高缩放按 `< 120 px` 标签规则安全换行，并在同一卡片描述区同时看到功能说明、当前实际生效材质及强制不透明原因，不丢失任何能力提示。
5. 作为通过设置搜索或旧链接查找 `backdrop`、`backdrop-status`、`mica`、`mica_alt`、`solid`、`window_material_v1`、`high contrast`、`transparency` 或 `appearance-material` 的用户，我希望检索与直接 `reveal` 旧 ID 均收敛定位到拍平后的 `Window material` 单卡，按可滚动范围居中或边界夹紧并获得完整 `1.8 s` 高亮环，且历史 `settings_sections_collapsed_v2` 中残留的 `appearance-material` 键被静默兼容而不再继续写入。
6. 作为在 `General & Appearance` 调整字体的用户，我希望宽屏下 `Fonts` 右侧实时 Specimen 预览栏收紧到 `280–300 px`，与左侧主/回退字体选择区在 `1120 px` 中轴内保持均衡比例，不产生过度拉长的空白。
7. 作为查看 `About`（`SkillPort`）区的用户，我希望 `Version` + `Introduction`、`Data folder` + `Repository` 与全宽 `Updates` 保持 `2 + 2 + 1` 对称布局，且在 `1120 px` 中轴内卡片宽度紧凑易读、按钮不再远离标题。
8. 作为在 `Skills & Platforms` 调整更新策略与扫描目录的用户，我希望 `Central update check mode` 单行卡片居上、`Scan Directories` 折叠卡独立占满内容列内宽居下，彻底消除 `Central update check mode` 下方的矩形空白坑。
9. 作为在 `Connections & Integrations` 管理远程目标与外部凭据的用户，我希望该分区继承统一的 `1120 px` 居中中轴与更清晰的语义图标，同时保留既有双列目标卡片、凭据脱敏、连接测试与确认删除边界。
10. 作为使用 `80%–150%` 字号缩放和各类窗口宽度（`760–2560 px`，含 `760 px` 配 `320 px` 侧栏 + `150%` 英文）的用户，我希望设置页在全部组合下零横向溢出、控件不互相遮挡、单行按钮不折行，且原有 `760 / 1080 px` 外框互斥断点与窄窗搜索堆叠、Tabs 自动换行行为完全保留。

### Kubai Icons 图标体系升级

11. 作为在全局主侧边栏导航的用户，我希望全部 10 个固定导航入口（`Dashboard`、`Central Skills`、`Collections`、`Marketplace`、`Skills CLI`、`Obsidian`、`Rules`、`Skill Usage`、`Operation Logs`、`Settings`）统一使用 Kubai `line` 体系（24×24 网格、1.5 光学线宽），常态为 `Outline`，线条利落一致。
12. 作为在全局主侧边栏切换页面的用户，我希望当前选中导航项在保持左缘 `3 px` 强调竖条和 `accent-text` 着色的同时，图标自动切换为 Kubai `LineDuo` 双调态（100% alpha 主描边 + 42% 装饰性柔填），提供清晰但不喧宾夺主的当前位置反馈。
13. 作为在深色/浅色 × Mica/不透明全部四条主题链下查看图标的用户，我希望 `Outline` 与 `LineDuo` 均严格跟随主题文字前景色着色，主描边与 `3 px` 竖条满足 WCAG 2.2 AA 对比度门禁，不出现死白块或双调塌陷成实心色块。
14. 作为关注性能与资源占用的用户，我希望所有迁移后的 Kubai 图标均为静态按需渲染，零新增纹理缓存压力，静置 60 s 空闲帧预算仍满足 `displayed_frames <= 1`。
15. 作为浏览侧边栏辅助元素和标题栏的用户，我希望侧栏排序/置顶、Ballast 状态指示、标题栏非原生窗口控制图标（侧栏折叠/展开、全局搜索触发、更新提醒、明暗切换）以及 Central Smart views 和高频壳层/Facet 控制统一使用 Kubai `line` `Outline`，避免在同一视觉区域混用两套线宽不同的线性图标家族。
16. 作为浏览设置页三个分区的用户，我希望设置页全部 **14 个固定带图标主卡、折叠卡与区段标题**使用专属语义 Kubai `line` `Outline` 图标（含为 `Platforms` 区段头补齐前置图标），彻底消除同分区内重复复用相同图标，而 `SettingRowCard` 子卡保持克制无图标。
17. 作为识别第三方平台与项目列表的用户，我希望真实平台品牌图标（`PlatformIcon`）、项目字母 `Monogram`、OS 原生窗口最小化/最大化/还原/关闭按钮以及底层微控件符号（chevron、勾、spinner、关闭 `×` 等）保持原貌，不被图标迁移误替换。
18. 作为维护开源合规与包体预算的工程师，我希望 `kubai-icons` 的 MIT 版权声明及 `THIRD-PARTY-NOTICES.txt`（覆盖部分图标使用的 Go 字体轮廓）完整保留在仓库根目录以及 Windows 便携 ZIP、NSIS/MSI 安装目录（并登记于 macOS/Linux `cargo-packager.json`），未引用的图标不会膨胀二进制体积，且已废弃的旧 Lucide 资源注册与清单条目被同步清除。
19. 作为保障跨区域语义清晰度的维护者，我希望自动化测试持续守卫「全局侧栏固定入口 + Central Smart views」跨区域图标零碰撞，并新增「设置页同分区 14 个主卡/区段图标唯一且不回退共享 Tab 图标」检查。

### 版本号升级至 2.1.0 与发布门禁

20. 作为打开应用查看版本的用户，我希望设置页 About 以及侧栏展开、目标就绪且无更高优先级任务时的 Ballast 状态条显示 `v2.1.0`，与构建清单及安装包元数据一致。
21. 作为在 Windows 上检查可执行文件属性、便携 ZIP 或运行安装器冒烟的用户，我希望 `skillport.exe` 的 `VERSIONINFO`、Windows `smoke-identity.json` NSIS/MSI 安装包、便携 ZIP（含 `THIRD-PARTY-NOTICES.txt`）、`Cargo.toml`、`Cargo.lock` 全部工作区成员及 `package.json` 严格同步为 `2.1.0` 且满足 `25,000,000` 字节 NSIS 体积预算。
22. 作为查阅更新记录的用户，我希望中英文 `CHANGELOG.md` / `CHANGELOG.zh.md` 与双语 `release-notes/2.1.0.md` 完整记录本次设置页中轴排版精修、Kubai Icons 体系升级与版本变更，同时保留 `2.0.0` 及更早历史记录不被篡改。
23. 作为执行项目质量门禁的维护者，我希望 `just sync-version`、`pnpm version:check`、`pnpm audit:dependencies`、全部定向契约/布局/对比度/打包单测及 `just ci` 均全绿，且不误触发打 tag 或发布 Release。

### Windows 真机验收与设计契约收口

24. 作为验收发布候选版的维护者，我希望在 Windows 11 Release 隔离环境下通过 Track A（无焦点截图 + UI Automation）和 Track B（前景 Mica 视觉、125%/150% DPI 下 Kubai 图标锐度与四链对比度、设置页 `1120 px` 中轴对齐与无空白坑、`v2.1.0` 显示与 `smoke-identity.json` 安装包冒烟、60 s 空闲帧预算）复验，并将实测结论与未验证项回写 `DESIGN.md` Known Gaps。
25. 作为后续协作开发者，我希望 `DESIGN.md`（含 OLED 纯黑 `2.1.0` 仍不开放说明）、`tests/design_drift.rs` 注释、`.trellis/spec/desktop/` 与 `code_map.md` 中关于设置页 `1120 px` 居中外框中轴、Kubai Icons `line` 体系、`LineDuo` alpha-mask 约束及 `2.1.0` 基线保持与源码完全一致，不残留过时的 `1440 px` 左对齐、Lucide 壳层或「延后到 2.1 开放 OLED」描述。

## Implementation Decisions

### 1. 设置页统一 `1120 px` 居中外框中轴（取代 2.8 的 `1440 px` 左对齐条款）

- **`1120 px` 口径锁定**：`DETAIL_MAX_W = 1120 px` 是**包含左右各 `24 px` `spacing::PAGE` 内边距的水平居中外框上限**；卡片与全宽区段实际可用内宽封顶为 **`1072 px`**。
- **度量层级锁定**：`detail_width` 与 `760 / 1080 px` 响应式断点继续度量**外框容器宽度**（保证 `1080..1120 px` 区间正常启用双列与 3 列网格）；外层 `settings-detail` 滚动视口保持贴合内容画布全宽，滚动条紧贴画布右缘。
- **`PageHeader`、`settings-tabs-bar` 与 `settings-detail-column`** 共用该居中 `max_w(1120 px)` 外框，保证右上角 `Search settings` 右缘与全宽卡片右缘在 `<= 2 px` 内对齐。
- 保留页头与 Tabs 的窄窗响应式规则：可用宽度不足时允许搜索框换至标题下方堆叠、Tabs 开启 `.wraps()` 自动换行增高；保留平台开关网格 `<= 760 px` 1 列 / `761..1079 px` 2 列 / `>= 1080 px` 3 列的互斥断点。
- 保留 2.8 已落地的所有其他改进：无嵌套二级设置左栏、全局主侧边栏独占 `3 px` 强调竖条、3 合并分区、升级后的共享按钮语义、`DA15` 光标守卫、全局侧边栏四区架构与 Ballast 状态条。

### 2. 设置页排版紧致化、拍平与旧锚点兼容契约

- **`Window material` 拍平**：在设置页分区一将 `appearance-material` 从可折叠 `SettingExpander` 拍平为标准 `SettingCard`，与 `Text size` 通过等高双列配对；宽度充足时（标签剩余 `>= 120 px`）材质选择下拉置于右侧，窄窗或高缩放（如 `760 px` + `320 px` 侧栏 + `150%` 英文）下遵循标准 `SettingCard` 换行契约（保持无折叠头单卡且按钮文字不折行）。描述区合并功能说明与当前实际生效态（含强制不透明原因）。
- **检索词与旧 ID 别名双重兼容**：目录层将 `appearance-material` 标记为非折叠静态卡片（`collapsible: false`），停止写入 `settings_sections_collapsed_v2` 并静默容错历史存储键；将全部旧材质关键词（`backdrop`、`mica`、`mica_alt`、`solid`、`window_material_v1`、`high contrast`、`transparency`）并入 `appearance-material` 的 `keywords`；同时在 `catalog::entry(id)` / `reveal(id)` 增加旧 ID `"backdrop"` 与 `"backdrop-status"` 到 `"appearance-material"` 的别名归一并移除无挂载孤儿行，确保实时搜索与直接 `reveal` 均绑定到唯一挂载卡片。
- **`Fonts` 预览栏收紧**：宽屏下实时字体 Specimen 预览栏宽由 `320 px` 调整为 **`280–300 px`**，维持左侧主/回退字体选择器与重置按钮在 `1120 px` 中轴内的舒适呼吸感。
- **`About` 保持对称**：保留 `Version` + `Introduction`、`Data folder` + `Repository` 与全宽 `Updates` 的 `2 + 2 + 1` 对称结构，依托 `1120 px` 中轴收窄单卡跨度。
- **`Skills & Platforms` 取消高低并排**：将 `Central update check mode`（单行卡片）与 `Scan Directories`（多行展开卡）拆开为上下排列，`Scan Directories` 独占内容列内宽（宽屏 `1072 px`），消除左侧单卡下方空白坑。

### 3. `kubai-icons` 集成、alpha-mask 着色、许可分发与图标作用域

- 新增并精确锁定 Rust 依赖 `kubai-icons = "=0.39.0"`（MIT，Rust 1.82+，仅依赖 `miniz_oxide`、`serde`、`serde_json`，按需调用具名函数保留链接器死代码裁剪）。保持 `docs/adr/0001-stay-on-gpui.md` 中所有 `gpui*` 依赖精确锁定不变。
- **许可与分发闭环**：`#200` 在仓库根目录新增 `THIRD-PARTY-NOTICES.txt`（含 `kubai-icons` MIT 版权/许可与 Go 字体轮廓声明）；`#204` 将其同步打包进 Windows 便携 ZIP、NSIS 与 MSI 安装目录并登记于 macOS/Linux `cargo-packager.json`；`#205` 在 Windows 解压 ZIP 与安装后目录验证存在且可读（macOS/Linux 在 Windows 宿主机标注未本地实测）。
- **决策核心：GPUI 0.3.0 alpha-mask 双调着色 + `style_guard` 合规**。GPUI 0.3.0 的 `gpui::svg()` 仅提取 `resvg` 光栅化像素的 `alpha` 通道（0–255）再乘以元素 `text_color`。由于 `kubai_icons::line::paint()` 默认生成混白不透明的 `#RRGGBB` 色值（会令 `LineDuo` 塌陷为实心色块），且 `style_guard` 的 `color-literal` 规则禁止在 `src/theme/tokens.rs` 之外出现 `"#RRGGBB"` 字面量（`ALLOW` 为空），遮罩编码常量必须集中定义在 `theme::tokens` 中，由图标层引用构造 `Paint`：

```rust
// src/theme/tokens.rs：唯一允许色彩字面量的模块，集中定义遮罩 alpha 编码
pub const KUBAI_MASK_INK: &str = "#000000";              // 100% alpha：主描边
pub const KUBAI_MASK_LIGHT: &str = "rgba(0,0,0,0.42)";   // 42% alpha：LineDuo 内层装饰柔填
pub const KUBAI_MASK_FILL: &str = "rgba(0,0,0,0.20)";    // 20% alpha：SolidTint 预留
pub const KUBAI_MASK_BADGE: &str = "#000000";            // 100% alpha：角标（若有）

// 图标层引用 tokens 常量构造 kubai_icons::Paint（零 hex 字面量、无需 style_guard ALLOW 例外）
```

- **对比度门禁口径**：WCAG 2.2 AA 识别与对比度门禁由 **100% alpha 主描边**（如 Light Opaque `selection` 底上 `accent-text` 为 `6.41:1`）及 `3 px` 左缘强调竖条承担；`LineDuo` 42% 柔填（Light Opaque `selection` 上合成约 `1.98:1`）仅作装饰性层次，由 alpha-mask 像素分布单测验证（不要求独立达到 `3:1`）。
- **变体与作用域规则**：
  - 全部迁移图标统一采用 Kubai `line` 家族、24×24 网格、`1.5` 光学线宽，并在 `AppAssets` 中使用确定且互不冲突的静态路径前缀（`Outline` 与 `LineDuo` 独立路径）。
  - 全局主侧边栏固定导航入口常态渲染 `Outline`，当前选中项渲染 `LineDuo`（仍使用 `accent-text` 着色与左缘 `3 px` 强调竖条）。
  - 侧栏控制图标（含 `Platforms` 选项菜单触发器、`Projects` 排序与置顶标记）、Ballast 状态指示、标题栏非窗口控制图标、Central Smart views / 高频壳层与 Facet 图标统一渲染 `Outline`。
  - **设置页图标唯一性作用域**：锁定在 **14 个固定带图标主卡、折叠卡与区段标题**（`Theme`、`Language`、`Text size`、`Window material`、`Fonts`、`About`、`Central update check mode`、`Scan Directories`、`Platforms` [补齐前置图标]、`Custom Platforms`、`Platform Visibility`、`Remote Targets`、`GitHub PAT`、`AI Provider`），每个分区内唯一且不回退共享 Tab 图标；`SettingRowCard` 子卡（`About` 5 张子卡、`Local`/动态 SSH/WSL 目标卡、`target-sync`）保持无图标，不修改 `SettingRowCard` 接口。
  - 保持以下图标不变：真实平台品牌资产（`PlatformIcon`）、项目字母 `Monogram`、OS 原生窗口最小化/最大化/还原/关闭按钮、底层 `gpui-component` 微控件符号。
  - **双清单同步清理**：同时清理 `icon_assets!(ShellGlyphs, [...])` 与 `SHELL_GLYPHS`（或收敛为单源宏生成），并行期保留设置页仍在引用的项，合流票 `#204` 完成终清并补充退役显式路径的 `AppAssets.load == Ok(None)` 反向断言。

### 4. 版本号 `2.1.0` 升级与文档对齐

- 将 `package.json` 版本号由 `2.0.0` 升至 `2.1.0`，执行 `just sync-version` 同步更新 `Cargo.toml` 的 `[workspace.package] version` 及 `Cargo.lock` 全部工作区成员（`skillport-core`、`skillport-cli`、`skillport-desktop`、`skillport-release-verifier`）。
- 桌面端 About、侧栏 Ballast 及 Windows `VERSIONINFO` 均直接由 `CARGO_PKG_VERSION` 驱动；同步更新受影响的版本断言（保留历史 `2.0.0` fixture 与归档文档不误改）。
- 新增双语 `release-notes/2.1.0.md`，在 `CHANGELOG.md` 与 `CHANGELOG.zh.md` 补充 `2.1.0` 条目；同步修订 `DESIGN.md`（含 `Theme & Material Settings` 与 `Known Gaps` 中过时的「OLED 延后到 2.1」说明改为「2.1.0 仍保留 `-oled` token，暂不开放 UI 选项」）、`tests/design_drift.rs` 对应注释、`.trellis/spec/desktop/settings-structure.md`、`.trellis/spec/desktop/boundaries.md`、`code_map.md` 与中英文 README。

## Testing Decisions

复用仓库既有测试接缝，仅断言外部可观测行为与契约守卫，遵循先红后绿 TDD：

1. **Kubai 渲染、对比度与合规接缝**：`ui::icon` / `AppAssets` 单测验证全部注册的 Kubai `Outline` 与 `LineDuo` 路径可加载、输出合法 SVG、`LineDuo` 光栅化后同时保留高 alpha 描边与约 42% alpha 内层装饰像素、退役 Lucide 显式路径返回 `Ok(None)`，以及跨区域/设置页 14 主卡唯一性守卫；`shell::nav_entries`、`shell::sidebar`、`shell::ballast` 图标身份断言同步迁移；配合 `style_guard`（零 hex 字面量、无 `ALLOW` 例外）、`contrast`（100% 描边与竖条四链 AA）、`pnpm audit:dependencies` 与打包单测核验 `THIRD-PARTY-NOTICES.txt`。
2. **设置页几何与交互接缝**：`views::settings::{layout, catalog, search}` 纯计算单测 + `tests/settings_wide_layout.rs` / `tests/shell_settings.rs` 整页挂载测试，覆盖 `760 / 1080 / 1120 / 1280 / 1536 / 1920 / 2560 px` 统一 `1120 px` 居中外框（页头、Tabs、详情列内缘对齐 `<= 2 px`，外框计算 `760/1080 px` 断点）、`Text size` 与拍平 `Window material` 宽屏等高且窄窗（`760 px` + `320 px` 侧栏 + `150%` 英文）安全换行、`Scan Directories` 独立占满内宽（宽屏 `1072 px`）、`Fonts` `280–300 px` 预览、`About` 对称 `2+2+1`、搜索命中（含 `mica alt`）、直接 `reveal("backdrop")` / `reveal("backdrop-status")`、按 `centered_offset` 夹紧边界居中验证以及 `< 1.8 s` 保持高亮与 `> 1.8 s` 清除。
3. **样式、侧栏与对比度守卫接缝**：`tests/style_guard.rs`、`tests/contrast.rs`、`tests/design_drift.rs`、`tests/shell_sidebar.rs`（验证侧栏选中态 `LineDuo`、无外阴影、`DA15` 光标隔离不回退），以及环境具备时运行 `design_catalog.py validate --root .`（缺失时标未验证并移交真机验收票补跑）。
4. **版本同步、打包与发布门禁接缝**：`just sync-version`、`pnpm version:check`、`syncVersion.test.mjs`、`releaseContext.test.mjs`、`windowsPackaging.test.mjs`、`nsisInstaller.test.mjs`、`msiInstaller.test.mjs`、`unixPackaging.test.mjs` 与全量 `just ci`；`#205` 使用 `packaging/windows/smoke-identity.json` 执行本地 NSIS/MSI/ZIP 打包与隔离冒烟（核对安装后 `2.1.0` 版本、ZIP 与安装目录 `THIRD-PARTY-NOTICES.txt` 及 `25,000,000` 字节 NSIS 预算；缺工具链时标 `未验证` 并写入 `DESIGN.md` Known Gaps）。

## Out of Scope

- 不升级或更换 `gpui` / `gpui-kit` / `gpui-base` / `gpui-component` 锁版本（严守 `docs/adr/0001-stay-on-gpui.md`）。
- 不接入 Kubai `Player` 悬停动效，也不切换为 `duotone` 或 `layered` 多色位图风格。
- 不替换真实平台品牌图标（`PlatformIcon`）、项目字母 `Monogram`、OS 原生窗口控制按钮或底层微控件符号，也不为 `SettingRowCard` 动态目标卡新增图标接口。
- 不开放 OLED 纯黑（`theme = "black"`）、Acrylic 或 HyperGlass 窗口材质选项。
- 不重构 Dashboard、Central Skills、Marketplace、Usage、Rules、Operation Logs 等页面的内部布局（仅完成图标迁移）。
- 不修改后端 SQLite schema、`skillport-core` 领域服务边界或 `SecretStore`。
- 不自动创建 git tag、不自动推送远端分支、不发布 GitHub Release、不在开发机使用正式发布身份执行安装冒烟。

## Further Notes

- **Design Atlas 门禁覆盖**：`DA1`、`DA4`、`DA9`、`DA10`、`DA12`、`DA14`、`DA15`、`icons.md`、`desktop-shell-settings.md`、`40`/`41`、`46a`、`49a`。
- **关于 `DESIGN.md` 1120 px 外框适配**：相比 2.8 暂定的左对齐 `1440 px`，本次统一居中 `1120 px` 外框中轴（内卡 `1072 px`）进一步解决了宽屏右缘割裂与搜索框/卡片错位；该变更在 `SK-03` 与 `SK-05` 中同步回写 `DESIGN.md` 与桌面设置契约。
- **Windows 真机性能红线**：保持 `NORMAL`（`400`）/ `SEMIBOLD`（`600`）双字重；Track B 静置 60 s 空闲帧满足 `displayed_frames <= 1`。
- **关于仓库已有未跟踪目录**：本规格不修改或删除 `docs/specs/2.8-settings-sidebar-controls-polish/`，保持既有历史工作原样。
