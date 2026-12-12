# 共享核心

`crates/skillport-core` 独立于 GPUI 和 Tauri。在 `src/` 下，`operations/` 提供领域操作，`services/` 执行业务规则，`targets/` 解析传输方式，`db/` 管理 SQLite。GPUI 任务桥和 1.x 命令适配器共用这些边界。

## AppState

`crates/skillport-core/src/state.rs` 中的 `AppState` 提供共享运行状态。下表列举部分字段。

| 字段 | 用途 |
| --- | --- |
| `db: DbPool` | 始终是本机 sqlite 池 |
| `targets: TargetRegistry` | 本机、SSH 和 WSL 目标选择与远程连接池 |
| `ai_tag_jobs: AiTagJobRegistry` | AI 标注任务的协作取消标志 |

在启动目标相关工作前解析一次 `TargetContext`，绑定目标、数据库、传输与日志上下文。不能跨目标切换分别读取 `active_db()` 和 `active_target()` 再拼接。

## 操作

GPUI 模型通过任务桥调用 `skillport_core::operations`，`OperationRunner` 应用注册表策略。1.x 的 `src-tauri/src/commands/` 适配器转换 Tauri 输入后调用同一组操作。

| 文件 | 域 |
| --- | --- |
| `bootstrap.rs` | dashboard 冷启动快照 |
| `targets.rs` | 活动目标 + SSH 目标 CRUD |
| `logs.rs` | Operation Log list / get / clear / export + Runtime Log 诊断 |
| `scanner.rs` | 按需 `scan_all_skills` |
| `agents/` | 内置与自定义平台配置 |
| `linker.rs` | 安装 / 卸载 / 批量安装 |
| `skills.rs` | 技能详情 / 内容 / 文件树 / 资源管理器 |
| `central_metadata.rs` | 仓库、标签、AI 标签建议 |
| `central_updates.rs` | 远端更新状态 + 批量应用 |
| `collections.rs` | 集合 CRUD + 导入导出 |
| `settings.rs` | 偏好与受保护的凭据操作 |
| `projects.rs` | 项目 add / list / rename / pin / scan / install / uninstall / remove |
| `obsidian.rs` | Obsidian vault 扫描 + 源模式导入 |
| `github_import.rs` | 仓库预览 + 导入 + raw fetch |
| `marketplace.rs` | 源 + 缓存 + AI 解释 |
| `portable_bundle.rs` | `.skillport` 便携包导出、导入预览与执行 |

兼容适配器见 [1.x IPC 字典](./ipc-commands.md)。

## Services 层

业务逻辑在 `crates/skillport-core/src/services/`，commands 保持薄壳：

```text
services/
├── scanner/             读盘 SKILL.md frontmatter
├── projects/            项目级 skill 管理（add / scan / install / uninstall）
├── obsidian/            Obsidian vault 扫描 + 源模式导入
├── installation/        centralize / native / project / remote / batch
├── central_skills/      中央仓库 query / delete / 文件树
├── github_import/       归档下载、预览工作区、原始 HTTP
├── marketplace/         源同步 + 缓存
└── ai_provider/         Claude + OpenAI 兼容流式
```

较大服务继续按职责拆文件，不堆积单文件 mod.rs。

## Targets

`targets/` 抽象本地与 SSH 执行：

| 文件 | 作用 |
| --- | --- |
| `model.rs` | 持久化的目标行 |
| `registry.rs` | 活动目标解析 + 远端池缓存 |
| `exec.rs` | 本地或 ssh 执行命令 |
| `cred.rs` | 加密密码存储 |
| `askpass.rs` | ssh 密码 helper |
| `commands.rs` | 供适配器使用的目标操作 |

服务不写 `if remote {}` 分支，统一调用 `targets::exec`。

## 持久化

`db/` 拆分如下：

```text
db/
├── pool.rs             私有 pool 工厂：WAL + 每连接 FK 回读验证
├── types.rs            共享结构体
├── schema/             按业务域冻结的 migration-1 legacy baseline
├── migrations.rs       path-aware open、preflight 与编排
├── migrations/         backup/restore、版本源与定向测试
├── repos/              一个业务对象一个 repo
├── seed.rs             agent 注册表 seed
└── tests.rs            集成式 db 测试
```

参见[数据模型](./data-model.md)了解表布局。

桌面、CLI 和远程数据库共用 `open_database*` 边界。迁移、外键检查和基础数据初始化完成后才能使用连接池。

## 日志与错误

业务操作写入 `operation_logs` 结构化记录，运行时诊断使用有界日文件。核心操作返回审核过的错误码与安全消息，桌面本地化不能展示原始错误。见[运行时观测](./runtime-observability.md)。
