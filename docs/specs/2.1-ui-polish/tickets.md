# SkillPort 2.1 GPUI 界面优化工单计划

> 配套 [`spec.md`](spec.md) 与 [`DESIGN.md`](../../../DESIGN.md)。本文件对应 GitHub 父 Spec Issue [bahayonghang/skillsport#129](https://github.com/bahayonghang/skillsport/issues/129)，下方 7 张 Tracer-Bullet 工单均为其原生子 Issue，并已在 GitHub 绑定一致的原生 `blocked_by` 依赖边。
>
> 通用完成定义（适用于每张票，下文不再重复）：
> - 开工前阅读 `AGENTS.md`、`DESIGN.md`、对应 `.trellis/spec/desktop/` 契约与 `spec.md`。
> - 验收标准逐条有自动化测试或实测证据；本地 `just ci` 通过；生产文件遵守 800 行上限；用户可见文案走双语 i18n；凭据只经 `SecretStore`。

## 总览

| ID | 标题 | 标签 | Blocked by | GitHub Issue |
| --- | --- | --- | --- | --- |
| UI-01 | 设计契约、Token/圆角、StatTile 与真实平台品牌图标资产基建 | `ready-for-agent` | None | [#130](https://github.com/bahayonghang/skillsport/issues/130) |
| UI-02 | 可搜索系统字体选择器（GPUI TextSystem 真源与 DirectWrite 双语检索） | `ready-for-agent` | None | [#131](https://github.com/bahayonghang/skillsport/issues/131) |
| UI-04 | 通用平滑滚轮与首页滚动渲染性能优化 | `ready-for-agent` | None | [#132](https://github.com/bahayonghang/skillsport/issues/132) |
| UI-03 | 设置页宽屏自适应排版与六子页均衡重排 | `ready-for-agent` | UI-01 (#130), UI-02 (#131) | [#133](https://github.com/bahayonghang/skillsport/issues/133) |
| UI-05 | Dashboard 首页还原 Tauri 原版布局与视觉层级 | `ready-for-agent` | UI-01 (#130), UI-04 (#132) | [#134](https://github.com/bahayonghang/skillsport/issues/134) |
| UI-06 | Central Skills 卡片布局、内联交互与 Facet 容器升级 | `ready-for-agent` | UI-01 (#130) | [#135](https://github.com/bahayonghang/skillsport/issues/135) |
| UI-07 | Windows 125% DPI 视觉矩阵、60fps 滚动实测与文档同步 | `ready-for-human` | UI-03 (#133), UI-05 (#134), UI-06 (#135) | [#136](https://github.com/bahayonghang/skillsport/issues/136) |

初始可执行前沿（Frontier）：`UI-01` (#130)、`UI-02` (#131)、`UI-04` (#132) 三张票互不阻塞，可并行启动。

---

## UI-01：设计契约、Token/圆角、StatTile 与真实平台品牌图标资产基建 (#130)

**What to build:** 在保留 SkillPort 2.0 原生玻璃工作台（Windows 11 Mica / Mica Alt 与不透明降级、四链 WCAG 2.2 AA 对比度、无元素级模糊与无卡片外阴影）的前提下，完成 2.1 视觉升级的共享基建：更新 `DESIGN.md`（登记从 1.x 借用的圆角阶梯、6 联 StatTile、1.25 : 0.85 Dashboard 比例、320 px / 最多 4 列 Central 卡片几何与真实平台品牌图标）并同步更新 Rust token 模块；在 `ui` 层新增共享 `StatTile` 大数字瓷砖原语；迁入 1.x 真实平台品牌 PNG/SVG 资产经 `AppAssets` 加载，提供单一 `PlatformIcon` 组件并率先用于主侧边栏平台行。

**Blocked by:** None (can start immediately)

**Status:** `ready-for-agent`

- [ ] `DESIGN.md` 已登记全部借用的 1.x 视觉属性与新圆角/组件契约，且设计漂移测试、样式守卫测试与四链 WCAG 2.2 AA 对比度测试全部通过
- [ ] 不透明降级链中所有表面与 wash token 保持 `alpha == 1.0`，Windows 字重保持仅用 400 / 600，不引入卡片外阴影、元素级模糊或合成渐变光斑
- [ ] `StatTile` 具备正常、可交互、加载骨架、错误占位等完整状态及无障碍名称（`label: value`），并有单测或 `#[gpui::test]` 覆盖
- [ ] 所有打包的平台品牌 PNG / SVG 资产均可经 `AppAssets` 成功加载（单元测试全覆盖），未知或自定义平台 ID 有清晰回退图标且不渲染空白
- [ ] 主侧边栏平台列表行已切换为真实 `PlatformIcon` 渲染，展开态与 52 px 图标 rail 收起态均对齐且无裁切
- [ ] 本地 `just ci` 通过，所有新增或修改的生产 Rust 文件遵守 800 行上限

---

## UI-02：可搜索系统字体选择器（GPUI TextSystem 真源与 DirectWrite 双语检索） (#131)

**What to build:** 以 GPUI `TextSystem::all_font_names()` 为已安装字体真源并在 Windows 上用 DirectWrite 补充中英文双语别名索引，替代有截断和假字重缺陷的 Win32 GDI 枚举；在 `ui` 层基于 `gpui-base::Combobox` 封装不透明、无阴影、内置虚拟滚动的可搜索 `FontPicker`；将 Settings Appearance 的界面字体与回退字体升级为即时生效的可搜索选择器，保留自定义输入校验、缺失/旧 GDI 名称警告、一键恢复系统字体与中英数代码 Specimen 预览。

**Blocked by:** None (can start immediately)

**Status:** `ready-for-agent`

- [ ] 打开 Settings Appearance 字体设置时，界面字体与回退字体下拉列表可展示本机全部已安装系统字体（跨平台均可列出，不再要求用户盲背字体名）
- [ ] Windows 上输入英文家族名或中文本地化名均可搜索命中同一字体，选中任意列表项后立即生效并可在 Specimen 预览与全局界面可见变化，不再出现 GDI 截断或假字重名导致的静默回退
- [ ] 下拉浮层遵守不透明 `flyout` + 1 px 边框 + 无阴影契约，内置虚拟滚动支持数百款字体无卡顿筛选，且支持完整键盘导航与 `Esc` 取消后焦点归还
- [ ] 保留自定义字体名输入校验、缺失/旧 GDI 字体名非阻断提示与一键恢复系统默认功能；晚到的异步目录读取不会覆盖用户刚刚选择的字体
- [ ] 补齐中英文双语 i18n 文案，覆盖纯逻辑单测与挂载 `#[gpui::test]`（目录筛选、双语匹配、点选生效、键盘导航、缺失提示与重置），本地 `just ci` 通过

---

## UI-04：通用平滑滚轮与首页滚动渲染性能优化 (#132)

**What to build:** 在 `ui` 层提供可复用的 `SmoothScroll` + 滚动条封装（对离散指针滚轮施加 120 至 160 ms 阻尼平滑插值，精确触控板像素直通，残差 < 0.5 px 立即停帧以严守 0 空闲帧，减动效模式瞬切）；在 `DashboardPage` 接入 `SmoothScroll` 并缓存派生视图投影与格式化时间戳以消除滚动期无效 CPU 重算和图表多余重绘；扩展 `--perf-report` 覆盖 Dashboard 滚动帧时间与 60 s 空闲帧测量。

**Blocked by:** None (can start immediately)

**Status:** `ready-for-agent`

- [ ] `SmoothScroll` 纯物理状态机单测覆盖：离散滚轮目标累积、边界夹紧、平滑插值收敛至残差 < 0.5 px 后彻底停帧、精确像素事件直通以及减动效模式瞬切
- [ ] 挂载交互测试验证 Dashboard 滚动容器持有持久化 `ScrollHandle`、渲染滚动条、响应鼠标滚轮平滑推进并在数据/语言未变化时不重复重建缓存投影
- [ ] 数据模型更新（目标切换、平台扫描完成、摘要刷新、语言切换）时，Dashboard 派生缓存正确失效并刷新展示内容，不出现陈旧数据
- [ ] `--perf-report` 支持 Dashboard 滚动与空闲采集，静置空闲帧计数为 0，滚动期无残留定时 `cx.notify()`
- [ ] 本地 `just ci` 通过，新增代码遵守 `style_guard` 与 800 行上限

---

## UI-03：设置页宽屏自适应排版与六子页均衡重排 (#133)

**What to build:** 移除 Settings 右侧 980 px 贴左死白，改为自适应居中容器（超宽屏上限约 1280 px 居中，中等屏流式展开），在内容区宽度 >= 1080 px 时对 Appearance 采用平衡双列卡片网格或主设+常驻实时预览布局并同步重排其余五个设置子页（Connections & Sync、Platform Management、Integrations & Keys、Skill Sources、Help & About），在 < 1080 px 折回单列，完整保留 <= 760 px 图标 rail 收起、< 120 px 标签换行与跨分类实时搜索高亮跳转。

**Blocked by:** UI-01 (#130), UI-02 (#131)

**Status:** `ready-for-agent`

- [ ] 在 1920x1080 与 2560x1440（125% 缩放及 100% 缩放）下，Settings 六个子页均无右侧大片贴左死白，且无超宽单行眼动断裂
- [ ] Appearance 在详情区宽度 >= 1080 px 时呈现平衡双列或主设+常驻预览排版，宽度 < 1080 px 平滑折回单列，<= 760 px 左侧分类栏自动收起为 52 px 图标条
- [ ] 全六类设置子页在 760 / 1280 / 1920 / 2560 px 与 80% 至 150% 字号缩放下均无横向溢出、标题过度截断或控件重叠
- [ ] 实时搜索跨分类跳转、闭合折叠卡自动展开、滚动居中与 1.8 s 高亮反馈在新宽屏排版下完全正常工作
- [ ] 补充覆盖断点与布局行为的自动化测试，本地 `just ci` 通过，遵守 `style_guard` 与 800 行上限

---

## UI-05：Dashboard 首页还原 Tauri 原版布局与视觉层级 (#134)

**What to build:** 在严格保持既有 Dashboard 数据契约与原生玻璃材质的前提下，还原 Tauri 1.x 原版 Dashboard 的信息结构与视觉层次：一体化顶部状态操作条（唯一 emerald 主按钮 Browse Central Skills + Marketplace + Quick migrate）、6 联大数字 `StatTile` 工作队列（6 / 3 / 2 响应式网格）、1.25 : 0.85 非对称 Readiness（独立评分瓷砖 + 4 条堆叠因子轨）与 Enabled platforms（真实圆形 `PlatformIcon` + 路径 + 进度条 + 计数 + `>`）、大号总操作数 Activity 头部与柔和圆角 Top tags / Recent logs / Skills CLI 面板。

**Blocked by:** UI-01 (#130), UI-04 (#132)

**Status:** `ready-for-agent`

- [ ] 顶部状态操作条在宽屏下整洁呈现标题、内联状态与三连操作（全屏仅 1 个 emerald 主按钮），窄屏下不发生文字裁切或横向滚动
- [ ] Work queues 完整展示 6 联大数字 `StatTile`（含 `Central skills` 与 `Sources`），响应式切换 6 / 3 / 2 列，点击四个队列瓷砖精确打开对应 Central 筛选视图且不触发任何写入操作
- [ ] Readiness 与 Enabled platforms 在宽屏下呈约 1.25 : 0.85 非对称分布、窄屏按阅读顺序堆叠；Readiness 含独立评分瓷砖与 4 条堆叠因子轨，Enabled platforms 每行展示真实圆形 `PlatformIcon`、路径副文本、进度条、计数与箭头
- [ ] Activity 面板展示大号总操作数与日期范围、圆角薄荷柱图（零值可见基线）；Top tags、Recent logs、Skills CLI 保持独立加载与隔离重试，且沿用 `SmoothScroll` 与派生缓存无性能回退
- [ ] 中英文 i18n、浅/深色、Mica/不透明模式及键盘可达性均通过验收，Dashboard 集成测试与 `just ci` 全部通过

---

## UI-06：Central Skills 卡片布局、内联交互与 Facet 容器升级 (#135)

**What to build:** 升级 `SkillCard` Grid 几何（>= 320 px 最小宽、最多 4 列、20 px 间距、16 px 内边距、随字号缩放的宽松行高）与四层卡片结构（勾选框+完整标题+操作、3 行描述、独立标签行与 `+` 快捷加标签入口、1 px 顶分隔底栏含左侧仓库色点/来源名与右侧可点击一键切换安装/卸载的圆形真实 `PlatformIcon`）；将 Central 左侧 Facet 面板包裹在独立圆角容器内并优化页头主次操作层级；保留 List 视图、多选、键盘导航与 `Scenario` 编译期类型安全。

**Blocked by:** UI-01 (#130)

**Status:** `ready-for-agent`

- [ ] Central Grid 卡片满足最小宽 >= 320 px、上限 4 列、20 px 间距、16 px 内边距及随字号缩放的固定虚拟行高，100% 缩放下常规技能名不再在首行被来源 chip 挤成截断省略号
- [ ] Grid 卡片呈现四层清晰结构（标题行、3 行描述、独立标签行含 `+` 入口、1 px 分隔底栏含仓库色点与来源名及右侧圆形真实 `PlatformIcon`）
- [ ] 点击卡片底栏圆形平台图标可直接切换该技能在对应平台的安装/卸载状态，显示进行中反馈，且最终状态严格以 Core 回读为准；只读或锁定平台不可误触发破坏性动作
- [ ] 点击卡片上的 `+` 标签入口可打开或执行当前技能的快捷加标签流程，变更后卡片标签行与左侧 Facet 计数同步刷新
- [ ] Central 左侧 Facet 面板具独立圆角容器包裹与清晰分组折叠控制；List 视图、多选、键盘导航与 `SkillCard` 场景编译失败 doctest 全部通过；10k 技能虚拟列表滚动性能不退化，本地 `just ci` 通过

---

## UI-07：Windows 125% DPI 视觉矩阵、60fps 滚动实测与文档同步 (#136)

**What to build:** 在 Windows 11 真机 125% DPI 下执行浅/深色 x Mica/Opaque x 1280/1920/2560 全视觉矩阵截图验收，使用 `--perf-report` 与 PresentMon 实测 60 fps Dashboard 滚动与 60 s 空闲 0 帧，完成 `design-atlas` anti-slop 评审，并同步更新 `.trellis/spec/desktop/` 长期契约文档与 `DESIGN.md` Known Gaps。

**Blocked by:** UI-03 (#133), UI-05 (#134), UI-06 (#135)

**Status:** `ready-for-human`

- [ ] 已在 Windows 11 真机 125% DPI 下完成 Settings、Dashboard、Central Skills 在浅/深色 x Mica/Opaque x 1280 / 1920 / 2560 宽度的视觉矩阵核验并留存证据
- [ ] 实测确认 Settings 右侧无大片死白、系统字体选择器可搜索并即时生效、Central 卡片与 Dashboard 首页均达到预期质感与无截断对齐
- [ ] `--perf-report` 与 PresentMon 实测证明 Dashboard 滚动帧时间 `p95 <= 8 ms`、滚动平滑无跳格、60 秒静置空闲帧为 0，且 Central 10k 滚动与搜索指标无回退
- [ ] 完成 `design-atlas` 人工检查项（含浅/深色对比度、键盘焦点环、减动效瞬切与无多余外阴影/光晕）
- [ ] `.trellis/spec/desktop/` 相关契约文档与 `DESIGN.md` Known Gaps 已同步更新，本地 `just ci` 全部通过
