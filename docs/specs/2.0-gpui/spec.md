# SkillPort 2.0：GPUI 原生重写规格

> 状态：已确认，待实施（2026-12-08）
> 决策来源：2026-12-08 grilling 会话，共 34 项决策（下文 D1–D34），用户逐轮确认。
> 配套文档：[`DESIGN.md`](../../../DESIGN.md)（设计契约）· [`page-inventory.md`](page-inventory.md)（页面对齐清单）· [`tickets.md`](tickets.md)（工单计划）
> 适用分支：`dev`（2.0 开发线）。1.x 维护线为 `release/1.x`。

## 1. 背景

SkillPort 1.x 是 Tauri v2 + React 19 应用：

- 前端约 9.3 万行 TS/TSX（233 个 TSX、13 个页面路由、约 1.2 万行 Zustand store），通过 `src/lib/ipc/invoke.ts` 调用 227 个 `#[tauri::command]`，前端监听 14 个 Rust 事件。
- 后端约 18 万行 Rust。业务逻辑基本在 `services/` 与 `db/`，`cli_api/`（5,712 行）已能在不依赖 Tauri 的情况下复用服务层；但 central_updates、github_import、ai_provider、portable_bundle、deep_link 等服务仍以 `Option<&AppHandle>` 推送进度，`skillport_lib` 无条件依赖 `tauri`。
- 视觉为「轻盈毛玻璃」（CSS `backdrop-filter` + 渐变 canvas），存档于 [`docs/design/DESIGN-1.x-light-glass.md`](../../design/DESIGN-1.x-light-glass.md)。

2.0 用 GPUI（Zed 的 Rust 原生 UI 框架）重写界面，保留并整理 Rust 后端，换用原生玻璃设计语言，并系统性地优化排版、卡片、侧边栏与性能。

## 2. 目标与非目标

### 目标

1. **功能全量对齐**：13 个路由、全局搜索 / 命令面板、快捷键、首次引导全部在 GPUI 中实现，重度用户无功能倒退（D2）。
2. **原生玻璃外观**：Windows 11 Mica / Mica Alt + 不透明降级，按 `DESIGN.md` 重做外壳、侧边栏、技能列表与卡片、排版（D3、D10–D13）。
3. **性能可度量地提升**：满足 §8 的预算，并在结构上消除 WebView 带来的启动、内存与滚动开销（D17、D21）。
4. **零数据迁移、可原地升级**：沿用应用标识、数据目录、数据库、凭据与设置键，1.x 用户经现有 updater 直接升级到 2.0（D6、D18）。
5. **可维护的分层**：Cargo workspace 拆分出不依赖 UI 的 `skillport-core`，CLI 与桌面端共享（D1、D19）。

### 非目标（2.0 不做）

- OLED 纯黑主题、Acrylic、HyperGlass、macOS vibrancy（延后，见 §14）。
- 新功能：2.0 只做对齐与体验优化，不新增业务能力。
- 浏览器演示模式、IPC fixture（删除，D22）。
- 在 GPUI 中模拟元素级背景模糊或渐变光斑。

## 3. 决策记录

| ID | 主题 | 决策 |
| --- | --- | --- |
| D1 | 迁移架构 | Cargo workspace：`crates/skillport-core`（services / db / paths / linker / cli_api，无 tauri 依赖）、`crates/skillport-cli`、`crates/skillport-desktop`（GPUI）。切换完成后删除 `src/` 与 Tauri 壳。 |
| D2 | 范围 | 全量对齐 13 个路由 + 命令面板 + 快捷键 + 首次引导后才发 2.0.0 正式版；按阶段排序，每阶段可独立验收。 |
| D3 | 视觉 | `style:native-glass` + emerald 主色 + 薰衣草辅助语义色；Win11 ≥ 22621 用 Mica，其余不透明；4/6/8 px 圆角，卡片无阴影，菜单 / tooltip 自绘。 |
| D4 | 组件库 | gpui-component（gpui-kit 系列），锁精确版本；项目自己的 `ui` 封装层，页面不直接引用库组件；菜单与 tooltip 自绘。 |
| D5 | 平台 | Windows x64 为第一验收面；macOS、Linux 继续构建发布，2.0 一律不透明主题。 |
| D6 | 兼容 | 沿用 `com.bahayonghang.skillport`、数据目录 `~/.skillsmanage`、SQLite（只向前迁移）、keyring、Central 路径与设置键；1.x 可经 updater 原地升级。 |
| D7 | 交付载体 | spec 在 `docs/specs/2.0-gpui/`；GitHub 父 issue（PRD）链接 spec，tickets 为子 issue，带标签与 `Blocked by`。 |
| D8 | 版本 | 本次在 `dev` 提升到 2.0.0；release-context 加发布闸：仍是 Tauri 壳时禁止发布 2.x。 |
| D9 | 本次交付 | 只交付 DESIGN.md、spec、tickets、版本提升；不写 GPUI 代码。 |
| D10 | 外壳与侧边栏 | 40 px 自绘标题栏；232 px 侧边栏（200–320 可调，< 760 px 收为 52 px）；入口分「库 / 来源 / 洞察」三组 + 平台、项目两个可折叠分区；3 px 左缘选中竖条；数量用等宽数字。 |
| D11 | 卡片 | 默认 40 px 虚拟列表，可切 112 px 网格卡片；Marketplace 默认网格；单一 `SkillCard` + 场景 enum；密度从 3 档减为 List / Grid。 |
| D12 | 排版 | 系统字体（Segoe UI Variable / YaHei UI / Cascadia Mono），字号 12/13/15/20/24，字重 400/600，全局 `tnum`，不内嵌字体；字体偏好简化为 系统 / 自定义 + 回退 + 缩放。 |
| D13 | 主题与材质 | 主题 跟随系统 / 浅 / 深；材质 Mica / Mica Alt / 纯色；高对比度、关闭透明、Win10、macOS、Linux 强制不透明；`window_material_v1` → `backdrop`（`off` → `solid`）。 |
| D14 | 状态架构 | 每个 Zustand store 对应一个 GPUI `Entity` 领域模型；视图不直接调用服务；筛选、排序、分组为纯 Rust 函数。 |
| D15 | 测试 | 纯 Rust 视图模型单测 + `#[gpui::test]` 交互测试 + 样式守卫 / 四链对比度 / 空闲帧门禁 + Windows UIA 冒烟；契约测试逐条改写为 Rust 门禁。 |
| D16 | 工单切分 | W0 行走骨架 → W1 外壳 → W2 页面 → W3 交付；每张票有验收标准、验证方式与依赖。 |
| D17 | 性能结构 | 全虚拟化、后台线程防抖搜索、增量扫描推送、空闲零 notify、Markdown 按哈希缓存、外壳先画数据后到。 |
| D18 | 偏好迁移 | 先发 1.1.4 桥接版（release/1.x）把 localStorage 中的偏好写入 SQLite settings（核对后为 5 个键，见 §6.2）；2.0 缺省回退；1.1.4 至少早于 2.0 正式版两周。 |
| D19 | 操作日志与事件 | `ipc_registry` 的 227 条策略收进 core 的 `OperationRunner`；14 个事件改为 `EventSink`；commands 层残留的业务逻辑（含 5 处直接 sqlx）下沉 core。 |
| D20 | i18n | 现有 `en.json` / `zh.json` 为唯一来源；`build.rs` 生成类型化键访问；保留 i18next 插值与复数语义；en/zh 键一致契约测试；回退语言跟随系统。 |
| D21 | 性能预算 | 见 §8；W0 先测 1.x 基线，超预算不得关票。 |
| D22 | 开发辅助 | 删除浏览器演示模式与 IPC fixture；`/__primitives` 改为 debug 构建的 `--gallery` 窗口；修正 README 过时的 V1 布局说明。 |
| D23 | 工具链 | Node / pnpm 只保留给文档站与 release / 检查脚本；`just ci` 以 Rust 为主（fmt、clippy、test、样式与对比度门禁、800 行上限、i18n 一致、版本同步、文档构建）。 |
| D24 | 生成文档 | 删除 IPC 字典生成器与 `ipc:codegen`；保留 schema 表生成；AGENTS 规则改为「改 `db/schema` 后跑 `docs:gen`」。 |
| D25 | tickets 规范 | 中文正文，标题 `[2.0][Wn] …`；标签 `gpui-2.0`、`wave-0`…`wave-3`、`ready-for-agent` / `ready-for-human`、`needs-triage`。 |
| D26 | 1.x 维护 | 2026-12-08 从 `dev@f5f35c1a`（1.1.3）切出 `release/1.x`；1.1.4 桥接与严重 / 安全修复从该分支发布；2.0 正式版后 3 个月停止维护。 |
| D27 | 引擎版本 | 官方 `gpui =0.3.0` + gpui-kit v1.1.0（2.7 起；2.0 至 2.6 为 gpui-kit v0.13.0 + `gpui-pre =0.3.16`），全部 `gpui*` 精确锁定；Rust 1.98.0 → 1.100.0；每个新版本开工时检查一次上游版本，需要时单独开票升级，不在开发途中变动。 |
| D28 | Windows 安装包 | vendored 1.x 所用 tauri-bundler 版本的 NSIS / WiX 模板，makensis / WiX 直接打包 GPUI exe，保证安装目录、卸载注册表键、`/P /UPDATE /R /ARGS` 处理与 MSI `upgradeCode` 不变；macOS / Linux 用 cargo-packager（`.rpm` 用 cargo-generate-rpm，cargo-packager 0.11.8 没有 rpm 格式）；继续发布 NSIS / MSI / ZIP。 |
| D29 | 更新器 | 自研 `updater` 模块：读同一份 Tauri 格式 `latest.json`，`minisign-verify` + 同一公钥验签，静默运行 NSIS；CI 只用 `tauri signer sign`（npx）；签名顺序 Authenticode → `.sig` → `latest.json` 不变。 |
| D30 | tokio 桥接 | core 拥有独立的多线程 tokio runtime；desktop 提供把 tokio 任务包成 GPUI `Task` 的薄适配层（丢弃即中止）；tokio 依赖的 future 不得在 `cx.spawn` 中直接 await。 |
| D31 | 单实例与深链 | `CreateMutexW` + 命名管道（`interprocess` 2.4）转发参数；`skillport://` 由安装包写 `HKCU\Software\Classes` 并在启动时自检；macOS `Info.plist` + `on_open_urls`；Linux `.desktop` MimeType；进入现有 import-intent 流程。 |
| D32 | 内容渲染 | `TextView::markdown`（按内容哈希缓存）；只读原文与 Rules 编辑器用 gpui-component 编辑器（tree-sitter 高亮 markdown / yaml）；柱状 / 折线图用 gpui-component chart，热力图自绘 canvas；文件选择与打开链接用 GPUI 内置能力。 |
| D33 | CI 与人工 | CI 跑单测、`#[gpui::test]`、样式与对比度门禁；UIA 快照、帧预算、Mica 截图、125% / 150% 截图做成发布前本地检查（`ready-for-human`）。 |
| D34 | 设计文件 | 根目录 `DESIGN.md` 为唯一设计契约（原生玻璃）；1.x 契约存档 `docs/design/DESIGN-1.x-light-glass.md`；`PRODUCT.md` 品牌描述同步更新；README 与 `.trellis/spec/frontend/` 留到切换票处理。 |

## 4. 目标架构

### 4.1 Workspace 布局

```text
Cargo.toml                    # [workspace]，统一 [workspace.dependencies]
rust-toolchain.toml           # 1.100.0
crates/
  skillport-core/             # 领域核心：services、db、paths、linker、secrets、targets、
                              # operation log、OperationRunner、EventSink、runtime
  skillport-cli/              # clap CLI（原 src-tauri/src/bin/skillport-cli.rs + cli_api 入口）
  skillport-desktop/          # GPUI 桌面端（最终 bin 名 skillport → skillport.exe；src-tauri 仍占用
                              # skillport bin 期间为 skillport-desktop，打包时安装为 skillport.exe，W3-08 改回）
    build.rs                  # i18n 类型化键生成
    locales/{en,zh}.json      # W3-08 由 src/i18n/locales 迁入；此前 build.rs 直接读取 src/i18n/locales
    src/
      main.rs / app.rs        # 启动、单实例、深链、窗口
      theme/                  # 唯一 token 模块 + typography 模块（DESIGN.md 映射）
      ui/                     # 项目封装的基础组件（包 gpui-component）
      shell/                  # 标题栏、侧边栏、页面头、命令条、命令面板
      models/                 # 领域 Entity（对应 1.x store）
      views/                  # 纯 Rust 视图模型（筛选、排序、分组）
      pages/                  # 13 个页面
      platform/               # Windows 材质、DWM 同步、系统设置查询、单实例、协议注册
      bridge.rs               # tokio → GPUI Task 适配
      updater/                # latest.json + minisign + 安装
      gallery.rs              # debug 构建 --gallery 窗口
packaging/
  windows/                    # vendored NSIS / WiX 模板（来源与许可证注明）
  macos/ linux/               # cargo-packager 配置
src-tauri/ src/               # 1.x 壳与 React 前端，切换票（W3-08）中删除
```

- `skillport-core` 不得依赖 `tauri*`、`gpui*`。依赖方向：`desktop → core`，`cli → core`。
- 800 行文件上限继续适用于所有 crate 的生产代码。

### 4.2 core 边界

| 组件 | 职责 | 来源 |
| --- | --- | --- |
| `services/*`、`db/*`、`paths/*`、`linker`、`secrets`、`targets` | 原样迁入，去掉 `AppHandle` 参数 | `src-tauri/src/` |
| `OperationRunner` | 每个对外操作的统一入口：按策略表（原 `ipc_registry.rs` 的 `runtime_only` / `operation(...)`）写操作日志、做错误分类与脱敏，调用对应服务 | `ipc_registry.rs`、`commands/*` |
| `EventSink` | 进度与通知的唯一出口：`trait EventSink: Send + Sync { fn emit(&self, event: CoreEvent); }`；`CoreEvent` 覆盖 §4.4 的 14 个 1.x 事件（`skill:explanation:*` 拆为 3 个变体，共 16 个变体）；需要感知投递失败的调用方（导入意图队列）用带默认实现的 `try_emit` | `.emit(...)` 调用点 |
| `runtime` | 进程内唯一的多线程 tokio runtime（工作线程数 `min(4, 逻辑核)`），提供 `spawn` / `spawn_blocking` 与关闭钩子 | `tauri::async_runtime` |
| `startup` | `StartupCoordinator`、待处理操作恢复、目标配置恢复、PAT / AI key 迁移、旧 Central 迁移 | `lib.rs` `install_ready_state` |

commands 层残留的业务逻辑（如 `commands/bootstrap.rs:268` 的直接 `sqlx::query`，非测试 `commands/` 中 5 处直接 sqlx、16 个直接引用 `db` / `sqlx` 的文件）全部下沉到对应 service。W0 期间 Tauri 壳改为调用 `OperationRunner` 的薄适配，保证 1.x 行为不变、`just ci` 持续通过。

### 4.3 desktop 状态模型

- 每个领域一个 `Entity<…Model>`，由 App 持有并注入页面；视图 `cx.observe` 模型。模型方法内部经 `bridge` 调用 `OperationRunner`，结果回到前台线程更新状态并 `cx.notify()`。
- 视图不得直接调用 core 服务（对应 1.x「组件不直接 `invoke()`」）。
- 1.x store → 2.0 model 对应（首批）：`platformStore` → `PlatformModel`；`centralSkillsStore.*` → `CentralModel`（list / install / metadata / update / portability / clear 子模块）；`updateCenterStore` → `UpdateCenterModel`；`targetStore` → `TargetModel`；`projectsStore` → `ProjectsModel`；`collectionStore` → `CollectionsModel`；`marketplaceStore.*` → `MarketplaceModel`；`skillsCliStore.*` → `SkillsCliModel`；`rulesStore` → `RulesModel`；`usageStore` → `UsageModel`；`settingsStore.*` → `SettingsModel`；`skillDetailStore` → `SkillDetailModel`；`importIntentStore` → `ImportIntentModel`；`themeStore` + `windowMaterialStore` → `AppearanceModel`；`appUpdateStore` → `UpdaterModel`。
- 1.x `src/pages/*ViewModel.ts` / `*Bindings.ts` 中的纯计算迁为 `views/` 下的纯函数，单元测试不依赖 GPUI。

### 4.4 事件映射

| 1.x 事件 | `CoreEvent` 变体 | 2.0 消费者 |
| --- | --- | --- |
| `system://migration-progress` | `MigrationProgress` | 启动外壳 |
| `project:scanned` | `ProjectScanned` | `ProjectsModel`、侧边栏 |
| `central://clear-progress` | `CentralClearProgress` | `CentralModel` |
| `central://ai-tag-progress` | `AiTagProgress` | `CentralModel` |
| `central://skill-update-progress` | `SkillUpdateProgress` | `CentralModel` |
| `central://update-center-job-progress` | `UpdateCenterJobProgress` | `UpdateCenterModel` |
| `central://skill-update-inventory-progress` | `UpdateInventoryProgress` | `UpdateCenterModel` |
| `central://portable-bundle-progress` | `PortableBundleProgress` | `CentralModel` |
| `skills-cli://update-progress` | `SkillsCliUpdateProgress` | `SkillsCliModel` |
| `github-import:progress` | `GithubImportProgress` | `MarketplaceModel` |
| `skillport://import-intent` | `ImportIntent` | `ImportIntentModel` |
| `skill:explanation:{chunk,complete,error}` | `ExplanationChunk` / `Complete` / `Error` | `SkillDetailModel` |
| `usage://scan-completed` | `UsageScanCompleted` | `UsageModel` |
| `usage://target-changed` | `UsageTargetChanged` | `UsageModel` |

desktop 的 `EventSink` 实现把事件投进一个 channel，前台任务按变体分发到对应 Entity；高频进度事件在前台合并（每帧最多处理一次同类进度），避免逐条 `cx.notify()`。

### 4.5 Tauri 能力替换

| 1.x 能力 | 2.0 替换 |
| --- | --- |
| `tauri-plugin-dialog`（6 处 open / save） | GPUI `prompt_for_paths` / `prompt_for_new_path` |
| `tauri-plugin-shell` open | GPUI `cx.open_url` / `reveal_path` |
| `tauri-plugin-updater` + `process` relaunch | 自研 `updater` 模块（§7.3） |
| `tauri-plugin-deep-link` + `single-instance` | `CreateMutexW` + 命名管道 + 注册表协议（D31） |
| `tauri-plugin-sql` | 删除（前端从未使用；数据库只由 Rust 访问） |
| `window_vibrancy` Mica | GPUI `WindowBackgroundAppearance::MicaBackdrop` / `MicaAltBackdrop` + 应用侧 R1 判定 |
| `force_windows_foreground` | 原样迁入 `platform/`，单实例唤起时调用 |
| `tauri::async_runtime::spawn_blocking`（`fs_util.rs`） | core `runtime::spawn_blocking` |
| react-markdown + remark-gfm | `TextView::markdown` |
| cmdk | 自建命令面板（`shell/`） |
| sonner | 自绘不透明 toast（`ui/`） |
| 虚拟列表 / 网格（`ui/virtualized-*`） | gpui-component `VirtualList` / `DataTable` |

## 5. 界面规格

视觉与交互的唯一依据是根目录 `DESIGN.md`（「App Shell」「Sidebar」「Skill List & Cards」「Theme & Material Settings」「Motion」与「SkillPort 扩展 token」各节）。要点：

- **外壳**：40 px 自绘标题栏（侧栏收起、标识、目标切换器、`Ctrl+K` 搜索、明暗切换、原生标题按钮 + Snap Layouts）；侧边栏与标题栏透明坐在 Mica 上；内容画布 `content-bg`；页面头 56 px + 44 px 命令条。
- **侧边栏**：库（Dashboard、Central、Collections）/ 来源（Marketplace、Skills CLI、Obsidian）/ 洞察（Rules、Usage、Operation Logs）+ 平台、项目可折叠分区 + 底部 Settings；删除 1.x 重复的 Projects 一级入口；明暗切换移到标题栏与设置页。
- **技能列表与卡片**：默认 40 px 列表，可切 112 px 网格；单一 `SkillCard` 场景 enum；状态徽章一律图标 / 文字 + wash 色。
- **设置页**：两栏布局（232 px 分类导航 + 980 px 详情列），64 px 设置卡片与整行展开器，实时搜索可跳转并高亮到展开器内部的设置项。
- 逐页对齐范围与 1.x 文件来源见 [`page-inventory.md`](page-inventory.md)。

## 6. 兼容与升级

### 6.1 数据兼容（不变项）

| 项 | 值 |
| --- | --- |
| 应用标识 | `com.bahayonghang.skillport` |
| 可执行文件名 | `skillport.exe`（快捷方式与升级替换依赖它） |
| 应用数据目录 | `~/.skillsmanage`（`paths::app_data_dir()`，含 Windows 旧 Git Bash HOME 兼容逻辑） |
| 数据库 | `~/.skillsmanage/db.sqlite`，迁移只向前，2.0 不改旧表语义 |
| 日志 / 锁 | `~/.skillsmanage/logs/`、`~/.skillsmanage/locks/central-mutation.lock` |
| 凭据 | `SecretStore`（keyring）条目不变 |
| Central / Universal / Rules 路径 | 与 1.x 相同（见 `CONTEXT.md`） |
| 设置键 | 通用 `get_setting` / `set_setting` 键全部沿用；新增键见 6.2 |

### 6.2 偏好迁移（1.1.4 桥接，D18）

1.x 有 5 个偏好存在 WebView2 的 localStorage（位于 `%LOCALAPPDATA%\com.bahayonghang.skillport\EBWebView`），GPUI 无法读取。1.1.4 在启动时把它们写入 SQLite settings；2.0 只读 settings：

| localStorage 键（1.x 位置） | 2.0 settings 键 | 2.0 缺省（键不存在时） |
| --- | --- | --- |
| `i18nextLng`（`src/i18n/index.ts`） | `ui_language_v2` | 跟随系统语言，非 zh / en 时用 en |
| `skillport-theme`（含旧 `catppuccin-*`，`stores/themeStore.ts`） | `theme_v2`（`glass-light` → `light`，`glass-dark` → `dark`） | `system` |
| `central.sidebarPinned`（`components/central/CentralSidebar.tsx`） | `central_sidebar_pinned_v2` | `false`（与 1.x 默认一致） |
| `skillport.logs.density`（`components/logs/logViewUtils.ts`） | `logs_density_v2` | `comfortable` |
| `settings.sectionCollapsed.v1`（`components/settings/SettingsSection.tsx`） | `settings_sections_collapsed_v2` | 全部展开 |

另：以下偏好在 1.x 已存于 SQLite，2.0 直接读取：`font_scale_v1`（`lib/displayFont.ts` 经 `writeSetting` 写入）、`ui_font_v3` 系列；`window_material_v1` 由 2.0 读取并映射为 `backdrop`（`mica` → `mica`，`off` → `solid`）；`ui_font_v3` 的 `geist` / `inter` / `jetbrains` / `serif` 映射为 `system`。迁移只读旧键、写新键，不删除旧键，以便回滚到 1.x。

2.0 新增、不从 1.x 迁移的侧栏偏好（W1-04；1.x 的 `sidebar.workspaceSections.v1` localStorage 不桥接，2.0 首次启动用缺省值），全部 `SettingCategory::Interface`：

| 2.0 settings 键 | 取值 | 缺省 |
| --- | --- | --- |
| `sidebar_width_v2` | 200–320 的十进制整数（逻辑 px） | `232` |
| `sidebar_collapsed_v2` | `true` / `false` | `false` |
| `sidebar_platforms_open_v2` / `sidebar_projects_open_v2` | `true` / `false` | `true` |
| `sidebar_hide_empty_platforms_v2` | `true` / `false` | `false` |
| `sidebar_project_sort_v2` | `name` / `skillCount` / `recent`（置顶项目始终在前） | `name` |

窗口窄于 760 px 时侧栏临时收为 52 px 轨道，`Ctrl+B` 临时展开，均不写 `sidebar_collapsed_v2`。

2.0 新增的技能列表显示方式（W2-01；1.x 无网格，不迁移），`SettingCategory::Interface`：

| 2.0 settings 键 | 取值 | 缺省 |
| --- | --- | --- |
| `skill_list_presentation_v2` | JSON 对象：页面 id（`central` / `platform` / `project` / `marketplace` / `skills_cli` / `collection` / `obsidian`）→ `list` / `grid`；未知页面或取值整体拒绝写入，读取时逐项忽略 | `{}`（Marketplace 为网格，其余为列表） |

首次引导（W1-09）：`onboarding_completed_v2`（`true` / `false`，缺省 `false`，`SettingCategory::Interface`，1.x 不读）。启动就绪且设置读完后值不为 `true` 时打开引导；完成或跳过都写 `true`；设置页可再次打开引导，不改写该键。

1.1.4 至少早于 2.0.0 正式版两周发布；updater 总是升级到最新版，所以 2.0 必须接受偏好缺失。

### 6.3 1.x → 2.0 原地升级

1.x 的 `tauri-plugin-updater` 2.14.1（Windows）行为（已核对本地锁定源码 `updater.rs`）：

- 下载 `latest.json` 中当前平台的 `url`，用内置公钥做 minisign 验签。
- 下载物为 `.exe` 时，`ShellExecuteW` 运行它，参数为 `/P /UPDATE`（passive 模式），需要重启时追加 `/R /ARGS …`，随后 `process::exit(0)`；为 MSI 时交给 `msiexec /i … /promptrestart`。

因此 2.0 的 Windows 安装包必须：

1. 是 NSIS 安装包，识别 `/P`、`/S`、`/UPDATE`、`/R`、`/ARGS` 的 1.x 语义。
2. 使用与 1.x 相同的按用户安装目录、卸载注册表键与产品名，覆盖 `skillport.exe` 而不是并存安装。
3. MSI 保持 `upgradeCode = 28d41c68-f4a4-5134-b959-34babea58f7f`。
4. 安装 / 升级时删除 1.x 的 WebView2 数据目录（`EBWebView`），不触碰 `~/.skillsmanage`。
5. 写入 `skillport://` 协议注册。

做法：vendored 1.x 所用 tauri-bundler 版本（`@tauri-apps/cli` 2.13.0 内置）的 NSIS / WiX 模板，标明来源与许可证（MIT / Apache-2.0），在 W3-01 中逐项核对并记录上述键值。真机升级验收是独立的 `ready-for-human` 票（W3-06）。

W3-01 核对结果（来源：`src-tauri/tauri.conf.json`、tauri-bundler 2.11.0 模板与 `nsis/mod.rs` / `msi/mod.rs`、本机已装 1.1.3 的注册表；2.0 取值在 `packaging/windows/skillport.json`，测试校验两者一致）：

| 项 | 1.x 值（2.0 相同） |
| --- | --- |
| 产品名 / 发布者 / 标识 | `SkillPort` / `bahayonghang` / `com.bahayonghang.skillport` |
| NSIS 安装模式与目录 | `currentUser`；`%LOCALAPPDATA%\SkillPort`（`$LOCALAPPDATA\${PRODUCTNAME}`），`/D=` 优先，其次 `HKCU\Software\bahayonghang\SkillPort` 默认值记住的目录 |
| NSIS 卸载键 | `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SkillPort`（`DisplayName`、`DisplayVersion`、`Publisher`、`InstallLocation`、`UninstallString`、`MainBinaryName = skillport.exe`） |
| 可执行文件 | `skillport.exe`；快捷方式 `SkillPort.lnk`（开始菜单、桌面），AUMID = 标识 |
| `/P` | passive：跳过页面；检测到旧版时直接走 `PageLeaveReinstall` |
| `/S` | silent：不显示页面（不进入重装页），原地覆盖；降级时中止 |
| `/UPDATE` | 不运行旧卸载程序，直接覆盖；卸载时保留快捷方式与 Run 键 |
| `/R` + `/ARGS` | 仅 passive / silent：安装成功后以 `/ARGS` 之后的参数 `RunAsUser` 启动 `skillport.exe` |
| 降级 | `allowDowngrades = false`：silent / passive / update 下降级即中止 |
| 深链 | NSIS 写 `HKCU\Software\Classes\skillport`（`URL Protocol`、默认值 `URL:com.bahayonghang.skillport protocol`、`DefaultIcon`、`shell\open\command = "<exe>" "%1"`）；卸载时仅当命令指向本安装才删除 |
| MSI | `upgradeCode = 28d41c68-f4a4-5134-b959-34babea58f7f`；`InstallScope="perMachine"`，`ProgramFiles64Folder\SkillPort`；`MajorUpgrade`（`AllowSameVersionUpgrades`，禁止降级）；`Path` 组件 GUID `9942a466-d14e-5b86-b29d-5c43ab6bf2e0`（由标识派生）；深链写 `HKLM\Software\Classes\skillport`，默认值为 `URL: protocol`（模板在循环内取不到 `bundle_id`，1.x 即如此） |
| NSIS 遇到 MSI 安装 | 按 `DisplayName` + `Publisher` 找到 WiX 安装后先卸载它 |
| 附带可执行文件 | tauri 把 `src-tauri` 包的其他 bin 一并装进安装目录：`skillport-cli.exe`（有意随应用分发）与 `release-signature-verifier.exe`（发布工具，仅因同包而被带上）；ZIP 只含 `skillport.exe` |
| 1.x WebView2 数据 | `%LOCALAPPDATA%\com.bahayonghang.skillport\EBWebView`；1.x 只在用户勾选「删除应用数据」卸载时删除 `$APPDATA` / `$LOCALAPPDATA` 下的标识目录 |

2.0 与 1.x 的有意差异：

- 不再安装 WebView2。
- NSIS 的 `NSIS_HOOK_POSTINSTALL`（`packaging/windows/installer-hooks.nsh`）与 MSI 的 `util:RemoveFolderEx` 片段在安装 / 升级时删除上述 `EBWebView`（同级其他文件与 `~/.skillsmanage` 不动）。
- 仍在 `skillport.exe` 旁安装 `skillport-cli.exe`（取自 `crates/skillport-cli`，其 `build.rs` 静态链接 VC 运行时，与 1.x 一致）；不再安装 `release-signature-verifier.exe`。`/UPDATE` 与 silent 升级不运行 1.x 卸载程序，所以 NSIS 钩子在安装后删除 1.x 留下的这份；MSI 由 `MajorUpgrade` 随旧产品一并移除。MSI 中 `skillport-cli` 组件的 GUID 由标识派生（tauri 每次构建随机生成）。
- `skillport.exe` 由 desktop crate 的 `build.rs` 嵌入版本信息、图标并静态链接 VC 运行时（1.x 由 tauri-build 提供）。
- 安装冒烟先核对产物内嵌的身份摘要、产品名和版本。MSI 另核对发布者与升级代码。指定隔离数据目录的 GPUI 进程跳过正式协议修复，常规启动仍会修复缺失或失效的注册。冒烟脚本在启动和卸载后核对 HKCU 和 HKLM 中受保护的协议注册。

构建方式见 `packaging/windows/README.md`。

### 6.4 1.x 维护线

- `release/1.x` 于 2026-12-08 从 `dev@f5f35c1a`（1.1.3）切出并推送。
- 只接受 1.1.4 桥接、严重缺陷与安全修复；2.0.0 正式版发布 3 个月后停止维护。
- 规则写入 [`docs/agents/git-and-release.md`](../../agents/git-and-release.md)。

## 7. 打包、签名与更新器

### 7.1 产物矩阵

| 平台 | 产物 | 工具 |
| --- | --- | --- |
| Windows x64 | `*_windows_x64_nsis.exe` + `.sig`、`*_windows_x64.msi`、`*_windows_x64.zip` | vendored NSIS / WiX 模板 + makensis / WiX |
| macOS universal | `.dmg`、`.zip`、`.tar.gz` | cargo-packager 0.11.8（`.app` / `.dmg`）；`.zip`（`ditto`）与 `.tar.gz`（`tar`）沿用 1.x 做法 |
| Linux x86_64 / arm64 | `.deb`、`.rpm`、`.AppImage` | cargo-packager 0.11.8（`.deb` / `.AppImage`）；cargo-generate-rpm 0.21.1（`.rpm`） |

产物命名与 `release-artifacts.mjs`、`windows-installer-smoke.ps1` 的现有约定保持一致。

W3-02 的 macOS / Linux 打包（入口 `scripts/release/build-unix-artifacts.mjs`，配置在 `packaging/macos/`、`packaging/linux/`）：

- 身份沿用 1.x：产品名 `SkillPort`、标识 `com.bahayonghang.skillport`；deb / rpm 包名 `skill-port`（tauri-bundler 2.11.0 取产品名的 kebab-case），所以 2.0 的 deb / rpm 升级而不是并装 1.x。包内仍带 `skillport-cli`，不再带 `release-signature-verifier`（同 W3-01）。
- 可执行文件：desktop bin 过渡期名为 `skillport-desktop`，脚本先把它暂存为 `skillport`（macOS 由 `lipo` 合并 aarch64 / x86_64 两个切片），`.app` 的 `CFBundleExecutable` 与 Linux 的 `/usr/bin/skillport` 都是 `skillport`。
- 深链：macOS 由 `packaging/macos/Info.plist` 合并进生成的 Info.plist，`CFBundleURLTypes` 与 1.x 相同（`CFBundleURLName = com.bahayonghang.skillport skillport`、`Editor`、scheme `skillport`）；Linux 的 `packaging/linux/skillport.desktop` 是静态文件（cargo-packager 把它当 Handlebars 模板渲染，原样输出），`Exec=skillport %u`（W1-07：深链只能是最后一个且唯一的参数）、`MimeType=x-scheme-handler/skillport;`、`StartupWMClass` 等于 GPUI 窗口的 `app_id`。
- 与 1.x 的有意差异：桌面文件名由 `SkillPort.desktop` 改为 `skillport.desktop`（cargo-packager 按主程序名命名，正好与 metainfo 的 `launchable` 一致，1.x 两者不一致）；1.x 的桌面文件没有 `MimeType`；metainfo 去掉过时的 `0.10.0` release 条目；macOS 最低版本由 10.13 提到 10.15（按 Zed / GPUI 公布的最低系统要求推定，未在真机核对）；Linux 运行依赖从 WebKitGTK 换成 GPUI 链接或 `dlopen` 的库（deb 列出包名；rpm 用 `--auto-req builtin` 取链接库，另声明 `dlopen` 的 `libwayland-client.so.0`、`libvulkan.so.1`）。

### 7.2 签名顺序

Windows 保持：exe Authenticode（Azure Artifact Signing）→ 安装包 Authenticode → updater `.sig`（`npx @tauri-apps/cli signer sign`，同一 `TAURI_SIGNING_PRIVATE_KEY`）→ `generate-latest-json.mjs` 生成 `latest.json`。NSIS、`.sig`、`latest.json`、MSI、ZIP 版本与哈希一致。

W3-04 在打包前核查桌面程序的签名和时间戳，记录桌面程序与 CLI 的摘要。CLI 沿用 1.x 范围，不单独做 Authenticode。ZIP 根目录只含已核对的桌面程序。安装测试按两项摘要回读装后的程序。未配置 Azure 的演练必须实测三件均为 `NotSigned`，不得发布。独立验签器 `skillport-release-verifier` 不随产品交付。详见[发布流程](../../zh/reference/release-process.md)。

### 7.3 2.0 updater

- 端点不变：`https://github.com/bahayonghang/skillsport/releases/latest/download/latest.json`。
- 解析 Tauri v2 `latest.json`（`version`、`notes`、`pub_date`、`platforms.<key>.{url,signature}`），semver 比较，下载后用 `minisign-verify` 与发布时注入的公钥验签，失败即中止并提示。
- 安装：Windows 以 `/P /UPDATE /R` 运行 NSIS 后退出；macOS / Linux 2.0 只提示并打开下载页（自动替换延后）。
- UI：设置页「更新」分区 + 标题栏可用更新提示；下载进度与失败原因如实显示。

## 8. 性能预算与测量

Windows release 构建、125% 缩放、热磁盘、5k / 10k 技能 fixture 数据集：

| 指标 | 预算 | 测量方式 |
| --- | --- | --- |
| 冷启动 → 外壳首帧 | ≤ 350 ms | 进程启动时间戳到首个 present（应用内计时 + PresentMon） |
| 5k 技能 Central 列表可交互 | ≤ 800 ms | 应用内计时（首帧后到列表首屏可滚动 / 可选中） |
| 空闲帧 | 预热 5 s 后 60 s 内 present ≤ 1 帧 | PresentMon，取 `max(displayed_v1, dxgi_present)` 上界 |
| 滚动 10k 技能列表 | p95 帧时间 ≤ 8 ms | 应用内帧计时，连续滚动 10 s |
| 搜索输入 → 结果更新（10k） | p95 ≤ 50 ms | 应用内计时 |
| 5k 技能常驻内存 | ≤ 200 MB（private working set） | Windows 性能计数器 |
| NSIS 安装包体积 | ≤ 25 MB | CI 产物大小检查 |

- W0-07 先用同一数据集测出 1.x 基线并记录到 `docs/specs/2.0-gpui/perf-baseline.md`，再交付 2.0 的 `--perf-report` 采集与报表。
- 页面票若影响上述指标，须附测量结果；超预算不得关票。
- 结构要求（D17）：所有长列表虚拟化、搜索在后台线程且防抖、平台扫描与计数增量推送不阻塞首帧、空闲无定时器与重复动画、Markdown 解析结果按内容哈希缓存、启动先画外壳再异步加载数据。

## 9. 测试与质量门禁

| 层 | 内容 | 运行位置 |
| --- | --- | --- |
| 1 | `views/` 纯 Rust 视图模型单测（筛选、排序、分组、查询语法、格式化） | CI |
| 2 | `#[gpui::test]` 交互测试（`TestAppContext` / `VisualTestContext`）：导航、批量选择、键盘操作、设置读写、事件分发 | CI（Windows） |
| 3 | 门禁：样式守卫（`tests/style_guard.rs`）、四链对比度（浅 / 深 × Mica 参考 / 不透明）、i18n 键一致、800 行上限、版本同步 | CI |
| 4 | Windows UIA 快照、空闲帧与性能基准、Mica 前台截图、125% / 150% 截图 | 发布前本地检查（W3-05） |

- 样式守卫禁止：token 模块外的颜色字面量；typography 模块外的 `text_size(`；字体族字面量散落；`FontWeight::MEDIUM`；`.dropdown_menu(`；flat-tooltip 辅助函数外的 `Tooltip::new(`。
- core 现有 Rust 测试（约 1,820 处 `#[test]` / `#[tokio::test]`）随代码迁入并保持通过。
- 1.x 的 18 个 Vitest 契约测试逐条处置：玻璃表面 / 对比度 / 字体 / 排版 / 窗口材质 → Rust 门禁；IPC 覆盖、capability drift、前端架构 → 删除（IPC 不再存在）；release / docs / CI / 依赖审计工作流契约 → 随 W3 改写保留。
- 注意：gpui-kit 的 CI 在 Windows 上跳过 UI 渲染测试，GPU-less runner 上的 D3D11 截图未验证，因此截图类验证只放第 4 层。

## 10. 工具链与 CI

- `rust-toolchain.toml`：1.100.0（gpui-base 1.1.0 依赖的 gpui-pre-macros 0.3.16 用到 `str::trim_prefix`）。Windows 构建需要 MSVC、Windows SDK、CMake。
- `just ci`（切换后）：`cargo fmt --check` → `cargo clippy --workspace -D warnings` → `cargo test --workspace` → 门禁 → `pnpm docs:build`。Node / pnpm 只服务于 VitePress 文档站与 `scripts/release`、`scripts/check`。
- 切换时删除 vite、react、vitest、eslint、tsc 及相关前端依赖；删除 `ipc:codegen` 与 IPC 字典生成；保留 `docs:gen` 的 schema 表生成。

## 11. 文档与规则迁移

在 W3-07（文档与规则迁移）与 W3-08（切换）中完成，期间 1.x 规则继续约束仍存在的 React / Tauri 代码：

- `AGENTS.md`：「Durable Project Rules」中关于 `src/i18n/`、Zustand、`invoke()`、`UnifiedSkillCard`、Tauri 命令生成文档的条目改写为 GPUI 对应规则（Entity 模型边界、`ui` 封装层、`SkillCard`、locale 文件、schema 生成）。
- `code_map.md`、`CONTEXT.md`（技术栈描述）、`README.md` / `README_CN.md`（2.0 外观与安装说明，同步修正过时的 V1 布局说明）。
- `.trellis/spec/frontend/`：迁为 `.trellis/spec/desktop/`，保留仍成立的契约（异步错误反馈、导入意图、任务关联与取消、设置结构、仪表盘数据契约等），删除 Web 专属契约。
- `docs/agents/build-and-test.md`、`docs/agents/git-and-release.md`：新命令、新产物与新签名流程。

## 12. 交付阶段

| 阶段 | 目标 | 出口条件 |
| --- | --- | --- |
| W0 行走骨架 | 工具链、workspace 拆分、core 边界（OperationRunner / EventSink / runtime）、CLI 独立、最小 GPUI 窗口从 core 读 Central 列表并能 NSIS 安装运行、性能基线、1.1.4 桥接 | 骨架安装包可装可跑；1.x 壳仍通过 `just ci`；基线已记录 |
| W1 外壳 | token / typography、`ui` 封装层与 gallery、材质与主题、标题栏与侧边栏、i18n、设置、单实例与深链、命令面板、启动流程 | 外壳在浅 / 深 × Mica / 不透明下通过门禁与人工截图 |
| W2 页面 | `SkillCard` 与 13 个页面逐个对齐 | `page-inventory.md` 全部勾选；性能预算达标 |
| W3 交付 | 打包、更新器、发布流水线、原地升级验收、发布前检查、CI 与文档迁移、删除 React / Tauri | 2.0.0 正式版发布 |

工单明细、依赖与验收标准见 [`tickets.md`](tickets.md)。

## 13. 风险与缓解

| 风险 | 影响 | 缓解 |
| --- | --- | --- |
| GPUI 未到 1.0，小版本常有破坏性改动（如 0.13 窗口创建改为异步） | 升级成本、行为漂移 | 精确锁定；按 D27 的规则检查和升级；`ui` 封装层隔离库 API |
| design-atlas 的 run 证据锚定 gpui-kit 0.12 / gpui-pre 0.3.15 | 0.13 上 Mica 根插件、菜单阴影等做法可能变化 | W0-06 骨架重新验证并记录 |
| Windows 已知问题：IME 取消（zed#67180）、候选窗位置（#64850）、`WM_NCHITTEST` 过期坐标（#67622）、透明弹层边框（#61508）、`WM_PAINT` 饥饿（#61469） | 输入与标题栏体验 | 记入 Known Gaps；搜索框与编辑器的 IME 走查进人工检查清单；不 fork 引擎 |
| 1.x updater 只认 NSIS 参数语义 | 原地升级失败或重复安装 | vendored Tauri 模板 + 真机验收票（W3-06） |
| localStorage 偏好丢失 | 用户感知主题 / 语言重置 | 1.1.4 桥接 + 2.0 跟随系统缺省 |
| 前端 9.3 万行全量对齐工作量大 | 周期长 | 纵向切片、每页独立验收；视图模型纯函数复用 1.x 逻辑与测试用例 |
| Windows CI 无法做截图测试 | 视觉回归漏检 | 第 4 层本地发布检查 + gallery 窗口对照 |
| macOS / Linux 未实测 | 非 Windows 用户体验 | 2.0 一律不透明主题；CI 构建 + 冒烟启动 |

## 14. 延后到 2.1 及以后

- OLED 纯黑主题（token 已在 `DESIGN.md`）。
- Acrylic、HyperGlass、macOS vibrancy / Liquid Glass。
- macOS / Linux 自动更新替换安装。
- 引擎升级到更新的 gpui-kit 版本（规则见 D27；2.7 已升级到官方 gpui 0.3.0 与 gpui-kit 1.1.0）。
