# 构建与测试命令

在仓库根目录运行 `pnpm install --frozen-lockfile` 后使用以下命令。

| 命令 | 用途 |
| --- | --- |
| `cargo build -p skillport-desktop --locked` | 构建 GPUI 原生桌面 |
| `cargo test -p skillport-desktop --locked` | 测试桌面状态、交互、设计与本地化 |
| `cargo build -p skillport-cli --locked` | 单独构建配套 CLI |
| `just doctor` | 只读工具诊断 |
| `just version-check` / `just sync-version` | 检查或写入版本元数据 |
| `just check` | 同步版本并快速检查 |
| `just ci` | 同步版本并运行通用和平台检查 |
| `just audit` | 检查依赖 |
| `just docs` | 刷新文档并启动 VitePress |
| `pnpm docs:gen` | 只刷新 schema 表 |
| `pnpm docs:ipc` | 只刷新 1.x 命令字典 |
| `pnpm docs:build` | 只读校验生成物，再构建 `dist-docs/` |
| `just help` | 列出配方 |

## 兼容命令

`just dev`、`just build` 和 `just install` 仍用于 1.x Tauri 壳。Windows 的安装命令会运行安装程序。GPUI 请参阅[隔离运行说明](../../agents/build-and-test.md)与[发布指南](./release-process.md)。

## CI

目标为 `dev` 或 `main` 的 PR 运行托管检查。普通推送依赖本地 CI。通用检查覆盖文档与兼容渲染器。平台检查对 core、CLI、1.x 壳和桌面分两组执行 Clippy 与锁定依赖的测试，避免 Cargo 合并特性。
