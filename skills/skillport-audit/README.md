# SkillPort Audit (`skillport-audit`)

面向多 AI 编程工具（Claude Code、Codex CLI、Gemini CLI、Cursor、Antigravity、Universal `~/.agents/skills` 等）的技能库体检与安全优化技能。用零外部依赖的确定性脚本盘点已安装 Skills 的**三层静态开销**（每轮常驻 Catalog Tokens、触发正文 Body Tokens、物理去重磁盘占用）、识别重复/遮蔽/闲置/臃肿/断链问题，并按「先只读 → 先备份 → 确认执行 → 前后实测对比」闭环优化。

## 核心价值

- **口径诚实透明**: 区分每轮必花的 `frontmatter` 常驻元数据开销与按需读入的正文体量，使用与 SkillPort Core（`enrichment.rs`）一致的静态估算公式，拒绝黑盒健康分与未经实测的夸大节省宣传。
- **跨平台零依赖**: 内置纯 Python 3 标准库扫描、归档、恢复与对比脚本（Windows / macOS / Linux 通用），无需等待 `skillport-cli audit` 上线即可立即可用；若本机已安装 `skillport-cli`，自动协同其 `--dry-run` / `--yes` 安全解绑流程。
- **备份可回滚**: 移除任何非 Central 独立副本前强制归档并写入 `manifest.json`，随时一键还原原路径且冲突时不静默覆盖。

## 安装方式

本地 SkillPort 仓库用户可直接从仓库目录安装，或通过 Skills CLI 安装:

```bash
# 使用 Skills CLI 从本仓库安装（示例）
npx skills add https://github.com/bahayonghang/skillsport --skill skillport-audit

# 或使用 SkillPort CLI 从本地导入到 Central 并同步给目标 Agent
skillport-cli --json skills import --from-dir ./skills/skillport-audit --dry-run
```

## 你可以直接这样说

- 「帮我检查一下本机所有 agent 安装的 skills 占用多少空间、每轮常驻消耗多少 Token」
- 「给我的 Claude Code、Codex 和 Universal skills 做一次大扫除，先出清单别直接删」
- 「扫描所有已安装 skills，找出重复副本、同名遮蔽和超过 1 MB 的大技能」
- 「帮我看下哪些 SKILL.md 描述太长或正文太臃肿，顺便看下全局 CLAUDE.md 和 AGENTS.md 体积」
- 「把清理前后的磁盘占用和常驻 Token 估算做个真实对比报告」

## 确定性脚本与输出示例

```bash
# 1. 只读扫描并导出基线快照（默认脱敏主目录为 ~）
python skills/skillport-audit/scripts/audit_skills.py --format markdown --json-out baseline.json

# 2. 附带当前项目技能与只读 MCP 列表探测
python skills/skillport-audit/scripts/audit_skills.py --project . --check-mcp --format markdown

# 3. 归档备份预览（dry-run 不修改磁盘）
python skills/skillport-audit/scripts/archive_and_diff.py archive \
  --target "~/.codex/skills/unused-demo" --agent codex --reason "stale-30d" --dry-run

# 4. 一键从归档恢复
python skills/skillport-audit/scripts/archive_and_diff.py restore \
  --archive-dir "<archive-item-dir>"

# 5. 生成清理前后真实对比报告
python skills/skillport-audit/scripts/archive_and_diff.py compare \
  --before baseline.json --after after.json --format markdown
```

## 验证与门禁命令

```bash
# 运行技能自带隔离单元测试
python -m unittest discover -s skills/skillport-audit/tests -p "test_*.py" -v

# 运行 qiaomu-meta-skill 校验与触发评测（将 <qiaomu-meta> 替换为本机路径）
python "<qiaomu-meta>/scripts/validate_skill.py" skills/skillport-audit
python "<qiaomu-meta>/scripts/export_skill_ir.py" skills/skillport-audit --output skills/skillport-audit/reports/skill-ir.json
python "<qiaomu-meta>/scripts/trigger_eval.py" skills/skillport-audit --cases skills/skillport-audit/evals/trigger_cases.json --output skills/skillport-audit/reports/trigger-eval.json
python "<qiaomu-meta>/scripts/release_check.py" skills/skillport-audit --phase local --run-tests
```

## 风险与权限边界

- **静态估算不等于实时账单**: 脚本统计的是磁盘文件与 `SKILL.md` 静态体量；查看当前对话实时上下文余量请使用宿主原生 `/status`（Codex）或 `/context`（Claude Code）。
- **默认只读**: 扫描阶段不改任何文件、不直接读写 SkillPort `db.sqlite`、不自动执行任何第三方技能目录里的脚本。
- **不会猜测闲置**: 若无真实调用历史数据（例如未接入 Usage 日志的 Agent），报告会明确标注 `usage_coverage: unavailable`，绝不把正常使用的技能误标为闲置。

## Troubleshooting

- **Windows 提示找不到 `python3`**: 使用 `python` 或 `py -3` 运行 `scripts/*.py`。
- **某 Agent 目录下技能数为 0 但实际装了插件**: 检查该工具是否将只读插件存放在缓存目录（如 Claude 插件缓存）或是否使用了 Universal `~/.agents/skills`，可通过 `--extra-root <agent-id>=<path>` 显式补充扫描根。
- **`--check-mcp` 某工具显示 `unavailable`**: 表示当前 `PATH` 下未找到对应 CLI（如 `codex`、`claude`、`gemini`）或命令超时；脚本会保留其余可用结果，不中断体检。
- **恢复归档提示目标路径已存在**: 为防止覆盖当前工作文件，`restore` 默认拒绝覆盖已有目录；确认旧文件不再需要后可先移走原路径或传入 `--force`。

## 来源与致谢

本技能由 SkillPort 项目维护，借鉴并吸收了以下上游技能的公开设计思路（详见 `reports/prior-art-research.md`，遵循语义吸收原则，未复制第三方源码）:

- Upstream inspiration: `https://github.com/affaan-m/ecc/tree/main/skills/context-budget; https://github.com/khendzel/skills-janitor/tree/main/skills/janitor-value; https://github.com/softaworks/agent-toolkit/tree/main/skills/skill-judge`
