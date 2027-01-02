# GPUI 桌面端

2.0 入口为 `crates/skillport-desktop`。本目录中相对的 `src/` 和 `tests/` 均指该 crate，另有说明除外。

## 跨页约定

- [模型与控件](boundaries.md) 规定状态归属、异步边界、样式与验证。
- [动作失败反馈](async-error-feedback.md) 区分动作失败、部分成功和回读失败。
- [任务关联与取消](job-correlation-cancellation.md) 规定任务 ID、进度、终态和取消。
- [技能卡片](skill-card-scenarios.md) 规定场景、选择和操作。
- [平台分组](platform-grouping.md) 与 [安装来源](platform-origin-classification.md) 规定成员、代表、筛选和计数。
- [导入意图与本地导入](import-intent-controller.md) 规定深链、预览与目标切换。

## 页面

- [Dashboard](dashboard-data-contract.md) 管理首页数据、目标和刷新。
- [Projects 与 Discover](projects.md) 管理本机项目、扫描、平台分组和安装。
- [Marketplace 和 GitHub 导入](marketplace.md) 管理来源、预览快照、确认和回读。
- [Skills CLI 全局技能](skills-cli.md) 规定 Local 边界、清理、导出、更新与进度隔离。
- [Rules](rules.md) 管理本机规则、草稿、工具接管与恢复。
- [Obsidian](obsidian.md) 规定 Local Vault、来源校验和导入边界。
- [技能使用](usage.md) 规定目标、排名、热力图与解除链接。
- [技能体检（Skill Audit）](skill-audit.md) 规定 Local 边界、五态可见性展示、暂存净变化、5 组审阅弹窗与归档恢复。
- [操作日志与诊断](operation-logs.md) 规定日志查询、关联、导出、清理和目标恢复。
- [设置和外观](settings-structure.md) 规定分类、搜索、偏好、字体与材质。
