# 简介

SkillPort 2.0 是管理 AI 编程工具技能的 GPUI 原生桌面应用。本指南介绍开发版，已发布版本见[安装](./installation.md)。

## 项目定位

`SkillPort` 遵循 [Agent Skills](https://github.com/anthropics/agent-skills) 的开放模式，但中央技能库使用私有目录 `~/.skillsmanage/skills/`。共享的 Universal Agents 目标仍然是 `~/.agents/skills/`，只有显式安装到这里的 skills 才会被 Antigravity（Desktop 2.36.0+ 与 CLI `agy`）、Codex CLI、Cursor、OpenCode、Amp、Copilot 等读取该目录的通用工具看到（workspace / project 安装继续共享 `.agents/skills/`）。Gemini CLI 仍作为 legacy/shared Google 目标保留在 `~/.gemini/skills/`。升级 Antigravity 的用户或 Antigravity IDE 用户另请参阅[平台](./platforms)中关于 `~/.gemini/config/skills/` 遮蔽优先级与自定义平台的说明。

应用在一个窗口里同时承担四个角色：

- **管理器**：管理本地中央技能库与各平台安装。
- **技能市场**：浏览发布者，导入 GitHub 仓库。
- **发现器**：扫描磁盘上的项目级 skill 库。
- **远程代理**：通过 SSH 管理远程 Linux 或 macOS 主机的 skills。

## 核心能力

- 中央技能库与按平台安装、卸载工作流。
- Claude Code 视图同时显示原生 skills 与只读的 marketplace plugin skills。
- 完整技能详情视图：Markdown 预览、原始源码视图、AI 解释生成。
- 通过技能集合整理与批量安装 skills。
- 支持扫描本地项目级 skill 库的 Discover 能力。
- 支持 Marketplace 浏览，以及带鉴权请求和重试回退的 GitHub 仓库导入。
- 从标题栏搜索，或用虚拟列表和网格浏览。
- 支持中英文切换，主题可跟随系统或选择浅色与深色。Windows 11 支持 Mica 和不透明降级。

## 隐私与安全

- **本地优先**：元数据、集合、扫描结果、设置、AI 解释缓存都保存在 `~/.skillsmanage/db.sqlite` 或你自己管理的本地 skill 目录。
- 使用统计保留在目标或缓存中，不上传遥测。
- 市场同步、GitHub 导入、SSH 和 AI 使用网络。启用后会在启动时检查更新，下载由用户发起。
- **SSH 只作用于当前目标**：只有当前远程目标会建立 SSH 连接；远程改动只发生在该远程用户的 skills 目录内。
- 凭据由 `SecretStore` 管理，不写入 SQLite。没有可用的受保护存储时仅在当前会话内存中保留。

## 免责声明

`SkillPort` 是一个独立的非官方桌面应用，用于管理本地 skill 目录并导入公开 skill 元数据。它与 Anthropic、OpenAI、GitHub、MiniMax 或其他受支持平台、发布方、商标所有者均无隶属、背书或赞助关系。

## 下一步

- 安装应用：[安装](./installation)。
- 在 [GitHub](https://github.com/bahayonghang/skillsport) 阅读项目 README。

---

Last reviewed: 2026-11-27
