# SkillPort 2.11: 全 Agent 技能体检（Skill Audit）、三层 Token 预算与安全优化工单

> [本地 Spec](spec.md) · GitHub 父票: [#213](https://github.com/bahayonghang/skillsport/issues/213)（仅 `enhancement` 标签，不含 `ready-for-agent`） · 审阅报告: `reports/tickets-review/github-spec-213.md`（修前快照，仓库本地忽略） · [DESIGN.md](../../../DESIGN.md) · [CONTEXT.md](../../../CONTEXT.md) · [架构决策 0001](../../adr/0001-stay-on-gpui.md) · [桌面端用量契约](../../../.trellis/spec/desktop/usage.md) · 配套优化技能 [`skills/skillport-audit/`](../../../skills/skillport-audit/SKILL.md)
> 状态: 已通过两轮 Grilling、融合 `ref/kitter` 分析、远端建单及 Codex（`gpt-6.3-astra` / `xhigh`）独立审阅修订（`TKR-01`–`TKR-17`），待实施（不绑定版本号升级，保持 `2.1.0`）。

## 拆分与依赖

| ID | 完成后能看到的结果 | 用户故事 | Blocked by | 分流标签 | GitHub Issue |
| --- | --- | --- | --- | --- | --- |
| SA-01 | 后端 Local 全 Agent 技能体检引擎就绪: 三键分离与所有权校验、五态可见性优先级与 4 组计数、固化内置/未知 Agent 有序扫描根与碰撞裁决、Claude/Codex 8 KB 确定性序列化与边界校验、去 frontmatter 正文 500 行口径、Agent ↔ Usage `source` 严格映射、非致命插件/配置 `warnings` 收集与 `db::repos` 合规，全量单测绿灯 | 1-10 | 无 | `ready-for-agent` | [#214](https://github.com/bahayonghang/skillsport/issues/214) |
| SA-02 | 双层安全归档与锁内防漂移原子优化引擎就绪: 实体目录（含 Platform leftover）强制先归档、按链接槽位矩阵区分修复/清理/拒写、按 `mount_key` 合并写入并校验外部所有权、锁内重评资格与完整目录 SHA-256 防 TOCTOU、`DeduplicateToSymlink` 同父目录临时 rename 回滚、`simulate_batch_plan` 净变化模拟与 `ipc_registry` 注册 | 14-19 | SA-01 | `ready-for-agent` | [#215](https://github.com/bahayonghang/skillsport/issues/215) |
| SA-03 | 零副作用只读 `skillport-cli --json audit` 子命令就绪: 先于 `open_default()` 分派（空环境不建目录/DB）、支持隔离根、可重复 `--agent` / `--source all\|user\|plugin`、`CommandOutput` 透传非致命 `warnings`、版本化 `--output` 快照兼容 `archive_and_diff.py compare`，并完成配套 Skill 单测与校验链回归 | 20, 21 | SA-01 | `ready-for-agent` | [#216](https://github.com/bahayonghang/skillsport/issues/216) |
| SA-04 | GPUI 侧栏 `Insights` 新增「技能体检 / Skill Audit」页面（Kubai `Stethoscope` 图标）与只读工作台: 含 Local-only 守卫、分段预算摘要条（含五态 4 组分布）、Agent 作用域条（含 > 8 KB 崖壁预警）、6 类筛选、全局指令摘要、宽窄分栏虚拟表（含多 Agent 共享与可见性徽章）与右侧三层拆解检查器 | 1-12, 22, 23 | SA-01 | `ready-for-agent` | [#217](https://github.com/bahayonghang/skillsport/issues/217) |
| SA-05 | GPUI 暂存优化闭环就绪: 指针 `Shift+Click` 与纯键盘 `Space` / `Shift+Up/Down` / `Ctrl+A` / `Esc` 分离支持、按 `mount_key` 合并暂存并展示全部受影响共享 Agent、刷新自动 `reconcile` 与跨筛选提示、`Staging Dock` 复用 `simulate_batch_plan` 净变化、5 组毛玻璃确认弹窗与 TOCTOU `drift` 反馈、「归档记录」恢复抽屉、瘦身/切 Manual-Only 提示词复制与报告导出 | 13-20 | SA-02, SA-04 | `ready-for-agent` | [#218](https://github.com/bahayonghang/skillsport/issues/218) |
| SA-06 | 设计契约与全量自动化门禁收口: 同步 `DESIGN.md`、`code_map.md`、`.trellis/spec/` 与双语 locale，补齐 80%/100%/150% 双语挂载测试、四链对比度（限定新增实体底面 `alpha == 1.0` 并保留共享 `scrim`/透明按钮例外）、`design_drift`、`style_guard`、唯一图标与配套 Skill 终审核验并通过 `just ci` | 23, 24 | SA-03, SA-05 | `ready-for-agent` | [#219](https://github.com/bahayonghang/skillsport/issues/219) |
| SA-07 | Windows 11 Release Track A/B 真机验收: 在独立测试账户或完全隔离 `USERPROFILE`/`HOME` + `--data-dir` 下实测深浅色 x Mica/不透明、端到端写入/恢复/收敛（核实全路径位于隔离根）、拆分验收纯键盘与鼠标交互、60 秒空闲帧预算 `<= 1` 与 `DA15` 光标策略，回写 `DESIGN.md` Known Gaps | 24 | SA-06 | `ready-for-human` | [#220](https://github.com/bahayonghang/skillsport/issues/220) |

**依赖波前结构**:
- **Wave 1**: `SA-01`（[#214](https://github.com/bahayonghang/skillsport/issues/214)）
- **Wave 2（3 路并行）**: `SA-02`（[#215](https://github.com/bahayonghang/skillsport/issues/215)）、`SA-03`（[#216](https://github.com/bahayonghang/skillsport/issues/216)）、`SA-04`（[#217](https://github.com/bahayonghang/skillsport/issues/217)）
- **Wave 3**: `SA-05`（[#218](https://github.com/bahayonghang/skillsport/issues/218)）
- **Wave 4**: `SA-06`（[#219](https://github.com/bahayonghang/skillsport/issues/219)）
- **Wave 5**: `SA-07`（[#220](https://github.com/bahayonghang/skillsport/issues/220)，`ready-for-human`）

**共同完成条件**: 每张工单均按 TDD 先补会失败的行为测试，再写最小实现；数据库查询严格走 `crate::db::repos::*_repo`（不突破 `rustBoundaryContract.test.mjs` 基线）；桌面端操作统一经 `operations::skill_audit` 单点 `TargetContext` 解析并注册进 `ipc_registry.rs`；可见文案同时维护中英文双语 locale 且禁用 U+2014 长破折号；严守生产 Rust 文件 800 行上限、Windows `400` / `600` 双字重、`style_guard` 零色值字面量泄露与不魔改 GPUI 引擎；完成定向验证后运行 `just ci`，不升级版本号（保持 `2.1.0`）。

---

## SA-01: Core Local 全 Agent 技能体检引擎、五态可见性感知与三层静态预算服务

**What to build:** 为 Local 目标提供确定性、可复现的跨 Agent 技能体检服务: 确立三键分离（`display_key` / `mount_key` / `physical_key`）与所有权模型（识别只读插件、Skills CLI `.skill-lock.json` 外部托管、父目录 `Alias` 与共享多 Agent 列表），固化全部内置与未知 Agent 的有序扫描根与碰撞方向，按五态可见性确定性优先级与去 frontmatter 正文口径计算三层静态预算与 Claude/Codex 8 KB 截断预警，严格按 Agent ↔ Usage `source` 映射判定 `stale`，并将局部配置/插件目录异常收集为非致命 `warnings`。

**Blocked by:** 无（可立即开始）。

**GitHub Issue:** [#214](https://github.com/bahayonghang/skillsport/issues/214)

**Status:** ready-for-agent

### Acceptance criteria

- [ ] 先补充会失败的行为测试（使用隔离临时目录与内存 SQLite），覆盖:
  - **三键分离与所有权（`TKR-03`）**: Universal `~/.agents/skills/<slug>` 在多 Agent 下生成各自 `display_key`、共享同一 `mount_key` 与 `physical_key`，完整填充 `affected_agents` 列表，并识别 Skills CLI `.skill-lock.json` 托管项（`SkillsCliManaged`）、只读插件（`ReadOnlyPlugin`）与父目录软链别名（`ParentAlias`）；
  - **五态可见性优先级与计数（`TKR-06`）**: 覆盖 `DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic` 多规则同命中裁决（含 `disable-model-invocation: true`、`paths`、Codex `agents/openai.yaml` 与 `config.toml`、Claude `settings.json` `skillOverrides`、OpenCode `metadata["opencode/autoinvoke"]`、OMP `enabled`/`hide`），验证 Agent 摘要 4 组计数（`Automatic` / `NameOnly` / `Manual & Conditional` / `Disabled`）且仅前两项计入常驻 Catalog Tokens、后三项免触发 `heavy_catalog`；
  - **固化有序扫描根与碰撞表（`TKR-09`）**: 覆盖 Antigravity Desktop/CLI（`~/.gemini/config/skills` > `~/.agents/skills` `firstWins` 同名夹具）、Codex（专属 + Universal + `config.toml` 启用最新版本插件 `keepAll`）、Claude（专属 + 启用插件 `keepAll`）、Cursor（`firstWins`）、OpenCode（`lastWins`）及未知/自定义 Agent（单根 `firstWins`），被遮蔽项常驻记 `0`；
  - **Claude/Codex 8 KB 序列化与精确边界（`TKR-10`）**: 锁定标准化名称升序与两宿主行格式模板，覆盖 `7,999 B`（不报警）、`8,000 B`（不报警）、`8,001 B`（触发 `host_truncation_risk` 与 `Danger`）以及中间超长条目对 `included_count` 的固定期望；
  - **正文 500 行口径（`TKR-11`）**: 统一按**去除 YAML frontmatter 后的正文行数 > 500 或正文 > 3,500 估算 Tokens** 判定 `heavy_body`，覆盖长 frontmatter + 正文 `500` 行（不触发）/ `501` 行（触发）+ UTF-8 BOM + CRLF + 末尾无换行用例；
  - **Usage 映射与防误杀（`TKR-08`）**: 固化 Agent ↔ Usage `source` 映射，分别测试单 Agent 活跃不掩盖另一 Agent 闲置、无日志源标 `unavailable` 免 `stale`、同 Agent 多根同名或 `Ambiguous` 歧义标 `ambiguous` 免 `stale`；
  - **断链探测与非致命警告（`TKR-13`）**: 指向存在但缺少常规 `SKILL.md` 目录的链接纳入断链并探测 Central 唯一有效母本填充 `repairable_central_uid`；宿主 JSON/TOML 损坏与插件子目录 `read_dir` 失败均进入带来源的非致命 `warnings` 而不中断扫描（禁止 `.ok()`/`flatten()` 吞错）；循环 symlink 不死循环且目录遍历有上限保护；可选项目汇总默认关闭。
- [ ] 数据库查询严格经 `crate::db::repos::*_repo` 执行（`scripts/tests/contracts/rustBoundaryContract.test.mjs` 通过，不增长历史 `388` 基线）；目录递归遍历运行在 `spawn_blocking` 且全程零磁盘写入；所有 Token 字段明确为静态估算且无主观 0-100 健康分。

---

## SA-02: 双层安全归档（Skill Archive）、断链重连、净变化模拟与锁内防 TOCTOU 原子优化服务

**What to build:** 为技能体检提供按 `mount_key` 合并、锁内全量复验、防数据丢失的 Local 优化写入能力: 强制所有实体目录（含 Platform leftover）先归档再移除，按链接槽位矩阵安全区分修复重连/仅删链接/拒写不可读槽位，提供 `DeduplicateToSymlink` 同父目录临时 rename 原子回滚，并在批处理服务中提供确定性 `simulate_batch_plan` 净变化模拟及 `operations::skill_audit` / `ipc_registry` 注册。

**Blocked by:** SA-01（[#214](https://github.com/bahayonghang/skillsport/issues/214)）。

**GitHub Issue:** [#215](https://github.com/bahayonghang/skillsport/issues/215)

**Status:** ready-for-agent

### Acceptance criteria

- [ ] 先补充会失败的行为测试，覆盖:
  - **实体 leftover 强制先归档（`TKR-01`）**: 非 Central 独立副本、内容偏离 Central 的副本以及仍含实体文件的 Platform leftover 均路由至 `ArchiveAndRemove`，在隔离 `<app_data_dir>/archive/skills/` 写入目录与完整 `manifest.json`（含校验和、原路径、`affected_agents`），移除原挂载后可一键逐字节还原；恢复遇目标路径已存在时拒绝静默覆盖并返回结构化错误；移入回收站清理归档条目；
  - **链接槽位动作矩阵（`TKR-12`）**: 命中 Central 唯一有效母本的断链走 `RepairBrokenLinkToCentral` 原地重连；无法匹配的悬空链接与指向现存但缺少 `SKILL.md` 目录的链接走 `CleanBrokenLink` 且测试断言**现存目标目录内文件 100% 完好保留**；`unreadable_entry` 与归属不明槽位强制拒绝写入；
  - **按 `mount_key` 合并与所有权硬拦截（`TKR-03`）**: 多个共享 Universal Agent 的 `display_key` 指向同一 `mount_key` 时自动去重为一次写入并返回全部 `affected_agents`；只读插件、Skills CLI `.skill-lock.json` 托管项、父目录 `Alias` 与 `has_pending_recovery == true` 条目在服务端强制拒绝写入；
  - **锁内完整 TOCTOU 复验（`TKR-02`）**: 获取 `CentralMutationLock` 后在锁内重评链接有效性、Central 匹配与动作资格，并对依赖内容一致性的写入复算完整目录内容 SHA-256；补充两个硬反例——① 外部以**相同文件大小与相同 mtime** 改写目录内容后执行被跳过（`skipped(drift)`）；② 预演时的断链在执行前由外部补齐目标 `SKILL.md` 自行恢复后执行被跳过（`skipped(drift)`）；
  - **原子收敛与净变化模拟（`TKR-15`）**: `DeduplicateToSymlink` 采用同父目录临时 rename 暂存原目录后建链接，注入建链失败时原目录原位无损回滚；`simulate_batch_plan` 准确输出 `removed_mount_bytes`、`archive_added_bytes`、`net_physical_disk_delta_bytes` 与重算遮蔽后的逐 Agent `net_catalog_tokens_delta`（测试覆盖断链修复导致 `+N` 正增量及移除 `firstWins` 胜出项后被遮蔽副本重新生效场景）。
- [ ] 在 `operations::skill_audit` 单点解析 `TargetContext`（通过 `operations::tests` 防混用守卫）并在 `ipc_registry.rs` 注册操作策略；写入获取共享 `CentralMutationLock`，结束后写一条脱敏 Operation Log（不含敏感路径、密钥或正文）；归档路径严格遵循应用数据目录覆盖机制。

---

## SA-03: 零副作用只读 `skillport-cli audit` 子命令、同源快照契约与配套 Skill 回归

**What to build:** 在 `skillport-cli` 新增在 `CliContext::open_default()` 之前分派的零副作用只读 `audit` 子命令，支持隔离根、可重复 `--agent` 与 `--source all|user|plugin`，扩展 `CommandOutput` 透传非致命 `warnings` 至标准信封，锁定与 `archive_and_diff.py compare` 兼容的版本化 `--output` 快照契约，并承接配套 `skills/skillport-audit/` 的同步更新与回归测试。

**Blocked by:** SA-01（[#214](https://github.com/bahayonghang/skillsport/issues/214)）。

**GitHub Issue:** [#216](https://github.com/bahayonghang/skillsport/issues/216)

**Status:** ready-for-agent

### Acceptance criteria

- [ ] 先补充会失败的 CLI 集成测试，覆盖:
  - **零副作用启动与隔离（`TKR-04`）**: `audit` 在 `CliContext::open_default()` 之前分派并支持显式隔离数据目录/隔离主目录环境；空环境无数据库时只读降级为无 Usage 历史且返回 exit 0，测试断言无 `--output` 时**不创建任何数据目录或 SQLite 文件**；
  - **筛选与标准信封警告透传（`TKR-13`）**: 支持可重复 `--agent`、`--source all|user|plugin`、`--issue`、`--unused-days`（非法值退出码 `2`）与 `--include-projects`；扩展 `CommandOutput` 携带 `warnings: Vec<String>` 并在 `render_success` 透传至 `SuccessEnvelope.warnings`；测试构造损坏宿主配置/无权插件目录，断言 exit 0、有效结果保留且具体警告出现在顶层 `warnings`；
  - **同源版本化快照与 Python `compare` 集成（`TKR-14`）**: `--output <path>` 写出版本化 `AuditSnapshot`（含 `schema_version`、`warnings` 及与 `archive_and_diff.py compare` 兼容的字段），端到端集成测试用两次 CLI `--output` 快照直接调用 `skills/skillport-audit/scripts/archive_and_diff.py compare` 验证差值准确。
- [ ] **配套 Skill 同步与验收归属（`TKR-07`）**: 同步更新 `skills/skillport-audit/SKILL.md`（明确同一轮前后快照使用同一后端）与检测逻辑，运行 `python -m unittest discover -s skills/skillport-audit/tests -p "test_*.py"` 全部通过；若当前环境存在 `qiaomu-meta` 校验脚本则复跑四步门禁（`validate_skill` / `export_skill_ir` / `trigger_eval` / `release_check --phase local --run-tests`），若环境缺失外部脚本则在汇报中明确记录未运行原因。

---

## SA-04: GPUI「技能体检 / Skill Audit」页面壳层与宽窄主从只读工作台

**What to build:** 在 GPUI 桌面端侧栏 `Insights` 分组新增「技能体检 / Skill Audit」独立入口与完整只读工作台，呈现分段预算摘要条（含五态 4 组分布）、Agent 作用域条（含 `> 8,000 B` 截断风险标）、6 类诊断筛选、轻量全局指令体量摘要、左侧高密度对齐虚拟表（含可见性、多 Agent 共享与遮蔽徽章）与右侧三层拆解检查器，并在非 Local 目标下清晰展示受限引导。

**Blocked by:** SA-01（[#214](https://github.com/bahayonghang/skillsport/issues/214)）。

**GitHub Issue:** [#217](https://github.com/bahayonghang/skillsport/issues/217)

**Status:** ready-for-agent

### Acceptance criteria

- [ ] 先补充会失败的桌面端模型与挂载测试，覆盖: 侧栏 `Insights` 分组新增唯一 Kubai `Stethoscope` 图标入口且与全应用固定入口和 Central Smart Views 零撞车；处于 SSH/WSL 目标时展示「仅支持 Local 目标」空态与一键切回 Local 按钮且不触发本机扫描；Local 目标加载中呈现稳定骨架、失败态提供原因与重试、空态明确说明；切换目标或快速重复刷新时旧异步任务被代次作废不回写过期状态。
- [ ] 实现顶部 56 px `PageHeader`（含上次体检时间、唯一主按钮「重新体检」与次要入口）+ 单条 4 格分段预算摘要条（Segmented KPI Strip，仅 1 张卡片配 1 px 竖分隔线、`display` + `NORMAL (400)` + `tnum`、展示五态 4 组计数分布、显式标注静态估算且无主观评分或虚构对比基准）。
- [ ] 实现 Agent 作用域切换条（展示合并多根后的每 Agent 常驻估算、双档负载预警及 Claude/Codex `> 8,000 B` 截断/丢弃风险标）、6 类问题筛选、`30/60/90` 天闲置切换、「包含已登记项目（只读）」开关与轻量全局指令文件摘要区。
- [ ] 复用 `Usage` 的响应式宽窄分栏几何（`>= 940 px` 内容宽显示左右双栏，`< 940 px` 切为单栏列表/检查器）：左栏虚拟表展示可见性/挂载徽章（`Manual` / `NameOnly` / `Disabled` / `Alias` / 被遮蔽 / 共享多 Agent 计数）并支持列排序与窄宽按优先级收起次要列（收起字段入 tooltip），右栏检查器展示三层构成、五态可见性来源、Top 5 大文件、所有挂载 Agent / 受影响共享 Agent 与遮蔽冲突及诊断详情；关闭窄屏检查器后恢复原筛选、排序、滚动位置与键盘焦点。

---

## SA-05: GPUI 暂存优化栏（Staging Dock）、安全确认弹窗、归档恢复与报告导出

**What to build:** 打通 GPUI 页面的交互式安全优化闭环: 分别支持指针 `Shift+Click` 与纯键盘 `Space` / `Shift+Up/Down` / `Ctrl+A` / `Esc` 多选，按 `mount_key` 合并暂存并展示全部受影响共享 Agent，刷新后自动 `reconcile` 清洗并提示跨筛选暂存数，`Staging Dock` 与 5 组毛玻璃确认弹窗直接复用 `#215` 的 `simulate_batch_plan` 净变化（含归档占盘与 `+N` 增耗），提供「归档记录」恢复抽屉、瘦身/切 Manual-Only 提示词复制与版本化报告导出。

**Blocked by:** SA-02（[#215](https://github.com/bahayonghang/skillsport/issues/215)）、SA-04（[#217](https://github.com/bahayonghang/skillsport/issues/217)）。

**GitHub Issue:** [#218](https://github.com/bahayonghang/skillsport/issues/218)

**Status:** ready-for-agent

### Acceptance criteria

- [ ] 先补充会失败的挂载交互测试，覆盖:
  - **指针与纯键盘多选分离（`TKR-17`）**: 分别验证鼠标勾选 + `Shift+Click` 连续范围选，以及全程无鼠标的纯键盘 `Space` 逐项勾选、`Shift+Up/Down` 范围选、`Ctrl+A` 仅全选当前可见可写项、`Esc` 清空；
  - **按 `mount_key` 合并、自动 `reconcile` 与共享受影响提示（`TKR-03`）**: 勾选共享 Universal 挂载时按 `mount_key` 去重合并，并在 `Staging Dock` 与确认弹窗完整列出全部 `affected_agents`；列表刷新后自动清洗失效/只读/Skills CLI lock 托管/`Alias`/待恢复项；切换筛选条件时保留暂存并显示「已选 N 处挂载（含 M 处在当前筛选外）」；
  - **真实净变化展示（`TKR-15`）**: `Staging Dock` 与确认弹窗直接展示 `simulate_batch_plan` 返回的「移除挂载字节 / 归档新增字节 / 净物理磁盘变化」与重算遮蔽后的各 Agent 净常驻 Token 变化（验证断链修复显示 `+N` 增量而非谎称节省）；
  - 只读插件、Skills CLI 外部托管项、父目录 `Alias` 与待恢复锁冲突项复选框禁用并暴露清晰原因与可访问名称。
- [ ] 点击「审阅并执行」打开居中毛玻璃确认弹窗（使用 `dialog_glass_surface` / `dialog_surface` 回退与 `modal_card_surface`），按 5 类分组（修复断链 / 直接解绑 / 先归档再移除 / 去重转为链接 / 仅删无载荷断链）全量列出待变更项、目标路径与 `affected_agents`；取消后焦点归还触发按钮，确认后异步执行并在结果区展示成功/跳过（含 TOCTOU `drift` 原因）/失败汇总与单项重试入口，同时刷新列表与预算摘要。
- [ ] 实现「归档记录」抽屉/弹窗: 列出 `<app_data_dir>/archive/skills/` 现有归档条目（原 Agent、受影响 Agents、技能名、归档时间、大小），支持「一键恢复」（遇路径冲突清晰提示不覆盖）与「移入回收站」（二次确认）。
- [ ] 在右侧检查器为 `heavy_catalog` / `heavy_body` / 语义重复或适合零删除改 Manual-Only 的技能提供「复制优化提示词」按钮（写入剪贴板并给出瞬态已复制反馈，无持续重绘定时器，遵循 `DA15` 光标策略），在页头提供导出版本化 JSON / Markdown 体检报告入口。

---

## SA-06: 设计契约同步、多字号双语回归测试与全量静态门禁收口

**What to build:** 将 Skill Audit 页面的最终表面层级、令牌、图标清单、响应式几何与读写契约同步回写项目文档与中英文 locale，补齐多字号/双语/四链对比度自动化回归测试（保留共享 `scrim` 与透明按钮既有例外），复核配套 Skill 回归与 `rustBoundaryContract`，并完成 `just ci` 全量收口。

**Blocked by:** SA-03（[#216](https://github.com/bahayonghang/skillsport/issues/216)）、SA-05（[#218](https://github.com/bahayonghang/skillsport/issues/218)）。

**GitHub Issue:** [#219](https://github.com/bahayonghang/skillsport/issues/219)

**Status:** ready-for-agent

### Acceptance criteria

- [ ] 同步更新 `DESIGN.md`（补充 Skill Audit 页面结构、分段预算条、暂存优化栏、归档抽屉与新增 Kubai 图标清单）、`code_map.md`、`.trellis/spec/desktop/skill-audit.md`、`.trellis/spec/backend/skill-audit.md` 与中英文 locale（确认零缺失键、零 U+2014 长破折号）。
- [ ] 补充多字号双语挂载回归测试（参照既有 `usage_table_scaled` / `usage_page_scaled`，覆盖中英文与 `80% / 100% / 150%` 缩放、宽窄分栏、侧栏展开与收起、Microsoft YaHei UI 实测字宽）。
- [ ] **四链对比度与不透明例外边界（`TKR-16`）**: 扩展 `tests/contrast.rs` 与 `tests/design_drift.rs`，将 `alpha == 1.0` 断言精确限定至 Skill Audit 新增实体数据底面、占比条轨道/填充、分段预算条与不透明弹窗面板，**明确保留共享 `scrim` 遮罩（`0 < alpha < 1`）与透明按钮的既有例外**，按真实叠加顺序核验 `{light, dark} x {mica, opaque}` 四链对比度（文字 `>= 4.5:1`，控件边/焦点 `>= 3.0:1`）。
- [ ] 复核 `tests/style_guard.rs`（`ALLOW` 保持空切片）、`nav_entries` 图标唯一性测试、`scripts/tests/contracts/rustBoundaryContract.test.mjs`、`python -m unittest discover -s skills/skillport-audit/tests -p "test_*.py"`（`TKR-07`）与完整 `just ci` 全部通过，且保持版本号为 `2.1.0` 不变。

---

## SA-07: Windows 11 Release Track A/B 真机验收与 Known Gaps 回写

**What to build:** 在完全隔离用户主目录与 `--data-dir` 的 Windows 11 Release 真机环境下完成视觉、纯键盘无障碍、端到端写入/恢复链路及性能预算验收，并将实测结论回写至 `DESIGN.md` Known Gaps。

**Blocked by:** SA-06（[#219](https://github.com/bahayonghang/skillsport/issues/219)）。

**GitHub Issue:** [#220](https://github.com/bahayonghang/skillsport/issues/220)

**Status:** ready-for-human

### Acceptance criteria

- [ ] **隔离用户根真机环境（`TKR-05`）**: 使用独立测试 Windows 账户，或同时隔离 `USERPROFILE`/`HOME` 与 `--data-dir` 启动 Windows 11 Release 构建，预置独立的临时 Agent、Universal、Central 与宿主配置（`.claude/settings.json`、`.codex/config.toml`）夹具；执行任何写入前核实全部可写目标规范路径均位于验收隔离目录内，绝不触碰真实日常技能目录。
- [ ] 在浅色 Mica、深色 Mica、浅色不透明、深色不透明四种组合下，于 `1024x640`、`1280x800`、`1920x1080` 与 `100% / 150%` 字号下截取并复核 Skill Audit 首页、右侧检查器、Staging Dock 5 组确认弹窗与归档记录抽屉截图，确认无文字重叠、裁切、双叠对比度跌破 AA 或毛玻璃透光异常。
- [ ] 在上述隔离根内端到端实测完整写入链路: 体检扫描（含五态可见性豁免与 8 KB 预警） -> 筛选重型/重复/断链/实体 leftover -> 勾选进入 Staging Dock（核对共享 Agent 列表与净变化） -> 执行断链重连与实体归档移除 -> 打开归档记录一键恢复 -> 核对磁盘内容与 Operation Log 一致。
- [ ] **拆分验收纯键盘与鼠标交互（`TKR-17`）**: 分别验证① 鼠标 `Shift+Click` 范围选择；② **全程无鼠标指针的纯键盘可达性**（Tab/方向键浏览、`Space` 逐项勾选、`Shift+Up/Down` 范围选、`Ctrl+A`、`Esc`、Enter 确认与抽屉焦点恢复）；同步核验 `60 s` 空闲帧预算 `displayed_frames <= 1` 与 `DA15` 光标策略（仅外链显示手型，普通按钮保持箭头）。
- [ ] 将真机验收日期、环境参数与实测结果回写 `DESIGN.md` Known Gaps，标明任何剩余未验证环境（如 macOS / Linux）。
