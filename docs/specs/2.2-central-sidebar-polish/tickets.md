# SkillPort 2.2 GPUI 中央技能页操作区、更新中心弹窗与双侧边栏优化工单计划

> 配套 [`spec.md`](spec.md) 与 [`DESIGN.md`](../../../DESIGN.md)。本文件对应 GitHub 父 Spec Issue [bahayonghang/skillsport#137](https://github.com/bahayonghang/skillsport/issues/137)（仅保留 `enhancement` 标签），下方 6 张 Tracer-Bullet 工单均为其原生子 Issue，并已在 GitHub 绑定一致的原生 `blocked_by` 依赖边（已按 `tickets-review` 核验结果将 `UI-03` `#140` 调整为依赖 `UI-02` `#139`）。
>
> 通用完成定义（适用于每张票，下文不再重复）：
> - 开工前阅读 `AGENTS.md`、`CONTEXT.md`、`DESIGN.md`、对应 `.trellis/spec/desktop/` 契约与 `spec.md`。
> - 验收标准逐条有自动化测试或实测证据；本地 `just ci` 通过；生产文件遵守 800 行上限；用户可见文案走双语 i18n；凭据只经 `SecretStore`。

## 总览

| ID | 标题 | 标签 | Blocked by | GitHub Issue |
| --- | --- | --- | --- | --- |
| UI-01 | 设计契约、Token/4px 栅格、居中原生玻璃弹窗原语与图标资产基建 | `ready-for-agent` | None | [#138](https://github.com/bahayonghang/skillsport/issues/138) |
| UI-02 | 中央技能页右上角主次操作重排与筛选 Tab 样式升级 | `ready-for-agent` | UI-01 (#138) | [#139](https://github.com/bahayonghang/skillsport/issues/139) |
| UI-03 | 更新中心升级为居中原生玻璃弹窗、单选检查表单与分桶 Tab 重构 | `ready-for-agent` | UI-01 (#138), UI-02 (#139) | [#140](https://github.com/bahayonghang/skillsport/issues/140) |
| UI-04 | 最左主侧边栏四区架构、格式塔间距、折叠头统一与语义色彩优化 | `ready-for-agent` | UI-01 (#138) | [#141](https://github.com/bahayonghang/skillsport/issues/141) |
| UI-05 | 中间 Facet 侧边栏层级解耦、仓库三级树引导线与待办胶囊徽章重构 | `ready-for-agent` | UI-01 (#138) | [#142](https://github.com/bahayonghang/skillsport/issues/142) |
| UI-06 | Windows 125% DPI 真机视觉矩阵验收、反模板复核与长期契约同步 | `ready-for-human` | UI-02 (#139), UI-03 (#140), UI-04 (#141), UI-05 (#142) | [#143](https://github.com/bahayonghang/skillsport/issues/143) |

执行波前（Wavefronts）：
- **Wave 1**：`UI-01` (#138)（初始可执行前沿）
- **Wave 2a**：`UI-02` (#139)、`UI-04` (#141)、`UI-05` (#142)（三条独立垂直切片，可并行启动）
- **Wave 2b**：`UI-03` (#140)（在 `UI-02` 完成页头入口迁移与测试迁移后启动，可与 `UI-04`/`UI-05` 并行）
- **Wave 3**：`UI-06` (#143)（真机视觉矩阵、反模板核验与长期契约收口）

---

## UI-01：设计契约、Token/4px 栅格、居中原生玻璃弹窗原语与图标资产基建 (#138)

**What to build:** 在坚守 SkillPort 原生玻璃工作台基线（Windows 11 Mica / Mica Alt + 高对比度/减透明/非支持系统无条件不透明降级 `alpha == 1.0`、四链 WCAG 2.2 AA 对比度、仅 400/600 字重、无卡片阴影与元素级模糊）的前提下，完成 2.2 界面升级的共享契约与基础原语基建：同步更新 `DESIGN.md` 与 Rust 主题 token 层（4px 规整侧栏内距、组距阶梯、`< 760 px` 收起边界、主/次侧栏视觉分工、树引导线与 Badge-Count Decoupling 独立预合成契约）；修订 `DESIGN.md` 模态遮罩条款，保持 `flyout` 与 `chart_canvas` 恒为 `alpha == 1.0`，新增独立居中玻璃模态面与顶部 1 px 高光派生方法，Mica 链将共享 `scrim` 升级为真半透明暗化层（Opaque 链强制 `alpha == 1.0`）；升级居中 `Dialog` 原语提供显式启用的关闭头栏（保持默认确认弹窗 Tab 序不变）、`max_h` 视口夹紧与内部滚动；固化跨区域唯一语义图标清单并扩展漂移、守卫、四链组合对比度与覆盖层自动化测试。

**Blocked by:** None (can start immediately)

**Status:** `ready-for-agent`

- [ ] `DESIGN.md` 已修订模态遮罩/表面条款并登记 4px 规整侧栏内距、主/次侧栏层级分工、树引导线与 Badge-Count Decoupling 合成规则；`design_drift` 已显式断言 `scrim`、居中模态面与树引导线透明度且与 `style_guard`（保留合法 `dialog_shadow` 与 `state::ring`）全部通过
- [ ] 四链中共享 `flyout` 与 `chart_canvas` 恒保持 `alpha == 1.0`；Mica 链的 `scrim` 为真半透明暗化色（`0 < alpha < 1`），Opaque 链中所有表面与派生 token（含 `scrim`、居中模态面、洗底色与树引导线预合成值）严格保持 `alpha == 1.0`
- [ ] 四链 WCAG 2.2 AA 对比度测试已扩展覆盖居中模态面、柔和次级侧栏图标、次级 Facet 表面局部激活洗底，以及普通态、悬停态与激活态 Facet 行上的 `warning` / `secondary` 非零胶囊徽章组合，全链 `>= 4.5:1`
- [ ] 居中 `Dialog` 原语支持显式启用关闭头栏、`max_h` 视口夹紧与内部滚动；默认 `Dialog::new` 焦点顺序与既有 `ui_overlay` 测试零回归；新增 `#[gpui::test]` 覆盖带关闭头栏 `Dialog` 的关闭按钮、`lock_while` 锁定、`Esc` 关闭、焦点循环与关闭后焦点恢复
- [ ] 固定本次语义图标映射并全部登记至应用图标清单，资产加载单测与跨区域唯一性单测（覆盖全局主侧栏固定入口与 Central Smart views 固定入口）均通过，无空白渲染且无入口撞车
- [ ] 本地 `just ci` 通过，所有新增或修改的生产 Rust 文件遵守 800 行上限

---

## UI-02：中央技能页右上角主次操作重排与筛选 Tab 样式升级 (#139)

**What to build:** 参考 Tauri 1.x 原版中央技能页右上角的操作节奏与 `design-atlas` 单主焦点规则（Gate `F4` / `DA10`），将 Central Skills 页头右上角按「中栏开关 | List/Grid | + Add Skill（次级）| 更新中心（次级）| 检查更新 / 同源动态范围与数量按钮（唯一 Emerald 主色）| 刷新 | More」重排；抽取并与更新中心弹窗共享同一纯作用域解析器（统一普通模式技能数与同步模式仓库数及全部禁用条件）；为页头操作区实现实测宽度分级降级机制（严守 `< 760 px` 收起与 1024 px 搜索框 `>= 140 px`）；移除搜索栏尾部重复「更新中心」按钮、精简 `More` 并同步迁移 `central_page` / `central_updates` / `central_transfers` 中受影响测试入口与菜单索引；升级来源筛选条（`All / Local / Git / Manual`）为轻盈语义激活 Tab 样式。

**Blocked by:** UI-01 (#138)

**Status:** `ready-for-agent`

- [ ] Central Skills 页头右上角直接呈现「中栏开关 | List/Grid | + Add Skill（次级）| 更新中心（次级）| 检查更新（唯一 Emerald 主色，含同源动态范围与数量）| 刷新 | More」，整屏仅存在 1 个实色主操作按钮（Gate `F4`）
- [ ] 页头「检查更新」按钮与更新中心弹窗复用同一作用域解析结果：勾选技能、输入筛选条件、选择单个 GitHub 或非 GitHub 仓库、切换默认普通/同步模式、空结果、投影中、变更中及目标切换中时，按钮文案、计数单位与禁用态完全一致，点击后以匹配作用域打开检查流程
- [ ] 搜索栏行尾部不再出现重复的「更新中心」向下箭头按钮，`More` 菜单保留全部次级库管理能力；`central_page`、`central_updates` 与 `central_transfers` 已同步迁移至新入口与菜单定位，原有业务断言无回归
- [ ] 页头操作区具备实测宽度分级降级：在 760 px（主侧栏展开态）与 1024 逻辑 px（1280 @ 125% DPI 且中栏展开）下，覆盖长仓库名与中英文 80%/150% 字号，页头标题、勾选摘要换行、搜索框（1024 px 展开 Facet 时 `>= 140 px`）、筛选菜单与操作组无重叠、无截断损坏且无横向滚动
- [ ] 来源筛选条（`All / Local / Git / Manual`）采用区别于 `List | Grid` 的清晰语义激活样式，支持鼠标与键盘方向键切换并在浅/深色与 Mica/不透明模式下均达 WCAG AA 对比度
- [ ] 覆盖纯逻辑作用域解析/文案组合单测与挂载 `CentralPage` 交互回归测试，中英文 i18n 对齐，本地 `just ci` 通过且遵守 800 行上限

---

## UI-03：更新中心升级为居中原生玻璃弹窗、单选检查表单与分桶 Tab 重构 (#140)

**What to build:** 在 `#139` 完成右上角入口迁移后，将 Central Skills 更新中心全部四个入口（检查更新、更新中心库存、单技能/批量更新确认、Platform 清理扫描）从右侧整高 `Sheet` 抽屉统一升级为显式启用关闭头栏的宽幅居中原生玻璃质感 `Dialog` 弹窗，并同轮更新 `code_map.md` 导航描述；逐入口明确未锁定遮罩点击策略与 `lock_while` 保护；重构检查模式表单为左对齐单选卡片并隔离「默认更新模式偏好」使偏好变更不覆写当次手动选择；将全部 9 种分桶（含仓库同步 `Skipped`）升级为支持 ARIA 方向键与滚动重置的紧凑带计数胶囊 Tab 条。

**Blocked by:** UI-01 (#138), UI-02 (#139)

**Status:** `ready-for-agent`

- [ ] 点击右上角「更新中心」「检查更新」、卡片单技能更新、批量更新或 Platform 清理扫描时，均以带关闭头栏的居中宽幅 `Dialog` 打开（不再贴右边缘作为抽屉弹出），Mica 下遮罩半透明透出工作台上下文、Solid 下完全不透明
- [ ] 检查表单以结构化左对齐单选卡片展示「常规检查」与「增量及移除模式」（含同步仓库不可用时的禁用态说明），底部「默认模式偏好」与「开始检查」层次分离；使用含已知 GitHub 仓库的离线夹具验证双模式切换、偏好保存不覆写本次手动选择及重开弹窗按新默认初始化
- [ ] 库存分桶切换条完整支持全部 9 种分桶及常规/仓库同步可见性分支，支持 ARIA 方向键切换、焦点跟随、计数显示与切桶滚动重置，覆盖 `Skipped` 分桶编辑回归，且在 760x480 至 2560x1440 下不溢出窗口
- [ ] 自动化测试覆盖未锁定时的差异化遮罩关闭策略（检查/库存/扫描可点遮罩关闭、`Open::Confirm` 不可）、变更提交期 `lock_while` 锁定前/锁定中/解锁后的遮罩/关闭按钮/`Esc` 拦截、以及切换 Active Target 自动关闭与常规关闭后焦点恢复
- [ ] 已同轮更新 `code_map.md` 中 Central updates 导航描述与相关源码注释，不再指向已撤除的 `sheet`；双语 i18n 对齐，挂载 `central_updates` 集成测试与本地 `just ci` 通过，遵守 800 行上限

---

## UI-04：最左主侧边栏四区架构、格式塔间距、折叠头统一与语义色彩优化 (#141)

**What to build:** 依据 `design-atlas` 四区工作台侧栏规范（`DA12`）、4px 格式塔间距（`DA9`）与 `style:native-glass` 契约，优化最左全局导航侧边栏：实现 Zone 2 固定主导航与 Zone 3 动态上下文（`Platforms / Projects`）滚动分离（极矮窗口退回整体滚动保可达）并在 Zone 4 `Settings` 上方补 `1 px` 分隔线；落实 4px 规整行内距与组内/组间间距阶梯；统一分组标题为 sentence-case `12 px` `Semibold` `muted` 与 `Platforms`/`Projects` 一致箭头对齐，换用 `#138` 双向排序图标；拆分展开态与 52 px 仅图标 rail 视觉契约（rail 保持 32 px 居中图标槽 + 3 px 竖条/选中底色/图标强调 + tooltip），严格遵循 `< 760 px` 收起边界并补齐 `759 / 760 / 761 px` 测试。

**Blocked by:** UI-01 (#138)

**Status:** `ready-for-agent`

- [ ] 主侧边栏遵循 4px 间距与格式塔组距阶梯（组内 < 组间），Zone 2 固定主导航与 Zone 3 动态上下文区滚动分离，Zone 4 `Settings` 上方具 `1 px` 分隔线；在 720 px 高度长平台/长项目夹具滚动前后，主导航与 `Settings` 纵坐标不变、动态列表发生位移，且极矮窗口下仍保证入口可达不裁切 `Settings`
- [ ] `Platforms` 与 `Projects` 两个折叠分组头的展开/收起箭头对齐位置完全一致，标题点击进入项目列表页与箭头折叠互不干扰，`Projects` 使用清晰的双向排序图标
- [ ] 展开态选中导航项保留 3 px 左缘主色竖条与强调态，未选中项图标柔化为 `muted` 且悬停反馈清晰；52 px 收起 rail 保持 32 px 居中图标按钮、保留 3 px 竖条/选中底色/图标强调与 tooltip/可访问名称，浅/深色 x Mica/不透明四链均满足 WCAG AA `>= 4.5:1`
- [ ] 覆盖 `759 / 760 / 761 px` 严格 `< 760 px` 自动收起边界测试（`759 -> Rail`、`760 -> Expanded`、窄窗临时展开后恢复宽窗不污染持久化偏好），且 200 至 320 px 调宽持久化、骨架加载、后台刷新指示与键盘焦点环零回归
- [ ] 扩展 `shell_sidebar` 挂载测试覆盖滚动分离、分隔锚定、标题对齐、边界收起与焦点/交互不变量，本地 `just ci` 通过且遵守 800 行上限

---

## UI-05：中间 Facet 侧边栏层级解耦、仓库三级树引导线与待办胶囊徽章重构 (#142)

**What to build:** 依据 `design-atlas`（`DA8`、`DA9`、`DA10`、`DA12`）重构 Central Skills 中间 Facet 侧边栏：引入独立于主导航的局部筛选行组件并彻底移除 `3 px` 左竖条，改用圆角柔底激活样式（默认「全部仓库」克制中性）；将中栏表面从 `card-bg` 降回次级工作台面板并收窄宽度至约 212 至 220 px；重构顶部为带文案「折叠/展开全部分组」加右侧「固定/取消固定」图标钮；按真实数据分支呈现仓库树（GitHub 三级树含 Owner 右对齐计数、缩进短仓库名、`1 px` 树引导线与 `repo_color_index` 色点；Local 两级不虚构 Owner；空搜索置顶 `All`/`Unassigned` 不重复未知仓库）与条件悬停 `...` 菜单（无操作不渲染空触发器，保留标签组头菜单）；消费 `#138` 唯一图标映射并将非零待办胶囊底色独立预合成到 Facet 面板底色确保暗色激活态 `>= 4.5:1`。

**Blocked by:** UI-01 (#138)

**Status:** `ready-for-agent`

- [ ] 中栏所有 Facet 行均不绘制 `3 px` 左缘竖条，主侧边栏保留唯一全局路由指示条；中栏表面退居次级面板层级，普通、悬停与激活态行及其上的非零胶囊徽章在浅/深色 x Mica/不透明四链中均满足 WCAG AA `>= 4.5:1`
- [ ] 中栏顶部清晰呈现带文案的「折叠/展开全部分组」控制与独立「固定/取消固定」图标按钮（含激活态、tooltip 与可访问名称），点击行为与持久化状态无回归
- [ ] 四大分组之间具备清晰 4px 栅格留白与层次；GitHub 仓库呈现三级缩进与 `1 px` 垂直树引导线、Owner 计数右对齐、剥离匹配 `owner/` 前缀的短名及与卡片同源的 `repo_color_index` 色点；Local 仓库按两级渲染不虚构 Owner；空搜索置顶 `All`/`Unassigned` 且不重复未知仓库，搜索态工作正常
- [ ] 行尾 `...` 操作入口仅在存在真实可用操作时渲染（无可分配分组的标签行不渲染空触发器），悬停或键盘聚焦时可达且不导致行布局跳动，完整保留仓库置顶、保存视图管理、标签分配与标签组头部管理菜单
- [ ] `Updates available` 与 `AI review queue` 消费 `#138` 唯一图标映射；两者数量 `> 0` 时渲染独立预合成底色的琥珀/薰衣草语义胶囊徽章（含激活态下 `>= 4.5:1`），数量为 `0` 时渲染低调 `tabular-nums` 灰字
- [ ] 补齐短仓库名剥离纯逻辑单测与挂载 `CentralPage` Facet 交互/树分支/条件菜单/徽章回归测试，双语 i18n 对齐，本地 `just ci` 通过且遵守 800 行上限

---

## UI-06：Windows 125% DPI 真机视觉矩阵验收、反模板复核与长期契约同步 (#143)

**What to build:** 在 Windows 11 真机 125% DPI 下对 2.2 中央技能页右上角、居中玻璃质感更新中心弹窗、最左主侧边栏与中间 Facet 侧边栏执行 `{Light, Dark} x {Mica, Opaque} x {1280x800, 1920x1080, 2560x1440}`、中英文双语与 `80%` / `150%` 字号缩放视觉矩阵验收（明确 `1280x800 @ 125%` 显式展开 Facet 与 `Ctrl+B` 52 px rail 准备态并留存证据索引）；按 `windows_check.py` 与 `2.1 UI-07` 口径（`1 预热 + 5 正式轮`）复验 `--perf-report` 空闲帧中位数 `== 0` 与 Central 10k 预算；走查 `design-atlas` 人工反模板清单，复核 `code_map.md`、`.trellis/spec/desktop/` 与 `DESIGN.md` 一致性。

**Blocked by:** UI-02 (#139), UI-03 (#140), UI-04 (#141), UI-05 (#142)

**Status:** `ready-for-human`

- [ ] 已在 Windows 11 真机 125% DPI 下完成 `{Light, Dark} x {Mica, Opaque} x {1280x800, 1920x1080, 2560x1440}`、中英文双语与 `80%` / `150%` 字号缩放代表性检查点验收，且在 `1280x800 @ 125% DPI` 下显式采集了展开 Facet 中栏与 `Ctrl+B` 52 px rail 状态，证据索引完整记录逻辑尺寸、语言、字号与侧栏状态
- [ ] 真机实测确认：更新中心居中弹窗在 Mica 下透出暗化工作台且无实心灰墙，Solid 下全不透明；双侧边栏不再出现三绿竖条冲突、折叠头错位、白框压迫、`owner/` 截断或暗色激活胶囊对比度不足问题
- [ ] `--perf-report`（`1 预热 + 5 正式轮` 并留存逐轮原始值与环境说明）实测满足：Dashboard 与 Central 60 秒静置空闲帧中位数 `== 0`、Central 10k List/Grid 滚动 `p95 <= 8 ms`、搜索 `<= 50 ms`、私有工作集 `<= 200 MiB`（对照 2.1 基线记录偏差）；键盘焦点环、焦点陷阱、方向键导航与关闭恢复全程可达
- [ ] 完成 `design-atlas` 人工检查清单（`DA4`、`DA8`、`DA9`、`DA10`、`DA12`、`F4`、Gate `40`/`41`/`49a`/`64`/`67`）全部通过且如实记录任何剩余未验证环境缺口
- [ ] `code_map.md`、`.trellis/spec/desktop/` 相关长期契约与 `DESIGN.md` 实测记录同步复核一致，本地 `just ci` 全部通过
