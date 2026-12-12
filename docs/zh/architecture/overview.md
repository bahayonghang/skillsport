# 架构概览

SkillPort 2.0 是原生 Rust 桌面应用。GPUI 应用和本机 CLI 共享不依赖界面的 Rust 核心。只有 1.x 兼容壳使用 React 和 Tauri。

## 从操作到存储

1. 页面把动作交给领域模型。模型记录目标，通过桌面任务桥启动工作。
2. 核心为本次操作解析目标与数据库，`OperationRunner` 应用日志和错误策略。
3. 服务协调仓储、文件与本机、SSH 或 WSL 传输。中央库写入与 CLI 共用跨进程锁。
4. `EventSink` 将进度送回外壳。模型确认结果仍属于当前请求后才更新界面。

## 源码布局

| 包 | 职责 |
| --- | --- |
| `crates/skillport-desktop` | [GPUI 桌面](./frontend.md)、原生集成与更新 |
| `crates/skillport-core` | [操作与服务](./backend.md)、持久化和目标身份 |
| `crates/skillport-cli` | [本机 CLI](../reference/skillport-cli.md) |
| `src/` 与 `src-tauri/` | 共享输入与 [1.x 兼容 IPC](./ipc-commands.md) |

## 数据路径

私有中央库默认为 `~/.skillsmanage/skills/`。Universal Agents 共享 `~/.agents/skills/`，安装后才能从该目录访问所选技能。详见[安装引擎](./installation-engine.md)与[数据模型](./data-model.md)。

SkillPort 通过 `SecretStore` 管理凭据，不将这些凭据写入 SQLite。[便携技能包](../reference/state-import-export.md)不包含凭据库条目，但会原样复制技能文件。分享前请检查文件中是否含有敏感信息。
