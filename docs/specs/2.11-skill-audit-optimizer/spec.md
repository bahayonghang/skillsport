# SkillPort 2.11: 全 Agent 技能体检（Skill Audit）、三层 Token 预算与安全优化规格

> 状态: 已通过两轮 Grilling、融合 `ref/kitter` 对照分析、远端建单及 Codex（`gpt-6.3-astra` / `xhigh`）独立审阅修订（`TKR-01`–`TKR-17`），待实施（不绑定版本号升级，保持 2.1.0）
> GitHub 父票: [bahayonghang/skillsport#213](https://github.com/bahayonghang/skillsport/issues/213)（仅保留 `enhancement` 标签，不含 `ready-for-agent`）
> 审阅报告: `reports/tickets-review/github-spec-213.md`（修前快照，仓库本地忽略）
> 配套文档: [`tickets.md`](tickets.md)（7 张垂直切片工单）· [`DESIGN.md`](../../../DESIGN.md)（原生玻璃设计契约）· [`CONTEXT.md`](../../../CONTEXT.md)（领域上下文）· [架构决策 0001](../../adr/0001-stay-on-gpui.md) · [2.7 技能用量页规格](../2.7-usage-page/spec.md) · [桌面端用量契约](../../../.trellis/spec/desktop/usage.md) · [后端技能用量契约](../../../.trellis/spec/backend/skill-usage-analytics.md) · 配套优化技能 [`skills/skillport-audit/`](../../../skills/skillport-audit/SKILL.md)
> 依据: 跨 Agent 技能库上下文膨胀与磁盘冗余痛点、Progressive Disclosure（三层按需加载）行业机制、`ref/kitter` 生效管线与安全回滚源码对照分析、Codex `gpt-6.3-astra` / `xhigh` 独立审阅（`TKR-01`–`TKR-17`）、SkillPort 现有 `scanner` / `usage` / `installation` 底层事实，以及 `design-atlas`（`style:native-glass`、`information-hierarchy.md`、`spacing-gestalt.md`、`implementation-gpui.md`、`anti-slop.md`）契约。

## Problem Statement

同时使用 Claude Code、Codex CLI、Cursor、Antigravity、Gemini CLI、OpenCode 等多个 AI 编程工具的重度用户，在长期积累上百个技能后，普遍遇到四类难以直观定位与安全治理的问题:

1. **每轮常驻上下文 Token 悄悄膨胀，甚至触及宿主 8 KB 截断/丢弃崖壁**: AI 编程工具启动会话时会把处于自动可见态的已挂载技能 YAML frontmatter（`name` + `description`）常驻注入系统提示词，冗余描述每轮都消耗输入 Token 并干扰路由判断；Claude Code 与 Codex 还在 ~8 KB 清单预算处压缩描述甚至静默丢弃后续技能。现有 `Usage` 页面聚焦「历史调用排名与活跃热力图」，既不区分「每轮常驻 Catalog 开销」与「触发后按需读入的 Body 体量」，也无法识别已设为手动/条件触发或宿主已禁用的技能，更无法按每个真实 Agent 合并专属根与 Universal 共享根核算当前静态预算与截断风险。
2. **磁盘占用、父目录别名、共享挂载归属与多副本漂移缺乏全局透视**: 技能目录常混杂大体积资产、冗余脚本、`node_modules` 或跨 Agent 的独立 `copy` 副本；多个 Universal Agent 共读 `~/.agents/skills/` 且 Skills CLI global 托管部分安装，缺乏将「逻辑展示、实际挂载与物理内容」清晰拆解的全局视图，也缺乏按 Agent 碰撞方向的同名遮蔽冲突检测（例如 `~/.gemini/config/skills` 遮蔽 `~/.agents/skills`）。
3. **清理与修复风险高、缺少「先归档备份、真实净变化预演、锁内内容复验、断链可重连」的安全闭环**: 直接卸载非 Central 独立副本、本地改过的副本或仍含实体文件的 Platform leftover 容易丢失数据；直接删断链会丢弃原本可重连回 Central 的迁移链接；用户希望在动手前把待处理项放入暂存清单，准确看到每个挂载点影响的全部共享 Agent 与动作模拟后的净空间/净常驻 Token 变化，执行前在锁内复验完整状态防 TOCTOU 漂移，安全归档留痕并支持一键恢复，同时严格屏蔽只读插件、外部 lock 托管项、父目录 `Alias` 与待恢复锁冲突项，且对未接入调用日志源或归属歧义的 Agent 不误判为「长期闲置」。
4. **内容级瘦身（压缩描述、改手动触发、拆入 `references/`、合并同类技能）与多工具 MCP/指令清理缺少协同入口**: 桌面端不应静默改写第三方 `SKILL.md` 正文，但用户需要能直接导出与前后对比脚本兼容的版本化体检快照或复制优化提示词，无缝交由配套的 Agent 优化技能（`skills/skillport-audit/`）及只读零副作用的 `skillport-cli audit` 执行深度瘦身、手动触发切换、MCP 排查与清理前后实测对比。

## Solution

在坚守 [DESIGN.md](../../../DESIGN.md) 的 `style:native-glass` 原生玻璃工作台架构、四条主题链 WCAG 2.2 AA 对比度门禁、Windows DirectWrite `NORMAL (400)` / `SEMIBOLD (600)` 双字重、新增实体数据底面在不透明链 `alpha == 1.0`（保留共享 `scrim` 遮罩与透明按钮既有例外）与零魔改 GPUI 引擎的前提下，构建「**桌面端 Skill Audit 页面 + 后端确定性体检/安全归档与断链修复引擎 + 零副作用只读 `skillport-cli audit` + 仓库内置 `skills/skillport-audit/` 技能**」四位一体方案:

1. **独立导航入口与 Local-only 安全边界**:
   - 在侧栏 `Insights` 分组新增独立入口 **技能体检 / Skill Audit**（排在 `Usage` 与 `Operation Logs` 之间），注册唯一 Kubai `line` 图标 `Stethoscope`（受跨区域唯一图标单测守卫）。
   - 首版明确限定于 **Local 目标**（与 `Rules`、`Skills CLI` 契约一致）；当用户处于 SSH 或 WSL 目标时，页面清晰展示「仅支持 Local 目标」说明、原因与一键切回 Local 入口，绝不隐式扫描本机充当远程状态。
2. **五态可见性感知、三键分离模型、三层诚实静态口径与 6 类确定性诊断（零主观评分、零虚构基准）**:
   - **五态可见性（`SkillVisibility`）与宿主配置禁用只读感知**（纯只读不写源文件）:
     - 统一定义 5 个状态及确定性优先级: `DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic`，伴随 `visibility_source` 说明来源。
     - **仅 `Automatic`（完整估算）与 `NameOnly`（仅 `name`）计入 Agent 每轮常驻 Catalog Tokens**；`ManualOnly`、`Conditional`、`DisabledByHost` 与**被高优先级根遮蔽的条目**常驻开销计为 `0` 且免触发 `heavy_catalog`。Agent 摘要统一拆列 4 组计数: `Automatic`、`NameOnly`、`Manual & Conditional`、`Disabled`。
   - **三键分离与所有权模型（`TKR-03`）**:
     - 每个体检条目显式区分三键: **逻辑展示键（`display_key = agent_id::mount_key`）**、**实际挂载位置键（`mount_key = canonical_parent/entry_name`）**与**物理内容键（`physical_key = realpath`）**。
     - 写入与暂存队列以 `mount_key` 为去重与合并单位；对 Universal `~/.agents/skills/` 等多 Agent 共享挂载，完整标注 `affected_agents` 列表；读取 Skills CLI `.skill-lock.json` 与只读插件元数据标出所有权，对外部 lock 托管、只读插件、父目录 `Alias` 及归属不明项一律禁止写入并注明原因。
   - **三层指标**（坚持 SkillPort 既有 CJK 1:1 / 其他非空白 3.8:1 向上取整估算公式，不采用对中文失真的 `bytes/4`，所有 Token 数字均显式标注「静态估算」，绝不冒充实时账单 Token）:
     1. **Catalog Tokens（常驻上下文开销）**: 对每个受支持 Agent 依固化有序扫描根表（含 Antigravity Desktop/CLI `~/.gemini/config/skills` > `~/.agents/skills` `firstWins`、Codex/Claude `keepAll`、Cursor `firstWins`、OpenCode `lastWins`、其余单根 `firstWins`，其中 Codex 插件按 `~/.codex/config.toml` `[plugins]` 启用态与最新版本精选）先做 canonical 路径去重，再按碰撞策略判定生效项并累加常驻估算。
     2. **宿主 8 KB 清单崖壁校验（`TKR-10`）**: 按锁定序列化模板与标准化名称升序分别估算 Claude Code / Codex 清单字节数（`estimated_catalog_bytes`）及严格 `<= 8,000 B` 下可完整纳入数（`included_count`），严格 `> 8,000 B` 触发 Danger 截断/丢弃预警（双档预警: Warning `> 2,000 tokens` 或 `> 20 automatic`；Danger `>= 5,000 tokens` 或 `>= 50 automatic` 或 `estimated_catalog_bytes > 8,000 B`）。
     3. **Body Tokens（触发正文体量，`TKR-11`）**: 统一计算**去除 YAML frontmatter 后的正文**静态估算 Token 与**正文行数**。
     4. **Disk Footprint（目录磁盘占用）**: 递归统计技能目录真实字节数，区分「物理磁盘占用（按 `physical_key` 去重只计 1 份）」与「逻辑挂载展示」。
   - **轻量只读全局指令摘要**: 扫描已检测 Agent 对应的全局指令文件（`~/.claude/CLAUDE.md`、`~/.codex/AGENTS.md`、`~/.gemini/GEMINI.md` 等）字节数与静态估算 Token，以可折叠轻量信息条呈现（不做页内修改）。
   - **6 类确定性诊断规则（内置固定常量阈值，不展示 0-100 主观健康分）**:
     - `stale`（长期闲置，`TKR-08`）: 按显式 Agent ↔ Usage `source` 映射表读取对应 `source` 历史事实，支持页内切换 `30 / 60 / 90` 天阈值（默认 `30` 天未调用或从未调用）；**无可用日志源标 `usage_coverage = unavailable`、同名跨根归属不清或歧义记录标 `usage_coverage = ambiguous`，两类均豁免 `stale` 防误杀**。
     - `heavy_catalog`（常驻描述过长）: 处于 `Automatic` 生效态的单技能 Catalog > `120` 估算 Tokens（或 > `400` 字符）；单 Agent 总常驻触发双档预警或 `> 8,000 B` 宿主截断风险。
     - `heavy_body`（触发正文臃肿）: **去除 frontmatter 后的正文行数 > `500` 行** 或 正文 Body > `3,500` 估算 Tokens。
     - `heavy_disk`（目录体积过大）: 物理目录占用 > `1 MiB`（`1,048,576` 字节，并列出 Top 5 体积子项）。
     - `duplicate_or_shadow`（多副本重复 / 同名遮蔽）: 同一技能在多位置以独立物理目录 `copy` 存在（排除父目录软链形成的 `Alias` 别名），或同一 Agent 生效链路上出现同名遮蔽冲突（依据该 Agent 的 `firstWins` / `lastWins` 方向标出遮蔽者与被遮蔽者）。
     - `broken_or_leftover`（失效断链 / 损坏 / 残留）: 悬空 symlink/Junction、指向存在但缺少有效常规 `SKILL.md` 的目录链接、缺少或无法解析有效 `SKILL.md`、或 Central 已删除的 Platform leftover；若断链在 Central 存在唯一同名有效母本，标记 `repairable_central_uid` 供优先重连修复。
   - **可选项目级只读汇总**: 默认主视图仅扫描全局已启用/已检测 Agents（含 Universal `~/.agents/skills`），筛选栏提供显式关闭态的「包含已登记项目技能（只读汇总）」开关，开启后附带展示已登记项目的技能体量与常驻估算（只读，不参与首版批量改写）。
3. **Design Atlas 原生玻璃排版与工作台交互（Structure Before Style）**:
   - **顶部 56 px `PageHeader`** + **单条 4 格分段预算摘要条（Segmented KPI Strip）**（物理总磁盘占用、最高负载 Agent 每轮常驻估算与五态分布、可优化项数、当前暂存净变化摘要；`display` + `tnum` + `NORMAL (400)`，严禁拆成散落方砖或虚构基准 `46a`）。
   - **Agent 作用域条 + 诊断筛选条**: 显示合并 Universal 后的真实总常驻估算、五态计数与 `> 8,000 B` 截断风险标 + 6 类问题筛选 + `30/60/90d` 闲置切换 +「包含项目（只读）」开关 + 轻量全局指令摘要入口。
   - **主区双栏（宽屏 >= 940 px 左右分栏 / 窄屏切页，严格复用 `Usage` 几何）**:
     - 左栏虚拟表支持**指针范围选（`Shift+Click`）**与**纯键盘多选（`Space` 逐项勾选、`Shift+Up/Down` 键盘范围选、`Ctrl+A` 仅选当前可见可写项、`Esc` 清空）**，展示可见性/挂载徽章（`Manual` / `NameOnly` / `Disabled` / `Alias` / 被遮蔽 / 共享多 Agent 标记）；
     - 右栏检查器展示三层构成、五态可见性来源、Top 5 大文件、全部挂载 Agent / 受影响共享 Agent 与遮蔽关系、触发的诊断原因及建议动作。
   - **底部悬浮暂存优化栏（Staging Dock，`TKR-03`/`TKR-15`）**: 按 `mount_key` 合并暂存，刷新后自动 `reconcile` 清洗失效/只读/`Alias`/锁托管项；切换筛选器提示「已选 N 处挂载（含 M 处在当前筛选外）」；**实时变化数值直接复用后端 `simulate_batch_plan` 净变化模拟结果**（明确拆列「移除挂载空间 / 归档占用 / 净物理磁盘变化」与重算遮蔽后的各 Agent 净常驻 Token 变化，允许显示正值 `+N`）。
4. **分级安全优化、断链智能修复、锁内完整复验与双层归档（Skill Archive）**:
   - **五类互斥清晰动作（`TKR-01`/`TKR-12`）**:
     1. `RepairBrokenLinkToCentral`: 命中 Central 唯一有效母本的断链原地重连修复（同父目录临时移走旧链接 → 调用 `directory_link` 重建 → 失败原位回滚）。
     2. `UnlinkCentralBacked`: 仅对指向 Central 的链接或与 Central 内容哈希完全一致的 `copy` 直接解绑（保留 Central 母本）。
     3. `ArchiveAndRemove`: **一切非 Central 托管或内容偏离 Central 的实体目录（含仍保留实体文件的 Platform leftover）均必须走先归档再移除**，先完整复制至 `<app_data_dir>/archive/skills/<timestamp>-<agent>-<skill>-<short_id>/`、核验 SHA-256 并原子写入 `manifest.json`，再移除原挂载；「归档记录」抽屉支持一键恢复（冲突拒覆）或移入系统回收站。
     4. `DeduplicateToSymlink`: 将与 Central 内容一致的独立 `copy` 通过「同父目录临时 rename → 建新链接 → 失败原位 rename 回滚 → 成功删除临时目录」原子收敛为链接。
     5. `CleanBrokenLink`: **仅限确认无有效载荷的不可修复链接槽位**（悬空链接，或指向现存但缺少 `SKILL.md` 目录的链接——确认后**仅移除链接本身，目标目录内容绝对保留**）；`unreadable_entry` 与归属不明槽位一律拒绝写入。
   - **锁内全量防 TOCTOU 复验（`TKR-02`）**: 预演生成每项 `expected_fingerprint`（链接槽位状态与完整目录内容 SHA-256），获取 `CentralMutationLock` 后执行前**在锁内重新评估链接有效性、Central 匹配与动作资格，并对依赖内容一致性的写入复算完整内容 SHA-256**，发现外部改动（含同大小同时间戳改内容或断链已自行恢复）则该项记 `skipped(drift)` 拒绝静默覆盖。
5. **只读零副作用 `skillport-cli audit` 与配套优化 Skill 协同（`TKR-04`/`TKR-07`/`TKR-13`/`TKR-14`）**:
   - `skillport-cli` 在 `CliContext::open_default()` 之前优先分派 `audit`（支持显式隔离根或隔离环境变量，数据库不存在时只读降级为无 Usage 历史且不建任何目录/DB 文件）；扩展 `CommandOutput` 透传非致命 `warnings` 至标准 `SuccessEnvelope.warnings`；`--output` 写出与 `archive_and_diff.py compare` 兼容的版本化 `AuditSnapshot`（同轮清理前后使用同一后端生成快照）。
   - 仓库内 [`skills/skillport-audit/`](../../../skills/skillport-audit/SKILL.md) 同步对齐五态可见性、正文行数 > 500、同源对比与独立单元测试。

## User Stories

### 扫描、五态可见性感知与三层静态预算透视

1. 作为同时使用 Claude Code、Codex、Cursor、Antigravity、OpenCode 与 Gemini CLI 的重度用户，我希望在侧栏 `Insights` 下打开「技能体检 / Skill Audit」页面，一次看清本机所有已启用/已检测 Agents 挂载的全部技能，而不必逐个打开终端目录排查。
2. 作为关注每轮上下文开销的用户，我希望每个技能都明确拆分为「常驻 Catalog Tokens（frontmatter）」「触发 Body Tokens（去除 frontmatter 后的正文与正文行数）」和「目录磁盘占用」，所有 Token 数字明确标注为静态估算，避免把按需正文误当成每轮常驻消耗。
3. 作为已经将部分低频技能设为 `disable-model-invocation: true`、带 `paths` 条件挂载、或在 Codex/Claude/OpenCode 宿主配置中禁用的用户，我希望这些技能按确定性优先级（`DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic`）被准确归类，非自动/非仅名称项常驻 Catalog Tokens 记为 `0` 且不误触 `heavy_catalog`，同时能看到每个 Agent 下四组可见性分布计数。
4. 作为重度使用 Claude Code 或 Codex 的用户，我希望在某 Agent 的自动常驻清单估算字节严格超过 `8,000 B`（或超过 20 / 50 个自动技能）时看到明确预警与按确定性序列化算法算出的可完整纳入数 `included_count`，及时察觉描述截断或静默丢弃风险。
5. 作为使用 Universal `~/.agents/skills` 与多扫描根的用户，我希望每个真实 Agent 依有序扫描根合并专属根、Universal 共享根与已启用插件根并经 canonical 去重核算总常驻预算，全局物理磁盘按 `physical_key` 去重只算 1 份，且父目录软链 `Alias` 不误报为重复 `copy`。
6. 作为在多个位置装过同名技能的用户，我希望系统按对应 Agent 的真实碰撞方向（`firstWins` / `lastWins` / `keepAll`）标出同名遮蔽冲突，让我一眼看清生效的是哪一份，且被遮蔽项不重复计入每轮常驻 Catalog Tokens。
7. 作为想排查额外常驻上下文负担的用户，我希望在页面看到已检测 Agent 对应的全局指令文件（`CLAUDE.md`、`AGENTS.md`、`GEMINI.md` 等）的只读字节数与静态 Token 估算。
8. 作为同时在多个项目里装了项目级技能的用户，我希望默认主视图保持聚焦全局 Agents 的加载速度，但可以手动打开「包含已登记项目技能（只读汇总）」开关查看项目技能开销。

### 确定性诊断、筛选与检查器

9. 作为不信任黑盒分数的工程师，我希望所有问题都基于 6 类公开透明的实测规则与固定阈值，不显示无依据的 0-100 主观健康分。
10. 作为使用尚未接入 Usage 日志解析或存在同名调用歧义的 Agent 用户，我希望系统按对应 Agent 的 `source` 严格映射调用事实，将无日志源标为 `unavailable`、归属不清标为 `ambiguous` 并均豁免 `stale`，防止误删在用技能。
11. 作为想优先处理最大浪费源的用户，我希望在左侧高密度表格中按常驻 Tokens、触发体量、磁盘占用、闲置天数或技能名排序，并按 Agent 胶囊与 6 类诊断标签快速过滤。
12. 作为想核实细节再决定是否清理的用户，我希望点击表格中任意技能就能在右侧检查器直接查看三层构成、五态可见性来源、Top 5 大文件、所有挂载 Agent / 受影响共享 Agent 与遮蔽关系以及触发诊断的具体原因，而左侧列表不跳动、不丢滚动位置。

### 暂存清理、断链修复、双层安全归档与防漂移保护

13. 作为需要批量筛选清理的用户，我希望同时支持鼠标 `Shift+Click` 范围选与纯键盘操作（`Space` 逐项勾选、`Shift+Up/Down` 范围选、`Ctrl+A` 仅全选当前可见可写项、`Esc` 清空）；重新体检后失效/只读/`Alias`/锁托管项自动从暂存队列清洗，切换筛选条件时 `Staging Dock` 明确提示「已选 N 处挂载（含 M 处在当前筛选外）」。
14. 作为担心误删共享技能或看错预期收益的用户，我希望 `Staging Dock` 与居中毛玻璃确认弹窗按 `mount_key` 合并去重、完整列出受影响的全部共享 Agent，并基于后端 `simulate_batch_plan` 如实展示「移除挂载字节 / 归档新增字节 / 净物理磁盘变化」与重算遮蔽后的各 Agent 净常驻 Token 变化（含断链修复可能带来的 `+N` 正增量）；执行前在锁内复验完整状态与内容 SHA-256，捕获外部改动（含同大小同时间戳改动或断链已自愈）并记为 `skipped(drift)`。
15. 作为曾移动目录导致出现断链的用户，我希望命中 Central 唯一有效母本的断链优先走 `RepairBrokenLinkToCentral` 原地重连，无法匹配的断链走 `CleanBrokenLink` 仅移除链接槽位本身（绝不删除现存目标目录里的文件），不可读或归属不明槽位拒绝写入。
16. 作为清理已被 Central 托管且内容一致的平台副本的用户，我希望系统直接将其从对应 Agent 解绑并保留 Central 母本，不制造冗余归档副本。
17. 作为清理非 Central 独立副本、本地修改过副本或仍含实体文件的 Platform leftover 的用户，我希望所有实体目录在移除前一律先完整归档至 `<app_data_dir>/archive/skills/`（附带 `manifest.json` 与校验和），以便在「归档记录」抽屉一键按原路径恢复或确认后移入系统回收站。
18. 作为在多个 Agent 间存在多份相同 `copy` 副本的用户，我希望一键将重复 `copy` 收敛为指向 Central 的链接，且转换过程具备同父目录临时 rename 原子回滚保护，失败时原文件完好无损。
19. 作为安装了只读插件、Skills CLI `.skill-lock.json` 外部托管项、父目录 `Alias` 或存在待恢复锁冲突的用户，我希望这些条目清晰展示但禁用勾选并说明原因，且后端服务同样强制拦截越权写入。

### 内容瘦身协同、CLI 与远程目标边界

20. 作为发现某个技能 `description` 过长、正文超 500 行或适合零删除改 Manual-Only 的用户，我希望在检查器一键复制优化提示词或导出版本化体检快照，交给配套 `skillport-audit` Skill 执行规范瘦身或合并，桌面端本身不静默改写第三方 `SKILL.md`。
21. 作为在终端或 AI Agent 中工作的用户，我希望在空目录或隔离环境下运行 `skillport-cli --json audit` 不产生任何默认数据目录或数据库副作用，局部配置/插件目录读取异常能真实透传至顶层 `warnings`，且 `--output` 导出的版本化快照能直接与 `archive_and_diff.py compare` 完成同源前后对比。
22. 作为当前处于 SSH 或 WSL 远程目标的用户，我希望打开 Skill Audit 页面时看到清晰诚实的「当前仅支持 Local 目标」说明与一键切换回 Local 的按钮。

### 响应式布局、无障碍与隔离真机验收

23. 作为在窄窗（`760x480`、`1024x640`）或 `80% / 100% / 150%` 字号缩放下的键盘用户，我希望表格按优先级收起次要列并把收起字段放入 tooltip，宽屏分栏在 `< 940 px` 内容宽切为单栏，且全流程（浏览、范围勾选、确认执行、归档恢复与取消）完全不依赖鼠标指针即可完成。
24. 作为在浅色/深色 Mica 与实色/高对比/减透明模式下的用户及验收工程师，我希望新增实体数据底面与确认弹窗面板满足四链 WCAG 2.2 AA（保留共享 `scrim` 与透明按钮既有例外）、`DA15` 光标策略、60 秒空闲帧 `<= 1` 预算，且真机端到端写入验收在完全隔离用户主目录与 `--data-dir` 的独立环境下完成，绝不触碰真实日常技能目录。

## Implementation Decisions

### D1. Core 技能体检服务边界（`skillport-core` 新增 `skill_audit` 领域模块）

- **数据访问与操作注册硬契约**: 所有数据库查询必须显式调用 `crate::db::repos::*_repo`（严禁新增 `db::<repo_fn>` 广调用，确保不突破 `scripts/tests/contracts/rustBoundaryContract.test.mjs` 的 `388` 基线）；所有供 GPUI `bridge.rs` 调用的读写入口统一封装在 `crates/skillport-core/src/operations/skill_audit.rs`（单点解析 `TargetContext`，不得混用 `state.active_target()` 与 `state.active_db()`）并在 `crates/skillport-core/src/ipc_registry.rs` 的 `__skillport_runtime_commands!` 注册日志策略。
- **三键分离与所有权判定（`TKR-03`）**:
  - `display_key`: `format!("{agent_id}::{mount_key}")`，用于 UI 列表与单 Agent 展示；
  - `mount_key`: 挂载目录规范父路径 + 入口名（跨 Agent 共享 `~/.agents/skills/<slug>` 映射至同一个 `mount_key`，并聚合出 `affected_agents: Vec<String>`）；
  - `physical_key`: 入口经 `realpath`/规范解析后的物理目录路径，用于全页物理磁盘去重与重复 `copy` 识别；
  - 所有权检查: 结合只读插件元数据（`is_read_only`）、Skills CLI `.skill-lock.json` 归属记录与 `fs_db_operations`（`has_pending_recovery`），产出 `ownership: ManagedCentral | ManagedLocal | SkillsCliManaged | ReadOnlyPlugin | ParentAlias | Unknown`，仅 `ManagedCentral` 与 `ManagedLocal`（且无待恢复冲突）允许进入写入队列。
- **固化有序扫描根与碰撞策略表（`TKR-09`）**:
  - 在 `skill_audit` 模块中声明完整的内置 Agent 有序扫描根表（不直接盲用仅含单根的 `scan_roots_for_agent`）:
    - `antigravity`（Desktop/CLI）: `[~/.gemini/config/skills (User), ~/.agents/skills (User)]`，碰撞 `firstWins`；
    - `codex`: `[~/.codex/skills (User), ~/.agents/skills (User), <enabled latest ~/.codex/plugins/cache/.../skills> (Plugin)]`，碰撞 `keepAll`；
    - `claude-code`: `[~/.claude/skills (User), <enabled ~/.claude/plugins/.../skills> (Plugin)]`，碰撞 `keepAll`；
    - `cursor`: `[~/.cursor/skills (User), ~/.agents/skills (User)]`，碰撞 `firstWins`；
    - `opencode`: `[~/.agents/skills (User), ~/.config/opencode/skills (User)]`，碰撞 `lastWins`；
    - 其他 Universal Agents: `[<agent.global_skills_dir> (User)]`（若非 Universal 则仅自身根），碰撞 `firstWins`；自定义/未知 Agent: 仅 `[agent.global_skills_dir (User)]`，碰撞 `firstWins`。
  - 扫描插件目录与宿主配置（`~/.claude/settings.json`、`~/.codex/config.toml`、`~/.codex/plugins/cache`）时，禁止沿用 `.ok()` / `Err(_) => return` / `.flatten()` 静默吞错；每条失败显式记录带来源标识与错误类的非致命 `AuditWarning`（`TKR-13`）。
- **五态可见性（`SkillVisibility`）优先级与计数归组（`TKR-06`）**:
  - 枚举值固定为 5 项: `DisabledByHost`、`ManualOnly`、`Conditional`、`NameOnly`、`Automatic`；
  - 多规则同时命中严格按优先级 **`DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic`** 取唯一终态，并保留 `visibility_source`；
  - Agent 摘要计数固定拆为 4 组: `automatic_count`、`name_only_count`、`manual_or_conditional_count`、`disabled_count`；仅 `Automatic`（完整估算）与 `NameOnly`（仅 `name`）计入 `catalog_tokens_estimate`。
- **Claude / Codex 8 KB 预算确定性序列化与边界规则（`TKR-10`）**:
  - 仅对非遮蔽且处于 `Automatic` / `NameOnly` 的技能按标准化名称升序（相同时按 `mount_key` 升序）序列化估算:
    - Claude Code: `Automatic` 按 `- {name}: {desc_truncated_250_chars}\n` 计 UTF-8 字节，`NameOnly` 按 `- {name}\n` 计；
    - Codex: 固定 `<skills_instructions>` 外壳字节常量 + 每条 `- {name}: {desc} (file: {path})\n`（`NameOnly` 仅 `- {name} (file: {path})\n`）；
  - 累加字节数得到 `estimated_catalog_bytes`，逐条累加且不超过 `8,000 B` 的条目数记为 `included_count`；**严格超过 `8,000 B`（`> 8,000`）判定为 `host_truncation_risk = true` 并升级 Agent `budget_tier = Danger`**（`7,999 B` 与 `8,000 B` 均不触发超限预警）。
- **Body 正文口径与 Usage 映射（`TKR-08`/`TKR-11`）**:
  - `body_lines` 与 `body_tokens` 均严格基于**去除 YAML frontmatter 后的正文**（兼容 UTF-8 BOM、CRLF 与文件末尾无换行），`heavy_body` 触发条件为 **`body_lines > 500 || body_tokens > 3_500`**。
  - 显式声明 Agent ↔ Usage `source` 映射表: 仅按当前 Agent 对应 `source` 读取调用统计；对无可用日志源的 Agent 标 `usage_coverage = unavailable`，对同名跨根无法唯一归属或 Usage 存在同名歧义（`Ambiguous`）的条目标 `usage_coverage = ambiguous`，二者均豁免 `stale`。
- **断链与可修复探测**:
  - 悬空 symlink/Junction 以及指向存在但缺少常规 `SKILL.md` 文件的目录链接均判定为 `broken_or_leftover`；按原目标末段名或链接目录名在 Central（`is_central = 1`）做唯一匹配，命中且目标含有效 `SKILL.md` 时填充 `repairable_central_uid`。

### D2. 双层安全归档（Skill Archive）、断链修复、净变化模拟与锁内防 TOCTOU 原子执行

- **归档路径与清单**: `<app_data_dir>/archive/skills/<YYYYMMDD-HHMMSS>-<agent_id>-<skill_slug>-<short_id>/` + 原子落盘 `manifest.json`（含 `schema_version`、`archive_id`、`archived_at_ms`、`mount_key`、`affected_agents`、`skill_id`、`skill_name`、`original_path`、`original_link_type`、`symlink_target`、`reason`、`content_sha256`、`byte_size`、`catalog_tokens`、`body_tokens`）。
- **五类安全动作矩阵（`TKR-01`/`TKR-12`）**:
  - `RepairBrokenLinkToCentral`: 针对带唯一 `repairable_central_uid` 的断链，锁内复核 Central 母本有效后同父目录临时移走旧链接并调用 `directory_link` 重建链接，失败原位还原。
  - `UnlinkCentralBacked`: 仅对指向 Central 的链接或锁内完整 SHA-256 确认与 Central 一致的 `copy` 直接解绑（保留 Central 母本）。
  - `ArchiveAndRemove`: **适用于一切非 Central 托管或内容偏离 Central 的实体目录，包括仍保有实体文件的 Platform leftover**；先完整复制到归档目录、校验目录内容 SHA-256 并落盘 `manifest.json`，再移除原挂载；任一步失败立即清理残留归档并保持原位置完好。
  - `DeduplicateToSymlink`: 对锁内 SHA-256 确认与 Central 一致的独立 `copy`（或经确认走 `ensure_centralized` 后）执行「同父目录临时 rename → 建链接 → 失败原位 rename 回滚 → 成功删除临时目录」。
  - `CleanBrokenLink`: **仅限不可修复且无实体载荷的链接槽位**（`broken_link` 悬空链接，或指向现存但缺少常规 `SKILL.md` 目录的链接——确认后**仅移除链接本身，绝不触碰目标目录中的任何文件**）；`unreadable_entry` 与归属不明槽位一律拒绝写入。
  - `RestoreFromArchive` / `TrashArchive`: 恢复时校验目标路径无冲突（冲突拒覆并返回结构化错误），成功后清理归档；彻底删除走系统回收站。
- **按 `mount_key` 合并、锁内完整 TOCTOU 复验与净变化模拟（`TKR-02`/`TKR-03`/`TKR-15`）**:
  - `simulate_batch_plan(audit_snapshot, selected_mount_keys)` 按 `mount_key` 去重合并动作，完整返回每项受影响的 `affected_agents`、分组计划、每项 `expected_fingerprint`（链接槽位状态 + 目录完整内容 SHA-256），并精确模拟批处理后的净指标: `removed_mount_bytes`、`archive_added_bytes`、`net_physical_disk_delta_bytes` 及重算遮蔽关系后的逐 Agent `net_catalog_tokens_delta`（允许正值 `+N`，例如修复断链或移除遮蔽胜出项后下方副本生效）。
  - 执行前获取 `CentralMutationLock`，在锁内逐项**重新判定链接有效性、Central 匹配、所有权、只读/待恢复状态，并对内容敏感操作复算完整目录内容 SHA-256**；任何漂移（含同大小同时间戳改内容或断链已自愈）均将该项记为 `skipped(drift)` 绝不静默覆盖；批处理结束写入脱敏 Operation Log 并触发 Local 刷新。

### D3. 只读零副作用 `skillport-cli audit` 与版本化快照契约（`TKR-04`/`TKR-13`/`TKR-14`）

- **零副作用启动分派**: `skillport-cli` 在调用 `CliContext::open_default()` 之前先识别并分派 `audit`（支持显式隔离根参数 `--data-dir` / 隔离用户主目录环境变量，且在任何路径解析前完成绑定）；当数据库文件不存在时，只读降级为无 Usage 历史且**绝不创建任何数据目录或 SQLite 文件**。
- **参数与标准信封警告透传**: 支持 `--json`、可重复 `--agent <id>`、`--source <all|user|plugin>`、`--issue <stale|heavy-catalog|heavy-body|heavy-disk|duplicate|broken>`、`--unused-days <30|60|90>`、`--include-projects`、`--output <path>`；扩展 `CommandOutput` 携带 `warnings: Vec<String>` 并在 `render_success` 透传至 `SuccessEnvelope.warnings`（不再硬编码空数组）。
- **版本化快照与同源对比契约**: `--output <path>` 写出版本化 `AuditSnapshot` JSON（含 `schema_version`、`warnings` 及与 `skills/skillport-audit/scripts/archive_and_diff.py compare` 兼容的 `summary`/`agents`/`skills` 键）；`skills/skillport-audit/SKILL.md` 规定同一轮清理前后的 `before` / `after` 快照必须由同一后端生成，杜绝跨源假差值。

### D4. GPUI 页面架构、Design Atlas 排版契约与令牌约束（`TKR-03`/`TKR-06`/`TKR-15`/`TKR-16`/`TKR-17`）

- **状态归属**: `SkillAuditModel` GPUI `Entity` 持有 Local 快照、筛选/排序/闲置天数/选中项、按 `mount_key` 存储的暂存队列（每次刷新执行 `reconcile` 自动清洗失效/只读/外部 lock 托管/`Alias`/待恢复项；维护 `anchor` 同时支持指针 `Shift+Click` 与纯键盘 `Space` / `Shift+Up/Down` / `Ctrl+A` / `Esc`）、归档记录与任务代次；`Staging Dock` 与确认弹窗直接消费 `#215` 的 `simulate_batch_plan` 净变化与 `affected_agents` 列表，绝不在视图层重算估算。
- **视觉层级与不透明例外边界**: 严格遵守 `content-bg` -> `card-bg` -> `tile-bg`（无嵌套卡片、无卡片阴影、4 px 栅格、`DA15` 光标策略、空闲 60 秒帧 `<= 1`）；侧栏新增 `Route::SkillAudit` 配唯一 Kubai `Stethoscope` 图标；不透明链 `alpha == 1.0` 断言限定至 Skill Audit 新增实体数据底面、占比条轨道/填充、分段预算条与不透明弹窗面板，明确保留 `design_drift.rs` 共享 `scrim` 半透明遮罩与 `contrast.rs` 透明按钮的既有例外。

## Testing Decisions

坚持只测外部可观察行为，覆盖四个最高接缝:

1. **Core 最高接缝（`skillport-core`）**: 隔离 `TempDir` + `mem_pool()`，覆盖五态可见性优先级与 4 组计数、Antigravity/Codex/Claude/Cursor/OpenCode 有序多根与碰撞方向、Claude/Codex `7,999 / 8,000 / 8,001 B` 与中间超长条目边界、正文 `500 / 501` 行 + 长 frontmatter + CRLF + 末尾无换行、Agent ↔ Usage `source` 映射与 `unavailable`/`ambiguous` 免误杀、三键分离与 Skills CLI `.skill-lock.json` 禁写、Platform leftover 实体目录强制归档、断链动作矩阵（悬空 / 现存缺 `SKILL.md` 目录保底内容不变 / `unreadable_entry` 拒写 / 命中 Central 重连）、锁内 SHA-256 复验（同大小同时间戳改内容 + 断链自愈两个反例）、`DeduplicateToSymlink` 失败原位回滚、`simulate_batch_plan` 净变化模拟（含正增量与遮蔽重算）、非致命插件/配置 `warnings` 收集，以及 `rustBoundaryContract.test.mjs` 与 `operations::tests` 守卫。
2. **CLI 与配套 Skill 最高接缝（`skillport-cli` + `skills/skillport-audit/`）**: 空环境只读运行 `skillport-cli --json audit` 断言零目录/零 DB 创建；局部损坏进入顶层 `warnings` 且 exit 0；CLI `--output` 快照喂给 `archive_and_diff.py compare` 端到端通过；必跑 `python -m unittest discover -s skills/skillport-audit/tests -p "test_*.py"` 并在环境具备 `qiaomu-meta` 脚本时复跑四步门禁。
3. **Desktop 最高接缝（GPUI 挂载与静态门禁）**: 参照 `tests/usage_page*` 覆盖 Local/SSH/WSL 守卫、`80% / 100% / 150%` 双语缩放与宽窄分栏、纯键盘（`Space`/`Shift+Up/Down`/`Ctrl+A`/`Esc` 无指针）与鼠标 `Shift+Click` 分开验收、`reconcile` 与跨筛选暂存计数、共享多 Agent 提示与 `simulate_batch_plan` 净变化展示、5 组确认弹窗与 TOCTOU `drift` 反馈；扩展 `tests/contrast.rs`、`tests/design_drift.rs`（保留共享 `scrim`/按钮例外）、`tests/style_guard.rs` 与 `nav_entries` 图标唯一性测试。
4. **Windows 11 真机验收接缝（`#220`）**: 在独立测试 Windows 账户或完全隔离 `USERPROFILE`/`HOME` + `--data-dir` 下执行完整端到端写入验收（断链重连、实体 leftover 归档、恢复、收敛），写入前核实全部目标规范路径均位于验收隔离根内。

## Out of Scope

- SSH / WSL 远程目标的体检扫描、远程归档备份与远程去重写入（首版显式引导切回 Local）。
- 0-100 主观健康度评分、星级评价或未经实测的「节省 80% Token」静态宣传文案。
- 在 GPUI 页面内解析或修改各 Agent 的 MCP 配置文件（由配套 `skills/skillport-audit/` 在 Agent 侧处理）。
- 在 GPUI 页面内自动改写或合并 `SKILL.md` / `description` / `agents/openai.yaml`（桌面端一键切换触发模式留待后续独立 Spec）。
- 在设置页新增 6 类诊断阈值的自定义表单（首版固化为清晰常量）。
- 引入第三方模型分词器（如 `tiktoken-rs`）或粗略 `bytes/4` 估算。
- 不照搬 `ref/kitter` 冲突机制: Go/MyGO 重写（违背 ADR-0001）、QuickJS 插件运行时、平铺 JSON 存储与 `tasklist` 轮询锁、全 `$HOME` 宽扫描、自定义渐变/纹理皮肤与普通按钮手型光标（违背 `DESIGN.md` 与 `DA15`）。
- 修改应用版本号（保持 `2.1.0`）或自动发布 GitHub Release。

## Further Notes

- **与 `Usage` 页的分工**: `Usage` 回答历史调用频次与活跃热力图；`Skill Audit` 回答当前各 Agent 挂载技能的五态可见性、常驻上下文预算与 8 KB 截断风险、物理磁盘占比、冗余/遮蔽/断链诊断及安全修复归档。
- **来自 `ref/kitter` 的后续独立演进候选（超出 2.11 Scope，按需另开独立 `ask-matt` Spec）**:
  1. 跨 Agent 技能触发策略托管（`follow / manual / auto` + 修改前快照原子回滚）；
  2. Tracked Copy 部署哈希与本地修改冲突守卫（Copy Drift Protection）；
  3. Presets（技能组合 + `AGENTS.md` 受管区块 + 5 态项目规则文件树同步）；
  4. 跨设备同步引擎（3-Way Merge + 恢复前安全快照 + WebDAV 强 ETag）；
  5. 桌面端层边界静态导入守卫（CI 拦截 `views/` 绕过 `model`/`bridge` 直调 `skillport_core::services`）。
