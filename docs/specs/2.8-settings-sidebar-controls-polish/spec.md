# SkillPort 2.8：设置页重构、全局主侧边栏与按钮控件体系优化规格

> 状态：已通过两轮 Grilling、拆分核定及 Codex 独立审阅修订（`TKR-01`–`TKR-20`），待实施
> GitHub 父票：[bahayonghang/skillsport#190](https://github.com/bahayonghang/skillsport/issues/190)（仅保留 `enhancement` 标签，不含 `ready-for-agent`）
> 配套文档：[tickets.md](tickets.md)（8 张垂直切片工单）· [DESIGN.md](../../../DESIGN.md)（原生玻璃设计契约）· [CONTEXT.md](../../../CONTEXT.md)（领域上下文）· [架构决策 0001](../../adr/0001-stay-on-gpui.md)
> 审阅报告：`reports/tickets-review/github-spec-190.md`（修前快照，仓库本地忽略）
> 依据：Windows 11 深色 Mica 设置页实机截图、当前 GPUI 桌面端源码核查、最新版 Design Atlas 规范（`desktop-shell-settings`、`sidebar-architecture`、`spacing-gestalt`、`information-hierarchy`、`craft-polish`、`anti-slop`）与两轮 Grilling 决策。
> 设计来源：坚守 `DESIGN.md` 已有的 `style:native-glass` 原生玻璃工作台外观，按 Design Atlas 改版流程增量修订，不更换设计语言，不魔改 GPUI 引擎。

## Problem Statement

用户在 Windows 11 桌面端打开设置页与日常工作台时，遇到以下四类影响空间利用率、层级判断与交互一致性的问题：

1. **设置页中间存在 250–400 px 贯通空白带且双侧栏焦点撞车**：全局已有 232 px 主侧边栏，设置页内部又嵌套了一根 232 px 二级左侧栏，且二级栏与右侧详情区之间缺少 `1 px` 分隔线；更直接的原因是详情列在宽屏下套用了居中对齐配 `1280 px` 上限，将卡片区推向右侧中间，在二级导航与设置卡片之间劈出宽阔真空带，同时右侧留出同样宽的空白。此外，设置二级栏直接复用了全局主导航行组件，导致屏幕左侧同时亮起两条 `3 px` Emerald 强调竖条（底部 `Settings` + 当前设置分类），破坏了 SkillPort 2.2 确立的「全局主侧栏独占 `3 px` 竖条」层级约定。
2. **设置页分类过碎导致下方 50%–83% 垂向大面积空白**：沿用 1.x Web 时代的 6 个独立子页，其中 4 个页面极度稀疏（`Connections & Sync` 仅 1 张折叠卡、`Skill Sources` 仅 2 张迷你卡、`Help & About` 仅 1 张折叠卡，各自下方约 78%–83% 空白；`Appearance` 与 `Integrations & Keys` 在两列压缩高度后仍有半屏以上空白）。把整页内容再包进单个默认展开的折叠外壳进一步放大了孤立与空旷感。
3. **按钮与控件层级模糊、状态混淆并违背 Design Atlas `DA10` / `DA15` / `F4`**：共享次要按钮沿用与设置卡片相同的 `card-bg` 填色和低对比装饰 `border`，在暗色 Mica 设置卡片内融进背景；`Active` 这类只读状态被画成禁用按钮，与相邻可点的 `Activate` 按钮几乎难以区分（`Compare like roles #3`）；行内危险操作（`Delete`、`Clear token`、`Clear key`）与外部链接（`Get key`、`Open releases`）统一使用无框 `Ghost` 裸文字，其中 `Delete` 直接紧挨静态文案 `Saved`，既缺乏 `danger` 风险色分离（`DA10`）又与静态文本混作一团；外部链接缺少外链图标与链接语义，而全应用 15 处应用内控件（折叠头、搜索结果行、字体选择器、技能卡片、统计瓷砖及多个页面列表行）反倒误用了手型光标，违背桌面反 Web 惯性（`DA15`）；分类名称 `Platform Management` 带有 `DA15` 明确禁止的冗余包装词 `Management`。
4. **全局主侧边栏区段分层不足、高屏中下部空洞且存在零值噪点（`DA12`）**：Zone 2（固定主导航 `Library / Sources / Insights`）与独立滚动的 Zone 3（动态工作区 `Platforms / Projects`）之间缺少明确区段分隔（间距同为 16 px，未体现 `intra-group < sibling-group < zone separation` 阶梯）；高分辨率窗口下侧边栏中下部留出约 35%–40% 空白，底部只有孤立的 `Settings` 入口，而 `AppShell` 已实时持有的应用更新、目标不可达与后台扫描状态尚未在侧栏底部形成统一的轻量化真实运行态承托；`Collections 0` 等被动零值计数平添扫视噪点，项目字母徽标与上方 18 px 线性图标的视觉基线亦有微弱漂移。

## Solution

在坚守 `style:native-glass` 原生玻璃工作台基线（Windows 11 Mica / Mica Alt + 高对比度、减透明与非支持系统无条件不透明降级 `alpha == 1.0` + 四链 WCAG 2.2 AA 对比度门禁 + Windows DirectWrite `400` / `600` 双字重约束，不魔改 GPUI 引擎、不引入元素级模糊或新依赖）的前提下，分四条主线系统优化设置页、共享按钮与全局主侧边栏：

- **共享按钮语义体系升级与全应用 `DA15` 光标收口**：重塑 `Secondary` 按钮（含页头 `GlyphIconButton`）在 `card-bg` 上的独立控件面色与描边层差（保持无外阴影、不强加 `3:1` 粗输入边、浅/深 × Mica/Opaque 四链全过 WCAG 2.2 AA，且禁用态与可用态一眼拉开）；新增 `DangerGhost`（`danger` 文字 + `danger-wash` 悬停）专用于行内破坏操作，新增 `ExternalLink`（`accent-text` + 外链图标 + `Role::Link` + 全应用唯一手型光标）覆盖全应用 4 处外部链接；将 `Active` / `Saved` 等被动状态拍平为语义或元信息徽章；清零全应用 15 处应用内手型光标并隔离 `ExternalLink` 实现，以静态风格守卫防回归。
- **设置页去二级左侧栏，重塑为「紧凑页头内联搜索 + 3 分区顶栏 Tabs + 左起 `1440 px` 上限流式双列布局」**：彻底移除嵌套二级左侧栏与重复 `3 px` 竖条；常规单行 56 px 页头（窄窗允许堆叠增高）左置 `Settings` 标题、右置 `260–320 px` 内联搜索框（支持 `Ctrl+F` / `/`），紧接下方最小 44 px 栏放置 3 个下划线 `Segmented::tabs`（窄窗开启自动换行增高）；详情区取消居中留沟，从左缘 24 px 铺展至 `1440 px` 上限并采用均衡 2 列卡片布局；拆掉 `Targets` / `About` 等冗余单卡外层折叠盒，将原 6 分类合并为 **General & Appearance**、**Skills & Platforms**、**Connections & Integrations** 三个饱满分区，同时无损兼容全部 1.x/2.0 旧子路径、section 锚点、折叠偏好与跨分区实时搜索高亮。
- **全局主侧边栏按 `DA12` 四区工作台契约精修并引入真实运行时 Ballast 状态条**：在 Zone 2 与 Zone 3 之间增加 `1 px` `divider` 与阶梯留白，在传入 `NavRow` 前统一过滤被动库存的 `0` 计数，对齐项目徽标与线性图标光学基线；在底部 `Settings` 上方增设 1 个常驻 2 行紧凑真实运行时 **Ballast 状态条**（严格绑定现有 `AppUpdateModel` / `TargetModel` / `PlatformModel` / `ProjectsModel` 可观测状态与确定性跳转表，52 px 图标 rail 下自动收起并保留状态提示与 tooltip，严守 `46a` 零伪造、`63` 无装饰中点、`<= 2` 透明层叠与四链 AA 对比度）。
- **全视口响应式、双语微文案经济性（`DA15`）与 Windows 双轨真机验收**：在 760–1920 px 宽与 80%–150% 字号下保障零横向溢出、按钮零折行（`49a`）与完整键盘焦点闭环（含 `Switch` 与 `ExternalLink` 语义），收口中英文 locale 与长期设计/桌面契约文档，最后经 Windows 11 Release 隔离环境 Track A/B 真机复验并回写 `DESIGN.md` Known Gaps。

## User Stories

### 按钮语义、状态拍平与光标规范

1. 作为在暗色 Mica 设置页中操作的用户，我希望次要按钮拥有区别于卡片底色的独立表面与柔和细描边，以便在不引入粗硬输入边框的前提下清晰辨认每个可点按钮。
2. 作为使用浅色或深色、Mica 或不透明降级的用户，我希望升级后的次要按钮、危险幽灵按钮、外部链接和状态徽章在全部四条主题链上都保持可读且符合 WCAG 2.2 AA 对比度，以便在任何系统外观下都不费力。
3. 作为操作禁用按钮的用户，我希望禁用态与可用态在填充、文字对比与交互反馈上一眼可分，以便不会反复点击不可用的控件。
4. 作为管理 SSH/WSL 目标的用户，我希望当前激活目标旁的 `Active` 以只读语义徽章呈现而不是禁用按钮，以便一眼区分「当前状态」与旁边的「`Activate` 操作」。
5. 作为查看凭证配置的用户，我希望 `Saved` 等凭证存储状态作为独立元信息徽章呈现并与操作按钮拉开间距，以便不会把静态状态误读为可点击按钮或与危险动作混淆。
6. 作为准备删除目标、扫描目录、自定义平台或清除 GitHub PAT / AI API Key 的用户，我希望这些行内破坏性操作使用带 `danger` 风险色与 `danger-wash` 悬停态的危险幽灵按钮并继续弹出二次确认弹窗，以便降低误操作风险同时避免与普通辅助按钮撞色（`DA10`）。
7. 作为点击 `Open on GitHub`、`Open releases`、`Get key` 或技能详情外部来源链接的用户，我希望外部链接统一使用强调文字色、外链图标、链接无障碍角色和手型光标，以便在点击前明确知道它会打开外部浏览器。
8. 作为使用任意桌面应用内按钮、折叠头、搜索结果行、列表行、统计瓷砖或选择器项的用户，我希望它们保持桌面默认箭头光标而非网页手型光标（`DA15`），以便获得一致的原生桌面操作体感。

### 设置页骨架、顶栏 Tabs 与实时搜索

9. 作为在宽屏显示器（1440 px / 1920 px / 2560 px）上打开设置页的用户，我希望设置页不再嵌套第二根左侧栏，以便消除屏幕中间 250–400 px 的贯通空白沟和重复出现的两根 `3 px` Emerald 强调竖条。
10. 作为浏览设置页的用户，我希望顶部由常规单行 56 px 页头（左侧 `Settings` 标题 + 右侧 260–320 px 内联搜索框，窄窗自然堆叠增高）和下方最小 44 px 三分区下划线 Tabs（窄窗自动换行）组成，以便一眼看清全部设置大类并保留最大的纵向内容空间。
11. 作为习惯键盘操作的用户，我希望在设置页按下 `Ctrl+F` 或 `/` 能直接聚焦内联搜索框，通过方向键浏览结果、`Enter` 直达目标设置项、`Esc` 清空搜索并归还焦点，以便无需鼠标也能快速检索。
12. 作为搜索任意设置标题、描述、中英文同义词或配置键的用户，我希望搜索结果原地展示跨全部 3 个分区的命中项，点选或回车后自动切换到所属 Tab、展开所属折叠区块、居中滚动并在目标首次挂载后给出完整 `1.8 s` 高亮环，以便瞬间定位到具体选项。
13. 作为在宽屏下阅读设置页的用户，我希望详情内容从左缘 24 px 开始流式铺展至 `1440 px` 上限并启用均衡双列卡片排布，以便左缘与全局主侧边栏右侧分隔线紧贴对齐、告别大屏两侧割裂死白。
14. 作为使用旧书签、旧深链或升级回滚数据的用户，我希望所有 1.x/2.0 旧分类路径（`appearance`、`about`、`skill-sources`、`platforms`、`connections`、`integrations`）和 section / hash 锚点都能自动映射到新 3 个对应分区，且既有 `settings_sections_collapsed_v2` 偏好键值不会引发异常或丢失折叠状态。

### 三个合并分区内容重塑

15. 作为打开 `General & Appearance` 分区的用户，我希望在同一页面内完成主题、语言、字号、窗口材质、字体与右侧 `320 px` 实时预览，并直接看到版本、引导重开、数据目录、仓库外链和应用更新区（拆掉多余的 `About` 单卡外层折叠外壳），以便一次浏览即可掌握外观与本机应用状态而不再面对整页空白。
16. 作为调整字体的用户，我希望 `Use system font` / `Clear fallback` 等重置按钮在可用与禁用态下层级清晰、与选择器协调对齐，且窗口材质与字体区块继续保留可折叠行为及持久化偏好。
17. 作为查看或检查应用更新的用户，我希望 `Open releases` 呈现为标准 `ExternalLink`，检查中、已是最新、失败、下载进度（含未知总大小）和可用更新状态完整清晰，且仅可安装的 `Delivery::Windows` 更新显示唯一主色安装按钮（保留手动下载与缺少密钥提示）。
18. 作为打开 `Skills & Platforms` 分区的用户，我希望看到精简后的 `Platforms` 区段标题（移除冗余词 `Management`），宽屏顶部两列并排展示更新检查模式与扫描目录入口，下方承接自定义平台与 2/3 列平台可见性开关网格，以便一次完成全部来源与平台配置。
19. 作为从 Central Skills 弹窗打开平台管理的用户，我希望设置页重构不破坏共享的平台编辑、类别约束、可见性开关行为与既有弹窗标题。
20. 作为打开 `Connections & Integrations` 分区的用户，我希望不再看到包住整块内容的 `Targets` 单卡外层折叠盒，而是由清晰区段头直接引导新增 SSH/WSL、本地与远程目标双列卡片以及本地到远程同步区，并紧接 GitHub PAT 与 AI Provider（含区域、API Key、模型、协议、API URL 与限流设置），以便一页管齐所有连接与外部凭据。
21. 作为在 `Connections & Integrations` 管理凭据与远程目标的用户，我希望凭据输入、脱敏、连接测试、失败重试、确认删除与同步预览边界完全保留，且主/次/危险/外链按钮主次分明。

### 全局主侧边栏与真实运行时 Ballast 状态条

22. 作为通过全局主侧边栏导航的用户，我希望 Zone 2（`Library / Sources / Insights`）与独立滚动的 Zone 3（`Platforms / Projects`）之间有清晰的 `1 px` 分隔线和更宽的区段留白，以便一眼分辨固定主入口与动态上下文列表。
23. 作为浏览左侧栏的用户，我希望被动库存的 `0` 计数（例如 `Collections 0`）在展开态和 `52 px` rail tooltip / 可访问名称中都不再显示，仅保留非零等宽数字与扫描加载指示，以减少无意义的视觉噪点。
24. 作为扫视 `Projects` 分区的用户，我希望项目字母徽标与上方 18 px 线性图标在光学基线和左对齐轨道上严丝合缝，置顶标记与排序按钮清晰不撞车。
25. 作为使用 SkillPort 的用户，我希望底部 `Settings` 上方常驻一个 2 行紧凑的真实运行时 **Ballast 状态条**，严格基于现有真实状态按优先级展示「应用更新可用 / 下载中（含未知总大小） / 已交接安装 → 目标不可达或检查中 / 项目扫描中 / 平台全局刷新中 → 常态版本与当前目标就绪态」，点击按确定性路由表直达对应页面，且不含任何伪造数据（`46a`）或装饰性中点（`63`）。
26. 作为将窗口缩窄到 `< 760 px` 或按 `Ctrl+B` 收起侧边栏的用户，我希望 `52 px` 图标 rail 自动收起 Ballast 文本卡并保留简洁状态指示与可访问 tooltip，同时在可用高度不足（含极矮窗口或高字号）时自动回退整体滚动，保证 `Settings` 与 Ballast 永不被裁切。

### 响应式、无障碍与双语验收

27. 作为在不同尺寸屏幕（`760×480`、`1024×640`、`1280×800`、`1440×900`、`1920×1080`）和 `80%–150%` 字号缩放下工作的用户，我希望设置页内联搜索、3 个 Tabs、双列卡片、平台开关网格与侧栏均无横向溢出，按钮与导航标签单行不折行（`49a`）。
28. 作为键盘或读屏用户，我希望设置页 Tabs、搜索框、折叠头、开关（`Switch`）、按钮、外链（`Role::Link`）和侧栏 Ballast 状态条都具备正确的角色、可访问名称、可见且无动画延迟的焦点环、方向键与 `Esc` 闭环。
29. 作为使用中文或英文界面的用户，我希望所有新增/重命名分区标题、描述、Ballast 状态文案、按钮与提示在中英文语言包中完整对齐，且已废弃的冗余键被清理。
30. 作为验收发布候选版的维护者，我希望在 Windows 11 Release 隔离环境下通过 Track A（无焦点截图 + UI Automation）和 Track B（前景 Mica 读回、设置页三分区去空白、侧栏分层与 Ballast 状态、按钮对比度与光标、60 s 空闲帧预算）复验，并把实测结论与未验证项如实记录进 `DESIGN.md` Known Gaps。

## Implementation Decisions

### 1. 设计契约与 Token 层（`DESIGN.md` + `theme` tokens）

- 维持单文件 `DESIGN.md` 增量更新，不拆分为 Companion Modules（保持变更面收敛）。
- 在 `DESIGN.md` 中显式记录设置页相对 `desktop-shell-settings.md` §2 的本地架构适配原因：SkillPort 已具备常驻 `232 px` 全局工作台侧边栏，因此设置页放弃嵌套二级左侧栏，改用顶部 3 分区下划线 Tabs + 页头内联搜索，彻底避免双侧栏与双 `3 px` 强调竖条冲突；主侧边栏继续严格遵循 `DA12` 与 `< 760 px` 收起为 `52 px` rail 的既有契约。
- 新增并固化与 `style:native-glass` 兼容的控件语义表面与描边契约：`Secondary` 按钮采用区别于 `card-bg` 的独立中性控件面色与 `surface_hairline` 细描边（不强制升级为 `3:1` 粗 `control-edge`），保证四条链文字对比度 `>= 4.5:1`；`DangerGhost` 使用 `danger` 文字配 `danger-wash` 悬停/按压底色；`ExternalLink` 使用 `accent-text` 文字、单色外链图标与透明底悬停反馈，作为全应用唯一允许手型光标的控件；侧栏 Ballast 状态条沿用不超过 2 层透明叠加规则，Opaque 链强制 `alpha == 1.0`。
- 严格遵守 Windows DirectWrite 双字重约束：仅使用 `NORMAL`（`400`）与 `SEMIBOLD`（`600`），禁用 `FontWeight::MEDIUM`（`500`）。

### 2. 共享按钮原语、状态徽章与全局 `DA15` 光标收口（`ui::Button` + `GlyphIconButton` + `style_guard`）

- 扩展共享 `ButtonVariant` 枚举，新增 `DangerGhost` 与 `ExternalLink`，并同步纳入页头 `GlyphIconButton`（复用共享按钮调色板或保持全部变体及禁用态完全一致，禁止两处分叉）。
- 统一 `Secondary` 按钮调色板，使其在 `card-bg` 上具有清楚但克制的层差与边界，同时保留无外阴影、`focus_visible` 2 px 即时内嵌环、loading spinner 与禁用态语义；同步更新 `contrast` 测试中的 `modal-card`、`bulk-dock` 分支为读取真实共享按钮调色板（而非旧 `card_bg` 硬编码公式），并补齐设置卡片上的实际变体、悬停/按压与禁用态四链对比度检查。
- `ExternalLink` 暴露 `Role::Link`（而非普通 `Role::Button`），将其唯一允许的手型光标实现隔离到独立窄模块或符号级检查中；`style_guard` 新增 `cursor-pointer` 静态规则，保证即使同一按钮文件内的普通按钮也无法绕过守卫。
- `Connections` 中已激活目标的 `Active` 禁用按钮拍平为语义状态徽章，`Saved` 等凭证状态转为独立元信息徽章，与旁边的编辑、测试、删除按钮形成明确空间分组。
- 将全应用 4 处真实 `open_url` 调用统一迁移至 `ExternalLink`；移除全应用现有 15 处应用内控件的手型光标。

### 3. 设置页骨架、6→3 分类合并、目录解耦与旧路由兼容（`views::settings` + `SettingsPage`）

- 将设置分类枚举由 6 项重构为 3 项：`GeneralAppearance`（`general`）、`SkillsPlatforms`（`skills-platforms`）、`ConnectionsIntegrations`（`connections-integrations`）。
- 全部 1.x/2.0 旧分类 ID 与 section / hash 锚点保留无损映射：`appearance`、`about` → `GeneralAppearance`；`skill-sources`、`scan-directories`、`central-update-check-mode`、`platforms`、`custom-platforms`、`platform-visibility` → `SkillsPlatforms`；`connections`、`remote-targets`、`integrations`、`github-pat`、`ai`、`ai-provider` → `ConnectionsIntegrations`。
- 由 `#192` 先将目录中的「区段容器/面包屑归属」与「可折叠所有者（`expander::ALL`）」解耦，使 `#193` 与 `#195` 能安全并行拆掉 `about` 与 `remote-targets` 的折叠壳，停止写入已失效折叠偏好，同时静默兼容历史 `settings_sections_collapsed_v2` 键值与既有 `quick_migrate` 锚点跳转。
- 同步更新 `views::settings::layout` 纯计算与 `theme::tokens::settings`：`detail_width` 不再扣除已删除的二级内栏，最大宽度上限改为 `1440 px`；平台开关网格断点改为互斥区间（`<= 760 px` 1 列、`761..1079 px` 2 列、`>= 1080 px` 3 列）。
- 将 `shared::retry` 参数化为区块专属唯一 ID（`settings-retry-sources`、`settings-retry-platforms`、`settings-retry-integrations`），消除合并后来源与平台并发失败时的控件 ID 撞车。
- 移除嵌套 `settings-rail` 及二级 `3 px` 竖条；顶部改为常规单行 `56 px` `PageHeader`（左侧标题 + 右侧 `260–320 px` 内联搜索框，支持 `Ctrl+F` / `/` 聚焦、`Esc` 清空；宽度不足时允许搜索框换至标题下方增高）+ 下方最小 `44 px` 下划线 `Segmented::tabs` 栏（开启 `.wraps()` 窄窗自动换行增高）。
- 详情滚动区取消居中留沟，改为左缘 `24 px` 内边距流式铺展、最大宽 `1440 px`。
- 输入关键词时原地展示跨 3 个分区的命中列表（含所属分区与折叠面包屑），方向键选择、`Enter` 或点击后切 Tab、展开折叠块、居中滚动，并自目标首次挂载/完成定位起算 `1.8 s` 强调高亮环（防止异步区块加载期间提前消耗高亮）。

### 4. 三个合并分区内部结构与去冗余折叠壳

- **General & Appearance**：上半部保留 `appearance-material` 与 `appearance-typography` 折叠能力及宽屏双列/右侧 `320 px` Specimen 预览，并为两个折叠头补齐 `page.anchor(...)` 居中定位；下半部拆掉 `About` 单卡外层折叠外壳（保持区段与子行搜索锚点），以区段头 + 均衡 2 列卡片排布版本、引导重开、数据目录、仓库外链（`ExternalLink`）与更新区（`Open releases` 用 `ExternalLink`，仅 `Delivery::Windows` 显示唯一主色安装按钮）。
- **Skills & Platforms**：Tab 2 标题为 `Skills & Platforms` / `技能与平台`；将原 `Platform Management` / `平台管理` 区段及面包屑收敛为 `Platforms` / `平台`（保留 `Custom Platforms` / `Platform Visibility` 子区段名及 Central 弹窗动词标题 `Manage install targets` / `管理安装目标` 不变）；宽屏上半部 2 列并排更新检查模式与扫描目录，下半部承接自定义平台与 2/3 列平台可见性开关网格；保持与 Central Skills 平台管理弹窗共享同一 `Host` 抽象。
- **Connections & Integrations**：拆掉 `Targets` 单卡外层折叠外壳（保留锚点、`quick_migrate` 跳转与历史键兼容），直接组织 Add SSH/WSL、Local 与远程目标均衡双列卡片以及本地到远程同步区块；`Active` 与 `Saved` 拍平为徽章，行内删除/清除使用 `DangerGhost`，`Get key` 使用 `ExternalLink`；下方承接 `GitHub PAT` 与 `AI Provider`，保留全部凭据脱敏与安全边界。

### 5. 全局主侧边栏四区精修与真实运行时 Ballast 状态条（`AppShell` + `NavRow` + `SidebarScrollLayout`）

- Zone 2 与 Zone 3 之间新增 `1 px` `divider` 与阶梯组距（`intra_gap < inter_gap < zone2_to_zone3`）。
- 在传入 `NavRow` 之前统一将符合隐藏条件的被动库存 `0` 计数归一化为 `None`，确保展开态与 `52 px` rail tooltip / 可访问名称都不输出 `0`（非零维持右对齐无底色 `tabular-nums`，扫描中保留加载指示）。
- 校准项目字母徽标与 18 px 线性图标的左对齐轨道与光学基线。
- Zone 4（`Settings` 上方）新增 1 个常驻 2 行紧凑真实运行时 Ballast 状态条，仅读取 `AppShell` 已观察的真实状态（零轮询、零伪造、零装饰中点），按确定性优先级展示与跳转：
  - **优先级 1（应用更新）**：`Available`、`Downloading`（含 `total` 为空时的未知总大小降级文案）、`HandedOff`（不虚构独立「校验中」态）→ 点击跳至 `Settings`（`General & Appearance` 更新区）。
  - **优先级 2（目标异常或后台任务）**：当前目标不可达 / 检查中 / 切换中 → 点击跳至 `Settings`（`Connections & Integrations`）；否则若存在项目扫描 → 单项目直达 `Route::Project(id)`，多项目跳至 `Route::Projects`；否则若平台全局刷新 → 点击跳至 `Route::Dashboard`。
  - **优先级 3（常态就绪）**：展示当前应用版本与当前目标就绪态 → 点击跳至 `Settings`（`General & Appearance`）。
- `52 px` rail 自动收起为简洁状态提示与 tooltip；`scroll_layout` 维持基于可用高度的动态判定（非按 `150%` 无条件回退），纳入 Zone 2/3 分隔线与 Ballast 实际占用高度预算，保证 `480/600/640 px @ 100%` 及 `720 px @ 150%` 等空间不足视口自动回退整体滚动而不裁切 `Settings` 与 Ballast，`720 px @ 100%` 与 `900 px @ 150%` 保持分栏。

### 6. 双语微文案经济性与文档同步

- 中英文 locale 同步更新并清理旧 6 分类无引用键；完成后同步更新 `DESIGN.md`、桌面端设置与边界契约文档以及 `code_map.md`。

## Testing Decisions

- 只验证外部可观测行为（几何对齐、对比度、角色/名称/选中态、焦点顺序、路由映射、搜索高亮、光标守卫），遵循先红后绿 TDD。
- 允许替换被新规格废止的旧几何/内栏/6 分类互斥与旧精确页脚高度断言，但必须保留原有用例覆盖的功能、持久化、安全与跨页行为（并将跨页回归迁移到真正不同的新分区及 `2560 px` 超宽检查）。
- 复用既有接缝：`theme_mapping`、`design_drift`、`contrast`（更新为读取真实共享按钮调色板）、`style_guard`（含 `ExternalLink` 隔离白名单与自测）；`views::settings` 单测与 `shell_settings`、`settings_wide_layout` 整页 `#[gpui::test]`；`shell::layout` 单测与 `shell_sidebar` 整页挂载测试；`#196` 唯一 `3 px` 竖条断言限定于主侧边栏，进入 `Route::Settings` 的跨窗口唯一性归口 `#197`；`#197` 补齐 `Switch` 键盘/互斥禁用与 `ExternalLink` `Role::Link` 回归。
- 外部契约校验 `design_catalog.py validate`：环境已装 `design-atlas` 时运行 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .` 并要求 0 error；若 AFK 环境缺失该外部脚本，允许以 `design_drift` + `contrast` + `style_guard` + `just ci` 作为自动化准出门禁，明确标注未验证并移交 `#198` 补跑。

## Out of Scope

- 不重构 Dashboard、Central Skills、Marketplace、Usage、Rules、Operation Logs 等其他页面的内部布局（仅共享 `ui::Button` 语义升级与 `DA15` 光标收口一并生效）。
- 不开放 OLED 纯黑（`theme = "black"`）、Acrylic 或 HyperGlass 窗口材质选项。
- 不为消除 `design_catalog.py validate` 的非阻断 `> 64 KB` 提示而拆分 `DESIGN.md` 为 Companion Modules。
- 不修改后端 SQLite schema、`skillport-core` 服务边界或 `SecretStore`，不引入任何新依赖。
- 不在侧栏 Ballast 状态条中添加任何伪造指标、占位遥测或后台空闲轮询定时器。

## Further Notes

- **Design Atlas 门禁覆盖**：`DA1`、`DA4`、`DA8`、`DA9`、`DA10`、`DA12`、`DA14`、`DA15`、`F4`、`40`/`41`、`46a`、`49a`、`63`、`69`。
- **关于 `desktop-shell-settings.md` §2 的本地适配**：因 SkillPort 已具备常驻 `232 px` 全局工作台侧边栏，设置页放弃嵌套二级左栏改用顶部 3 分区 Tabs + 页头内联搜索，消除双侧栏与双 `3 px` 竖条冲突。
- **Windows 真机性能与渲染红线**：保持 `NORMAL`（`400`）/ `SEMIBOLD`（`600`）双字重；Track B 静置 60 s 空闲帧 `displayed_frames <= 1`。
