# Projects 与 Discover

GPUI 的项目列表和详情共用侧栏的 `ProjectsModel`。Discover 在项目内扫描。数据来自 `skillport-core::operations::projects`，项目路径和索引都属于本机。目标尚未解析、正在切换或为 SSH / WSL 时，页面、侧栏和命令面板不提供本机项目。离开本机会清空列表、详情、平台选择和在途读取，旧写入的回调不能切回旧项目。

## 后台扫描

- `add_project` 返回时扫描可能尚未完成，也可能已经发出 `CoreEvent::ProjectScanned`。添加期间按项目 ID 暂存提前到达的计数。添加成功后只处理对应 ID。
- 事件粒度是一个项目。扫描期间保留已显示的技能，其他项目仍可用。收到计数后更新该行，再通过后台任务读回技能、摘要和最后扫描时间。早先的列表响应不能回写旧计数。移除项目后忽略它的迟到事件。
- 添加触发的扫描失败也可能上报零项，零项不能证明扫描成功。手动重扫失败会结束等待并提示，可重试。

## 安装位置与计数

多个平台可以共用一个目录，`project_skill_installations` 仍是每个平台一行。以下规则都在 `skillport-core` 的 `services/projects/{locations,location_ops}.rs`，页面和命令行只用结果，不自己按行分组。

- 位置按规范化路径识别，Windows 忽略大小写与分隔符差异。只解析上级目录的链接，不解析技能目录自身：同一 Central 技能链接到 `.agents/skills` 和 `.claude/skills` 是两个位置，两个上级目录互相链接则是同一位置。`SkillLocationId` 标识一个已安装目录，用于读取和移除。`SkillsDirId` 标识一个平台技能目录，用于安装，与位置的 `skills_dir` 对应。
- `get_project_skill_layout` 返回卡片和可安装位置。同一 Central 技能合成一张卡，列出全部位置；项目自带技能每个位置一张卡；同 ID 两种来源是两张卡。位置上任一记录来自 Central，该位置就是 Central。可安装位置在没有安装记录时也完整，含全部共用成员、写入代表和成员可见性；代表取已启用成员，没有已启用成员的目录不列出。
- 技能数就是卡片数。项目列表、侧栏、排序、`CoreEvent::ProjectScanned`、重扫返回值和命令行 `projects add` 的 `skillCount` 用同一个数。扫描失败时的事件、错误和空值不受此约束。
- `remove_project_skill_location` 清理该位置的全部平台记录，目录只删一次。删除失败时恢复全部记录并返回原错误。只有确认目录不存在才只清记录，读取状态失败算删除失败。沿用平台标识的接口和命令行接受任一共用成员，按它的位置处理。
- `install_project_skill_at` 不替换任何内容。目标是别的目录、链接或文件时返回 `Occupied`，文件与记录不变；已装有同一 Central 技能时返回 `AlreadyInstalled`。按平台标识安装的旧接口行为不变。
- `.codex/skills` 和 `.opencode/skills` 是旧目录，只能移除。同名技能同时在 `.agents/skills` 时只记录后者，移除后再读回旧目录中的那份。
- 重扫不收录停用平台的新技能，但它已有的记录在目录存在时保留并计数，目录消失后清理。记录换到另一共用成员名下时保留 Central 来源；没有 Central 记录的同名目录仍归项目。

## 分组与写入

- `views/projects.rs` 沿用侧栏可见顺序，保留有项目路径且计数为零的 CLI。Universal 合并代表和历史成员，其他不可见成员进入兜底组。展示采用组名，卸载仍使用原始 `agent_id` 和 `skill_id`。
- 从 Central 安装时每个目标独立执行，Universal 提交代表。默认使用符号链接，复制需显式选择。若仅部分失败，保留失败目标供重试。安装和卸载后刷新项目技能、数量和 Central 关联。另见 [Central 反查约定](../backend/central-project-install-visibility.md)。
- 移除项目默认保留文件。勾选同时卸载时，core 尽力清理，移除成功不能证明文件全部删除。

`crates/skillport-core/src/services/projects/{location,layout}_tests.rs` 用真实目录和链接覆盖位置规则。在 `crates/skillport-desktop` 下，`src/models/projects/tests.rs` 覆盖事件时序、各处计数一致与隔离目录读写，`src/views/projects/tests.rs` 覆盖分组，`tests/projects_page.rs` 和 `tests/shell_palette.rs` 覆盖页面与命令面板。
