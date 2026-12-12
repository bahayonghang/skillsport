# 1.x 兼容壳

仅适用于仓库根 `src/` 和 `src-tauri/` 中保留的 1.x 实现。维护者在 #126 移除该壳及专属检查。此前保持可构建、行为兼容，以下约束只在这条路径使用。

- React 组件经领域 Zustand store 调用类型化 IPC adapter，禁止组件直接 `invoke()`。浏览器 fixture 与真实 IPC 隔离。渲染器无文件系统、凭据或安装权限，命令和能力按 [IPC 清单](../../../docs/reference/ipc-capability-inventory.md) 核对。改签名、策略或绑定后运行 `pnpm ipc:codegen` 与 `pnpm docs:ipc`。
- 保留 `UnifiedSkillCard` 显式场景、`platformRegistry.ts` 登记顺序与 `platformSkillViewModel.ts` 分类。异步反馈经 `formatBackendError`，保证草稿、任务 ID、预览令牌和刷新失败语义。保留现有 Dashboard、Rules、Usage、日志和 Settings 的数据隔离与导航。视觉规则沿用 [1.x 设计存档](../../../docs/design/DESIGN-1.x-light-glass.md)。
- 沿用 `src/test/` 的 Vitest、IPC、能力、样式和交互契约。异步测试等待可见结果，避免固定延时，结束前清理订阅和未完成请求。`pnpm typecheck`、`pnpm lint`、`pnpm test` 和 Tauri Windows bundle 只证明相应兼容路径。独立验证 [GPUI 桌面](index.md)。
