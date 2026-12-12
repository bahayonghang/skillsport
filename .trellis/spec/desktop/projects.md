# Projects 与 Discover

GPUI 的项目列表和详情共用侧栏的 `ProjectsModel`。Discover 在项目内扫描。数据来自 `skillport-core::operations::projects`，项目路径和索引都属于本机。目标尚未解析、正在切换或为 SSH / WSL 时，页面、侧栏和命令面板不提供本机项目。离开本机会清空列表、详情、平台选择和在途读取，旧写入的回调不能切回旧项目。

## 后台扫描

- `add_project` 返回时扫描可能尚未完成，也可能已经发出 `CoreEvent::ProjectScanned`。添加期间按项目 ID 暂存提前到达的计数。添加成功后只处理对应 ID。
- 事件粒度是一个项目。扫描期间保留已显示的技能，其他项目仍可用。收到计数后更新该行，再通过后台任务读回技能、摘要和最后扫描时间。早先的列表响应不能回写旧计数。移除项目后忽略它的迟到事件。
- 添加触发的扫描失败也可能上报零项，零项不能证明扫描成功。手动重扫失败会结束等待并提示，可重试。

## 分组与写入

- `views/projects.rs` 沿用侧栏可见顺序，保留有项目路径且计数为零的 CLI。Universal 合并代表和历史成员，其他不可见成员进入兜底组。展示采用组名，卸载仍使用原始 `agent_id` 和 `skill_id`。
- 从 Central 安装时每个目标独立执行，Universal 提交代表。默认使用符号链接，复制需显式选择。若仅部分失败，保留失败目标供重试。安装和卸载后刷新项目技能、数量和 Central 关联。另见 [Central 反查约定](../backend/central-project-install-visibility.md)。
- 移除项目默认保留文件。勾选同时卸载时，core 尽力清理，移除成功不能证明文件全部删除。

在 `crates/skillport-desktop` 下，`src/models/projects/tests.rs` 覆盖事件时序与隔离目录读写，`src/views/projects/tests.rs` 覆盖分组，`tests/projects_page.rs` 和 `tests/shell_palette.rs` 覆盖页面与命令面板。
