# Audit Thresholds & Measurement Contract

本参考文档定义 `skillport-audit` 与 SkillPort 2.11 桌面端共用的确定性口径、四态可见性规则、宿主 8 KB 截断预警与 6 类诊断规则。

## 1. 三层静态口径（与 SkillPort `enrichment.rs` 对齐）

所有 Token 数字均基于 `SKILL.md` 静态文本估算，与 `crates/skillport-core/src/services/usage/enrichment.rs` 中的 `estimate_static_tokens` 严格一致:

- 跳过所有空白字符（`str.isspace()`）。
- CJK 字符（Unicode `U+3400..U+4DBF`, `U+4E00..U+9FFF`, `U+F900..U+FAFF`, `U+20000..U+2EBEF`, `U+3000..U+303F`, `U+3040..U+30FF`, `U+AC00..U+D7AF`）按 `1:1` 计入。
- 其余非空白字符按 `(other * 10 + 37) // 38`（约 `3.8` 字符 = `1` Token，向上取整）计入。

三层含义绝不混算:

| 层级 | 计算对象 | 上下文含义 | 汇总规则 |
| --- | --- | --- | --- |
| **Catalog Tokens** | YAML frontmatter 中的 `name` 与 `description` 文本（按可见性过滤） | 每轮会话启动时常驻注入系统提示词的基线开销 | 按每个真实 Agent 合并专属根与 Universal 共享根、canonical 去重及碰撞裁决后累加；仅 `automatic`（全量）与 `name_only`（仅 `name`）计入 |
| **Body Tokens** | 去除 frontmatter 后的 `SKILL.md` 正文（附带正文行数） | 技能被触发后按需读入上下文的体量 | 仅作单技能体量诊断，**严禁**累加进每轮常驻开销 |
| **Disk Footprint** | 技能规范目录下全部普通文件字节总和（附 Top 5 最大子文件） | 本地磁盘真实存储占用 | 按规范真实路径（`physical_key`）去重累加，多条 `symlink`/Junction、`Alias` 父目录软链或 Universal 共享目录只计 1 份 |

## 2. 五态可见性（`Visibility`）与宿主禁用感知

只读识别技能是否真正常驻注入上下文，多规则同时命中严格按优先级 **`disabled_by_host > manual_only > conditional > name_only > automatic`** 裁决，防止把手动/条件/已禁用技能误算进常驻预算:

- `automatic`: 默认形态，完整 `name + description` 常驻注入。
- `name_only`: 宿主配置为仅注入名称（如 Claude `settings.json` `skillOverrides = "name-only"`），常驻仅估算 `name`。
- `manual_only`: 显式禁用隐式调用（frontmatter `disable-model-invocation: true`、Codex `agents/openai.yaml` `allow_implicit_invocation: false`、Claude `skillOverrides = "user-invocable-only"`、OpenCode `metadata["opencode/autoinvoke"] == false`），常驻开销记 `0` 且豁免 `heavy_catalog`。
- `conditional`: frontmatter 声明了路径条件 `paths`，仅在匹配路径下激活，常驻开销记 `0` 且豁免 `heavy_catalog`。
- `disabled_by_host`: 宿主配置明确禁用（如 Codex `~/.codex/config.toml` `enabled = false` 或 Claude `skillOverrides = "off"`），常驻开销记 `0` 且豁免 `heavy_catalog`。

## 3. Agent 多根合并、碰撞方向与 8 KB 截断崖壁

- **多根合并与碰撞**: 每个真实 Agent 合并其专属技能目录与适用的 Universal `~/.agents/skills`，先按规范真实路径去重，再按宿主碰撞策略判定生效项与被遮蔽项（如 Antigravity/Cursor 为 `firstWins`，OpenCode 为 `lastWins`，Claude/Codex 为 `keepAll`）。**被遮蔽项常驻 Catalog 记 `0`**。
- **父目录别名（`alias`）**: 当整个 `skills/` 父目录本身是软链/Junction 时，标记为 `alias`，不误判为独立重复 `copy`。
- **Agent 双档预警与宿主 8 KB 崖壁**:
  - **Warning**: Agent 常驻 Catalog > `2,000` 估算 Tokens 或自动常驻技能 > `20` 个。
  - **Danger**: Agent 常驻 Catalog >= `5,000` 估算 Tokens、自动常驻技能 >= `50` 个，或 Claude Code / Codex 估算清单字节（`estimated_catalog_bytes`）超过 `8,000 B`（可能触发描述强截断或 Codex 静默丢弃后续技能）。

## 4. 六类确定性诊断规则（零主观健康分）

| 诊断代码 | 中文名称 | 默认触发阈值 | 说明与防误杀守卫 |
| --- | --- | --- | --- |
| `stale` | 长期闲置 | 默认 `30` 天未调用或从未调用（可选 `60` / `90` 天） | 仅在具备真实调用日志源时判定；无调用历史源时标 `usage_coverage: unavailable`，**绝不误标为闲置** |
| `heavy_catalog` | 常驻描述过长 | 处于 `automatic` 生效态的单技能 Catalog > `120` 估算 Tokens 或 `description` > `400` 字符 | `manual_only`/`conditional`/`disabled_by_host`/被遮蔽项自动豁免 |
| `heavy_body` | 触发正文臃肿 | 去除 frontmatter 后的正文行数 > `500` 行或正文 Body > `3,500` 估算 Tokens | 建议按 Progressive Disclosure 拆至 `references/` 或 `scripts/` |
| `heavy_disk` | 目录体积过大 | 规范目录物理占用 > `1 MiB`（`1,048,576` 字节） | 常见于残留 `node_modules`、未压缩图片/视频或构建缓存 |
| `duplicate_or_shadow` | 多副本重复 / 同名遮蔽 | 多个不同物理目录共享同一标准化技能名/ID（排除 `alias` 别名），或同一 Agent 高优先级目录遮蔽低优先级目录同名技能 | 区分可收敛为 Central `symlink` 的独立 `copy` 与同名遮蔽冲突 |
| `broken_or_leftover` | 失效断链 / 损坏 / 残留 | 悬空 symlink/Junction、指向无常规 `SKILL.md` 的空目录链接、缺少合法 frontmatter `name` 或 Central 已删除残留 | 命中 Central 唯一同名有效母本时标记 `repairable_central_slug` 供优先重连 |

## 5. 全局指令与 MCP 只读范围

- **全局指令文件**: 仅检查已知固定路径（`~/.claude/CLAUDE.md`、`~/.codex/AGENTS.md`、`~/.gemini/GEMINI.md`、`~/.agents/AGENTS.md` 等），仅统计存在性、字节数、行数与静态估算 Token；超过 `1,500` 估算 Tokens 时标记 `heavy_instruction`。
- **MCP 只读探测（`--check-mcp` 开启时）**: 仅尝试运行已安装 CLI 的只读列表命令（`claude mcp list`、`codex mcp list`、`gemini mcp list`），单命令限时 `10` 秒；不存在或失败时记为 `unavailable`，绝不猜测或启动未验证服务。
