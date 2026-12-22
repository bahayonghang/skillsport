# 任务关联与取消

- 一项长任务在提交前创建非空 ID，先记录活动状态，再把同一个 ID 传给 core。正在运行或取消中的同类任务不能被新提交覆盖。跨入口互斥以 [core 任务注册表](../backend/exclusive-job-lifecycle.md) 为准。
- `src/models/central/progress.rs` 按任务类别和 ID 合并 `CoreEvent`。仅接受当前目标、当前轮次、当前活动任务的进度和完成结果。终态后忽略迟到的进度，旧请求的成功或失败均不能清除新请求。只显示审核过的计数，禁止原始报错和路径。
- 更新检查（刷新与重试）不锁定弹窗，关闭后继续运行。`InventoryProgress` 保留本轮出现过的全部仓库，按检查中、失败、已完成分组，组内保持首次出现顺序。`Updated::kind` 说明结束事件属于哪个命令；弹窗已关闭时由 `CentralPage` 的 `updates/background.rs` 弹出一条提示：成功、部分失败（重试沿用重试文案）或失败（命令出错，或命令成功但库存读取失败）。弹窗仍打开时只有重试提示；普通加载与切换目标后的旧检查不提示。
- 取消只针对捕获的活动 ID。没有活动任务时不发送请求。取消中不能提前显示已取消，取消请求失败仅恢复仍匹配的活动任务。以操作返回结果决定最终状态。切换目标时隔离正在进行的旧操作。
- 更新、清空、AI 批处理、便携包和 [Skills CLI](skills-cli.md) 各自保留自己的进度与限制。更新中心在提交锁定（`lock_while`）期间拦截头栏关闭、`Esc`、遮罩关闭与发起新变更操作，仅在 64 px 固定底栏保留 `update-stop` 按 `Status::Running` 触发取消并在解锁后恢复交互。验证重复提交、取消失败、旧 ID、终态后的进度、目标切换与部分成功。入口为 `models::central::progress`、`tests/central_updates.rs`、`tests/central_transfers.rs`、`tests/skills_cli_page.rs`。
