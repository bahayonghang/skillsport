# SkillPort 2.8 设置页重构、全局主侧边栏与按钮控件体系优化工单

> [本地 Spec](spec.md) · GitHub 父票 [#190](https://github.com/bahayonghang/skillsport/issues/190)（仅 `enhancement` 标签，不含 `ready-for-agent`）· 审阅报告 `reports/tickets-review/github-spec-190.md`（修前快照）· [DESIGN.md](../../../DESIGN.md) · [CONTEXT.md](../../../CONTEXT.md) · [架构决策 0001](../../adr/0001-stay-on-gpui.md)。拆分已通过两轮 Grilling、用户核定及 Codex 独立审阅修订（`TKR-01`–`TKR-20`）。状态以各票为准。

## 拆分与依赖

| ID | 完成后能看到的结果 | 用户故事 | Blocked by | 分流标签 | GitHub Issue |
| --- | --- | --- | --- | --- | --- |
| SS-01 | 共享次要按钮（含 `GlyphIconButton`）在卡片面清晰分层，新增 `DangerGhost` 与 `ExternalLink`（`Role::Link`），`contrast` 读取真实调色板，全应用 15 处应用内手型光标清零并由细粒度静态守卫锁死 | 1–3、6–8 | 无 | `ready-for-agent` | [#191](https://github.com/bahayonghang/skillsport/issues/191) |
| SS-02 | 设置页移除二级左侧栏与双 `3 px` 竖条，上线单行 56 px/换行页头内联搜索 + 最小 44 px 换行 3 分区顶栏 Tabs + 左起 `1440 px` 上限流式容器、目录解耦、专属重试 ID 与挂载起算高亮 | 9–14 | SS-01 | `ready-for-agent` | [#192](https://github.com/bahayonghang/skillsport/issues/192) |
| SS-03 | 分区一 `General & Appearance` 拆掉 `About` 外层折叠壳，补齐折叠头锚点，限定仅 `Delivery::Windows` 显示安装主按钮，均衡双列排布外观、实时字体预览与版本/更新区 | 15–17 | SS-02 | `ready-for-agent` | [#193](https://github.com/bahayonghang/skillsport/issues/193) |
| SS-04 | 分区二 `Skills & Platforms` 精确收敛 `Platforms` 区段名（保留 Tab 与弹窗标题），统一 `760/1080 px` 互斥开关网格断点，顶部并排更新策略与扫描目录 | 18–19 | SS-02 | `ready-for-agent` | [#194](https://github.com/bahayonghang/skillsport/issues/194) |
| SS-05 | 分区三 `Connections & Integrations` 拆掉 `Targets` 外层折叠壳并停止写入旧折叠键，保留 `quick_migrate` 锚点，`Active` / `Saved` 拍平为徽章，删除/清除用 `DangerGhost`、`Get key` 用 `ExternalLink` | 4–6、20–21 | SS-02 | `ready-for-agent` | [#195](https://github.com/bahayonghang/skillsport/issues/195) |
| SS-06 | 全局主侧边栏 Zone 2/3 增加 `1 px` 分隔线并统一过滤展开态与 rail tooltip 中的被动 `0` 计数，对齐项目徽标基线，底部 `Settings` 上方上线 2 行真实运行时 Ballast 状态条及确定性跳转表 | 22–26 | SS-01 | `ready-for-agent` | [#196](https://github.com/bahayonghang/skillsport/issues/196) |
| SS-07 | 760–1920 px 与 80%–150% 字号零溢出、按钮不折行、跨窗口唯一 `3 px` 竖条、`Switch`/`ExternalLink` 键盘与角色闭环、双语文案收口并同步文档，定义 `design_catalog.py` 缺失环境准出 | 27–29 | SS-03、SS-04、SS-05、SS-06 | `ready-for-agent` | [#197](https://github.com/bahayonghang/skillsport/issues/197) |
| SS-08 | Windows 11 Release 隔离环境 Track A/B 双轨真机验收（含 `ExternalLink`/`Switch` UIA 节点、60 s 空闲帧预算及按需补跑 `design_catalog.py`），结论回写 `DESIGN.md` Known Gaps | 30 | SS-07 | `ready-for-human` | [#198](https://github.com/bahayonghang/skillsport/issues/198) |

**并行波前结构**：`SS-01` 完成后，`SS-02` 与 `SS-06` 可并行（`SS-06` 唯一 `3 px` 竖条断言限定于全局主侧边栏，跨窗口唯一性由 `SS-07` 验收）；`SS-02` 完成后（已解耦目录与可折叠所有者），`SS-03`、`SS-04`、`SS-05` 三个设置分区可三路并行，再合流至 `SS-07` 与真机验收 `SS-08`。

**共同完成条件**：先为将要改变的行为补一条会失败的测试，再改生产代码。从仓库根目录运行各票列出的定向测试，最后运行 `just ci`，报告跳过或未验证的项目。可见文案同时更新中英文语言文件。现有用例与新交互冲突时，迁移操作路径并保留原有行为断言，允许替换已被新规格废止的几何与旧结构断言，不删除用例。改变了既有契约时，在同一票中更新 `DESIGN.md`、桌面契约与 `code_map.md` 的原文。遵守生产 Rust 文件 800 行上限与 Windows `400` / `600` 双字重约束，不魔改 GPUI 引擎或新增第三方依赖。

## SS-01：升级共享按钮语义体系、全局 `DA15` 光标收口与契约守卫

**What to build:** 用户在暗色和浅色 Mica 卡片内能清楚分辨次要按钮（含页头 `GlyphIconButton`）与背景、禁用态与可用态；危险的行内删除/清除操作用 `danger` 风险色呈现，外部链接带外链图标、暴露 `Role::Link` 无障碍角色并统一使用手型光标；全应用其他按钮、行、卡片和选择器统一恢复桌面默认箭头光标，并由细粒度自动化静态守卫防回退。

**Blocked by:** 无，可独立开始。

### Acceptance criteria

- [ ] 先补充会失败的测试：覆盖新按钮变体与 `GlyphIconButton` 在四条主题链的对比度、禁用态区分、外部链接 `Role::Link` 与光标，以及 `style_guard` 对同文件普通按钮违规、合法外链和其他生产文件违规的守卫自测。
- [ ] 在 `DESIGN.md` 与主题 token 层增量登记共享 `Secondary` 控件面色与描边语义（区别于 `card-bg`，不强加 `3:1` 粗输入边）、`DangerGhost` 与 `ExternalLink` 规则，保持 `style:native-glass`、无外阴影、Opaque 链 `alpha == 1.0` 及四链 WCAG 2.2 AA 对比度（`>= 4.5:1`）。
- [ ] `ui::Button` 与 `GlyphIconButton` 共同支持并复用共享调色板，新增 `DangerGhost`（`danger` 文字 + `danger-wash` 悬停/按压）与 `ExternalLink`（`accent-text` 文字 + 单色外链图标 + `Role::Link` + 唯一允许手型光标），并保持原有 `Primary` / `Secondary` / `Ghost` / `Destructive` 的键盘焦点环、loading、disabled 与 ARIA 语义；补齐 `Button` 与 `GlyphIconButton` 一致性断言。
- [ ] 更新 `contrast` 测试中 `modal-card` 与 `bulk-dock` 分支的硬编码旧 `card_bg` 按钮公式，改为直接读取真实共享按钮调色板，并补齐设置卡片上的实际变体、悬停/按压与禁用态四链对比度检查。
- [ ] 全应用 4 处外部链接（仓库链接、Releases 链接、AI 获取 API Key 链接、技能详情外部来源链接）全部迁移为 `ExternalLink`。
- [ ] 全应用 15 处应用内控件的手型光标全部清理完毕（设置搜索结果行、折叠头、字体选择器、技能卡片、统计瓷砖、仪表盘、日志表、规则页、技能使用页）。
- [ ] 将唯一允许 `.cursor_pointer()` 的 `ExternalLink` 实现隔离到独立窄模块（或为 `style_guard` 增加符号/实现位置级放行检查），确保 `style_guard` 不因整文件放行而漏掉同文件普通按钮回归；`theme_mapping`、`design_drift`、`contrast`、`style_guard` 与桌面端全量相关测试通过。

**验证入口：** `cargo test -p skillport-desktop --locked --test style_guard --test theme_mapping --test design_drift --test contrast`，`just ci`。

## SS-02：重构设置页顶栏 Tabs + 内联搜索骨架与 6→3 路由迁移

**What to build:** 用户打开设置页后不再看到嵌套的二级左侧栏和屏幕左侧并排的两根 `3 px` 强调竖条，也不再在导航与卡片之间看到 250–400 px 的贯通空白带；顶部改为常规单行 56 px 页头（左标题 + 右 `260–320 px` 内联搜索，窄窗堆叠增高）与最小 44 px 三分区下划线 Tabs（窄窗换行增高），详情区从左缘 `24 px` 流式铺展至 `1440 px` 上限，目录解耦与共享重试 ID 一次就绪，所有旧路由与跨分区实时搜索定位完整保留。

**Blocked by:** SS-01。

### Acceptance criteria

- [ ] 先补充会失败的测试：断言设置页不存在嵌套二级左栏与双 `3 px` 竖条、宽屏左缘紧贴内容画布且无居中真空沟、全部旧分类 ID / section / hash 锚点正确映射至新 3 分区、`detail_width` / 开关网格边界计算、并发加载失败独立重试，以及 `Ctrl+F` / `/` 搜索与跨分区跳转高亮。
- [ ] 设置分类目录重构为 3 个稳定分区：`GeneralAppearance`、`SkillsPlatforms`、`ConnectionsIntegrations`，并为全部 1.x/2.0 旧子路径、`?section=` 与 `#...` 锚点提供无损兼容映射。
- [ ] 在目录中将「区段容器/面包屑归属」与「可折叠所有者（`expander::ALL`）」解耦，为后续 `#193` 与 `#195` 并行拆壳提供稳定契约，避免并行修改同一折叠清单或写入失效折叠偏好。
- [ ] 同步迁移 `views::settings::layout` 纯计算与 `theme::tokens::settings`：`detail_width` 不再扣除已移除的二级内栏，最大宽度上限改为 `1440 px`；平台开关网格断点改为互斥区间（`<= 760 px` 1 列、`761..1079 px` 2 列、`>= 1080 px` 3 列），并补 `759`、`760`、`761`、`1079`、`1080`、`1439`、`1440`、`2560 px` 边界测试。
- [ ] 顶部采用常规单行 `56 px` `PageHeader`（左侧标题 + 右侧 `260–320 px` 内联搜索框，支持 `Ctrl+F` / `/` 聚焦、`Esc` 清空并归还焦点；实测宽度不足时允许搜索框换至标题下方增高），紧接下方最小 `44 px` `Segmented::tabs` 三分区切换栏（开启 `.wraps()` 窄窗自动换行增高，与全局主侧栏左缘 `3 px` 竖条视觉解耦）。
- [ ] 移除 `settings-rail` 与详情列居中留沟，改为左缘 `24 px` 内边距流式铺展、最大宽 `1440 px`。
- [ ] 跨 3 分区实时搜索原地展示命中结果（含所属分区与折叠面包屑），方向键选择后 `Enter` 或点击自动切换目标 Tab、展开所属折叠卡、居中滚动，并自目标首次挂载/完成定位起算 `1.8 s` 强调高亮（补延迟异步加载、切换目标与连续快速跳转挂载测试）。
- [ ] 将 `shared::retry` 参数化为区块专属唯一 ID（`settings-retry-sources`、`settings-retry-platforms`、`settings-retry-integrations`），并补来源与平台并发失败、各自独立重试的挂载测试。
- [ ] 将既有各设置区块暂挂进对应新 3 分区以保证本票合入时 CI 与全部功能可用，原有 `settings_sections_collapsed_v2` 历史键值读写兼容不报错。
- [ ] 允许替换已被新规格废止的 `232 px` 二级栏、`1280 px` 居中左右等距与 `Appearance` vs `About` 互斥旧断言，保留全部功能、持久化与安全覆盖，并将跨分区搜索/折叠回归迁移至真正不同的新分区（同时保留 `2560 px` 超宽检查）。

**验证入口：** `cargo test -p skillport-desktop --locked --lib views::settings`，`cargo test -p skillport-desktop --locked --test shell_settings --test settings_wide_layout --test style_guard`，`just ci`。

## SS-03：重塑分区一「General & Appearance」（外观、字体预览与关于更新）

**What to build:** 用户在 `General & Appearance` 分区一屏内即可协调管理外观/材质/语言/字号、字体与右侧 `320 px` 实时预览，以及去除外层冗余折叠外壳后的版本、引导重开、数据目录、仓库外链和应用更新区，显著消除原 `Appearance` 与 `Help & About` 页面的底部空白。

**Blocked by:** SS-02。

### Acceptance criteria

- [ ] 先补充会失败的测试：覆盖 `About` 不再包裹单卡外层折叠外壳、双列卡片均衡排布、`appearance-material` / `appearance-typography` 折叠头及 `about` 区段锚点居中定位、更新交付类型边界、重置与外链按钮变体正确。
- [ ] 使用 `#192` 建立的区段/可折叠拆分契约，将 `about` 标记为不可折叠区段（停止向 `settings_sections_collapsed_v2` 写入 `about` 键，保留 `about` 与子行锚点/面包屑及历史折叠键静默容错）。
- [ ] 上半部保留 `appearance-material` 与 `appearance-typography` 折叠能力及持久化偏好；宽屏（`>= 1080 px`）下 `Theme` 与 `Language`、`Text size` 与 `Window material` 均衡双列，`Fonts` 内左侧主/回退字体选择器与右侧 `320 px` 实时 Specimen 预览并排展示。
- [ ] 下半部拆掉 `About` 单卡外层折叠外壳，以清晰区段头 + 均衡双列卡片/行排布版本、新手引导重开、数据目录、仓库外链与应用更新（检查、下载进度、已是最新、错误提示与可用更新）。
- [ ] 明确限定仅可安装的 `Delivery::Windows` 可用更新显示唯一主色安装按钮；分别保留 `Delivery::DownloadPage`（不显示安装按钮，保留手动下载说明）、`Delivery::MissingKey`、安装失败与重新检查的原有断言。
- [ ] `Open on GitHub` 与 `Open releases` 使用 `ExternalLink`；字体重置按钮（`Use system font` / `Clear fallback`）层级清晰且禁用态可辨。
- [ ] 为 `appearance-material`、`appearance-typography` 折叠头以及拆壳后的 `about` 区段锚点补齐 `page.anchor(...)` 包装，验证实际居中滚动位置与边界夹紧（不仅测试子行），保留全部既有条目 ID、`1.8 s` 高亮以及材质不可用时的状态原因说明与不透明降级逻辑。

**验证入口：** `cargo test -p skillport-desktop --locked --test shell_settings --test settings_wide_layout --test font_preference --test ui_font_picker --test style_guard`，`just ci`。

## SS-04：重塑分区二「Skills & Platforms」（来源策略、扫描目录与平台开关）

**What to build:** 用户在 `Skills & Platforms` 分区看到去除冗余词 `Management` 后的清晰区段命名，宽屏顶部两列并排管理更新检查模式与扫描目录，下方连贯管理自定义平台与 2/3 列平台可见性开关网格；Central Skills 的平台管理弹窗共享逻辑与标题保持零回归。

**Blocked by:** SS-02。

### Acceptance criteria

- [ ] 先补充会失败的测试：断言各可见位置的中英文命名精确一致、顶部双列布局、详情实宽 `759/760/761/1079/1080 px` 开关网格列数、并发失败重试 ID 互不冲突、行内删除按钮使用 `DangerGhost` 且触发确认弹窗、Central 平台弹窗共享行为无回归。
- [ ] 按可见位置精确收敛中英文名称：Tab 2 标题保持 `Skills & Platforms` / `技能与平台`；原 `Platform Management` / `平台管理` 区段及面包屑收敛为 `Platforms` / `平台`；保留 `Custom Platforms` / `Platform Visibility` 子区段名及 Central 平台管理弹窗的动词标题 `Manage install targets` / `管理安装目标` 不变。
- [ ] 宽屏（`>= 1080 px`）上半部双列并排更新检查模式与扫描目录区块（保留添加、内置目录折叠展开、启用开关与独立 ID 失败重试）。
- [ ] 下半部承接自定义平台（添加、编辑与删除）与平台可见性（搜索过滤、大类开关与平台开关网格），与 `#192` 的去内栏 `detail_width` 对齐互斥断点：`<= 760 px` 1 列、`761..1079 px` 2 列、`>= 1080 px` 3 列，并在 `759`、`760`、`761`、`1079`、`1080 px` 逐点断言列数。
- [ ] 扫描目录与自定义平台的行内删除操作统一使用 `DangerGhost` 并保留既有确认弹窗与目标隔离约束。
- [ ] 验证来源与平台同时加载失败时使用各自专属重试按钮 ID（来自 `#192`）且互不干扰；保留与 Central Skills 平台管理弹窗共享的 `Host` 抽象与类别可见性约束，既有弹窗用例全通过。

**验证入口：** `cargo test -p skillport-desktop --locked --test shell_settings --test settings_wide_layout --test central_page --test style_guard`，`just ci`。

## SS-05：重塑分区三「Connections & Integrations」（目标同步、PAT 与 AI 服务）

**What to build:** 用户在 `Connections & Integrations` 分区一页管齐 SSH/WSL 目标管理、本地到远程同步、GitHub PAT 与 AI Provider；拆掉冗余的 `Targets` 单卡外层折叠外壳，`Active` 与 `Saved` 拍平为清晰徽章，删除与清除操作统一使用 `DangerGhost`，`Get key` 使用 `ExternalLink`。

**Blocked by:** SS-02。

### Acceptance criteria

- [ ] 先补充会失败的测试：断言 `Targets` 不再包裹单卡外层折叠外壳且不再写入 `remote-targets` 折叠偏好、历史折叠键与 `quick_migrate` 快速跳转仍正常落位、`Active` 目标为只读状态徽章而非禁用按钮、`Saved` 凭据态与危险按钮清晰分离、`Delete` / `Clear token` / `Clear key` 使用 `DangerGhost`、`Get key` 使用 `ExternalLink`。
- [ ] 使用 `#192` 建立的区段/可折叠拆分契约，将 `remote-targets` 标记为不可折叠区段（停止向 `settings_sections_collapsed_v2` 写入 `remote-targets` 键，保留 `remote-targets` / `target-ssh` / `target-wsl` / `target-sync` 锚点与面包屑，静默容错历史存储键值，并确保 `quick_migrate` 入口仍准确定位至 `target-sync` / `target-ssh`）。
- [ ] 拆掉 `Targets` 单卡外层折叠外壳，以清晰区段头组织 Add SSH / Add WSL、Local 与远程目标均衡双列卡片以及本地到远程同步区块。
- [ ] 已激活目标的 `Active` 拍平为语义状态徽章；凭据存储状态（`Saved` 等）呈现为独立元信息徽章，不与操作按钮紧贴混排。
- [ ] 目标 `Delete`、GitHub PAT `Clear token`、AI API Key `Clear key` 均迁移至 `DangerGhost` 并保留二次确认弹窗；AI `Get key` 迁移至 `ExternalLink`；`Add` / `Edit` / `Test` / `Save password` / `Activate` 按钮层级清晰且加载禁用状态准确。
- [ ] 保留全部凭据仅经 `SecretStore` 存储与脱敏、连接测试结果反馈、模型/自定义协议/API URL 编辑、AI 打标限流开关与远程同步预览边界。

**验证入口：** `cargo test -p skillport-desktop --locked --test shell_settings --test settings_wide_layout --test style_guard`，`just ci`。

## SS-06：精修全局主侧边栏四区结构、隐藏 0 计数与真实运行时 Ballast 状态条

**What to build:** 用户在全局主侧边栏看到更清晰的固定导航与动态列表分层（Zone 2/3 间 `1 px` 分隔线）、更干净的计数列（展开态与 `52 px` rail tooltip / 可访问名称均隐藏被动库存 `0`）、与线性图标光学对齐的项目徽标，以及底部 `Settings` 上方 1 个仅基于现有真实运行态的 2 行紧凑 **Ballast 状态条**（更新/异常/扫描/常态确定性优先级与点击跳转、窄窗 rail 自动收起）。

**Blocked by:** SS-01。

### Acceptance criteria

- [ ] 先补充会失败的测试：覆盖 Zone 2/3 `1 px` 分隔线与 `intra_gap < inter_gap < zone2_to_zone3` 层级、新页脚高度预算、`Some(0)` / 非零 / `None` / 扫描中在展开态与 rail 态下的计数及 tooltip/可访问名称、Ballast 三档确定性优先级与并发任务点击路由（含未知下载总大小与无可见平台场景）、主侧边栏自身唯一 `3 px` 左缘竖条，以及纳入 Ballast 与分隔线高度后的 `scroll_layout` 矩阵。
- [ ] Zone 2（`Library / Sources / Insights`）与 Zone 3（`Platforms / Projects`）之间增加 `1 px` `divider` 并拉开区段间距，满足 `intra_gap < inter_gap < zone2_to_zone3`；允许替换 `shell_sidebar` 中被废止的 `zone2_to_zone3 == GROUP_GAP` 与单行页脚固定高度旧等式断言，保留底部锚定与独立滚动隔离断言。
- [ ] 在传入 `NavRow` 之前统一将符合隐藏条件的被动库存 `0` 计数归一化为 `None`，确保展开态数字与 `52 px` rail tooltip / 可访问名称均不输出 `Collections (0)`；非零计数维持右对齐无底色 `tabular-nums`，扫描中仍显示加载指示。
- [ ] 校准项目字母徽标（`Monogram`）与 18 px 线性图标的左对齐轨道与光学基线，确保 Zones 2–3 视觉一致。
- [ ] 在 Zone 4（底部 `Settings` 上方）新增 1 个常驻 2 行紧凑真实运行时 Ballast 状态条，严格读取现有可观测模型状态（不含任何伪造指标 `46a`、无装饰中点 `63`、不新增轮询定时器、不虚构独立「更新校验中」态、不超过 2 层透明叠加且四链过 WCAG AA），锁定确定性优先级与点击目标路由：
  1. 应用更新（`Available` / `Downloading` 含 `total` 为空降级文案 / `HandedOff`）→ `Settings`（`General & Appearance` 更新区）
  2. 目标不可达 / 检查中 / 切换中 → `Settings`（`Connections & Integrations`）
  3. 项目扫描中 → 单项目直达 `Route::Project(id)`，多项目跳至 `Route::Projects`
  4. 平台全局刷新中 → `Route::Dashboard`
  5. 常态空闲 → 当前版本与目标就绪态 → `Settings`（`General & Appearance`）
- [ ] `52 px` rail 模式（`< 760 px` 或 `Ctrl+B`）下 Ballast 文本卡自动收起为简洁状态提示并保留可访问名称与 tooltip；本票唯一 `3 px` 左缘竖条断言限定于全局主侧边栏本身（打开 `Route::Settings` 后的跨窗口唯一性由 `#197` 验收，以保持与 `#192` 并行）。
- [ ] `scroll_layout` 维持基于可用高度的动态判定（而非按 `150%` 无条件回退），纳入 Zone 2/3 分隔线与 Ballast 实际占用高度预算（展开态与 rail 态分别核算），并对 `480`、`600`、`640`、`720`、`900 px` × `100%` / `150%` 的展开态与 rail 态显式断言分界结果（确保 `720 px @ 100%` 与 `900 px @ 150%` 保持 `SplitZones`，`480/600/640 px @ 100%` 与 `720 px @ 150%` 空间不足时自动回退 `CombinedScroll` 且永不裁切 `Settings` 或 Ballast）。

**验证入口：** `cargo test -p skillport-desktop --locked --lib shell::layout`，`cargo test -p skillport-desktop --locked --lib shell::sidebar`，`cargo test -p skillport-desktop --locked --test shell_sidebar --test style_guard --test contrast`，`just ci`。

## SS-07：全视口响应式、键盘可达性、双语文案收口与长期文档同步

**What to build:** 合并后的设置页 3 分区、升级后的共享按钮与精修后的全局主侧边栏在全视口矩阵（`760–1920 px`）和 `80%–150%` 字号下均零溢出、无按钮折行、跨窗口唯一 `3 px` 竖条与键盘/无障碍语义（含 `Switch` 与 `ExternalLink`）闭环完整，中英文语言包精简一致，长期设计与桌面契约文档全面同步。

**Blocked by:** SS-03、SS-04、SS-05、SS-06。

### Acceptance criteria

- [ ] 整页挂载验证覆盖 `760×480`、`1024×640`、`1280×800`、`1440×900`、`1920×1080` 及 `80%–150%` 字号缩放：零横向溢出、按钮与导航标签单行不折行（`49a`）、窄窗（含 `760 px` 最大侧栏宽度、`150%` 字号与英文长标签组合）下设置页头搜索框自然堆叠、Tabs `.wraps()` 自动换行不裁切、宽屏下无左侧/中间真空带。
- [ ] 验证打开 `Route::Settings`（含从 Ballast 点击跳转）时，全窗口仅存在全局主侧边栏唯一的 `3 px` 左缘强调竖条。
- [ ] 完整键盘与无障碍回归：`Ctrl+F` / `/` 聚焦设置搜索、方向键切 Tab 与遍历搜索结果、`Enter` / `Space` 激活折叠头/按钮/Ballast、`Esc` 退出搜索或关闭弹窗并归还焦点；显式验证 `ExternalLink` 暴露 `Role::Link`、可访问名称与激活结果，以及设置页 `Switch` 控件（平台类别互斥禁用约束、扫描目录开关、AI 限流开关）的键盘切换、状态读回与焦点环，所有焦点环即时呈现无动画延迟。
- [ ] 完成 `DA15` 微文案经济性清查，清理无引用方的旧 6 分类冗余 i18n 键，保持中英文 locale 键、插值与复数严格一致。
- [ ] 同步更新 `DESIGN.md`（含本地适配说明与最新契约）、桌面端设置与边界规格文档以及 `code_map.md` 的模块导航指针。
- [ ] 运行 `just ci` 达到 0 error。对于仓库外契约校验脚本 `design_catalog.py validate`：环境已安装 `design-atlas` 时在仓库根目录运行 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .` 并要求 0 error；若 AFK 环境缺失该外部脚本，允许以仓库内 `design_drift` + `contrast` + `style_guard` + `just ci` 作为自动化准出门禁，并在交付说明中明确标注未验证、移交 `#198` 人工验收补跑。

**验证入口：** `just ci`；如环境已安装 `design-atlas`，补充 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .`。

## SS-08：Windows 真机双轨视觉验收（Track A/B）与设计门禁收口

**What to build:** 维护者在 Windows 11 Release 构建与隔离数据目录下完成 Track A（无焦点截图 + `UIAutomationClient`）与 Track B（前景 Mica 视觉、光标与空闲帧预算）复验，将实测结果与任何未验证项写入 `DESIGN.md` Known Gaps 并确认最终观感。

**Blocked by:** SS-07。

### Acceptance criteria

- [ ] 使用 Windows 11 Release 构建与隔离数据目录，在 `125%` DPI（并抽查 `150%` DPI）下覆盖浅色与深色、Mica / Mica Alt 与不透明降级，记录系统构建号与 DWM 材质读回值。
- [ ] 逐一核查设置页 3 个合并分区（`General & Appearance`、`Skills & Platforms`、`Connections & Integrations`）：确认中间贯通真空带与底部大面积空白显著消除，无双 `3 px` 左竖条，搜索跳定位与 `1.8 s` 高亮流畅清晰。
- [ ] 核查共享按钮语义与光标：`Secondary`（含页头 `GlyphIconButton`）在暗色/浅色 Mica 卡片上边界清晰、`Active`/`Saved` 徽章不与按钮混淆、`DangerGhost` 风险色可辨、`ExternalLink` 悬停显示手型光标而全应用内控件保持箭头光标。
- [ ] 核查全局主侧边栏：Zone 2/3 `1 px` 分隔层次清楚、被动 `0` 计数在展开态与 rail tooltip 中均隐藏、项目徽标基线对齐、Ballast 状态条各真实状态显示清晰且 `52 px` rail 收起态无拥挤或裁切。
- [ ] Track A 跑通 `UIAutomationClient` 可访问性快照核对（显式覆盖 `ExternalLink` 的 `Link` 角色与 `Switch` 开关及类别互斥禁用状态节点）；Track B 前景无遮挡 Mica 像素采色与 PresentMon 静置 60 s 空闲帧数验证满足 `displayed_frames <= 1`（无法运行的项明确标为未验证并注明原因）。
- [ ] 若 `#197` 在 AFK 环境中因缺少外部 `design-atlas` 脚本而将 `design_catalog.py validate` 标为未验证，本票在具备环境的机器上补跑 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .` 并确认 0 error。
- [ ] 将全部实测结论与未验证项写入 `DESIGN.md` Known Gaps，获维护者确认后收口关闭全部工单。

**验证入口：** Windows 真机 Track A / Track B 操作记录、截图对比、`design_catalog.py validate`（若 `#197` 延期）与 `DESIGN.md` Known Gaps 更新。
