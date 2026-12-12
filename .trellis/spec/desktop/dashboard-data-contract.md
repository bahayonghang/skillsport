# Dashboard 数据契约

[1.x 的数据契约](../frontend/dashboard-data-contract.md) 在 GPUI 中由 `crates/skillport-desktop/src/models/dashboard.rs`、`views/dashboard.rs` 和 `shell/dashboard.rs` 承接。普通启动进入 Dashboard。数据库恢复页优先，导入提示和首次引导仍由外壳管理。性能脚本显式进入 Central 的条件见 [测量说明](../../../docs/specs/2.0-gpui/perf-baseline.md)。

## 当前目标

- `bootstrap::get_dashboard_central_summary` 是中央库总数、来源数、可更新、AI 复核、未分类、未知来源与就绪度的唯一来源。不得用已加载的 Central 列表或平台计数重算。只从 Central 模型读取任务进度和加载错误。
- 进入页面并解析出目标后读一次汇总。平台扫描成功触发 `Scanned`，刷新汇总、热门标签和活动。更新检查、更新安装或 AI 分类完成触发 `SummaryChanged`，单独刷新汇总。离开期间无需加载，重新进入时重新读取。
- 热门标签使用 `central_metadata::get_central_top_tags` 的前 6 项。目标切换时立即丢弃旧汇总、标签和 Local 库存，等新目标解析后重新读取。目标专属读在返回前校验当前目标。
- 平台使用平台模型的目录、技能数、扫描时间与扫描状态。按可见类别合并 Universal，包含启用的龙虾平台，显示前 7 项，保留零值。全部平台数量和各行比例的分母均基于完整分组。

## 跨目标日志与 Local 库存

- `logs::get_daily_operation_counts(14)` 独立返回连续 14 个本地日历日，包含零值。最近日志另读 `list_operation_logs` 前 5 条。两者跨目标保留，不能用最近五条日志推算活动图。
- 仅在目标已解析且为 Local 时显示独立的 Skills CLI 库存。用 `skills_cli_list_global` 的技能数、至少链接一个平台的技能数、实际出现的来源类别数做摘要。按 `skills_cli_install_targets` 的显示名匹配技能关联平台，保留完整顺序和零值，共用最大值。此面板不改变 Central 计数。
- 每个面板独立持有 GPUI 任务。替换或移除面板会取消上一次读取的回调。加载失败时只重试对应面板，保留其他面板及其交互。

## 显示与交互

- 复用 PageHeader、主题与字号令牌。宽度取扣除侧栏后的实际内容区。窄屏摘要独占一行，队列变为两列，两侧面板按阅读顺序堆叠。
- `ui/chart.rs` 使用 gpui-component 的 `BarChart` 和不透明 `chart_canvas()`。图表提供概述及每日日期与数量，今天另有文本标注。分类比例、平台、标签与库存条形均有文字计数。
- 队列通过 Central 的视图解析器设置对应筛选，清除旧选择，保留列表或网格偏好。快速迁移进入目标同步确认流程，无可用目标时进入连接设置。点击首页入口不会提交安装、同步或批量操作。
- 回归测试见 `models/dashboard/tests.rs`、`views/dashboard.rs`、`tests/dashboard.rs` 和 `tests/shell_startup.rs`。
