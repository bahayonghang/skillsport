# Optimization Playbook（分级安全优化手册）

所有写操作必须遵守同一条铁律: **先只读扫描 → 给出逐项计划与预计收益 → 获得用户明确确认 → 先备份/校指纹再执行 → 复扫出前后实测对比**。

## 1. 清理、修复与解绑决策树

| 场景 | 优先路径 | 备份与回滚保障 |
| --- | --- | --- |
| 断链但 Central 存在唯一同名有效母本（`repairable_central_slug` 非空） | 优先原地重连回 Central（`skillport-cli skills sync <uid> --agent <agent-id>`），避免直接删除 | 无损修复历史迁移断链 |
| 低频但不想卸载的重型描述技能（**零删除归零常驻 Token**） | 经用户确认后改为 `Manual-Only`（见第 2 节），保留 `/skill-name` 显式调用能力同时把每轮常驻 Catalog Tokens 降至 `0` | 仅改 frontmatter 或伴生配置，修改前先备份原文件 |
| Central 已托管且内容一致的平台挂载（`symlink`/Junction 或一致 `copy`） | `skillport-cli --json skills unlink <uid> --agent <agent-id> --dry-run` → 确认后加 `--yes` | Central（`~/.skillsmanage/skills/`）母本完好，可随时重新 `skills sync` |
| 非 Central 独立副本 / 本地改过的副本 / 未安装 `skillport-cli` | `archive_and_diff.py archive --target <path> --agent <id> --reason <reason> --expected-sha256 <sha> --dry-run` → 确认后执行 | 校验 TOCTOU 指纹防外部改动覆盖；完整归档并落盘 `manifest.json`，随时用 `restore` 无损还原 |
| 多个 Agent 存在相同独立 `copy` 副本 | 先确保一份权威母本在 Central（`skillport-cli skills import --from-dir ...`），其余平台转为指向 Central 的 `symlink`/Junction（`skillport-cli skills sync`） | 物理磁盘立即降为 1 份，后续更新单点生效 |
| 无法匹配 Central 的悬空断链 | 记录原 `symlink_target` 进 `manifest.json` 后安全移除断链 | 绝不触碰链接目标目录 |
| 只读插件目录（`is_read_only`）或父目录软链别名（`alias`） | **仅报告、不删除**；只读插件请通过对应工具插件管理器禁用，父目录软链避免误删共用源目录 | 严禁越权删改宿主插件缓存或共用目录 |

## 2. 零删除降常驻 Token（切换为 Manual-Only）

对「偶尔才用、不想删、但每轮都在吃 Catalog 预算」的技能，优先通过可见性开关将每轮常驻开销清零（仅在用户明确授权修改目标技能配置时执行，修改前先备份原文件）:

- **通用 / Claude Code / Antigravity**: 在 `SKILL.md` YAML frontmatter 中添加 `disable-model-invocation: true`（或限定路径作用域 `paths: [...]`）。
- **Codex CLI**: 在技能目录 `agents/openai.yaml` 的 `policy:` 下设置 `allow_implicit_invocation: false`，或在 `~/.codex/config.toml` 中将对应技能设为 `enabled = false`。
- **OpenCode**: 在 frontmatter `metadata:` 下设置 `"opencode/autoinvoke": false`。

## 3. Progressive Disclosure 技能瘦身与合并（内容级优化）

仅在用户明确授权编辑目标技能源码时执行（第三方受管目录与上游缓存不直接改写）:

1. **压缩常驻 `description`（降每轮 Catalog Tokens，避开 8 KB 截断崖壁）**:
   - 目标控制在 `30–100` 估算 Tokens（<= 250–300 字符，避免被 Claude Code 在 250 字符处截断）。
   - 只保留三件事: 做什么、何时触发（含中英文自然触发词）、明确不做什么（排除邻近技能）。
   - 删除营销修辞、使用教程、参数枚举与模型已知常识（Knowledge Delta 原则）。
2. **精简 `SKILL.md` 正文（降按需 Body Tokens）**:
   - `SKILL.md` 保持在 `150–400` 行以内，充当路由表与最小执行流程。
   - 长判断细则、反例对照、领域清单移入 `references/*.md`（按分支按需读取）。
   - 重复的机械解析、校验或批处理移入 `scripts/`，由 Agent 跑脚本只回收结果，不把长逻辑贴进上下文。
3. **合并同类零散技能（消除路由打架）**:
   - 当同一领域装了 5–20 个高度重叠的细碎技能时，保留 1 个顶层总入口 `SKILL.md`，将专项子流程下沉到 `references/` 或 `modules/` 子目录，命中场景再读取对应文件。
   - 合并前先归档原零散技能目录，验证新入口触发正常后再移除旧挂载。

## 4. MCP 与全局指令精简

- **MCP**: 对长期闲置或重复能力的 MCP 服务，优先查看是否支持宿主侧按需/懒加载；确需移除时先备份对应配置文件，再使用宿主官方命令（如 `codex mcp remove <name>`、`claude mcp remove <name>`、`gemini mcp remove <name>`）。
- **全局指令（`AGENTS.md` / `CLAUDE.md` / `GEMINI.md`）**: 修改前先将原文件复制到备份目录（带时间戳）；删除过时要求、与代码/Lint 重复的说明以及仅偶发使用的专项指南（下沉至按需 Skill）；保留用户显式声明的安全护栏与外部受管围栏（如 `<!-- TRELLIS:START -->`）。

## 5. 前后对比实测纪律

每次优化收尾必须重跑 `audit_skills.py` 生成 `<after.json>`，并运行:

```bash
python "<skill-dir>/scripts/archive_and_diff.py" compare \
  --before "<baseline.json>" --after "<after.json>" --format markdown
```

如实汇报实测变化（物理字节差值、各真实 Agent 常驻 Catalog Tokens 与 8 KB 预算差值、受影响技能与归档位置）；若涉及实时任务对比（如某典型任务的真实耗时/账单 Token），仅记录实际跑出的结果，未跑则明确标注 `missing evidence`。
