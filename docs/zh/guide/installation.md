# 安装

SkillPort 2.0 仍在开发中。下载前请在 [GitHub Releases](https://github.com/bahayonghang/skillsport/releases/latest) 核对已发布版本和实际文件。

## 2.0 计划提供的安装包

- **Windows x64** — 常规安装运行 NSIS `.exe`，集中部署可选 MSI。两者都安装 `skillport.exe` 和 `skillport-cli.exe`。免安装运行可解压 ZIP 后打开 `skillport.exe`。ZIP 只含桌面程序。GPUI 无需 WebView2。
- **macOS Universal** — 打开 DMG，把 SkillPort 拖入「应用程序」，也可以解压 ZIP 或 tar.gz。构建未签名、未经公证。
- **Linux x86_64** — 用包管理器安装 DEB 或 RPM，或为 AppImage 添加执行权限后启动。arm64 以发布页实际文件为准。

## 升级

先备份 `~/.skillsmanage/` 和自定义中央目录。1.1.4 桥接版本用于保留界面偏好，从更早版本升级可能会有部分设置恢复默认。1.x 原地升级仍待实机验证。

启用检查后，可在「设置 → 关于 → 更新」查看新版本。Windows 会验证最终 NSIS 安装包的更新签名。macOS 和 Linux 通过发布页下载新版本。

## 从源码构建

使用 Rust 1.100.0、Node 26、pnpm 最新稳定版和 just。Windows 还需要 MSVC C++ 工具链、Windows SDK 和 CMake。完整 CI 仍检查 1.x 兼容壳，需安装 [Tauri 前置依赖](https://v2.tauri.app/start/prerequisites/)。

```sh
pnpm install --frozen-lockfile
just doctor
cargo build -p skillport-desktop --locked
cargo test -p skillport-desktop --locked
just ci
```

开发运行请使用[隔离主目录和数据目录](../../agents/build-and-test.md#desktop-build)。原生构建和兼容命令的差异见 [just 参考](../reference/cli-just.md)。
