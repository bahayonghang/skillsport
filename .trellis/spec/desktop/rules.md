# Rules 桌面页

共享文件、支持格式、工具目录、权限和恢复凭据沿用 [Rules 文件库与恢复契约](../backend/rules-management.md)。页面状态沿用 [1.x Rules 前端状态契约](../frontend/rules-management.md) 的草稿、切换和确认语义。

- App 为窗口持有 `Entity<RulesModel>`。首次进入 Rules 时挂载页面，之后即使切到其他页面也观察 `TargetModel`。只有目标已解析、未切换且类型和 ID 都属于 Local 时才能读写。切换目标撤销旧请求的所有权，保留按文件名索引的会话草稿。
- `models/rules.rs` 通过 `spawn_core` 调用 `operations::rules`。`models/rules/state.rs` 生成带版本和指纹的请求，按请求号接收结果。工具分别维护进行中状态，写入使旧读取失效。写入后刷新失败提示重新加载，不自动重试写入。
- 文件名和标题过滤不影响当前正文。分隔条可拖动或聚焦后用左右方向键调宽。编辑器使用 `ui::markdown_editor`，Ctrl/Cmd+S 保存正文。预览读取当前草稿，源文件只读并包含已保存的 YAML。保存期间的新编辑保留在新版本基线上。
- 导入只提交所选的新增或相同项及所有来源指纹。启用与导入分开。接管前展示工具路径、备份目录并绑定确认的指纹。恢复前展示记录和备份位置，仅传操作 ID。冲突或恢复失败保留确认面板。
- 回归入口为 `cargo test -p skillport-desktop --lib models::rules` 与 `cargo test -p skillport-desktop --test rules_page`。原生检查使用隔离 HOME、USERPROFILE、APPDATA、LOCALAPPDATA、`--data-dir` 和合成文件。
