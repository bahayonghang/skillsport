# SkillPort 2.0 工单计划

> 配套 [`spec.md`](spec.md)（决策 D1–D34）与 [`page-inventory.md`](page-inventory.md)。本文件是 GitHub issue 的来源：父 issue（PRD）为 [bahayonghang/skillsport#84](https://github.com/bahayonghang/skillsport/issues/84)，下列每张票是它的子 issue，并设了与「Blocked by」列一致的 GitHub 原生依赖。「Issue」列是对应编号；改动票的范围或依赖时同步更新 issue。
>
> 通用约定（适用于每张票，正文不再重复）：
> - 标签：`gpui-2.0` + `wave-N` + `ready-for-agent` 或 `ready-for-human`；标题格式 `[2.0][Wn] …`。
> - 开工前读 `AGENTS.md`、`DESIGN.md`、相关 `.trellis/spec/<layer>/index.md` 与 spec 对应章节。
> - 完成定义：验收标准逐条有证据；`just ci` 通过；影响 spec §8 指标的票附测量结果；800 行上限；用户可见文字走 i18n；凭据只经 `SecretStore`；更新受影响的文档与 `page-inventory.md` 勾选。
> - W0–W2 期间 1.x Tauri 壳必须保持可构建、行为不变。

## 总览

| ID | 标题 | 标签 | Blocked by | Issue |
| --- | --- | --- | --- | --- |
| W0-01 | Rust 工具链升级到 1.100.0 | agent | — | #85 |
| W0-02 | 建立 Cargo workspace，抽出 skillport-core 与 skillport-cli | agent | W0-01 | #86 |
| W0-03 | core 进度与通知改为 EventSink | agent | W0-02 | #87 |
| W0-04 | OperationRunner：命令策略与操作日志下沉 core | agent | W0-02 | #88 |
| W0-05 | core tokio runtime 与 GPUI 任务桥接契约 | agent | W0-02 | #89 |
| W0-06 | 行走骨架：GPUI 窗口读取 Central 列表并可 NSIS 安装 | agent | W0-03, W0-04, W0-05 | #90 |
| W0-07 | 性能基线与测量工具 | human | W0-06 | #91 |
| W0-08 | 1.1.4 偏好桥接版本（release/1.x） | agent | — | #92 |
| W1-01 | 设计 token、typography 模块与样式 / 对比度门禁 | agent | W0-06 | #93 |
| W1-02 | ui 封装层基础组件与 --gallery 窗口 | agent | W1-01 | #94 |
| W1-03 | 窗口材质、主题与系统设置联动 | agent | W1-01 | #95 |
| W1-04 | 标题栏、侧边栏、导航与页面头 | agent | W1-02, W1-03 | #96 |
| W1-05 | i18n 类型化键生成与语言回退 | agent | W0-06 | #97 |
| W1-06 | 设置模型与偏好读取（含 1.x 迁移键） | agent | W1-05, W0-08 | #98 |
| W1-07 | 单实例、深链与导入意图入口 | agent | W0-06 | #99 |
| W1-08 | 命令面板、全局搜索与快捷键 | agent | W1-04 | #100 |
| W1-09 | 启动流程、恢复视图与首次引导 | agent | W1-04 | #101 |
| W2-01 | SkillCard 与虚拟列表 / 网格 | agent | W1-02 | #102 |
| W2-02 | Dashboard | agent | W1-04 | #103 |
| W2-03 | Central：列表、查询、Facet、保存视图与标签组 | agent | W2-01, W1-04 | #104 |
| W2-04 | Central：安装、卸载、删除、平台管理与清空 | agent | W2-03 | #105 |
| W2-05 | Central：更新中心与仓库同步 | agent | W2-03 | #106 |
| W2-06 | Central：导入导出、存储位置与 AI 标签 | agent | W2-03 | #107 |
| W2-07 | Platform | agent | W2-01, W1-04 | #108 |
| W2-08 | Skill 详情 | agent | W1-04 | #109 |
| W2-09 | Projects 与 Discover | agent | W2-01, W1-04 | #110 |
| W2-10 | Collections | agent | W2-01, W1-04 | #111 |
| W2-11 | Marketplace | agent | W2-01, W1-04 | #112 |
| W2-12 | Skills CLI | agent | W2-01, W1-04 | #113 |
| W2-13 | Rules | agent | W1-04 | #114 |
| W2-14 | Obsidian | agent | W2-01, W1-04 | #115 |
| W2-15 | Operation Logs | agent | W1-04 | #116 |
| W2-16 | Usage | agent | W1-04 | #117 |
| W2-17 | Settings | agent | W1-03, W1-06 | #118 |
| W3-01 | Windows 安装包流水线（NSIS / WiX / ZIP） | agent | W0-06 | #119 |
| W3-02 | macOS 与 Linux 打包（cargo-packager） | agent | W0-06 | #120 |
| W3-03 | 自研 updater 模块与更新界面 | agent | W3-01, W2-17 | #121 |
| W3-04 | Release workflow 改造为 GPUI 产物 | agent | W3-01, W3-02, W3-03 | #122 |
| W3-05 | 发布前本地检查脚本（UIA、帧预算、Mica、DPI） | human | W1-04, W0-07 | #123 |
| W3-06 | 1.x → 2.0 原地升级真机验收 | human | W3-04, W0-08 | #124 |
| W3-07 | 文档与规则迁移 | agent | W2-01 ~ W2-17 | #125 |
| W3-08 | 切换：删除 React / Tauri，收敛 CI，发布 2.0.0 | human | W3-04, W3-05, W3-06, W3-07 | #126 |

「agent」= `ready-for-agent`，「human」= `ready-for-human`。共 42 张票。

---

## W0 行走骨架

### W0-01 Rust 工具链升级到 1.100.0

- **目标**：满足 `gpui-pre-macros` 0.3.16 对 Rust 1.100 的要求（D27），且 1.x 不退化。
- **范围**：`rust-toolchain.toml`；CI / release workflow 与 `scripts/check/doctor.mjs` 中的工具链版本；新版 clippy 告警；`AGENTS.md` 中「Rust 1.98.0」表述。
- **验收**：`rustc --version` 为 1.100.0；`just ci` 通过；`pnpm tauri build` 在 Windows 本地成功；doctor 检查新版本。
- **验证**：本地 `just ci` 输出；Windows 构建日志。

### W0-02 建立 Cargo workspace，抽出 skillport-core 与 skillport-cli

- **目标**：D1 的 workspace 布局；core 不依赖 `tauri*` / `gpui*`。
- **范围**：根 `Cargo.toml` `[workspace]` 与 `[workspace.dependencies]`；`services/`、`db/`、`paths/`、`linker`、`secrets/`、`targets/`、`cli_api/`、`logging`、`fs_util` 等迁入 `crates/skillport-core`；`bin/skillport-cli*` 迁入 `crates/skillport-cli`；`src-tauri` 依赖 core；`sync-version.mjs`、`release-context.mjs`、`build.mjs`、`package.json` 脚本（`build:cli`、`install:cli`、`cli`）、size budget 与 docs 生成脚本中的路径更新；Rust 测试随代码迁移。
- **验收**：`cargo tree -p skillport-core` 与 `-p skillport-cli` 中无 `tauri`；`cargo test --workspace` 通过；`just ci` 通过；1.x 应用功能不变；版本同步覆盖新 manifest（`workspace.package.version`）。
- **验证**：`cargo tree` 输出；`just ci`；1.x 冒烟启动。

### W0-03 core 进度与通知改为 EventSink

- **目标**：D19 / spec §4.4；core 内不再出现 `AppHandle`。
- **范围**：`CoreEvent`（14 个变体）与 `EventSink` trait；central_updates、github_import、ai_provider、portable_bundle、deep_link、skills_cli updates、projects、usage、central_clear、ai tag、migration 的发射点；Tauri 壳实现 `TauriEventSink`，事件名与 payload 与 1.x 完全一致。
- **验收**：`rg "AppHandle|tauri::" crates/skillport-core` 无结果；适配器对 14 个变体的事件名 / payload 映射有单测；前端监听相关 Vitest 全部通过。
- **验证**：grep 结果；`cargo test`；`pnpm test`。

### W0-04 OperationRunner：命令策略与操作日志下沉 core

- **目标**：D19；GPUI 与 Tauri 走同一操作入口，操作日志语义不变。
- **范围**：把 `ipc_registry.rs` 的 227 条 `runtime_only` / `operation(...)` 策略迁成 core 的策略表与 `OperationRunner`；错误分类与脱敏（`ipc_error`、`redaction-policy`）沿用；commands 层残留业务逻辑（`commands/bootstrap.rs:268` 等 5 处直接 sqlx、16 个直接引用 db 的文件）下沉到 service；Tauri commands 改为薄适配。
- **验收**：commands 层无直接 sqlx；同一操作在改造前后写出的操作日志字段一致（对比测试）；`ipcCommandCoverage` 与 IPC codegen 检查通过；`just ci` 通过。
- **验证**：对比测试；`just ci`。

### W0-05 core tokio runtime 与 GPUI 任务桥接契约

- **目标**：D30。
- **范围**：core `runtime` 模块（多线程 tokio，工作线程 `min(4, 逻辑核)`，`spawn` / `spawn_blocking` / 关闭钩子）；替换 `tauri::async_runtime` 用法（如 `fs_util.rs`）；文档化「tokio 依赖的 future 不得在 `cx.spawn` 中直接 await」并给出 desktop 侧适配接口（返回值可被包装为 GPUI `Task`，丢弃即中止）。
- **验收**：core 中无 `tauri::async_runtime`；runtime 的中止与关闭语义有单测；规则写入 `.trellis/spec/backend/`（或新的 desktop spec）。
- **验证**：`cargo test -p skillport-core`。

### W0-06 行走骨架：GPUI 窗口读取 Central 列表并可 NSIS 安装

- **目标**：尽早打通「core → GPUI → 安装包」全链路（D16）。
- **范围**：
  - 新建 `crates/skillport-desktop`（bin 名 `skillport`），精确锁定 gpui-kit 0.13.0 与 `gpui-pre =0.3.16`（D27）。
  - 窗口：Win11 ≥ 22621 用 `MicaBackdrop`，否则 `Opaque`；`RootPlugin` 在 Mica 下透明、不透明时画 `window-bg`。
  - desktop 侧 tokio → GPUI `Task` 桥接；经 `OperationRunner` 读取 Central 列表并用虚拟列表显示名称（无样式要求）。
  - 打包 spike：vendored 1.x 所用 tauri-bundler 版本的 NSIS 模板（注明来源与许可证）打包骨架 exe。
  - 在 0.13 上重新验证 design-atlas 标为 run 的做法：Mica 根插件、`Popover::new(...).shadow_none()` 自绘菜单、flat tooltip、`FontWeight` 400 / 600、`.cached` 标题栏限制，结果写入 `DESIGN.md` Known Gaps。
- **验收**：Windows 11 上安装包可安装、启动、显示真实 Central 数据；前台截图可见 Mica，不透明回退为单色；`cargo test --workspace` 通过；验证结果已记录。
- **验证**：安装与运行截图（注明 track A / B）；DWM 读回值；`cargo metadata` 中 `gpui*` 版本。
- **实施说明**：src-tauri 仍有 `skillport` bin，同一 target 目录下两个同名 bin 会互相覆盖，因此过渡期 bin 名为 `skillport-desktop`，打包脚本 `scripts/release/build-nsis-installer.mjs` 把它安装为 `skillport.exe`；改回 `skillport` 属于 W3-08。spike 只构建独立身份「SkillPort Skeleton」，真实身份安装包属于 W3-01，原地升级验收属于 W3-06（#124）。

### W0-07 性能基线与测量工具（ready-for-human）

- **目标**：D21 / spec §8。
- **范围**：5k / 10k 技能 fixture 数据集生成脚本；在同一台 Windows 11 机器上测 1.x 基线（启动、列表可交互、空闲帧、滚动、搜索、内存、安装包体积），写入 `docs/specs/2.0-gpui/perf-baseline.md`；2.0 侧 `--perf-report` 采集（应用内计时 + 帧计时）与 PresentMon 脚本；报表格式。
- **验收**：基线表完整并注明机器、系统版本、缩放、构建类型；骨架可输出 `--perf-report`；测量步骤可复现。
- **验证**：基线文件；一次骨架测量报告。

### W0-08 1.1.4 偏好桥接版本（release/1.x）

- **目标**：D18 / spec §6.2。
- **范围**（全部在 `release/1.x` 分支）：启动时把 5 个 localStorage 键写入 settings（`ui_language_v2`、`theme_v2`、`central_sidebar_pinned_v2`、`logs_density_v2`、`settings_sections_collapsed_v2`），`settings_policy.rs` 加入允许清单与取值校验；只写新键不删旧键；release-context 祖先校验改为接受 `origin/release/1.x`；版本 1.1.4、CHANGELOG、release notes。
- **验收**：Vitest 覆盖迁移逻辑（含缺失与非法值）；Rust 校验单测；`just ci` 在 `release/1.x` 通过；1.1.4 发布时间早于 2.0.0 正式版至少两周（发布本身由维护者执行）。
- **验证**：测试输出；发布记录。

## W1 外壳

### W1-01 设计 token、typography 模块与样式 / 对比度门禁

- **目标**：`DESIGN.md` 的唯一 Rust 映射（D3、D12、D15）。
- **范围**：`theme/tokens.rs`（17 个规范 role + SkillPort 扩展 token，`light()` / `dark()` / `opaque()`，`Tint` 颜色加 alpha 类型）；`theme/typography.rs`（5 级字号、行高、`tnum`、Windows 字体链与 `FontFallbacks`，`resolve_font` + `get_font_for_id` 校验）；gpui-kit 主题映射（`Theme::update` + `apply_semantic_tokens`，`shadow = false`，`Theme::sync_base`）；`LayoutDirection::Ltr`；`tests/style_guard.rs`；四链对比度测试；一个读取 `DESIGN.md` frontmatter 并与 token 值比对的漂移测试。
- **验收**：token 值与 `DESIGN.md` 一致（漂移测试）；四链对比度全部达标；样式守卫覆盖 spec §9 列出的禁用项；`opaque()` 下所有表面 `alpha == 1.0`。
- **验证**：`cargo test -p skillport-desktop`。

### W1-02 ui 封装层基础组件与 --gallery 窗口

- **目标**：D4、D22；页面只依赖 `ui/`。
- **范围**：Button（主 / 次 / ghost / destructive）、IconButton（必带 tooltip 与可访问名称）、Input / SearchInput、Checkbox、Radio、Switch、Select、Segmented / Tabs、Badge / StatusChip（四种 wash）、flat Tooltip、自绘 Menu（Popover + `shadow_none`，键盘 ↑↓ Enter Space Esc，焦点回到触发器）、Dialog（不透明遮罩）、Sheet / Drawer、Toast、Skeleton、EmptyState、Spinner / ProgressBar、VirtualList 封装；所有状态（default / hover / focus-visible / active / disabled / loading / error）；debug 构建 `--gallery` 窗口逐组件展示；所有交互元素显式 `.id(...)`。
- **验收**：gallery 在浅 / 深 × Mica / 不透明下截图齐全；键盘可达；样式守卫通过（禁止 `.dropdown_menu(`、`Button::tooltip("…")`）。
- **验证**：gallery 截图；交互测试。

### W1-03 窗口材质、主题与系统设置联动

- **目标**：D13、`DESIGN.md`「Theme & Material Settings」。
- **范围**：R1 判定纯函数（高对比度、应用内 solid、跟随系统且透明效果关闭、build < 22621、mica / mica_alt）；`DWMWA_USE_IMMERSIVE_DARK_MODE` 四时机同步；`SPI_GETHIGHCONTRAST`、`SPI_GETCLIENTAREAANIMATION`、`UISettings.AdvancedEffectsEnabled` 查询与 `WM_SETTINGCHANGE` / 窗口激活重读；运行时 Mica → 不透明切换（根节点实心 + `opaque()` token）；`AppearanceModel`；读取 `theme_v2` / `backdrop`，兼容 `window_material_v1`。
- **验收**：R1 判定全分支单测；浅 / 深 × Mica / Mica Alt / 纯色切换无需重启；固定主题时系统切换明暗不改变 Mica 色调；减动效开启时动画直达终态。
- **验证**：单测；track B 前台截图与 DWM 读回。

### W1-04 标题栏、侧边栏、导航与页面头

- **目标**：D10、`DESIGN.md`「App Shell」「Sidebar」。
- **范围**：40 px 标题栏（`WindowControlArea` 拖拽 / 按钮、Snap Layouts、不 `.cached`）；目标切换器（Local / SSH / WSL + 可达性）；侧边栏三组导航 + 平台 / 项目分区（计数、隐藏空平台、Universal 成组、排序、置顶、扫描指示）、可调宽 200–320、< 760 px 收起、`Ctrl+B`、状态持久化；路由枚举与导航历史（`Alt+Left`）；页面头 + 命令条组件（按内容区实测宽度逐级降级）。
- **验收**：`WM_NCHITTEST` 返回预期码（拖拽、最小化、最大化、关闭）；侧边栏所有状态有交互测试；收起态保留可访问名称与 tooltip；每个入口图标唯一。
- **验证**：交互测试；UIA 快照；截图。

### W1-05 i18n 类型化键生成与语言回退

- **目标**：D20。
- **范围**：`build.rs` 读取 `src/i18n/locales/{en,zh}.json`（切换前保持唯一来源，W3-08 迁入 desktop crate），生成类型化键访问函数；支持 `{{var}}` 插值与 `_one` / `_other` 复数后缀；运行时切换语言；缺省跟随系统语言（非 zh / en 用 en）；en / zh 键集合一致的测试。
- **验收**：引用不存在的键编译失败；插值与复数单测；键一致测试接入 `just ci`。
- **验证**：`cargo test`；一个故意写错键的编译失败示例记录在 PR 说明中。

### W1-06 设置模型与偏好读取（含 1.x 迁移键）

- **目标**：D12、D18。
- **范围**：`SettingsModel`（`get_setting` / `set_setting` 经 `OperationRunner`）；读取 W0-08 写入的 5 个 v2 键并按 spec §6.2 缺省；字体偏好（系统 / 自定义字体族 / 回退字体 / 缩放 80%–150%，`ui_font_v3` 预设映射为 `system`，`font_scale_v1` 直接读取）；偏好变化即时生效。
- **验收**：每个键的「存在 / 缺失 / 非法值」三种情况有单测；字体缩放改变 rem 后布局无截断。
- **验证**：单测；缩放 80% / 150% 截图。

### W1-07 单实例、深链与导入意图入口

- **目标**：D31。
- **范围**：`CreateMutexW` + 命名管道（`interprocess` 2.4）转发参数与 URL，唤起已有窗口（迁移 `force_windows_foreground`）；冷启动与运行中两条 `skillport://` 路径进入 `ImportIntentModel`；启动时自检 `HKCU\Software\Classes\skillport` 并修复；macOS `on_open_urls`、Linux 参数解析。
- **验收**：二次启动不出现第二个窗口且参数被转发；两条深链路径都能打开导入流程；注册表缺失时自动修复。
- **验证**：手动步骤记录 + 单测（参数解析、URL 校验）。

### W1-08 命令面板、全局搜索与快捷键

- **目标**：D2（命令面板与快捷键对齐）。
- **范围**：`Ctrl+K` 命令面板（导航、Central 动作，对应 1.x `centralPaletteActions`）；全局搜索（技能、平台、项目），后台线程 + 防抖；快捷键注册表与快捷键面板（对应 `shortcutRegistry`、`ShortcutsSheet`）。
- **验收**：10k 技能下搜索 p95 ≤ 50 ms；全部动作键盘可达；快捷键无冲突检测测试。
- **验证**：交互测试；`--perf-report`。

### W1-09 启动流程、恢复视图与首次引导

- **目标**：D17（外壳先画）、对齐 1.x `StartupGate` / `StartupRecoveryView`。
- **范围**：首帧只画外壳与骨架，`StartupCoordinator` 与恢复流程在后台；恢复视图；迁移进度（`MigrationProgress`）；首次引导；外部变更监视触发刷新。
- **验收**：冷启动 → 外壳首帧 ≤ 350 ms（release）；恢复态可操作；引导可跳过且可在设置中重新打开。
- **验证**：`--perf-report`；交互测试。

## W2 页面

每张页面票的共同验收：`page-inventory.md` 对应条目全部勾选；视觉符合 `DESIGN.md`；浅 / 深 × Mica / 不透明截图；交互测试覆盖主流程；视图模型纯函数复用并迁移 1.x 对应 `*ViewModel.ts` / `*Bindings.ts` 的测试用例；影响性能指标时附 `--perf-report`。

### W2-01 SkillCard 与虚拟列表 / 网格

- **范围**：单一 `SkillCard`，场景 enum（central / platform / project / marketplace / skills-cli / collection），只暴露各场景合法字段与操作；List（40 px）/ Grid（112 px，最小宽 260 px）两种呈现；平台安装点、状态徽章、标签 +N、悬停 / 聚焦才显示的操作区（预留宽度不跳动）；连续多选左缘竖条拼接；每页记住呈现选择；骨架行。
- **额外验收**：10k 行滚动 p95 ≤ 8 ms；场景 enum 的非法字段组合无法编译。

### W2-02 Dashboard

- **范围**：见 `page-inventory.md`「Dashboard」；活动图用 gpui-component chart，绘图区不透明。

### W2-03 Central：列表、查询、Facet、保存视图与标签组

- **范围**：见 `page-inventory.md`「W2-03」；查询语法解析为纯函数并迁移 1.x 测试。
- **额外验收**：5k 技能列表可交互 ≤ 800 ms。

### W2-04 Central：安装、卸载、删除、平台管理与清空

- **范围**：见 `page-inventory.md`「W2-04」；沿用 Central mutation lock 与 `ensure_centralized`；清空进度用 `CentralClearProgress`。

### W2-05 Central：更新中心与仓库同步

- **范围**：见 `page-inventory.md`「W2-05」；三个更新相关进度事件在前台合并处理。

### W2-06 Central：导入导出、存储位置与 AI 标签

- **范围**：见 `page-inventory.md`「W2-06」；文件选择用 `prompt_for_paths` / `prompt_for_new_path`；portable bundle 不含凭据。

### W2-07 Platform

- **范围**：见 `page-inventory.md`「Platform」；遵循平台分组与来源分类契约。

### W2-08 Skill 详情

- **范围**：见 `page-inventory.md`「Skill 详情」；`TextView::markdown` 按内容哈希缓存；原文视图用只读编辑器（tree-sitter markdown / yaml 高亮）；AI 解释流式渲染。

### W2-09 Projects 与 Discover

- **范围**：见 `page-inventory.md`「Projects」；扫描结果增量推送，不阻塞页面。

### W2-10 Collections

- **范围**：见 `page-inventory.md`「Collections」。

### W2-11 Marketplace

- **范围**：见 `page-inventory.md`「Marketplace」；默认网格；GitHub 导入沿用预览快照令牌契约与鉴权重试。

### W2-12 Skills CLI

- **范围**：见 `page-inventory.md`「Skills CLI」；仅 Local 目标；所有权以 Skills CLI lock 为准（`CONTEXT.md`）。

### W2-13 Rules

- **范围**：见 `page-inventory.md`「Rules」；编辑器用 gpui-component 编辑器，可调宽分栏。

### W2-14 Obsidian

- **范围**：见 `page-inventory.md`「Obsidian」。

### W2-15 Operation Logs

- **范围**：见 `page-inventory.md`「Operation Logs」；日志列表虚拟化；密度读 `logs_density_v2`。

### W2-16 Usage

- **范围**：见 `page-inventory.md`「Usage」；热力图自绘 canvas（色阶 + 数值 tooltip，不只靠颜色）；用量表虚拟化。

### W2-17 Settings

- **范围**：见 `page-inventory.md`「Settings」；两栏布局（232 px 分类 + 980 px 详情）、64 px 设置卡片与整行展开器、实时搜索跳转并高亮到展开器内部；材质选项按系统能力显示。

## W3 交付

### W3-01 Windows 安装包流水线（NSIS / WiX / ZIP）

- **目标**：D28 / spec §6.3、§7。
- **范围**：把 W0-06 的打包 spike 产品化：`packaging/windows/` 存放 vendored NSIS / WiX 模板（来源、版本、许可证）；逐项核对并在 spec 中记录 1.x 的安装目录、卸载注册表键、产品名、`/P /S /UPDATE /R /ARGS` 处理与 MSI `upgradeCode`；安装 / 升级时删除 `EBWebView` 数据目录、注册 `skillport://`；ZIP 便携版；产物命名与 `release-artifacts.mjs` 一致。
- **验收**：在装有 1.1.4 的机器上运行 2.0 NSIS 覆盖安装后只有一个安装项、`~/.skillsmanage` 未变；MSI 同理；`windows-installer-smoke.ps1` 改造后通过。
- **验证**：安装前后注册表与目录快照。

### W3-02 macOS 与 Linux 打包（cargo-packager）

- **范围**：`.app` / `.dmg`（universal）、`.deb` / `.rpm` / `.AppImage`（x86_64 / arm64）；`Info.plist` URL scheme、`.desktop` MimeType 与 metainfo；产物命名不变。
- **验收**：CI 产物生成；各平台冒烟启动（无需视觉验收）。
- **实施说明**：cargo-packager 0.11.8 没有 rpm 格式，`.rpm` 由 cargo-generate-rpm 0.21.1 生成；两者版本由 `build-unix-artifacts.mjs` 的 `TOOL_VERSIONS` 固定并在打包前校验。本地（Windows）只能静态验证；CI 产物与冒烟启动交给 W3-04。

### W3-03 自研 updater 模块与更新界面

- **范围**：spec §7.3；解析 Tauri v2 `latest.json`；semver 比较；`minisign-verify` + 发布时注入的公钥；下载进度与失败原因；Windows 以 `/P /UPDATE /R` 运行安装包后退出；macOS / Linux 提示并打开下载页；设置页「更新」分区与标题栏提示。
- **验收**：签名错误、版本不新、网络失败、下载中断都有单测与明确提示；用测试签名的本地 `latest.json` 完成一次端到端升级。

### W3-04 Release workflow 改造为 GPUI 产物

- **W3-03 交接**：编译 Windows x64 的 `skillport-desktop` 前注入 `TAURI_UPDATER_PUBLIC_KEY`，沿用 Tauri 的 Base64 包装公钥。运行时不读环境变量换钥。保留最终 NSIS 的独立验签，隔离演练见 [Windows 打包说明](../../../packaging/windows/README.md#app-updates)。

- **范围**：`.github/workflows/release-desktop.yml` 改为构建 desktop crate 并调用 W3-01 / W3-02 的打包；保持签名顺序 Authenticode → `.sig`（`npx @tauri-apps/cli signer sign`）→ `generate-latest-json.mjs`；`release-context.mjs` 的版本来源与 Tauri 壳闸门随之调整；release / signing / artifacts 相关脚本与测试更新；`updater-staging-smoke` 改造。
- **W3-01 交接**：分别执行 `cargo build -p skillport-desktop --release --locked` 和 `cargo build -p skillport-cli --release --locked`，将两个 exe 通过 `--binary` 和 `--cli-binary` 传给 `scripts/release/build-windows-artifacts.mjs`。Authenticode 是否覆盖 `skillport-cli.exe` 需按 1.x 的签名范围核对（W3-01 未核对）。
- **验收**：rehearsal 模式完整跑通并产出全部产物；NSIS、`.sig`、`latest.json`、MSI、ZIP 版本与哈希一致。
- **W3-02 交接**：macOS / Linux 分别运行 `cargo build -p skillport-desktop --release --locked` 和 `cargo build -p skillport-cli --release --locked`（macOS 两个 Apple target 都要各执行两条命令）后运行 `node scripts/release/build-unix-artifacts.mjs --platform macos` 或 `--platform linux --arch x86_64|arm64`，产物直接用发布名写入 `--out`；runner 先 `cargo install --locked cargo-packager --version 0.11.8`（Linux 另装 `cargo-generate-rpm --version 0.21.1`）；Linux apt 依赖换成 `ci.yml` linux lane 中的 GPUI 一组（`libxkbcommon-dev`、`libxkbcommon-x11-dev`、`libwayland-dev`、`libx11-xcb-dev`、`libfontconfig1-dev`、`libfreetype6-dev`）加 `build-essential`、`pkg-config`、`libssl-dev`，保留 `libfuse2`、`file`（AppImage）；WebKitGTK 一组可删。AppImage 打包时 cargo-packager 从 GitHub 下载 linuxdeploy / AppRun（其中 linuxdeploy-plugin-appimage 是 `continuous`，未固定）。冒烟步骤见 W3-02 报告。

### W3-05 发布前本地检查脚本（ready-for-human）

- **目标**：D33 / spec §9 第 4 层。
- **范围**：一个脚本串起：隔离 app data 启动、UIA 快照与基线比对、PresentMon 空闲帧与性能基准（`--perf-report`）、track B 前台 Mica 截图与 DWM 读回、125% / 150% 截图、减动效与高对比度各看一次；输出报告目录。
- **验收**：在一台 Windows 11 真机上跑通并产出报告；步骤写入 `docs/agents/build-and-test.md`。

### W3-06 1.x → 2.0 原地升级真机验收（ready-for-human）

- **范围**：在 Windows 11 真机安装 1.1.4（NSIS 与 MSI 各一次），配置偏好与数据，经 1.x updater 指向 2.0 rehearsal 产物的 `latest.json` 自动升级；检查安装项唯一、快捷方式、深链、偏好、数据库、凭据、Central 与平台链接。
- **验收**：检查表全部通过并附截图；失败项回到对应票修复。

### W3-07 文档与规则迁移

- **范围**：spec §11 全部条目：`AGENTS.md` 持久规则、`code_map.md`、`CONTEXT.md`、`README.md` / `README_CN.md`（2.0 外观与安装说明）、`.trellis/spec/frontend/` → `.trellis/spec/desktop/`、`docs/agents/build-and-test.md`、`docs/agents/git-and-release.md`、`docs:gen` 只保留 schema 表。
- **验收**：文档中不再把 React / Tauri 描述为现行实现；`pnpm docs:build` 通过；README 中英一致。

### W3-08 切换：删除 React / Tauri，收敛 CI，发布 2.0.0（ready-for-human）

- **范围**：删除 `src/`、`src-tauri/` 壳、`index.html`、vite / vitest / eslint / tsc / React 相关依赖与配置；locales 迁入 desktop crate；`just ci` 收敛为 spec §10 的 Rust 为主流程；删除 IPC 字典与 `ipc:codegen`；desktop bin 由 `skillport-desktop` 改名为 `skillport` 并移除 entrypoint 检查中的过渡规则；移除 release-context 的 Tauri 壳闸门；契约测试按 spec §9 处置完毕；正式发布 2.0.0（维护者执行）。
- **W3-07 交接**：`pnpm docs:gen` 和 `docs:gen:check` 仅处理 schema。切换时移除 `docs:ipc`、`docs:ipc:check` 及其 CI、站点和测试引用，保留只读 schema 校验与站点构建。同步移除 desktop 下的 `compatibility.md` 和 1.x 专用说明。
- **W2-11 交接**：删除 `src/` 前，将两套壳共享的 `src/data/marketplace.json` 与 locales 一起迁入 desktop crate，同步更新 `crates/skillport-desktop/src/views/marketplace.rs` 的 `include_str!` 路径。重跑 `cargo test -p skillport-desktop --test marketplace_page`，确认推荐与官方源目录仍可离线浏览。
- **W3-01 交接**：`src-tauri/icons/icon.ico` 仍被 `packaging/windows/{skillport,smoke-identity}.json` 与 `crates/skillport-desktop/build-support/windows_resources.rs` 引用，删除 `src-tauri/` 前先迁走；`windowsPackaging.test.ts` 中与 `tauri.conf.json` 的一致性用例随之删除（键值已记录在 spec §6.3）。
- **验收**：`just ci` 通过；rehearsal 与 W3-05、W3-06 报告齐全；2.0.0 发布后 `latest.json` 指向 2.0 NSIS；`release/1.x` 后续发布按 `docs/agents/git-and-release.md` 关闭 latest。
- **W3-02 交接**：`packaging/macos/cargo-packager.json` 与 `packaging/linux/cargo-packager.json` 引用 `src-tauri/icons/`（`icon.icns` 与 4 个 PNG），删除 `src-tauri/` 前先迁走；bin 改名为 `skillport` 后 `build-unix-artifacts.mjs` 的 `BINARIES` 暂存改名随之去掉；`unixPackaging.test.ts` 中与 `tauri.conf.json` 的一致性断言改为字面值。
