# 构建与测试命令

在仓库根目录运行 `pnpm install --frozen-lockfile` 后使用以下命令。

| 命令 | 用途 |
| --- | --- |
| `cargo build -p skillport-desktop --locked` | 构建 GPUI 原生桌面 |
| `cargo test -p skillport-desktop --locked` | 测试桌面状态、交互、设计与本地化 |
| `cargo build -p skillport-cli --locked` | 单独构建配套 CLI |
| `just doctor` | 只读工具诊断 |
| `just gpui-dev` | 启动 GPUI 原生桌面开发模式（在 `--` 后透传应用参数，如 `-- --gallery`） |
| `just gpui-build` | 同步版本并构建 GPUI 原生安装包（Windows 默认 NSIS，支持 `-- --smoke`、`-- --only nsis,msi,zip`）复制到 `outputs/` |
| `just gpui-install` | 同步版本并在 Windows 上构建并静默进度安装 GPUI NSIS 安装包（支持 `-- --smoke`、`-- --skip-build`；macOS 转为 `just gpui-build`） |
| `just version-check` / `just sync-version` | 检查或写入版本元数据 |
| `just check` | 同步版本并快速检查 |
| `just ci` | 同步版本并运行通用和平台检查 |
| `just audit` | 检查依赖 |
| `just docs` | 刷新文档并启动 VitePress |
| `pnpm docs:gen` | 只刷新 schema 表 |
| `pnpm docs:gen` | 刷新生成的 SQLite schema 表 |
| `pnpm docs:build` | 只读校验生成物，再构建 `dist-docs/` |
| `just help` | 列出配方 |

## 兼容命令

`just gpui-dev`、`just gpui-build` 和 `just gpui-install` 面向 **2.0 GPUI 原生桌面**，`just dev`、`just build` 和 `just install` 仍用于 **1.x Tauri 壳**。Windows 上两条安装命令均会以 passive 模式运行 NSIS 安装程序。需要隔离数据/凭据运行或执行完整发布流程时，请参阅[隔离运行说明](../../agents/build-and-test.md)与[发布指南](./release-process.md)。

## CI

目标为 `dev` 或 `main` 的 PR 运行托管检查。普通推送依赖本地 CI。通用检查覆盖文档与兼容渲染器。平台检查对 core、CLI、1.x 壳和桌面分两组执行 Clippy 与锁定依赖的测试，避免 Cargo 合并特性。
