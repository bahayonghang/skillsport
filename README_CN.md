# SkillPort

SkillPort 2.1 使用 Rust 和 GPUI 构建原生桌面应用，集中管理多个 AI 编程平台的技能。

**开发版本。** 2.1.0 正在 `dev` 分支开发中。已发布的安装包和升级说明见[下载](#下载)。

[English](README.md)

> **免责声明**
>
> `SkillPort` 是一个独立的非官方桌面应用，用于管理本地 skill 目录并导入公开 skill 元数据。它与 Anthropic、OpenAI、GitHub、MiniMax 或其他受支持平台、发布方、商标所有者均无隶属、背书或赞助关系。

## 项目简介

`SkillPort` 遵循 [Agent Skills](https://github.com/anthropics/agent-skills) 的开放模式，但中央技能库默认使用私有目录 `~/.skillsmanage/skills/`。在本机 Local 目标下，可以在中央技能库页面修改这个位置：切换前会先预览，迁移时当前中央库覆盖目标目录同名技能，目标目录独有技能会保留并扫描导入，旧目录不会删除。共享的 Universal Agents 目标仍是 `~/.agents/skills/`，只有显式安装到这里的技能才会暴露给 Antigravity（Desktop 2.36.0+ 与 CLI `agy`）、Codex CLI、Cursor、OpenCode、Amp、Copilot 等读取该目录的通用工具（workspace / project 安装继续共享 `.agents/skills/`）。Grok 按上游兼容的独立目标管理，全局目录为 `~/.grok/skills/`，项目安装目录为 `.grok/skills/`。Gemini CLI 仍作为 legacy/shared Google 目标保留在 `~/.gemini/skills/`。

## 与上游关系

`SkillPort` 源自上游 [`iamzhihuix/skills-manage`](https://github.com/iamzhihuix/skills-manage)。本 fork 独立维护和分发。上游项目仍作为原始基础保留致谢；当前 fork 保持 Windows-first 构建和发布契约，用于安装包打包与 release 工作流。

## 核心能力

- 中央技能库与按平台安装、卸载工作流。
- 在本机 Local 目标上管理 Skills CLI 全局技能（`npx skills -g`）。SkillPort 并不把 `~/.agents/skills/` 整棵树视为 Skills CLI 所有；所有权以 Skills CLI lock 文件为准。
- Claude Code 平台页同时显示原生技能和只读的市场插件技能。
- 完整技能详情视图，支持 Markdown 预览、原始源码查看和 AI 解释生成。
- 通过技能集合整理和批量安装 skills。
- 支持扫描本地项目级 skill 库的 Discover 能力。
- 从技能市场或中央技能库的「添加 → GitHub 仓库」打开居中弹窗，预览并确认导入，支持鉴权请求和重试回退。
- 首页展示待处理队列、活动记录、平滑滚动和带真实平台品牌图标的平台状态。队列名称可换行，悬停可查看说明。按 `Ctrl+K` 搜索，或用虚拟列表与支持内联平台开关和快捷加标签的四段式技能卡片浏览。中央技能库清除筛选后可直接继续输入搜索词。
- 支持跟随系统、浅色和深色主题、宽屏自适应设置页与可搜索系统字体选择器（Windows 上支持 DirectWrite 中英文双语检索与实时字样预览）。Windows 11 build 22621 及以上支持 Mica 和 Mica Alt。所有平台都能选择不透明背景，无法启用透明效果时自动切换为不透明。
- 高级筛选、详情和确认统一在窗口中央打开。启用 Mica 或 Mica Alt 时，弹窗背后保留当前页面的模糊轮廓。关闭弹窗即可回到原来的位置。
- `.skillport` 便携包：把整个中央库（技能文件、标签、标签分组、保存的视图与来源注册表）导出为一个文件，在另一台机器或另一个目标上导入。导入前逐个预览，内容相同的技能自动跳过，内容不同的技能需确认后才覆盖（覆盖前备份）。便携包从不包含凭据。不再接受旧版 JSON 状态导出文件。
- 提供中英文界面、首次引导和响应式导航。
- **中央技能库**：支持结构化查询语法（`tag:`、`repo:`、`owner:`、`has:source` 等）、保存视图、命令面板（`Ctrl+K`）、标签分组、列表分组视图（不分组 / 按仓库 / 按 owner / 按标签 / 按状态）。
- **[更新中心](docs/zh/guide/update-center.md)**：查看写入失败的具体步骤和中央库是否已更新。首屏清单较短时弹窗更紧凑，长清单和运行中的任务有更多显示空间。切换标签不会改变弹窗高度。写入失败显示在对应条目下方，和仓库检查失败分开统计。「重新读取」只刷新清单，不重复写入。Windows 本机目标替换目录失败后，点「查看占用」可查当前打开技能文件或目录的程序。可在原行重试，或从结果中选择多个普通更新失败项。强制更新须重新确认，镜像须重新预览。重新扫描会跳过恢复用的暂存和备份目录，保留其中的文件。

## Rules 管理

Rules 页面在本机 Local 目标上管理平面的无条件 Markdown 规则。可以预览并导入 `~/.claude/rules/` 与 `~/.omp/agent/rules/` 中的现有规则，将共享内容保存到 `~/.skillport/rules/`，再编辑和预览正文。共享文件包含 OMP 所需的 `alwaysApply: true` 和 description。

导入会保留工具原文件。分别启用 Claude Code 或 OMP 后，工具入口通过文件 symlink 指向共享规则。接管同内容的普通文件需要确认，并生成原始字节备份；异文文件和外部链接保留。Windows 需要允许创建文件软链接，权限不足时会显示错误。

备份与恢复凭据分别保存在 `~/.skillport/rules/.backups/` 和 `~/.skillport/rules/.state/`。目标被外部修改后，恢复会停止。会话草稿在切页和切换目标后保留，关闭应用后清除。首版不支持 SSH、WSL、项目规则、条件规则、自定义配置根目录及 OMP profile。

## SSH 远程模式

SkillPort 可以通过 SSH 管理远程 Linux 或 macOS 用户目录里的全局 skills。桌面界面仍在本机运行，后端会连接当前选中的远程目标，并扫描远程用户的 Central 与各平台 skills 目录。

- 在 Settings 中新增、测试、删除和切换 SSH 目标。
- SSH 目标支持 key 和账号密码两种 OpenSSH 登录方式。SkillPort 不保存私钥内容；密码登录会把密码存入系统凭据库，不写入 SQLite。
- 连接成功后探测远程 HOME；远程 Central Skills 使用该主机上的 `~/.skillsmanage/skills/`，Universal Agents 使用 `~/.agents/skills/`，Grok 使用 `~/.grok/skills/`。
- 每个 SSH 目标都有独立的本机缓存数据库：`~/.skillsmanage/targets/<target_id>/db.sqlite`。
- 远程安装默认使用 copy。首版不启用 symlink 安装，也不启用远程 Discover 项目扫描。
- 文件管理器打开动作会改为复制远程路径，因为该路径存在于远程主机，不存在于本机。

远程模式只管理当前远程用户目录。切回 Local 之前，不会修改本机 skills。

## 桌面预览

以下是 Windows 11 开发版使用样本库的实机截图。侧栏按库、来源、洞察、平台和项目分组。点击「浏览中央技能」进入中央库。

![深色不透明首页，展示待处理队列和已启用平台](images/gpui-dashboard-dark-solid.png)

<details>
<summary>浅色主题</summary>

![使用 Mica 的浅色首页](images/gpui-dashboard-light-mica.png)

</details>

## 本机 CLI

`skillport-cli` 与桌面端共用同一个本机 SQLite 数据库、稳定技能 `uid`、GitHub/skills.sh 导入服务、安装服务和跨进程 Central mutation lock。

```powershell
npm run cli -- skills list
npm run cli -- skills show <uid-or-slug-or-unique-name>
npm run cli -- skills search "react" --limit 10
npm run cli -- skills install vercel-labs/agent-skills@react-best-practices --sync
npm run cli -- skills import --from-dir ./my-skill --dry-run
npm run cli -- skills sync <uid-or-slug> --agent codex --method copy --dry-run
npm run cli -- projects install . <uid> --agent claude-code --dry-run
npm run cli -- tags add <uid> --tag docs --dry-run
```

除 `skills` 外，CLI 还提供 `agents`、`projects`、`tags` 和 `notes` 命令组。写命令支持 `--dry-run`，风险较高的写入需要 `--yes`。重复安装默认停止，不会静默覆盖；需要覆盖时必须显式传入 `--replace`。CLI 只管理 Local 目标。已经运行的桌面窗口重新获得焦点时会重新加载变化的数据。GitHub 凭据继续读取 SkillPort 现有的受保护 secret store。

仓库在 [`skills/skillport/`](skills/skillport/SKILL.md) 中提供一份面向编码 Agent 的指导 skill。用 `skillport-cli skills import --from-dir skills/skillport` 导入后同步到各 Agent，它们就能在任意项目中管理 SkillPort。

使用以下命令把 binary 安装到 `PATH`：

```powershell
cargo install --path crates/skillport-cli --bin skillport-cli --locked --force
```

完整的命令参数、JSON 输出、退出码、写操作确认和 Agent 用法见
[SkillPort CLI 使用参考](docs/zh/reference/skillport-cli.md)。

## 下载

在 [GitHub Releases](https://github.com/bahayonghang/skillsport/releases/latest) 选择已发布版本。下列内容介绍 2.0 的打包计划，安装前请核对发布页的版本和实际文件。

- **Windows x64** — 常规安装运行 NSIS `.exe`，集中部署可选 MSI `.msi`。两者都包含配套 CLI。便携 ZIP 仅含 `skillport.exe`，解压后启动。GPUI 应用无需 WebView2。
- **macOS Universal** — 打开 `.dmg`，把 SkillPort 拖入「应用程序」，也可使用 `.zip` 或 `.tar.gz`。macOS 构建未签名、未经公证。
- **Linux x86_64** — 用包管理器安装 `.deb` 或 `.rpm`，或为 `.AppImage` 添加执行权限后启动。arm64 以发布页实际文件为准。
- **从 1.x 升级** — 先备份 `~/.skillsmanage/` 和另行指定的中央库。1.1.4 桥接版本用于迁移偏好，从更早版本升级可能会有部分界面设置恢复默认。原地升级仍待实机验证。
- **更新** — Windows 校验 `latest.json` 指向的最终 NSIS 安装包及更新签名 `.sig`。发布流程单独验证 Windows Authenticode。macOS 和 Linux 通过发布页下载更新。详见[发布流程](docs/zh/reference/release-process.md)。

### macOS 未签名构建说明

当前公开发布的 macOS 安装包还没有 notarization。如果 macOS 提示：

![macOS 应用损坏警告](images/app-damaged.png)

- `"SkillPort" is damaged and can't be opened`
- `"SkillPort" cannot be opened because Apple could not verify it`

这通常不代表安装包真的损坏，而是未签名应用被 Gatekeeper 的 quarantine 机制拦截。

把应用移动到 `/Applications` 后，执行：

```bash
xattr -dr com.apple.quarantine "/Applications/SkillPort.app"
```

然后回到 Finder 再次打开应用。如果你的应用不在 `/Applications`，把命令中的路径替换成实际 `.app` 路径即可。

## 支持的平台

| 类别 | 平台 | Skills 目录 |
|------|------|------------|
| Coding | Claude Code | `~/.claude/skills/` |
| Coding | Codex CLI | `~/.agents/skills/` |
| Coding | Grok | `~/.grok/skills/` |
| Coding | Cursor | `~/.agents/skills/` |
| Coding | Antigravity | `~/.agents/skills/` |
| Coding | Zed（社区兼容） | `~/.config/zed/skills/` |
| Coding | Gemini CLI（legacy） | `~/.gemini/skills/` |
| Coding | Trae | `~/.trae/skills/` |
| Coding | Factory Droid | `~/.factory/skills/` |
| Coding | Junie | `~/.junie/skills/` |
| Coding | Qwen | `~/.qwen/skills/` |
| Coding | Trae CN | `~/.trae-cn/skills/` |
| Coding | Windsurf | `~/.windsurf/skills/` |
| Coding | Qoder | `~/.qoder/skills/` |
| Coding | Augment | `~/.augment/skills/` |
| Coding | OpenCode | `~/.agents/skills/` |
| Coding | KiloCode | `~/.kilocode/skills/` |
| Coding | OB1 | `~/.ob1/skills/` |
| Coding | Amp | `~/.agents/skills/` |
| Coding | Kiro | `~/.kiro/skills/` |
| Coding | CodeBuddy | `~/.codebuddy/skills/` |
| Coding | Hermes | `~/.hermes/skills/` |
| Coding | Copilot | `~/.agents/skills/` |
| Coding | Aider | `~/.aider/skills/` |
| Lobster | OpenClaw（开爪） | `~/.openclaw/skills/` |
| Lobster | QClaw（千爪） | `~/.qclaw/skills/` |
| Lobster | EasyClaw（简爪） | `~/.easyclaw/skills/` |
| Lobster | EasyClaw V2 | `~/.easyclaw-20260322-01/skills/` |
| Lobster | AutoClaw | `~/.openclaw-autoclaw/skills/` |
| Lobster | WorkBuddy（打工搭子） | `~/.workbuddy/skills-marketplace/skills/` |
| Central | 中央技能库 | `~/.skillsmanage/skills/` |

> 说明：Claude Code 还会把 `~/.claude/plugins/marketplaces/*` 下的 marketplace plugin 目录显示成只读行。这些条目只做展示，不按 `~/.claude/skills/` 里的原生技能那套方式管理。Antigravity plugin bundle 属于独立 CLI 插件机制；SkillPort 当前只管理 Google 平台的 `SKILL.md` 技能目录，不导入或导出 plugin bundle。Zed 以社区兼容 skills 路径列出；SkillPort 不宣称该目录是 Zed 官方原生 skills 规范。

> **Antigravity 升级与 `~/.gemini/config/skills/` 遮蔽警告**
>
> - **同名技能遮蔽优先级**：Antigravity Desktop（2.36.0+）与 CLI（`agy`）已支持读取全局 `~/.agents/skills/`，但当 `~/.gemini/config/skills/` 中仍存在同名技能时，`~/.gemini/config/skills/` 的加载优先级仍高于 `~/.agents/skills/`。
> - **不自动删盘与手动清理步骤**：SkillPort 升级仅清理旧数据库元数据，**不会**自动删除、移动或修改磁盘上 `~/.gemini/config/skills/` 里的任何文件。升级后建议按以下步骤手动排查：（1）检查 `~/.gemini/config/skills/` 中是否残留与 `~/.agents/skills/` 同名的技能目录；（2）确认所需技能已备份在中央技能库（`~/.skillsmanage/skills/`）或已安装至 `~/.agents/skills/`；（3）再手动移除 `~/.gemini/config/skills/` 中的多余副本。
> - **Antigravity IDE 回退方案**：Antigravity IDE 官方文档尚未宣布支持 `~/.agents/skills/`。如果你仍使用 Antigravity IDE 并希望通过 SkillPort 管理 `~/.gemini/config/skills/`，可在 **Settings → 自定义平台（Custom Platforms）** 中手动添加 `~/.gemini/config/skills/`。

也可以在 Settings 中添加自定义平台。

## 隐私与安全

- **本地优先** — 元数据、集合、扫描结果、设置和 AI explanation 缓存都保存在 `~/.skillsmanage/db.sqlite` 或你自己管理的本地 skill 目录中。`.skillsmanage` 路径会继续保留，用来兼容已有安装。
- **本地使用统计** 保留在所选目标或其缓存中。应用不会发送使用遥测。
- **网络访问** 包括启用后的启动更新检查、市场同步、GitHub 导入、远程连接和 AI 功能。应用更新由用户主动下载。
- **SSH 只作用于当前目标** - 只有当前远程目标会建立 SSH 连接；远程文件改动只发生在该远程用户的 skills 目录内。
- **凭据只保存在本机** — GitHub PAT、AI API key 和 SSH 密码会优先写入操作系统凭据库。Windows 上如果系统凭据库不可用，SkillPort 会退回到 `~/.skillsmanage/protected-secrets/` 下由 DPAPI 保护的应用本地 secret 文件。
- **旧版密钥迁移** — 如果 SQLite settings 中仍有旧版 GitHub PAT 或 AI API key，应用会把它们迁移到 secret store，并从 settings 中移除。若无法使用持久化受保护存储，该值只会保留在当前应用会话中。
- 不要在 issue、PR、截图或日志里公开真实密钥。

## 开发

原生桌面使用 GPUI、gpui-kit、领域模型和类型化的中英文语言键。共享 Rust 核心通过 SQLx 将元数据保存在 SQLite 中。切换前保留 1.x React 和 Tauri 兼容壳。

使用 Node 26、pnpm 最新稳定版、Rust 1.100.0 和 just。Windows 还需安装 MSVC、Windows SDK 和 CMake。完整 CI 也需要 [1.x Tauri 前置依赖](https://v2.tauri.app/start/prerequisites/)。

```bash
pnpm install --frozen-lockfile
just doctor
cargo build -p skillport-desktop --locked
cargo test -p skillport-desktop --locked
just check
just ci
just audit
```

试用开发版请按[隔离启动说明](docs/agents/build-and-test.md#desktop-build)配置临时主目录和样本数据。构建 2.0 安装包见 [Windows 打包说明](packaging/windows/README.md)。

- `just doctor` 只诊断工具，不安装软件。`just version-check` 只读检查版本元数据。
- `just check` 用于快速检查。`just ci` 运行通用检查、1.x 构建、文档、Clippy 和锁定依赖的 Rust 测试。两个命令都会在本地同步版本元数据。`just audit` 检查依赖。
- `just gpui-dev`、`just gpui-build` 和 `just gpui-install` 面向 **2.0 GPUI 原生桌面**（独立构建桌面与 CLI 以避免 Cargo 特性合并，按平台输出安装包到 `outputs/`，并在 Windows 上以 passive 模式运行 NSIS 安装器；按需可传 `-- --smoke` 或 `-- --only nsis,msi,zip`）。
- `just dev`、`just build` 和 `just install` 仍面向 **1.x 兼容壳**。最后一条命令会在 Windows 上运行安装程序。

GitHub 会为指向 `dev` 或 `main` 的 PR 并行运行 `common`、Windows Rust、Linux Rust、macOS Rust 和供应链 lane；稳定的 `just-ci` 检查只有在全部 required lane 成功时才通过。直接手动触发还会运行跨平台 smoke package；桌面发布 workflow 则在冻结 SHA 上复用同一质量门禁，并独立负责正式发布打包。

### 分支与 PR 流程

`dev` 是长期保留的日常开发分支，不会退役。短生命周期 task 分支以 `dev` 为目标并使用 squash merge，合并后自动删除 task 分支。`dev` -> `main` 的 promotion PR 使用 merge commit 保留祖先关系。每次 promotion 后，先刷新并确认精确的 promotion merge SHA，再把 `dev` fast-forward 到该 SHA，之后才能写 Trellis 证据或开始下一个 task。CI 只响应目标为 `dev` 或 `main` 的 PR，普通 push 不触发 CI。

## 项目结构

- `crates/skillport-desktop/` — GPUI 外壳、领域模型、控件、主题、更新器以及内置语言与市场目录资源。
- `crates/skillport-core/` — 操作、服务、数据库和目标管理。
- `crates/skillport-cli/` — 配套 CLI。
- `packaging/` 和 `scripts/release/` — 共享图标、各平台打包和发布验证。详见[代码地图](code_map.md)。

## 数据库

SQLite 数据库位于 `~/.skillsmanage/db.sqlite`，首次启动时会自动初始化。这个旧目录名会继续保留，避免已有安装丢失当前数据。

## 更新日志

- 英文：[CHANGELOG.md](CHANGELOG.md)
- 中文：[CHANGELOG.zh.md](CHANGELOG.zh.md)

## 参与贡献

开发环境、验证命令和 PR 约定见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 安全报告

漏洞反馈和数据处理说明见 [SECURITY.md](SECURITY.md)。

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=bahayonghang/skillsport&type=Date)](https://www.star-history.com/#bahayonghang/skillsport&Date)

## 文档站点

`docs/` 下提供基于 VitePress 的中英双语文档站点。本地预览：

```bash
pnpm docs:dev
pnpm docs:build
pnpm docs:preview
```

`pnpm docs:gen` 用于刷新数据库 schema 表。提交 `docs/architecture/_generated/` 下的生成物变更。`pnpm docs:dev` 会先刷新 schema 表再启动服务。`pnpm docs:build` 运行 `pnpm docs:gen:check`，不会改写已跟踪文件。

英文入口为 `/`，中文镜像为 `/zh/`。构建产物输出到仓库根的 `dist-docs/`。公开 release 会把该产物部署到 GitHub Pages；维护者也可以从 canonical `main` 手动触发 Docs workflow 进行迁移或恢复。workflow 只部署这一份构建产物，随后验证公开页面确实属于 SkillPort。

## 许可证

本项目使用 Apache License 2.0，详见 [LICENSE](LICENSE)。
