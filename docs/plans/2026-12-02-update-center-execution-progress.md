# Update Center 执行进度条、实时状态与优雅取消优化计划

- **状态**：已实施（`just ci` 全量门禁通过）
- **日期**：2026-12-02
- **影响范围**：Update Center 全量长耗时操作（`Apply` 含 `Clean leftovers`、`Force update`、`Force mirror`、弹窗内 `Refresh` 与 Failed 列表 `Retry`）
- **关联规范**：
  - `.trellis/spec/backend/exclusive-job-lifecycle.md`
  - `.trellis/spec/backend/central-update-inventory-progress.md`
  - `.trellis/spec/backend/central-update-batching.md`
  - `.trellis/spec/backend/redaction-policy.md`
  - `.trellis/spec/backend/spawn-blocking-io.md`
  - `.trellis/spec/frontend/job-correlation-cancellation.md`
  - `.trellis/spec/frontend/async-error-feedback.md`

---

## 1. 背景与根因诊断

当前在 Update Center 执行应用变更时，底部仅在主按钮上显示旋转图标 + `Applying...`（或 `Cleaning leftovers...` / `Forcing...` / `Refreshing...`），缺乏进度条与实时执行内容，尤其在同时勾选多类变更（更新 + 新增导入 + 删除决策）或连接远程 SSH / WSL 目标时，弹窗长时间看似卡死。

基于源码核验，存在 6 处具体断层：

1. **Apply 后端 8 阶段中 7 阶段无进度事件**：`apply_skill_update_decisions_impl`（`src-tauri/src/services/central_updates/inventory/mod.rs`）串行执行 `keep_missing` → `delete_missing` → `skip/unskip` → `import_additions` → `updates` → `remove_platform_duplicates` → `remove_deleted_platform_copies` → `prune`，仅步骤 5 内部向 `central://skill-update-progress` 发送事件，且前端 `updateCenterStore.apply()` 从未订阅任何进度事件。
2. **`updates` 核心批量写入阶段静默**：`update_central_skills_impl`（`src-tauri/src/services/central_updates/core.rs`）在准备循环快速发完 `"running"` 后，调用 `update_skills_batch()`（完成暂存写入、原子替换、DB 提交、平台副本刷新）期间完全无事件，直到整批结束才集中冒泡；而底层其实已具备 `StageWriteProgressReporter` 与 `prepare_snapshots_for_repo_refs_with_policy_and_progress`。
3. **已有 Refresh 进度未在弹窗内渲染**：`updateCenterStore.refresh()` 已订阅 `central://skill-update-inventory-progress` 并维护 `refreshProgress`，`UpdateCheckModeDialog` 已消费它，但 `UpdateCenterDialog` 完全未渲染；且 `retryRepositories()` 虽传递了 `operationId` 给后端，却未订阅进度事件。
4. **Force update / Force mirror 缺少租约与进度通道**：`force_update_central_skills` 与 `force_mirror_central_repositories` 目前不接收 `job_id`，未接入 `state.central_update_jobs` 独占租约，也无进度上报和取消能力。
5. **写入期间可误关窗，且未暴露已有取消能力**：`apply_skill_update_decisions` 后端已持有 `ExclusiveJobLease` 与 `cancel_flag`，`cancel_central_skill_updates` 也已存在，但弹窗禁用底部 `Cancel` 按钮的同时，`<Dialog onOpenChange>` 仍允许通过右上角 `×`、`Esc` 或遮罩直接关窗，关窗后进度完全丢失。
6. **收尾反馈截断且背景视图陈旧**：Apply 完成后仅弹 toast（超过 3 条失败直接截断），且只重新加载 `inventory`，未顺带刷新背景 `Central Skills` 列表与左侧平台计数。

---

## 2. 已确认的产品与交互决策

| 决策项 | 确认结论 |
| --- | --- |
| **覆盖范围** | 全覆盖：`Apply`（含 `Clean leftovers`）、`Force update`、`Force mirror`、弹窗内 `Refresh` 与 `Failed` 列表重试 |
| **布局形态** | **弹窗内常驻进度面板**，固定在 `<DialogFooter>` 正上方（不随 `<DialogBody>` 滚动消失）；上方 Tab 栏与列表保持只读可见，保留上下文 |
| **进度粒度** | **双层真实进度（紧凑面板）**：总进度条（`completed / total` + 百分比；未知总数时脉冲不确定态）+ 当前阶段与具体目标（含 `updates` 内部子阶段：拉快照 / 写暂存 / 写库 / 刷副本，显示安全逻辑名如技能 ID 或 `owner/repo`）+ 步骤序号与实时成败计数；禁止定时器造假进度，保持远端 16/32/256 分批策略 |
| **取消与锁窗（写入类）** | `Apply / Clean leftovers / Force update / Force mirror` 执行期间锁定弹窗（禁用 `×`、`Esc`、遮罩关闭，对齐 `ClearCentralSkillsDialog`）；底部 `Cancel` 切换为「取消执行 / 正在取消…」，安全停在步骤与远端批次边界，不中断已开始的原子 Saga |
| **收尾结果反馈** | 全成功 → 自动收起进度面板并保留 toast；部分失败 / 失败 / 已取消 → 在原位切为可关闭的橙/红结果横幅，展示成败与取消统计及可展开的**完整失败列表**（经 `formatBackendError` 本地化），直到手动关闭或开始下次操作 |
| **Refresh / Retry 行为** | 顶部 `Refresh` 与 `Failed` 标签页重试复用同一常驻进度面板展示仓库级实时进度（含最多 4 路活跃 `owner/repo`）；保持读操作轻量（不加 Refresh 后端取消、不锁定弹窗关窗） |
| **背景数据同步** | 写入完成后的最后 `reloading` 阶段，在 `loadInventory(scope)` 之后 best-effort 触发 `centralSkillsStore.loadCentralSkills()` 与 `platformStore.refreshCounts()`（刷新异常仅弹 toast，不覆盖已提交写入结果） |

---

## 3. 总体架构与数据流

```mermaid
flowchart LR
  UI["UpdateCenterDialog + UpdateCenterProgressPanel"]
  Store["updateCenterStore (activeJob / refreshProgress / lastResult)"]
  Cmd["commands/skill_update_inventory.rs"]
  Lease["AppState.central_update_jobs (ExclusiveJobRegistry)"]
  Svc["services/central_updates/inventory & core"]

  UI -- "1. 生成 jobId & 先 listen" --> Store
  Store -- "2. invoke apply / force_update / force_mirror" --> Cmd
  Store -. "cancelActiveJob -> cancel_central_skill_updates(jobId)" .-> Lease
  Cmd -- "acquire(jobId) 独占租约" --> Lease
  Cmd -- "注入 progress sink + cancel_flag" --> Svc
  Svc -- "emit central://update-center-job-progress (节流 + 脱敏)" --> Store
  Store -- "按 jobId 精确关联并合流状态" --> UI
  Store -- "Refresh / Retry 复用 central://skill-update-inventory-progress" --> UI
```

### 核心架构边界

1. **独立事件通道，避免污染旧通道**：
   - 新增事件常量 `central://update-center-job-progress`，专供 Update Center 写入类任务（`apply`、`cleanup_leftovers`、`force_update`、`force_mirror`）。
   - 不复用 `central://skill-update-progress`（留给 `centralSkillsStore.updateSkills` / `TaskCenterDrawer` 单项更新路径），不改变 `central://skill-update-inventory-progress`（继续专供 `refresh` / `retry`）。
   - 当 `apply_skill_update_decisions_impl` 调用 `update_central_skills` 逻辑时，走带内部 observer/progress sink 的变体，避免同时向无人订阅的旧通道发射冗余事件。
2. **Service 层零 `AppHandle` 依赖**（遵循 `spawn-blocking-io.md` 与 `central_skills/clear_all/progress.rs` 范式）：
   - Service 层仅接收轻量回调 `UpdateCenterProgressSink`（`Arc<dyn Fn(UpdateCenterJobProgressPayload) + Send + Sync>`），由 `commands/skill_update_inventory.rs` 注入 Tauri `app.emit(...)` 闭包；Rust 单元测试可直接注入内存收集器验证事件序列。
3. **严格隐私脱敏与安全标识**（遵循 `redaction-policy.md` 与 `central-update-inventory-progress.md`）：
   - 进度事件中的 `currentItem` 仅允许安全逻辑标识：`skill_id`、`owner/repo`、`agent_id::skill_id`（经 `safe_logical_identifier` 过滤）。
   - 严禁携带本地绝对路径、OS 用户名、token、完整 URL 或后端错误 Display 原文。

---

## 4. 协议与类型设计

### 4.1 后端与前端共享进度事件契约

事件名：`central://update-center-job-progress`

```ts
export type UpdateCenterJobKind =
  | "apply"
  | "cleanup_leftovers"
  | "force_update"
  | "force_mirror";

export type UpdateCenterJobStatus =
  | "started"
  | "running"
  | "cancelling"
  | "completed"
  | "partial"
  | "cancelled"
  | "failed";

export type UpdateCenterJobPhase =
  | "preparing"
  | "keep_missing"
  | "delete_missing"
  | "skip_additions"
  | "unskip_additions"
  | "import_additions"
  | "downloading_snapshots"
  | "updating_skills"
  | "staging_updates"
  | "committing_updates"
  | "refreshing_copies"
  | "removing_duplicates"
  | "removing_leftovers"
  | "pruning_inventory"
  | "reloading"; // 仅前端在 invoke 返回后、刷新清单/列表期间设置

export interface UpdateCenterJobProgressPayload {
  jobId: string;
  kind: UpdateCenterJobKind;
  status: UpdateCenterJobStatus;
  phase: UpdateCenterJobPhase;
  stepIndex: number;           // 1-based 当前顶层步骤序号（preparing 时为 0）
  stepTotal: number;           // 本次实际参与的非空顶层步骤总数
  completed: number;           // 全局单调递增的已结算工作项数
  total: number;               // 总工作项数；0 表示不确定态（如 force_mirror 发现阶段）
  succeeded: number;
  failed: number;
  skipped: number;
  currentItem?: string | null; // 安全逻辑名：skill_id / owner/repo / agent::skill
  batchIndex?: number | null;  // 1-based 远端批次号（chunks of 16 / 32 / 256）
  batchTotal?: number | null;  // 远端总批次数
  subCompleted?: number | null;// 当前子阶段完成数（如仓库快照数、本地暂存文件数）
  subTotal?: number | null;    // 当前子阶段总数
}
```

### 4.2 IPC 命令签名与返回值增量变更

1. **新增 `job_id: String` 到两个 Force 命令**（调用方已核验仅 `src/stores/updateCenterStore.ts` 一处）：
   - `force_update_central_skills(app: AppHandle, state: State<'_, AppState>, job_id: String, request: ForceSkillUpdateRequest)`
   - `force_mirror_central_repositories(app: AppHandle, state: State<'_, AppState>, job_id: String, request: ForceRepositoryMirrorRequest)`
   - 两个命令均在首个 `.await` 前通过 `state.central_update_jobs.acquire(&job_id)` 获取租约，纳入 `cancel_central_skill_updates` 同一取消家族；并将 `batch_id` 写入 `OperationContext`。
2. **`apply_skill_update_decisions` 保持兼容扩展**：
   - 命令签名可保持 `(app, state, job_id, decisions)`（或按需由 `decisions` 判断是否纯 leftover 清理，前端展示文案根据触发入口区分 `apply` / `cleanup_leftovers`，无需破坏已有测试调用签名）。
3. **结果结构体增加 `#[serde(default)] pub cancelled: bool`**：
   - `SkillUpdateApplyResult`
   - `ForceSkillUpdateResult`
   - `ForceRepositoryMirrorResult`
   - 便于前端准确区分「全成功 / 部分失败 / 用户取消」，同时让 `commands/skill_update_inventory.rs` 中的 `apply_result` / `force_update_result` / `force_mirror_result` 审计结果准确反映取消状态。

---

## 5. 后端进度插桩与取消语义设计

### 5.1 统一节流追踪器：`UpdateCenterProgressTracker`

新建 `src-tauri/src/services/central_updates/inventory/progress.rs`（对齐 `central_skills/clear_all/progress.rs`）：

- **节流规则**：`PROGRESS_INTERVAL = 100ms`；阶段切换（`start_phase` / `enter_subphase`）、远端分批边界、目标项变更（低频）、以及终态（`completed` / `partial` / `cancelled` / `failed`）**立即发送**；高频文件/本地项计数按 100ms 或每 25 项节流。
- **单调不变式**：`completed` 只增不减，上限钳制为 `total`（当 `total > 0`）；支持 `set_total(n)`（供 `force_mirror` 从不确定态 `total = 0` 切到确定态）。
- **步骤计划（`stepIndex` / `stepTotal`）**：
  - `apply`：按非空输入动态计算参与步骤集合（`keep_missing`、`delete_missing`、`skip_additions`、`unskip_additions`、`import_additions`、`updating_skills`、`removing_duplicates`、`removing_leftovers`）+ 最后 `pruning_inventory`（仅当至少执行了一步）。
  - `force_update`：`downloading_snapshots` → `updating_skills` → `pruning_inventory`。
  - `force_mirror`：`downloading_snapshots`（兼发现远端新增/删除）→ 按需 `updating_skills` / `import_additions` / `delete_missing` → `pruning_inventory`。

### 5.2 各阶段真实进度与取消检查点

| 阶段 | 工作量计数（`total` 贡献） | `currentItem` / 子进度 | 取消检查点（`cancel.load(SeqCst)`） |
| --- | --- | --- | --- |
| `keep_missing` | `keep_missing.len()` | 当前 `skill_id` | 进入阶段前；本步纯 DB 操作极快 |
| `delete_missing` | 去重后的 `delete_missing.len()` | 当前 `skill_id` | 进入阶段前 + `delete_central_skills_under_guard` 逐 skill 循环前（已开始单个删除 Saga 安全完成） |
| `skip/unskip_additions` | `skip.len() + unskip.len()` | 当前 `skill_id` / `repo_id` | 进入阶段前 + 每项循环前 |
| `import_additions` | 各仓库待导入 selection 总数 | 拉取快照时：`downloading_snapshots` + `owner/repo`；导入时：`import_additions` + `skill_id` / `owner/repo` | 进入阶段前 + 每个仓库组前 + 单项导入前（已开始单 skill 导入 Saga 安全完成） |
| `updates` / `force_update` / `force_mirror` 覆盖 | 待更新 skill 数 | ① `preparing`（算本地/远端目录哈希）<br>② `downloading_snapshots`（复用 `SnapshotProgressReporter`，`currentItem = owner/repo`，`subCompleted/subTotal`）<br>③ `staging_updates`（本地接入 `StageWriteProgressReporter` 上报文件进度；远程按 16-skill 分块上报 `batchIndex/batchTotal`）<br>④ `committing_updates`（逐 skill 上报 `currentItem = skill_id`）<br>⑤ `refreshing_copies`（本地/远程按 32-copy 分块上报 `batchIndex/batchTotal`） | 进入阶段前 + 哈希/快照前 + 准备循环内 + `stage_operation_updates_with_progress` 块间（16）+ `refresh_copy_installs_cancellable` 块间（32）；已进入 staging/swap 的单项按 Saga 正常结算或可恢复落盘 |
| `removing_duplicates` | 选中冗余路径总数 | `agent_id::skill_id` | 进入阶段前 + 每路径前 |
| `removing_leftovers` | 选中残留路径总数 | 本地：`agent_id::skill_id`；远程：按 256-path 分块上报 `batchIndex/batchTotal` | 进入阶段前 + 本地每路径前 + 远程每 256-path 块前（远程已有，补齐本地循环取消检查） |
| `pruning_inventory` | 不额外增加项数（保持终值） | 无 | **即便已取消也执行**：对本次已实际成功的项执行 `prune_applied_inventory_entries`，确保清单与真实落盘一致 |

> **关键约束守护**：严禁为做进度条把远程 `update_skills_batch`（16 skill/块）、`refresh_copy_installs`（32 copy/块）或 `REMOTE_LEFTOVER_DELETE_SCRIPT`（256 path/块）拆回逐项 SSH/WSL 调用；必须通过分块前/后回调上报 `batchIndex / batchTotal` 并保持既有 `FakeRunner` 调用次数断言全部通过。

---

## 6. 前端 Store 与 UI 交互设计

### 6.1 `src/stores/updateCenterStore.ts` 状态机与关联契约

遵循 `.trellis/spec/frontend/job-correlation-cancellation.md`：

1. **新增状态字段**：
   - `activeJob: UpdateCenterActiveJob | null`（写入类任务实时态，含 `jobId`、`kind`、`status`、`phase`、`stepIndex`、`stepTotal`、`completed`、`total`、`succeeded`、`failed`、`skipped`、`currentItem`、`batchIndex`、`batchTotal`、`subCompleted`、`subTotal`）。
   - `lastResult: UpdateCenterExecutionResultSummary | null`（仅在 `partial` / `failed` / `cancelled` 时写入，供常驻结果横幅展示：`kind`、`status`、`succeeded`、`failed`、`skipped`、`cancelled`、`failures: UpdateCenterFailureItem[]`、`error?: string | null`）。
2. **订阅与关联铁律**：
   - 启动 `apply` / `forceUpdateSkills` / `forceMirrorRepositories` 前：
     1. 检查 `isApplying || isForcing`（防同 store 重复触发，抛出 `job.central_update_busy`）；
     2. 同步生成 `jobId`，清空旧 `lastResult`，初始化 `activeJob` 为 `{ jobId, kind, status: "started", phase: "preparing", ... }`；
     3. **先 `await listen("central://update-center-job-progress", ...)`**，仅当 `event.payload.jobId === jobId` 且当前 `activeJob` 非终态时合并；
     4. 再 `await invoke(...)`；
     5. `finally` 中必调用 `unlisten()`。
   - **收尾 `reloading` 阶段**：
     - `invoke` 返回后，若 `activeJob.jobId === jobId`，将 `phase` 切为 `"reloading"`（进度条停在完成态，文案变为「正在刷新清单与技能列表…」）；
     - 顺序执行 `loadInventory(scope)`（若失败设置 `requiresInventoryReload: true`）；
     - 接着 best-effort 刷新 `useCentralSkillsStore.getState().loadCentralSkills()` 与 `usePlatformStore.getState().refreshCounts()`（或由调用回调注入，避免 store 间循环依赖；刷新异常捕获并转交 UI 弹 `toast.error`，不掩盖已提交写入结果）；
     - 根据返回值组装 `lastResult`：若 `failed === 0 && !cancelled` 则 `lastResult = null`（全成功自动收起），否则保留 `lastResult`；最后清空 `activeJob`（仅当 `jobId` 匹配）。
3. **新增 `cancelActiveJob()`**：
   - 读取 `activeJob?.jobId`，若空或已是 `cancelling` 则 no-op；
   - 乐观将 `activeJob.status` 置为 `"cancelling"`，调用 `invoke("cancel_central_skill_updates", { jobId })`。
4. **补齐 `retryRepositories()` 的进度订阅**：
   - 与 `refresh()` 共享同一 `listen("central://skill-update-inventory-progress", ...)` 模式（按 `operationId` 过滤，更新 `refreshProgress`，`finally` 中 `unlisten` 并清理匹配的 `refreshProgress`）。

### 6.2 `UpdateCenterProgressPanel` 视觉与布局规范

新建 `src/components/central/updateCenter/UpdateCenterProgressPanel.tsx`，挂载于 `UpdateCenterDialog.tsx` 中 `</DialogBody>` 之后、`<DialogFooter>` 之前（使用统一内边距与顶部细分割线，确保滚动列表时进度条始终吸底可见）。

三种互斥展示态：

1. **写入任务运行态（`activeJob !== null`）**：
   - **标题行**：左侧 `<Loader2 className="animate-spin" />` + 阶段主文案（如 `步骤 2/3 · 正在更新技能 · 写入暂存`；取消中显示 `正在取消，等待当前原子步骤安全完成…`）；右侧 `tabular-nums` 显示 `3 / 8 · 38%`（`total === 0` 时不显示百分比）。
   - **当前执行项行**：展示安全目标名（如 `claude-context-improver`、`owner/repo`），可选拼接批次/子进度标签（如 `第 1/2 批`、`128 / 400 文件`），超长单行 `truncate` + `title`。
   - **进度条**：`h-2 overflow-hidden rounded-full bg-popover` + `bg-primary`（与 `ClearProgressPanel` / `UpdateCheckModeDialog` 视觉一致）；`role="progressbar"`，确定态带 `aria-valuemin/max/now/valuetext`，不确定态省略 `aria-valuenow` 并使用 `w-1/3 animate-pulse`。
   - **实时统计行**：紧凑展示 `成功 X · 跳过 Y · 失败 Z`（`failed > 0` 时以 `bg-destructive-tint text-destructive-text` 微徽章标出）。
2. **刷新 / 重试运行态（`!activeJob && refreshProgress && (isRefreshing || retryingRepositoryIds.length > 0)`）**：
   - 复用相同视觉卡片：展示仓库级状态（准备中 / `正在检查仓库 2/6` / 整理清单）、`h-2` 进度条，下方以紧凑 flex-wrap 胶囊展示当前并发拉取中的活跃 `owner/repo`（最多 4 路，带小 spinner 与 `truncate`）。
3. **异常 / 取消结果横幅（`!activeJob && !isRefreshing && lastResult !== null`）**：
   - 部分失败 / 取消用 `bg-warning-tint border-warning/30`，全部失败用 `bg-destructive-tint border-destructive/30`；
   - 顶部摘要行：状态图标 + 汇总文案（如 `已部分完成：成功 5 项，失败 2 项` 或 `已取消：已完成 3 项，未继续后续步骤`）+ 右侧关闭按钮（`dismissLastResult`）；
   - 当 `failures.length > 0` 时，提供 `<details>` 折叠列表（默认折叠或少于等于 3 条时可一键展开，内部 `max-h-32 overflow-y-auto`），完整列出全部失败项的 `identifier` 与经 `formatBackendError` 翻译后的原因。

### 6.3 `UpdateCenterDialog.tsx` 锁窗与按钮联动

- 定义 `const isWriteRunning = isApplying || isForcing;` 与 `const isCancelling = activeJob?.status === "cancelling";`。
- `<Dialog open={isDialogOpen} disablePointerDismissal={isWriteRunning} onOpenChange={(open) => { if (!open && !isWriteRunning) closeDialog(); }}>`。
- `<DialogContent showCloseButton={!isWriteRunning} className="sm:max-w-5xl">`（`Refresh` 时 `isWriteRunning` 为 `false`，依然可随时关窗）。
- 底部 `Cancel` 按钮：
  - `isWriteRunning` 为 `true` 时，文案切换为「取消执行」（`isCancelling` 时显示「正在取消…」并禁用），点击调用 `cancelActiveJob()`；
  - 空闲或仅 `Refresh` 时保持原有 `Cancel` 关窗行为。
- 底部 `Selected: ...` 摘要行：当进度面板或结果横幅展开时依然可保留在 Footer 下方，或维持现有结构不跳变按钮位置。
- 更新 `src/i18n/locales/en.json` 与 `src/i18n/locales/zh.json`，所有新增阶段文案、取消按钮文案、结果横幅与 ARIA 文案全部走 i18n。

---

## 7. 逐文件改动清单

### 7.1 后端（Rust）

| 文件 | 改动内容 |
| --- | --- |
| `src-tauri/src/services/central_updates/inventory/progress.rs` *(新增)* | 定义 `UpdateCenterJobKind`、`UpdateCenterJobStatus`、`UpdateCenterJobPhase`、`UpdateCenterJobProgressPayload`、`UpdateCenterProgressSink` 与节流 `UpdateCenterProgressTracker`（含单调性、节流预算与安全标识过滤单元测试） |
| `src-tauri/src/services/central_updates/inventory/types.rs` | 为 `SkillUpdateApplyResult`、`ForceSkillUpdateResult`、`ForceRepositoryMirrorResult` 增加 `#[serde(default)] pub cancelled: bool` |
| `src-tauri/src/services/central_updates/inventory/mod.rs` | 重构 `apply_skill_update_decisions_impl` 接入 `Option<UpdateCenterProgressSink>`：规划步骤数与总工作项，在全部 8 阶段发射真实进度并执行步骤间取消检查；取消后仍执行 `prune_applied_inventory_entries` |
| `src-tauri/src/services/central_updates/inventory/apply_steps.rs` | 为 `keep_missing`、`delete_missing`、`skip/unskip`、`remove_platform_duplicates` 接入进度回调与取消检查 |
| `src-tauri/src/services/central_updates/inventory/additions.rs` | 在 `apply_pinned_repository_additions` 暴露快照下载阶段与导入进度回调、取消检查 |
| `src-tauri/src/services/central_updates/inventory/leftover_cleanup.rs` | 补齐本地 leftover 删除循环的取消检查；本地逐项与远程 256-path 块前后上报进度 |
| `src-tauri/src/services/central_updates/core.rs` | 提供可注入阶段/子进度观察者的内部更新入口（复用 `prepare_snapshots_for_repo_refs_with_policy_and_progress`），同时保持既有 `update_central_skills_impl` 契约不变 |
| `src-tauri/src/services/central_updates/core/batch.rs` & `fs/operation.rs` & `fs/batch.rs` | 为 `update_skills_batch` 增加轻量可选阶段/块进度观察者（本地暂存接入 `StageWriteProgressReporter`，远程 16-skill / 32-copy 分块前后回调 `batchIndex/batchTotal`），**不改变任何批处理脚本与分块大小** |
| `src-tauri/src/services/central_skills/delete/batch.rs` | 为 `delete_central_skills_for_target` 增加可选每 skill 进度 + 取消检查钩子（现有公开函数包装传 `None` 保持零破坏） |
| `src-tauri/src/services/central_updates/inventory/force.rs` | `force_update_central_skills_impl` 与 `force_mirror_central_repositories_impl` 接入 `cancel: &AtomicBool` 与进度追踪器（`force_mirror` 支持 `total=0` 不确定态转确定态） |
| `src-tauri/src/commands/skill_update_inventory.rs` | 为 `apply_skill_update_decisions` 注入 `central://update-center-job-progress` emitter；为 `force_update_central_skills` 与 `force_mirror_central_repositories` 增加 `job_id: String`、接入 `state.central_update_jobs.acquire(&job_id)`、审计结果区分 `cancelled` |

### 7.2 前端（TypeScript / React）与生成物

| 文件 | 改动内容 |
| --- | --- |
| `src/types/skillUpdateInventory.ts` | 新增 `UpdateCenterJobKind/Status/Phase`、`UpdateCenterJobProgressPayload`、`UpdateCenterActiveJob`、`UpdateCenterExecutionResultSummary`，为 3 个 Result 接口补充 `cancelled?: boolean` |
| `src/lib/ipc/generatedCommandMap.ts` & `docs/architecture/_generated/*` | 运行 `pnpm ipc:codegen` 与 `pnpm docs:gen` 自动同步 `force_update_central_skills` / `force_mirror_central_repositories` 的 `jobId` 参数与文档 |
| `src/stores/updateCenterStore.ts` | 新增 `activeJob`、`lastResult`、`cancelActiveJob()`、`dismissLastResult()`；`apply` / `forceUpdateSkills` / `forceMirrorRepositories` 实现先 `listen` 后 `invoke`、`jobId` 过滤、`reloading` 阶段与 `finally unlisten`；`retryRepositories` 接入 `refreshProgress` 订阅 |
| `src/components/central/updateCenter/UpdateCenterProgressPanel.tsx` *(新增)* | 统一常驻进度面板组件（写入运行态 / 刷新重试态 / 异常或取消结果横幅 + 可展开失败列表） |
| `src/components/central/UpdateCenterDialog.tsx` | 挂载 `UpdateCenterProgressPanel`；写入期间锁窗（`disablePointerDismissal` + `showCloseButton={!isWriteRunning}` + `onOpenChange` 保护）；Footer `Cancel` 联动 `cancelActiveJob`；收尾 best-effort 触发 `loadCentralSkills()` 与 `refreshCounts()` |
| `src/i18n/locales/en.json` & `src/i18n/locales/zh.json` | 补齐所有阶段名、子阶段名、批次/文件进度、取消按钮、结果横幅与 ARIA 中英文文案 |
| `.trellis/spec/backend/exclusive-job-lifecycle.md` & `.trellis/spec/frontend/job-correlation-cancellation.md` | 更新 `Central update` 家族命令表（加入 `force_update_central_skills`、`force_mirror_central_repositories`）与 `central://update-center-job-progress` 契约记录 |

---

## 8. 边界条件与异常矩阵

| 场景 | 预期行为 |
| --- | --- |
| 尚未收到首个后端事件或 `force_mirror` 发现阶段 `total === 0` | 显示准备/分析文案 + 不确定脉冲进度条，不设置 `aria-valuenow` |
| 收到旧任务或无关 `jobId` 的进度事件 | 严格丢弃，不修改 `activeJob` |
| 终态后到达延迟节流事件 | 忽略，禁止把已终结任务复活回 `running` |
| `listen()` 建立失败 | 不调用后端命令，报错并清理状态 |
| `app.emit()` 发送失败 | best-effort 忽略，不得中断实际写入任务 |
| 用户在远程 16-skill / 32-copy / 256-leftover 第 1 批中途点取消 | 按钮立刻切为「正在取消…」；第 1 批原子收尾，**不启动第 2 批及后续步骤**；对已成功项照常 prune 清单；返回 `cancelled: true` 并展示橙色已取消结果横幅 |
| 全部选中项均成功且未取消 | 进度条走到 `reloading` 并刷新清单 + 背景列表/计数，随后自动收起面板并弹 `toast.success` |
| 部分项失败（如 5 成功 4 失败） | 面板原位切为橙色结果横幅，展示统计并提供可展开的**全部 4 条**失败明细（本地化文案，不暴露原始 `code:summary` 或敏感路径） |
| 写入已提交但 `loadInventory` 或 `loadCentralSkills` 刷新失败 | 写入结果照常呈现，刷新失败通过 `toast.error` 提示并标记 `requiresInventoryReload`，不伪报写入失败 |
| `Refresh` 或 `Retry` 运行期间用户点击 `×` / 遮罩 | 允许正常关闭弹窗（不锁窗），`finally` 正常清理 listener 与 `refreshProgress` |
| 同一时间外部入口已有 `central_update_jobs` 活跃任务 | 后端返回 `job.central_update_busy`，前端通过 `formatBackendError` 本地化提示且不覆盖已有任务 |

---

## 9. 分阶段实施顺序

1. **阶段 1（后端契约与追踪器）**：新增 `inventory/progress.rs` 追踪器与类型；给 3 个 Result 结构体加 `cancelled`；补齐 `force_update` / `force_mirror` 的 `job_id` 与 `ExclusiveJobRegistry` 租约；运行 `pnpm ipc:codegen` 与 `pnpm docs:gen`。
2. **阶段 2（后端全链路插桩与取消点）**：依次接入 `apply_skill_update_decisions_impl`、`apply_steps.rs`、`additions.rs`、`leftover_cleanup.rs`、`delete/batch.rs`、`core.rs` + `core/batch.rs`（含本地文件暂存与远程分块回调）以及 `force.rs`，确保所有现有单测与 `FakeRunner` 分块断言全绿。
3. **阶段 3（前端 Store 与订阅契约）**：升级 `updateCenterStore.ts`（`activeJob`、`lastResult`、`cancelActiveJob`、`dismissLastResult`、`reloading` 阶段与 `retryRepositories` 进度订阅），补齐 store 单元测试。
4. **阶段 4（UI 进度面板、锁窗与 i18n）**：实现 `UpdateCenterProgressPanel.tsx`，接入 `UpdateCenterDialog.tsx`（含锁窗、取消联动、背景列表/平台计数 best-effort 刷新），同步 `en.json` / `zh.json` 与 `.trellis/spec/` 文档。
5. **阶段 5（测试与全量验收）**：补齐 Rust 单元测试 + Vitest 组件/store 测试，运行定向测试 → `just ci` → Windows 本地 + 远程目标手测验证。

---

## 10. 验证与测试计划

### 10.1 Rust 单元测试（`cargo test`）

- `inventory::progress`：单调递增、节流预算、阶段切换/终态必发、`set_total` 不确定→确定切换、敏感路径/URL 不进入 `currentItem`。
- `inventory::tests`：
  - 多步骤 `apply`（delete + import + update + duplicate + leftover）发出严格有序的 `stepIndex/stepTotal`、阶段转换与最终计数一致。
  - 取消测试：在 `delete_missing` 后 / `updates` 块间 / `leftover` 局部与远程块间置位 `cancel`，验证后续步骤和后续块**零启动**、已成功项已 prune、`result.cancelled == true`。
  - `force_update` 与 `force_mirror`：验证 `central_update_jobs` 独占互斥、精确 `jobId` 取消、以及 `force_mirror` 从 `total=0` 到确定总数的进度转换。
- `central_updates::core::batch_tests` & `leftover_cleanup::tests`：回归断言 `FakeRunner` 调用次数仍严格满足 `ceil(N / 16)`、`ceil(C / 32)`、`ceil(U / 256)`，未退化为逐项远程调用。

### 10.2 前端测试（Vitest）

- `src/test/stores/updateCenterStore.test.ts`：
  - `apply` / `forceUpdateSkills` / `forceMirrorRepositories` 均先 `listen` 后 `invoke`、携带 `jobId`、忽略脏 `jobId` 与终态后迟到事件、`finally` 必调 `unlisten`。
  - `cancelActiveJob` 发送精确 `{ jobId }` 并进入 `cancelling`；重复点击不重发。
  - `retryRepositories` 订阅 `central://skill-update-inventory-progress` 并按 `operationId` 合并与清理 `refreshProgress`。
  - 全成功 `lastResult` 为 `null`；部分失败 / 取消保留完整 `failures`；背景刷新失败仅报刷新错误不伪造写入失败。
- `src/test/components/central/updateCenter/UpdateCenterProgressPanel.test.tsx` *(新增)* & `UpdateCenterDialog.*.test.tsx`：
  - 渲染确定态 / 不确定态进度条（含 ARIA 属性）、当前步骤/阶段/目标项、批次标签、实时计数、Refresh 活跃仓库胶囊。
  - 写入运行态：弹窗 `showCloseButton=false`、`disablePointerDismissal=true`、忽略外部关窗请求、底部按钮变为「取消执行 / 正在取消…」并触发 `cancelActiveJob`。
  - 部分失败 / 取消态：原位显示结果横幅、支持展开超过 3 条的完整失败列表、点击关闭横幅后消失。

### 10.3 全量门禁与手工验收

- 运行 `pnpm ipc:codegen:check`、`pnpm docs:gen:check` 与 `just ci`。
- 在 Windows Tauri 实际安装包/开发构建下，分别在 **Local** 与 **SSH/WSL 远程目标** 手测：
  1. 同时勾选多类决策（更新 + 新增 + 删除）点击 Apply，确认进度条平滑推进且实时展示当前步骤与技能/仓库名；
  2. 点击 Clean leftovers、Force update、Force mirror 与弹窗内 Refresh / Failed Retry，确认共用同一进度面板；
  3. 写入中途点击「取消执行」及尝试按 `Esc`/遮罩，确认无法误关窗且取消能安全停在边界并弹出结果横幅；
  4. 写入完成后确认背景 Central Skills 列表与左侧平台计数已同步更新。
