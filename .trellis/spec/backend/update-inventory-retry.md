# Update Inventory Retry and Relocation Contract

更新中心失败项的分类、重试合并语义，以及技能移动/改名的自动归位规则。

## 1. 失败项分类

仓库检查失败与写入失败分别处理。普通更新、强制更新和仓库镜像共用 `inventory/summary.rs` 的逐项计数。明确取消优先，成功和跳过都为零时有错误即失败，否则有错误为部分成功。跳过不是写入，回读失败不改写已提交结果。一次写入只记一条操作日志，按计划顺序保留前 50 项的安全诊断与截断数。不能归属的失败只记批级原因。

`inventory/reference.rs` 的 `WriteReference` 只在内存中关联原请求、目标代次、技能 UID、来源、指纹、选项和恢复记录。`JournalBinding::NotCreated` 表示确定未建记录，不能用当前查不到记录代替；`Unknown` 不授权写入。展示名、错误文本、日志及旧结果不能重建引用。真实子目录占用见 `inventory/write_windows_tests.rs`，提交未知、副本及清理故障见 `inventory/write_tests.rs`。

定向写入重试与仓库重查分开。`inventory/retry_write.rs` 只接收当前会话的原始引用，普通更新按原顺序去重，强制覆盖必须单独重新确认，镜像只走新预览。在中央锁内先验证原操作 ID、种类、目标、UID、来源和副本归属；不得按技能 ID 顺手恢复另一笔更新或删除。未建记录与原记录消失不可混同。新写入前重验上游快照，回滚后再核本地内容。`fs/operation/retry.rs` 在改动前校验标记和各阶段涉及的目录指纹；冲突保留现场。暂存之后、逐个刷新副本之前和清理之前均重验归属和现场指纹。已提交只补缺失副本或清理，已结案只对账；这两类成功返回 `completed`，不计入 `overwritten`。裁剪清单时保留后来发现的版本。见 `inventory/retry_write_tests.rs`、`write_windows_tests.rs`。

`FailedRepository.retry`（`services/central_updates/inventory/types.rs`）决定前端在 Failed 标签页给出什么动作，写入方必须显式指定：

| 分类                | 语义                                                   | 产生位置                                     |
| ------------------- | ------------------------------------------------------ | -------------------------------------------- |
| `retryable`         | 重跑同一范围可能得到不同结果                           | 快照获取失败、归位执行失败、远端新增收集失败 |
| `decision_required` | 源路径消失且无法唯一定位新位置，需要用户决定保留或删除 | 常规模式归位未命中                           |
| `unknown`           | 本字段出现之前持久化的条目                             | 仅反序列化默认值                             |

`unknown` 是 `Default`，前端对它不提供任何动作。新增失败项写入点必须给出前两类之一，不得依赖默认值。

失败项文案只允许是 `ipc_error::public_message_for_code` 返回的已审阅句子，不得把域错误 Display、传输细节、仓库 URL、本地路径或 token 放进 `error`。技能标识不进文案，需要定位时放 `diagnostics.source_path`。

Snapshot acquisition 写入的失败项还必须带 optional/default `diagnostic_category`，并由同一 typed classifier 同时决定 category 与自动重试资格。refresh/retry 结果携带 optional retry attempted/recovered 计数；旧持久化 inventory 缺少这些字段时读取为 `None`。

refresh/retry Operation Log 最多保存 50 个 `{repositoryId,errorCode,errorCategory}`，保持结果顺序并记录截断数；repository ID 通过有限长度 ASCII allowlist（并经 `redact_operation_details` 筛查），不安全值降级为固定 `batch`。Runtime Log 只保存排序去重 code/category 与 retry counts，且 refresh/retry 分别使用 `update_center.refresh` / `update_center.retry_repositories` 准确的 action，并在 `commands/skill_update_inventory.rs` 经由 `SafeOperationResult` 白名单详情通道与 `skillport::update_center` 告警直接接通（不得依赖 `#[allow(dead_code)]`）。两层均不得读取 failed row 的动态 `error` 生成诊断。

前端 Failed 标签页在 `errorCode === "github_import.transport_failed"` 时优先按 `diagnosticCategory` 区分展示中英文诊断提示（`github_import.archive_timeout` 提示下载超时、`github_import.archive_response_body` 提示传输中断），缺失 `diagnosticCategory` 的历史持久化记录优雅回退至 `backendErrors.github_import.transport_failed`。对 `errorCode === "github_import.configured_token_failed"` 的失败行，与既有「重试」按钮并列提供「打开 GitHub 令牌设置」按钮，点击后关闭更新中心弹窗并导航定位至 `/settings/integrations#github-pat-section`（其它失败行不渲染该按钮）。

## 2. 仓库归属与重试合并语义

### 2.1 Actionable inventory 的仓库归属

检查 scope 只决定本轮检查哪些技能、是否扫描远端新增项，不改变技能已有的仓库归属。凡是从 `PreparedSkillUpdate` 生成的仓库型 `updatable` / `remote_missing`，都必须直接携带 `assignment.repository.id`：

- Skills / Platform scope 即使没有显式 `repository_ids`，也必须写入 `Some(repository_id)`。
- Inventory 计算与 relocation 之间用仓库 ID 和 state 的组合值传递，不得从 state 的 URL / branch 反向猜归属。
- 公开载荷继续使用 `Option<String>` 以读取旧 inventory；新生产的仓库型 actionable item 不得写 `None`。

### 2.2 分片重试

`refresh_skill_update_inventory_impl` 按 `inventory_id = kind:mode:ids` 整体覆盖持久化，前端也整体替换视图。因此**分片刷新必须由后端合并后返回完整清单**，不得让前端自行拼接，也不得用一个更窄的 scope 直接调 refresh 来重试。

`retry_failed_repositories_impl`（`inventory/retry.rs`）的固定顺序：

1. 读基线清单（按 `base_scope`）；`repository_ids` 为空时直接返回基线，不触网、不写库。
2. 用 `compute_skill_update_inventory`（compute/persist 已分离）算出仓库分片，**不落库**。
3. 从 `skill_repository_members` 读取目标仓库当前的 Central member skill ids，供旧 inventory 兼容使用。
4. `merge_inventory_for_repositories` 替换 `updatable` / `remote_added` / `remote_missing` / `failed_repositories`；`unsupported` 与平台桶（platform duplicates / deleted platform copies / orphans）只由全量扫描产出，一律保留基线值。
   - `repository_id = Some(id)`：只按显式 id 是否命中目标仓库判断；显式属于其它仓库的条目不得因 skill id 相同而删除。
   - `repository_id = None`：仅当当前 member skill ids 能证明该技能属于目标仓库时替换；无法证明的旧条目保守保留。
   - 先删除目标基线项再追加分片；分片已变为 up-to-date、没有 replacement 时，旧 actionable row 必须消失。
5. 合并后的 entry keys 必须在进入数据库事务前通过唯一性校验，然后继续使用严格 INSERT 持久化。重复 `(inventory_id, bucket, entity_key)` 返回固定的 `central_updates.inventory_invariant`，不得使用 `INSERT OR REPLACE`、静默 dedup 或“最后一项获胜”。
6. 以 `base_scope` 与基线 mode 落库，`inventory_id` 与 `run.mode` 不受 `mode_override` 影响。

`mode_override` 只改变本次分片查找的内容（例如让 `decision_required` 的技能进入 `remote_missing` 决策桶），不改变面板自身所处的模式。

分片继承基线的 cache policy，使重试看到的与再刷一次该面板一致。

### 2.3 Remote addition 的不可变 Apply 权威

- Refresh 从同一 pinned repository snapshot 生成新增项，并在每个 pending row
  写入同一 full commit SHA 和 repository digest。
- Apply 先按 repository 合并 selections，再读取 selected pending rows；缺失、
  legacy `NULL`、格式错误或混合 identity 只失败该 repository，并保留其 rows。
- Local exact cache hit不得触网；cache miss 只获取持久化 full SHA 并校验摘要。
  SSH / WSL 同样以 full SHA 创建 workspace并校验完整 repository manifest。
- Apply 禁止重新解析 display branch。成功后只删除成功 imported 或明确 skip 的
  pending rows，不影响同批其它 repository 的 partial success。

### 2.4 Commit-SHA 短路、TreeRaw 增量获取与同步时间戳保护

- **同步时间戳保护与短路失效**：`skill_repositories.last_synced_at` 仅对本轮检查成功的仓库更新，失败仓库永不覆盖 `last_synced_at` 与 `last_synced_commit_sha`；`last_synced_commit_sha`（Migration 11）仅在 `Sync` 模式检查成功时写入该仓库解析出的 40 位提交 SHA。当取消跳过远端新增项（`delete_skill_repository_sync_skip` 实际删行）、解绑技能来源（`detach_skill_remote_source` / 无来源 bundle 覆写）或删除已跟踪技能时，必须在同一事务内将所属仓库的 `last_synced_commit_sha` 置为 `NULL`（同时保留 `last_synced_at`），避免后续同提交 `Sync` 刷新误短路。
- **Commit-SHA 短路**（仅在更新中心 inventory 计算时生效，**Force Update / Force Mirror 永不短路**）：解析远端分支最新 `commit_sha` 后、下载树或 tarball 前判定：
  - **Regular 模式**：该仓库全部已跟踪 Central 技能均具有非空且等于远端 SHA 的 `resolved_commit_sha`，且本地目录内容无漂移（存在 `content_digest` 时比对 `sha256-v1:...` 目录内容摘要；否则要求 `skill_update_states` 处于 `UpToDate` 且 `last_remote_hash == latest_remote_hash == local_hash`），缺失本地文件不短路。
  - **Sync 模式**：除满足上述全部已跟踪成员条件外，还要求 `skill_repositories.last_synced_commit_sha == remote_sha`，且该仓库所有现存 `skill_repository_pending_additions` 行均携带匹配的 `resolved_commit_sha` 与一致有效的 `snapshot_digest`。短路时跳过树与 tarball 下载，并过滤掉已 skip/已导入路径后保留有效 pending additions。
  - 任一成员溯源为 `NULL`/不匹配、本地发生编辑、远端提交变化或触发救援操作时，均绕过短路。
- **Update Center `TreeRaw` 增量获取与整仓回退**：未短路且缓存未命中（或 `Bypass`）时，复用递归 Git Tree + 定向 raw blob 原语仅下载已跟踪技能子目录与候选清单（遵循 64 文件 / 8 MiB / 非根目录 `.` 阈值），产出的部分快照以 `CentralUpdateRepositorySnapshot.complete_repository = false` 与显式 `complete_source_paths`（仅记录实际下载完整子树的规范化 `source_path`，不含 `extra_metadata_files`）写入缓存。缓存复用时：`plan = None`（如 `prepare_snapshots_for_repo_refs` / `repository_sync` / `force_mirror`）与 `Sync` 模式必须要求 `complete_repository == true`；仅声明窄范围 `tracked_source_paths` 的 `Regular` 刷新与已跟踪技能 `Apply` 更新在全部目标路径均命中 `complete_source_paths` 时复用部分快照，且不破坏 `content_digest` 校验。`matches_identity` 要求 `complete_repository == true`，因此部分快照永不会冒充整仓 `snapshot_digest`。当树被截断、存在不支持模式/缺失大小、超出阈值、原始读取失败，或 `Sync` 模式发现任何新的未跳过远端新增技能时，必须自动回退至流式 tarball 下载以生成跨 Local / SSH / WSL 一致的不可变整仓 `snapshot_digest`。

Inventory invariant 是内部 fail-closed 错误：IPC code 固定为 `central_updates.inventory_invariant`、`retryable=false`，Operation Log 只记录固定 category / phase，不得写重复 key、skill id、仓库 URL、本地路径或 SQLite 错误文本。全局 legacy unique-constraint 映射不作为 inventory 的错误分类路径。

## 3. 自动归位规则

两种检查模式共用 `unique_relocation_target` + `apply_relocation`（`inventory/relocation.rs`），归位只在**恰好一个**候选满足「同 `skill_id` 且路径不同」时执行：

- 增量模式的候选来自远端新增清单（`collect_remote_added_skills`），并额外校验 addition 的 conflict 不指向别的技能。
- 常规模式没有新增清单，候选来自该仓库已下载的整仓快照：`build_repo_skill_candidates_from_snapshot_at_path(repo, snapshot, None)`。快照已在内存中，**不产生额外网络请求**；同一仓库的多个待归位技能共用一次候选扫描。
- 归位前必须确认新路径没有被别的中央技能占用（`db::get_skill_id_for_repository_source_path`）。
- 0 个候选、多个候选、新路径被占用：不写库，产出 `decision_required` 失败项。

常规模式不构建 `remote_missing` 决策桶、不删除任何技能；这是"常规检查低风险"的边界，归位只做路径跟随。

## 4. 现有实现

- `services/central_updates/inventory/mod.rs` — `compute_skill_update_inventory` / `refresh_skill_update_inventory_impl`，步骤 3 收集 `pending_relocations`
- `services/central_updates/inventory/relocation.rs` — 匹配与落库
- `services/central_updates/inventory/retry.rs` — 分片刷新与合并
- `services/central_updates/inventory/persistence.rs` — inventory entry key 唯一性校验与严格持久化
- `commands/skill_update_inventory.rs` — `retry_failed_update_repositories`，复用 refresh 的进度事件与 Operation Log 结构
- `src/stores/updateCenterStore.ts` — `retryRepositories`（整体替换后端返回的合并清单）

## 5. 测试要求

- Skills + Regular 与 Platform + Regular 基线中，同一仓库同时有 updatable 和 missing skill，再以 Sync repository slice 重试；结果不得重复并可从原 scope inventory reload。
- Skills / Platform 新生产的 updatable 与 remote-missing 必须断言精确 repository id。
- 用旧 payload 形状（`repository_id = null`）覆盖：目标替换、目标变为 up-to-date 后 stale row 删除、非目标 null row 保留。
- 人为构造重复 entry key 时断言 typed invariant、固定 IPC envelope 和旧 run 无修改；错误载荷不得出现数据库结构或动态标识。
- 既有 All / Repositories retry、relocation、platform buckets 和 empty-target no-op 用例保持通过。
