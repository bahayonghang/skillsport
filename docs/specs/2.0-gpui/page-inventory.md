# SkillPort 2.0 页面对齐清单

> 配套 [`spec.md`](spec.md)。每一页在 2.0 中必须覆盖「1.x 能力」列的全部条目，界面按 [`DESIGN.md`](../../../DESIGN.md) 重新组织。行数为 2026-12-08 的 1.x 代码量（页面文件 + `src/pages/` 同前缀伴随文件 + `src/components/<area>/`），用于估算工作量。勾选在对应页面票验收时完成。

- [x] W3-07 文档对齐。见 [GPUI 桌面契约](../../../.trellis/spec/desktop/index.md) 与 [构建说明](../../agents/build-and-test.md)。页面勾选不代表已通过真机升级或发布验收。

## 路由

| 1.x 路由 | 2.0 页面 | 工单 |
| --- | --- | --- |
| `/` → `/dashboard` | 启动默认页 Dashboard | W2-02 |
| `dashboard` | Dashboard | W2-02 |
| `central` | Central Skills | W2-03 ~ W2-06 |
| `platform/:agentId` | Platform | W2-07 |
| `skill/:skillId` | Skill 详情 | W2-08 |
| `projects`、`projects/:projectId`（含 `discover` 重定向） | Projects | W2-09 |
| `collections` | Collections | W2-10 |
| `marketplace` | Marketplace | W2-11 |
| `skills-cli` | Skills CLI | W2-12 |
| `rules` | Rules | W2-13 |
| `obsidian`、`obsidian/:vaultId` | Obsidian | W2-14 |
| `logs` | Operation Logs | W2-15 |
| `usage` | Usage | W2-16 |
| `settings/*` | Settings | W2-17 |
| `__primitives`（DEV） | `--gallery` 窗口（debug 构建） | W1-02（已交付：`src/gallery/`） |

## 全局（外壳）

- [x] 标题栏：侧栏收起（`Ctrl+B`）、标识、目标切换器（Local / SSH / WSL + 可达性状态，1.x `TargetQuickSwitcher`、`SshReachabilityStatus`）、全局搜索 / 命令面板（`Ctrl+K`，1.x `GlobalSearchDialog`、`CommandPalette`、`centralPaletteActions`）、明暗切换、原生标题按钮 — W1-04 / W1-08
  - W1-04 提供 `shell/title_bar.rs`、`shell/target_switcher.rs` 与 Snap Layouts 命中测试。系统主题变化由 `AppearanceModel` 统一处理，保留用户指定的浅色或深色模式。SSH 连接失败时提示目标名称。
  - W1-08 提供标题栏中部触发器与 `Ctrl+K` 命令面板 `shell/palette.rs`，后台搜索 `shell/search.rs`。`shell/palette/central.rs` 的 `CentralPaletteInput::bind` 按页面能力生成动作，关闭面板后向页面分发 `CentralCommand`。W1 列表只启用刷新。技能、平台、项目按当前目标更新，切换目标即清空旧数据。查询期间禁用旧结果的回车和点击操作。
  - W2-03（#104）已通过同一入口接入保存当前视图、创建标签组与分组切换。W2-04（#105）接入 `PreviewClearCentral`，仅打开清空预览，实际清空仍需用户确认。
- [x] 侧边栏：分组导航、平台分区（计数、Universal 成组、隐藏空平台、扫描状态）、项目分区（排序、置顶、扫描中指示）、可调宽、收起态 — W1-04（`shell/sidebar.rs`、`shell/layout.rs`；点击项目标题进入列表，箭头单独折叠，导航行悬停显示全名。置顶以排序与图钉标记呈现，切换置顶的操作随 W2-09 项目页）
- [x] 路由、导航历史（`Alt+←` / `Alt+→`）、页头（56 px）与命令栏（44 px）按宽度分级退化 — W1-04（`shell/route.rs`、`ui/page_header.rs`；各页面内容随 W2）
- [x] 快捷键体系与快捷键面板（1.x `keyboardShortcuts`、`shortcutRegistry`、`ShortcutsSheet`） — W1-08（`shell/shortcuts.rs` 注册表与组合键格式化，`shell/shortcuts_sheet.rs`（`?` / `Ctrl+/`），`tests/shortcuts_keymap.rs` 对真实 keymap 做存在、生效与冲突检查；W2-15 已注册 Operation Logs 页内快捷键）
- [x] 启动：`StartupGate` / `StartupRecoveryView`、迁移进度（`system://migration-progress`）、首次引导 — W1-09（`models/startup.rs` 后台启动与恢复状态、`shell/startup_view.rs` 恢复视图与迁移提示（建窗前收到的迁移结果保留至首次提示）、`shell/onboarding.rs` 四步引导，设置页可再次打开；设置页本体随 W2-17）
- [x] 深链导入意图（`ImportIntentController`、`SkillImportLauncher`） — W1-07（单实例转发、冷 / 热深链、`ImportIntentModel` 与各页面共享的导入提示；GitHub 导入向导本体随 W2 页面）
- [x] Toast 与异步失败反馈（1.x `async-error-feedback` 契约） — W1-02（`ui::Toast`、`ui::ActionFeedback` + `ui::report_failure`、`i18n::format_backend_error`，Central 和命令面板按错误码显示本地化文案）
- [x] 外部变更监视（`externalChangeWatcher`）触发的刷新 — W1-09（`models/data_watch.rs`：窗口激活后防抖 300 ms 读数据变更标记，变化才刷新 Central 与项目；标签组随其 2.0 模型）

## Dashboard（1.x 约 1,780 行）— W2-02

- [x] 默认首页的状态头（`StatusHeader`）与健康概览（`HealthOrbit`）
- [x] 平台面板（`AgentsPanel`）、工作队列（`WorkQueuePanel`）、最近日志（`LogsPanel`）
- [x] 活动图（`ActivityPanel` 使用 gpui-component BarChart 与不透明绘图区）、热门标签（`TopTagsPanel`）
- [x] 遵循 1.x 数据契约，含独立 Local 库存，见 [GPUI Dashboard 数据契约](../../../.trellis/spec/desktop/dashboard-data-contract.md)

## Central Skills（1.x 约 21,000 行，最大）

### W2-03 列表、筛选与视图

- [x] 虚拟列表 / 网格（`CentralSkillListContent`、`CentralGroupedSkillList`、`centralSkillGrid`）。`shell/central/cards.rs` 使用当前目标的技能和 W2-01 `CardList`，支持无分组、按仓库、作者、标签或状态分组，折叠组、多选与按页记忆 `skill_list_presentation_v2`。
- [x] 结构化查询（`CentralSearchBar`）、顶部筛选与已安装快速筛选。`views/central/query.rs` 解析 `tag:`、`repo:`、`owner:` 等。清单新增的 `has:source` 按「有关联仓库，且技能与仓库均未标为未知来源」实现。
- [x] Facet 侧栏（`CentralSidebar`、`FacetSection`、`FacetItem`）。`shell/central/facets.rs` 支持交叉计数、仓库和作者搜索、折叠与 `central_sidebar_pinned_v2` 固定偏好。
- [x] 保存视图（`CentralSavedViewsSection`）、标签组（`CentralTagGroupsSection`）均可重排。`views/central/view.rs` 兼容 1.x 查询串，`models/central/library.rs` 经 core 操作读写当前目标的数据。
- [x] 空态（`CentralSkillEmptyStates`）、进度顶线（`CentralProgressTopLine`）、SSH 库可用性门（`useCentralSshLibraryGate`）。`shell/central.rs` 区分加载、首次使用、无结果、错误和 SSH 检查及重试，`models/central/progress.rs` 合并运行中的任务进度。

回归见 `tests/central_page.rs`、`tests/central_target.rs`、`tests/ui_skill_card.rs` 和 Central 的视图及模型单元测试。远程目标测试覆盖模拟探测和隔离的 WSL 缓存，真实 SSH 与 WSL 主机尚未验证。

### W2-04 安装、卸载、删除与清理

- [x] 安装对话框 / 批量安装（`InstallDialog`、`BatchInstallCentralSkillsDialog`）。`shell/central/manage/install.rs` 与 `views/central/actions.rs` 处理全局和项目路径、复制和软链接、共享目录及远程限制。
- [x] 批量卸载 / 删除（`BatchUninstall…`、`BatchDelete…`、`DeleteCentralSkillDialog`）、批量操作条（`BulkActionBar`）。`shell/central/manage.rs` 与 `models/central/management.rs` 按真实安装分组卸载、预览删除和保留失败项。
- [x] 平台管理抽屉（`CentralPlatformManageDrawer`）。安装框复用 `shell/settings/platforms.rs` 的分类显隐、搜索、自定义平台增改删。
- [x] 清空 Central（`ClearCentralSkillsDialog`、`ClearPreviewSummary`、`ClearProgressPanel`、`ClearResultPanel`、`ClearAgentTable`、`ClearPathDetails`）。`shell/central/manage/clear.rs` 处理按目标预览、确认词、取消和重新预览。GPUI 直接接收 `CoreEvent::CentralClearProgress`，1.x 沿用 `central://clear-progress`。
- [x] 任务中心（`TaskCenterDrawer`）。`shell/central/manage/tasks.rs` 展示进度并按任务 ID 取消。更新、AI、便携包的发起入口分别归 W2-05 和 W2-06，清空前可通过备份链接直接打开导出。

回归见 `tests/central_management.rs`、Central 视图及进度单元测试和 core 的目标绑定测试。文件变更仅在合成目录中验证，未连接真实远程主机。

### W2-05 更新中心与仓库同步

- [x] 更新检查模式（`UpdateCheckModeDialog`、`UpdateModePreferenceSelect`）。常规检查按选中或当前结果获取技能 ID。同步仅在单仓库且无其他筛选时限定仓库。默认模式和设置页共用同一选择器。
- [x] 更新中心对话框与各分页（`UpdateCenter*`、`*TabPanel`）。展示可更新、新增、缺失、失败仓库、平台重复、已删副本、孤儿和不支持项。孤儿检测沿用 core 暂空约定。支持重试、清空清单、未知来源重置预览、强制更新、显式仓库镜像和清理确认。远程重复项只读，防止固定使用本机传输的重复卸载误操作本机。
- [x] 卡片、详情和批量更新确认与进度（`CentralUpdateConfirmDialog`）。`central://skill-update-progress`、`update-center-job-progress` 和 `skill-update-inventory-progress` 在前台按任务或请求 ID 合并，每帧通知一次。
- [x] 仓库同步（`CentralRepositorySyncDialog`、`CentralRepositorySyncPanels`）与缺失项（`RemoteMissingSkillsDialog`）。有可更新项时先确认，再处理新增、已跳过、缺失和失败仓库。默认保留缺失项并解除来源，删除须通过预览。强制镜像另取完整快照，展示覆盖、导入、删除和平台副本明细。确认时先核对整份计划，在写锁内再次检查删除对象。

回归见 `tests/central_updates.rs`、`tests/platform_page.rs`、`views/central/updates/tests.rs` 和 `models/central/progress.rs`。验证使用合成目录与离线清单，未连接真实提供方或远程目标。

### W2-06 导入、导出、位置与标签

- [x] 本地归档导入向导（`LocalArchiveImportWizard`）。添加技能菜单打开 ZIP 选择、预览、冲突处理和确认，执行时复查文件指纹与 Central 目标。已确认的冲突目录若被同名目录替换，须重新预览。
- [x] Portable bundle 导出 / 导入预览与决策（`PortabilityDialog`、`ExportPanel`、`ImportFilePicker`、`ImportDecisionList`、`ImportResultView`、`central://portable-bundle-progress`）。`shell/central/manage/transfer/bundle.rs` 接入原生对话框与进度，`views/central/portability.rs` 处理冲突、筛选和重试。
- [x] Central 存储位置迁移（`CentralStoreLocationDialog`）。`shell/central/manage/transfer.rs` 提供路径输入、目录选择、预览与确认，保留目标独有技能。
- [x] AI 标签与分类（`CentralSkillAiTagPanel`、`CentralSkillCategorizePanel`、`CategorizeDrawer`、`central://ai-tag-progress`）、卡片标签编辑（`CardTagEditor`）。`shell/central/manage/tags.rs` 提供手动、AI 和复核页。任务按目标访问轮次与作业 ID 隔离。

`tests/central_transfers.rs` 使用临时 Central 实测以上四项的交互，AI 部分使用未配置的模拟凭据库和预置复核记录，未访问真实提供商。

## Platform（1.x 约 2,130 行）— W2-07

- [x] 平台页头与来源导航。先选用户或插件，再按 Central、Skills CLI、独立安装和 Central 仓库过滤。
- [x] 分组列表与多选。`views::platform` 按来源分组并计算使用排名，`CardList` 按行选择，安装目标复用 Universal 分组。
- [x] 中转栏与批量删除。经 Central 安装到其他平台，默认排除来源组。确认删除仅作用于当前平台，部分失败保留失败行供重试。
- [x] 遗留清理扫描与工具栏菜单。按当前目标与平台扫描重复安装和已删技能副本，预览结果。清理执行由 W2-05 更新中心负责。
- [x] Claude Code 的用户技能和只读插件同页展示。同名行可独立查看详情，勾选、快捷键和区间选择都跳过只读行。

## Skill 详情（1.x 约 5,030 行）— W2-08

- [x] 详情视图（`SkillDetailView`、`SkillDetailDrawer`、`SkillDetailModalShell`）。全局搜索打开整页，Central 卡片名称或 Enter 打开抽屉，两种入口共享 `views::detail::SkillDetailView`。
- [x] Markdown 预览（`SkillDetailPreview`、`SkillMarkdownRenderer`）与原文视图。`ui::DocumentReader` 按内容哈希保留预览解析状态与只读编辑器，原文支持 Markdown 和 YAML 高亮。
- [x] Frontmatter 卡片、文件树、已安装平台（`SkillFrontmatterCard`、`SkillDetailFileTree`、`SkillDetailInstalledPlatforms`）。侧栏还展示来源、集合和项目关联，支持为 Central 技能分配已有仓库与标签。
- [x] AI 解释流式生成（`skill:explanation:*`）。`SkillDetailModel` 按技能行和语言读取缓存，逐次订阅流事件，覆盖 Agent 笔记前需确认。

## Projects（1.x 约 1,580 行）— W2-09

- [x] 项目列表与详情（`ProjectsShell`）、添加 / 重命名 / 移除 / 置顶。`shell/projects.rs` 和 `shell/projects/manage.rs` 处理本机项目、名称及路径搜索、分平台列表和网格。
- [x] 项目级安装（`ProjectInstallDialog`）、Discover 扫描（`project:scanned`）。`shell/projects/install.rs` 按目标安装，`models/projects.rs` 按项目接收后台扫描结果并读回技能。交互回归见 `tests/projects_page.rs`。

## Collections（1.x 约 1,530 行）— W2-10

- [x] 集合列表与编辑（`CollectionEditor`）、技能选择（`SkillPickerDialog`、`CollectionPickerDialog`）。按 ID 恢复选择，可从全局搜索进入集合，也可从技能详情加入集合。
- [x] 批量安装到平台（`CollectionInstallDialog`）、导入 / 导出。逐项展示安装失败。JSON 文件在本机读写，导入上限 16 MiB。

## Marketplace（1.x 约 5,770 行）— W2-11

- [x] Registry 浏览（默认网格）、技能详情抽屉（`MarketplaceSkillDetail*`、`MarkdownPreview`）
- [x] GitHub 仓库导入向导：输入、预览快照、文件树选择（`GitHubRepoImportWizard*`、`GitHubImportFileTree`；`github-import:progress`；GitHub 预览快照令牌契约）
- [x] skills.sh 来源、鉴权请求与重试回退。每次成功回读同一目标的 Central 清单时校正已安装状态，删除后可重新安装。

## Skills CLI（1.x 约 7,070 行）— W2-12

- [x] 头部与库存普查（`SkillsCliHeader`、`InventoryCensus`）、工具栏与分组（`SkillsCliToolbar`、`SkillsCliGroupHeader`） — 复用 Dashboard 普查、CardList 折叠组与按组选择
- [x] 安装多步骤（`SkillsCliInstallDialog*`、`SkillsCliInstallSurface`）、卸载、清理（`SkillsCliCleanupDialog`） — Local 锁内技能，预览后确认，清理只默认选中失效记录
- [x] 批量条、详情抽屉、更新抽屉（`SkillsCliBatchBar`、`SkillsCliDetailDrawer`、`SkillsCliUpdateDrawer`；`skills-cli://update-progress`）、导出、最近来源 — 按仓库串行应用与恢复，每帧合并进度，导出前过滤凭据。见 `tests/skills_cli_page.rs` 和 [桌面契约](../../../.trellis/spec/desktop/skills-cli.md)

## Rules（1.x 约 410 行）— W2-13

- [x] 规则列表、编辑与预览（`RuleEditor`，可调宽）
- [x] 从 Claude Code / OMP 预览导入、逐工具启用（`RuleTargets`）、备份恢复（Rules 前端状态契约）

## Obsidian（1.x 约 540 行）— W2-14

- [x] Vault 列表与详情、导入技能。支持按名称和描述搜索、列表与网格、打开目录、查看文档、复制到迁移后的当前 Central，以及向多个平台复制或建立链接。见 `tests/obsidian_page.rs` 和 [桌面契约](../../../.trellis/spec/desktop/obsidian.md)。

## Operation Logs（1.x 约 3,020 行）— W2-15

- [x] KPI 行与活动卡（`LogsKpiRow`、`LogsActivityCard`）、快速筛选（`LogsQuickFilters`）
- [x] 虚拟化日志列表（`LogsListRow`，密度 `logs_density_v2`）、加载更多、详情对话框（`OperationLogDetailDialog`）
- [x] 运行时日志面板（`RuntimeLogsPanel`）、导出
- [x] 当前目标待恢复列表、重试与预备删除核对。见 `.trellis/spec/desktop/operation-logs.md` 和 `crates/skillport-desktop/tests/{logs_page,runtime_logs}.rs`。

## Usage（1.x 约 2,840 行）— W2-16

- [x] 指标条、筛选与平台筛选（`UsageMetricStrip`、`UsageFilterControls`、`PlatformFilterBar`）
- [x] 活动热力图（自绘 canvas）、用量表（虚拟化）、详情面板
- [x] 最近调用、Provider 健康、未用技能与解除链接（`UnusedSkillsPanel`、`UnusedSkillUnlinkDialog`）；`usage://scan-completed`、`usage://target-changed`

## Settings（1.x 约 7,340 行）— W2-17

- [x] 两栏布局与实时搜索（1.x `SettingsSideNav` + 设置结构约定）
- [x] 外观：主题、材质（`backdrop`）、字体（系统 / 自定义 / 回退 / 缩放）、语言
- [x] 平台：自定义平台、平台可见性、扫描目录（`CustomPlatformsSettingsSection`、`PlatformVisibilitySettingsSection`、`ScanDirectoriesSettingsSection`、`AddDirectoryDialog`、`PlatformDialog`）
- [x] 远程目标：SSH / WSL、同步（`RemoteTargetsSettingsSection`、`LocalRemoteSyncDialog`、`RemoteTargetSyncButton`）
- [x] AI provider、GitHub PAT（`SecretValueInput`，凭据只经 `SecretStore`）
- [x] Central 更新检查模式、关于与更新（版本、数据目录、仓库与发布页入口、再次打开引导）
- [x] 应用更新（W3-03，#121）启动检查、标题栏提示、手动检查、进度与失败反馈、Windows x64 验签安装、其他平台打开发布页

W2-17 的设置目录、搜索与表单规则在 `views/settings/`，页面在 `shell/settings/`，核心服务接入在
`models/settings_data/`。标题栏提示跳转到关于页的 `about-updates`，共用 `models/app_update.rs`
的状态。交互回归见 `tests/shell_settings.rs`。更新器与隔离签名升级测试见 `updater/` 和
[Windows 打包说明](../../../packaging/windows/README.md#app-updates)。

- [x] 应用更新的发布侧校验（W3-04，#122）核对 Windows 产物摘要、双平台键和最终 NSIS 签名。
  [离线复验](../../zh/reference/updater-staging-runbook.md)不增加页面，真实旧版升级仍由 #124 验收。
