# SkillPort 领域上下文

本文件记录架构讨论必须沿用的项目语言。后续计划、代码审查和重构建议优先使用这里的名称。

## 项目定位

SkillPort 2.0 是一个本地优先的 GPUI 原生桌面应用，用来在一个界面里管理多平台 AI coding agent skills。

本仓库是 `iamzhihuix/skills-manage` 的 fork。当前 fork 保持 Windows-first build 约束：涉及桌面打包、资源文件、发布说明、构建脚本和依赖升级时，必须先保证 Windows 安装包链路可用。

## 核心领域词汇

### SkillPort

2.0 的 `skillport-desktop` 使用 Rust、GPUI 和 gpui-kit（产出 `skillport` 可执行文件）。它与 `skillport-cli` 共享 `skillport-core` 的服务、操作边界与 SQLite 存储。1.x 维护线独立保留在 `release/1.x` 分支。

### Skill

AI coding agent 可读取的技能目录。通常包含 `SKILL.md`，可能带有额外资源文件。

### Central Skills

SkillPort 的私有中央技能库。README 中的权威目录是：

```text
~/.skillsmanage/skills/
```

Central Skills 不等同于 Universal Agents。只有显式安装到目标平台的 Skill 才会暴露给对应工具。

### Rules

本机无条件 Markdown 规则，权威目录为 `~/.skillport/rules/`。Rules 页面预览并导入 Claude Code 和 OMP 的现有规则，工具原文件在导入后保留。逐工具启用后，`~/.claude/rules/` 与 `~/.omp/agent/rules/` 中的文件 symlink 指向同一个共享规则。

Rules 不使用 Skill uid 或数据库表；备份与恢复凭据保存在规则库的隐藏子目录。Rules 首版只支持 Local，全局规则与配置根目录固定。旧 `~/.skillsmanage/` 路径保持原有领域语义。

### Universal Agents

多个 AI coding agent 共享的技能目标位置。README 中的权威目录是：

```text
~/.agents/skills/
```

Antigravity（Desktop 2.36.0+ / CLI `agy`）、Codex CLI、Cursor、OpenCode、Amp、Copilot 等 11 个全局 universal agents 共同读取这个全局位置，项目级技能同样共享 `.agents/skills/`。Google 平台补充约定：Antigravity Desktop 与 CLI 对 `~/.gemini/config/skills/` 中的同名技能仍保持高于 `~/.agents/skills/` 的遮蔽优先级（SkillPort 升级仅清理旧数据库元数据，不自动删除磁盘文件）；Antigravity IDE 官方文档尚未宣布支持 `~/.agents/skills/`，如需管理 `~/.gemini/config/skills/` 可通过自定义平台添加；Gemini CLI 仍作为 legacy/shared 目标承载 `~/.gemini/skills/`。

### Skills CLI global

官方 `skills` npm 包（SkillPort 使用未钉死的 `npx skills`，跟随 npm `latest`）的全局（`-g`）生命周期。SkillPort 在本机 Local 目标上通过 `node` + npx JS CLI 调用它，用来预览、安装和卸载全局技能。

约束：

- 不把 `~/.agents/skills/` 整棵树当成 Skills CLI 所有。所有权以 lock 为准：`$XDG_STATE_HOME/skills/.skill-lock.json` 或 `~/.agents/.skill-lock.json`。
- 不是 Central（`~/.skillsmanage/skills/`），也不是「拥有全部 Universal Agents」。
- MVP 只支持 Local target。SSH/WSL 不得 spawn 或用本机 lock 做远程 leftover 保护。
- 安装不得默认 `--all`、`--agent '*'` 或 `--copy`。官方默认 symlink。

### Platform

SkillPort 支持的目标工具或平台，例如 Claude Code、Codex CLI、Cursor、Antigravity、Gemini CLI (legacy)、OpenCode、OpenClaw。Platform 有自己的 skills 目录，也可能共享 Universal Agents 目录。

### Platform install

把 Central Skills 中的 Skill 安装到一个或多个 Platform 的流程。安装方式包括 copy 和 symlink。涉及安装、卸载、中央化链路时，优先复用现有 linker 逻辑，尤其是 `ensure_centralized` 约束。

### Platform leftover

Platform 中仍存在、但对应 Central Skill 已不存在的可写 Skill 副本。它是清理候选项；清理时只删除 Platform 侧副本，不删除 Central Skills。

### Skill Audit（技能体检）

Local 目标下对全局已启用/已检测 Agents（含 Universal Agents 共享目录，及可选的已登记项目只读汇总）已安装 Skills 与全局指令文件的跨平台诊断与优化视图。它汇总磁盘空间占用、三层静态 Token 预算、冗余副本、同名遮蔽冲突、长期闲置与断链/残留状态，并复用 Usage 调用事实与 Central/Archive 安全边界执行可逆优化，不输出无实证支撑的主观健康评分。

### 三层静态 Token 与空间口径（Catalog / Body / Disk）

Skill Audit 区分三项独立、可验证的开销指标（均明确标注为静态估算，绝不冒充模型实际账单 Token）：

- **Catalog Tokens（常驻上下文开销）**：单个技能 `SKILL.md` YAML frontmatter 中 `name` 与 `description` 的静态 Token 估算，代表每轮会话常驻系统提示词的基线开销；按各读取该技能的 Agent 合并自身专属根与 Universal 共享根做 canonical 去重及碰撞裁决后分别聚合，被遮蔽项不计入常驻预算。
- **Visibility（五态可见性）**：区分 `Automatic`（完整描述常驻注入）、`NameOnly`（仅名称常驻）、`ManualOnly`（显式禁止隐式调用，如 `disable-model-invocation: true` 或宿主配置禁用）、`Conditional`（带 `paths` 条件挂载）与 `DisabledByHost`（宿主配置关闭），多规则同命中按 `DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic` 裁决。仅 `Automatic` 与 `NameOnly` 计入每轮常驻 Catalog Tokens，其余常驻开销为 `0`。
- **Body Tokens（触发正文体量）**：单个技能去除 YAML frontmatter 后的 `SKILL.md` 正文静态 Token 估算与正文行数，代表技能被触发后按需读入上下文的体量。
- **Disk Footprint（目录磁盘占用）**：技能目录实际文件总字节数；区分三类稳定标识——逻辑展示键（`display_key`）、实际挂载位置键（`mount_key`，多 Agent 共用 Universal `~/.agents/skills/<slug>` 时归并到同一挂载键并展示全部受影响 Agent）与物理内容键（`physical_key`，多条 symlink / Windows Junction、父目录软链形成的 `Alias` 与 Universal 共享目录按规范真实路径去重，只计 1 份物理大小）。

### Skill Archive（技能归档）

位于 `<app_data_dir>/archive/skills/` 的本地可逆备份目录（随 `--data-dir` / `SKILLPORT_DATA_DIR` 自动隔离）。当 Skill Audit 移除任何非 Central 托管的实体目录（包括非 Central 独立副本、与 Central 内容存在差异的平台副本以及仍保留实体文件的 Platform leftover）时，必须先完整归档并写入记录原路径、原 Agent、`link_type` 与时间戳的 `manifest.json`，再解除目标挂载，支持应用内一键恢复或移入系统回收站。Central 已托管且与母本内容一致的平台副本直接执行解绑，保留 Central 母本，不重复归档；无有效载荷的断链槽位确认后走断链清理。

### Staging Dock（暂存优化栏）

Skill Audit 页底部的悬浮批量操作栏。勾选待清理、归档或去重收敛（copy → symlink）的条目后，实时累计「已选数量、预计释放物理磁盘空间与预计减少每轮常驻 Tokens」，经居中毛玻璃确认弹窗逐项核对变更与备份计划后才执行写入。

### 可管理技能

Platform 中 SkillPort 可以卸载或中转的技能。与之相对的是只读技能，主要来自平台自己的插件，只能查看。两者互斥，合起来是该 Platform 的全部技能。

### 安装位置

项目内一个实际的技能目录。多个 Platform 可以共用同一个安装位置，移除它会同时影响全部共用者。不要用“平台记录数”代替安装位置数或技能数。

### 项目自带技能

位于项目目录中、不来自 Central Skills 的技能。不同安装位置的同名项目自带技能可能内容不同，因此按安装位置分别看待。

### Discover

扫描本地磁盘中的项目级 skill 库。Discover 识别项目目录下的 platform skill patterns，把找到的 Skill 汇总成可导入项。

当前版本的 SSH remote target 不启用远程 Discover 项目扫描。

### Marketplace import

从 marketplace 或 GitHub 仓库导入公开 Skill 元数据和内容。GitHub 导入支持鉴权请求和重试回退。

### SSH remote target

SkillPort 通过 SSH 管理远程 Linux 或 macOS 用户的全局 skills。桌面界面仍在本机运行，后端连接当前选中的 remote target。

约束：

- SSH remote target 支持 key 和 password 两种 OpenSSH 登录方式。
- 私钥内容不保存。
- password 登录把密码存入系统凭据库，不写入 SQLite。
- 每个 SSH remote target 有本地缓存数据库：`~/.skillsmanage/targets/<target_id>/db.sqlite`。
- remote install 默认使用 copy。
- remote path 不能用本机文件管理器打开，只能复制路径。

### Operation Log

SkillPort 的操作日志。记录安装、卸载、扫描、设置、target 切换、导入导出等用户可见操作，是面向用户审计和历史回看的一层。

Operation Log 必须保护敏感信息。password、token、PAT、API key、secret、private key、credential 等字段需要 redaction。

Operation Log 不用于承载前后端异常栈、IPC 失败、tracing 诊断或开发期调试噪声；这类内容属于 Runtime Log。

### Runtime Log

SkillPort 的运行时诊断日志。记录 Rust tracing 事件和运行时错误上下文。

Runtime Log 是有界本地文件日志，不是 `operation_logs` 表。文件名固定为 `skillport-YYYY-MM-DD.log`，默认保留 14 天；读取、导出和前端写入都必须做敏感字段 redaction。

### Observability Console

操作日志页的双层日志控制台。Operation layer 展示 Operation Log；Runtime layer 展示 Runtime Log。两个 layer 共享诊断视觉语言，但数据源、生命周期和清理语义必须保持分离。

### Local-first storage

SkillPort 默认本地优先。元数据、集合、扫描结果、设置和 AI explanation 缓存在本地数据库或用户管理的本地 skill 目录中。

权威数据库路径：

```text
~/.skillsmanage/db.sqlite
```

## 外观字体词汇

### Primary Font

GPUI 界面使用的系统字体或自定义字体，由 `SettingsModel` 保存并同步应用。

### Chinese Fallback Font

追加在 Primary Font 后、用于补齐其缺失中文字形的可选字体。主字体已含中文字形时，回退字体不会强制接管中文。

## 架构走查约束

### 路径语义

路径词汇以 README 为准：

- Central Skills：`~/.skillsmanage/skills/`
- Universal Agents：`~/.agents/skills/`
- 本地数据库：`~/.skillsmanage/db.sqlite`
- SSH remote target 缓存数据库：`~/.skillsmanage/targets/<target_id>/db.sqlite`

如果其它文档出现不同说法，先按 README 解释，再决定是否修正文档。

### 桌面状态访问

GPUI 页面观察领域 `Entity`，模型借助 `bridge` 调用 core 操作，回到前台线程提交状态。控件统一从 `ui` 层取用。

### 技能卡片

2.0 使用 `ui::SkillCard` 的显式场景和 `CardList`。

### Windows-first build

优先验收 Windows x64 的 GPUI NSIS、MSI 和 ZIP，详见 [构建与测试](docs/agents/build-and-test.md)。

## 不要重复建议的方向

- 不要把 SSH remote target lifecycle 作为独立 deepening target。当前更真实的摩擦来自 Operation Log policy 泄露。
- 不要因为 Central Skills 文件大就机械拆分。只有 deletion test 证明 workflow 独立时才拆。
- 不要创建泛用 Operation Log DSL。目标是提高 Locality，不是扩大 Interface。
- 不要把 Settings store 只按文件数量拆分。只有调用依赖或测试 setup 明显变小时才拆。

## 当前优先 deepening opportunities

2026-07 架构深化专项（9 个子任务）已全部落地：Path policy（含 remote 半边）、Platform management Module、Redaction policy 统一、typed IPC adapter、Rust test-support harness、UnifiedSkillCard 显式场景、frontmatter 解析统一、Update Center service 域归位、Local/SSH/WSL transport seam 试点（install/uninstall）。旧清单中「收窄 Central Skills workflow Modules」评审确认已拆分、「Settings store behavior slices」证据不支持、「Discover scan core」随 Discover 页面废弃（重定向 `/projects`）而失效，均不再保留。

当前登记（依据 transport seam 试点结论，见 `.trellis/spec/backend/transport-seam.md`）：

1. Transport seam 扩展到 central_skills：delete×3 族收进 `InstallTransport` 编排（顺删该域 3 个死 `_ssh_impl`）；preview×2 族先统一 `_ssh_impl` 命名再评估收敛。
2. exec.rs 远程执行的 spawn_blocking 债：同步 `std::process` 在 async 上下文直跑；若补应做在 `CommandRunner` runner 边界单点，不是 10 个调用点。
3. `InstallationError::Remote(String)` 类型化：拍平边界已收敛到 `transport_error` 单点，出现按错误类别分支的需求时再类型化。

低 fork 密度域（scanner / agents / github_import / usage）观望：等该域出现新操作需求时顺势收进 seam，不单独立项；local_remote_sync（remote-only 语义）与 obsidian（守卫非分发）不收。
