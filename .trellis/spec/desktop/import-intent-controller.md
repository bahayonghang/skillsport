# 导入意图与本地预览

- `src/models/import_intent.rs` 的 `ImportIntentModel` 统一承接 Central、Marketplace 与冷启动或运行中的 `skillport://` 请求。只使用 [core 解析的来源](../backend/import-deep-link-lifecycle.md)。打开向导只预填，不自动预览、下载或写入。
- 来源或分支非空，或有预览、加载、错误、导入和结果时，保留当前会话。不同来源去重后排入 FIFO，最多 8 条，溢出丢弃最旧项。用户决定何时切换。切换和关闭时遵守 [GitHub 预览快照](marketplace.md) 的释放规则。不能用一次新的网络请求替代确认过的内容。
- [本机 ZIP](../backend/local-archive-import.md) 独立于 GitHub 会话。只在 Local 选择、预览与确认。取消选择不写入，路径或内容变化时必须重新确认。`src/models/central/transfer.rs` 用目标和访问轮次隔离选择器与预览响应，即使切回原目标也丢弃旧结果。
- 便携包预览按 [core 契约](../backend/portable-bundle.md) 处理。成功后回读，失败保留可恢复状态。旧目标的预览不能交给新目标应用。回归用例见 `tests/central_transfers.rs`、`tests/marketplace_page.rs` 和 `models::import_intent`。
