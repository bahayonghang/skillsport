# 技能体检（Skill Audit）

## Local-Only 边界与状态归属

- 入口位于主侧边栏 `Insights` 分组（`Usage` 与 `Operation Logs` 之间），对应 `Route::SkillAudit` 与唯一 Kubai `line` 图标 `KubaiIcon::Stethoscope`（受 `nav_entries` 跨区域唯一图标单测守卫）。
- 首版严格限定于 **Local 目标**（`is_target_local` 要求已解析、非切换中且 `active.id == "local"`）。切至 SSH / WSL 时展示只读说明与「切换回 Local」按钮，绝不隐式扫描本机；`SkillAuditModel::set_local(false)` 立即递增 `generation` / `exec_generation` / `archive_generation`、取消在途任务并清空快照、暂存队列与归档缓存。
- 领域状态归属 GPUI `Entity<SkillAuditModel>`（`src/models/skill_audit.rs` 及 `{archives,source,staging}.rs`），通过 `SkillAuditSource` trait 与 `operations::skill_audit` 解耦，视图层严禁直接调用 `skillport_core::services`。
- 每次扫描、执行、单项重试或归档操作均带单调代次守卫，忽略迟到异步回包。新快照落地后自动执行 `StagingQueue::reconcile(&report)`，清洗已消失、变为只读、`Alias`、Skills CLI 锁托管、存在待恢复冲突或项目级的暂存项，并基于 `simulate_batch_plan` 重算净变化计划。

## 页面结构、响应式分栏与表格列收起

- 页面骨架（`shell/skill_audit/{mod,page,kpi,filters,table,columns,inspector}.rs`）自上而下为：
  1. 56 px `PageHeader`（副标题显示上次体检时间或扫描状态，右侧含「归档记录」「导出报告」次要按钮与主色「重新体检」）。
  2. 单条 4 格扁平分段预算条（`audit-kpi-strip`：`card-bg` + 1 px `border` + 3 条 1 px 竖向 `divider`，数值为 `Display` + `NORMAL (400)` + `tnum`）：去重物理磁盘、最高负载 Agent 每轮常驻估算及四组可见性分布、问题技能与可优化挂载数、静态预算/提示（暂存非空时切换为后端模拟净物理与净常驻变化）。
  3. Agent 作用域条（超 `8,000 B` 宿上限附 `Tone::Danger` 的 `> 8 KB` 截断风险徽章与可完整纳入数 tooltip）、6 类确定性问题筛选条、`30/60/90d` 闲置窗口切换、「包含已登记项目（只读）」开关、非致命警告条与可折叠全局指令摘要卡。
  4. 主区虚拟表与右侧检查器。
- 断点与分栏数学集中在 `views/skill_audit/layout.rs` 与 `theme/tokens/skill_audit.rs`（零生产 `px(...)` 字面量）：内容宽 `>= 940 px`（`SPLIT_MIN_W`）左右并排表格与检查器（检查器宽为内容宽的 `28%`，夹紧 `360–520 px`）；`< 940 px` 切为单栏，点击行打开全宽检查器，点击「返回列表」或按 `Esc` 恢复原页面滚动偏移、列表行与键盘焦点。
- 虚拟表使用 `ui::virtual_list` + `ui::FixedRows`（行高随字号增长，下限 `size::LIST_ROW`），表头支持 `Name / Catalog / Body / Disk / Unused` 排序。当前选中检查行采用 `tokens.accent_wash`（不在 `card-bg` 上叠加 `selection`，避免深色链 `muted` 对比度跌破 `4.5:1`）。窄幅下按 `SPARE = [Visibility, Mount, Body, Unused, Issues]` 依次整列收起，始终保留「勾选框、技能、常驻、磁盘」；收起列自动写入行 tooltip，且可见性/挂载收起时在名称列行内补显关键徽章。

## 分离的指针与纯键盘多选

- 暂存队列按 `mount_key` 去重合并，使共享 `~/.agents/skills/<slug>` 的多 Agent 行联动勾选且仅提交一处挂载变更。
- **指针路径**：点击行体选中检查（窄屏进入检查器）；点击行勾选框切换该挂载暂存；`Shift+Click`（行或勾选框）按 `anchor` 范围暂存区间内所有可写挂载，自动跳过禁用项；表头全选框仅切换当前可见可写项。
- **纯键盘路径**（零鼠标依赖，焦点在 `audit-table`）：`Up` / `Down` / `Home` / `End` 移动活动行；`Space` 逐项切换暂存（遇到不可写项不修改队列并弹出说明 toast）；`Shift+Up/Down/Home/End` 范围暂存；`Ctrl/Cmd+A` 仅全选当前可见可写挂载；`Esc` 清空全部暂存；`Enter` 在窄屏打开检查器。
- 禁用项（只读插件、Skills CLI `.skill-lock.json`、父目录 `Alias`、待恢复锁冲突、项目只读、`UnreadableEntry`）保留可见但禁用勾选，tooltip 与可访问名称均注明拦截原因。

## 悬浮暂存栏、5 组审阅弹窗与归档历史

- **Layer 4 `StagingDock`**（`shell/skill_audit/staging_dock.rs`）：基于 `ui::BulkDockFrame::standalone("audit", ...)`，通过 `canvas` 实测高度动态追加虚拟表底部留白（`>= size::BULK_DOCK_CLEARANCE`）并经 `ui::set_toast_bottom_offset` 抬升右下角 toast。切换筛选器时明确提示「已选 N 处挂载（含 M 处在当前筛选外）」，共享挂载聚合展示 `affected_agents` 徽章；磁盘移除/归档新增/净物理变化与各 Agent 净常驻 Token 变化（允许正值 `+N`，以 `warning_text` 醒目标注）全部直接消费后端 `simulate_batch_plan`，不在视图层重算。
- **5 组毛玻璃审阅执行弹窗**（`shell/skill_audit/review_dialog.rs`，`780 × 680 px`）：使用 `ui::Dialog::fixed_height().lock_while(...)`，内部卡片使用 `modal_card_surface()` + `surface_hairline(dialog_ground())`。按五类安全动作分组展示受影响 Agent 与 Central 副本的「去重转链接 / 直接解绑」切换；执行期间锁闭关闭；结果阶段清晰展示成功、TOCTOU 漂移跳过（`SkippedDrift` 提示未静默覆盖）、拦截与失败，并为漂移/失败项提供基于最新快照重模拟的单项重试；关窗后焦点回到触发按钮。
- **归档历史弹窗**（`shell/skill_audit/archive_dialog.rs`，`760 × 600 px`）：列出 `<app_data_dir>/archive/skills/` 归档记录、受影响 Agent、原路径与大小；支持一键恢复（若目标已存在，展示非破坏性 `skill_audit.destination_exists` 错误横幅且保留归档不覆盖），以及经二次确认告警弹窗后移入系统回收站。

## 瘦身协同与报告导出

- 检查器对存在可优化诊断（`heavy_catalog` / `heavy_body` / `heavy_disk` / `stale` / `duplicate_or_shadow`）或高体量技能提供「复制优化提示词」（`views/skill_audit/prompt.rs`），脱敏主目录前缀为 `~`，写入剪贴板并即时更新按钮状态（零定时轮询）。
- 页头「导出报告」菜单（`shell/skill_audit/export.rs` + `views/skill_audit/export.rs`）通过原生保存对话框导出版本化 JSON 快照（兼容 `skills/skillport-audit/scripts/archive_and_diff.py compare`）或 Markdown 体检报告。

## 回归测试与静态门禁

- 行为与交互挂载测试：`cargo test -p skillport-desktop --test skill_audit_page --test skill_audit_staging --locked`。
- 多字号双语几何回归（单测试进程，覆盖中英文 × `80% / 100% / 150%` × 侧栏默认/最宽/收起 × 窄窗单栏与宽窗分栏 + 可见 `StagingDock`，采用微软雅黑字宽 `tests/usage_page/faces.rs`）：`cargo test -p skillport-desktop --test skill_audit_scaled --locked`。
- 四链对比度、不透明底面与静态守卫：`cargo test -p skillport-desktop --test contrast --test design_drift --test style_guard --test shell_sidebar --locked`，以及 `--lib nav_entries`、`--lib ui::icon`、`--lib i18n`。
- 后端读写与防漂移契约见 [Backend Skill Audit Contract](../backend/skill-audit.md)。
