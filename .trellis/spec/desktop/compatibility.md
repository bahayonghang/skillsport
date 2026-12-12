# 1.x 兼容壳

仅适用于仓库根 `src/` 和 `src-tauri/` 中保留的 1.x 实现。维护者在 #126 移除该壳及专属检查。此前保持可构建、行为兼容，以下约束只在这条路径使用。

- React 组件经领域 Zustand store 调用类型化 IPC adapter，禁止组件直接 `invoke()`。浏览器 fixture 与真实 IPC 隔离。渲染器无文件系统、凭据或安装权限，命令和能力按 [IPC 清单](../../../docs/reference/ipc-capability-inventory.md) 核对。改签名、策略或绑定后运行 `pnpm ipc:codegen` 与 `pnpm docs:ipc`。
- 保留 `UnifiedSkillCard` 显式场景、`platformRegistry.ts` 登记顺序与 `platformSkillViewModel.ts` 分类。异步反馈经 `formatBackendError`，保证草稿、任务 ID、预览令牌和刷新失败语义。保留现有 Dashboard、Rules、Usage、日志和 Settings 的数据隔离与导航。视觉规则沿用 [1.x 设计存档](../../../docs/design/DESIGN-1.x-light-glass.md)。
- 沿用 `src/test/` 的 Vitest、IPC、能力、样式和交互契约。异步测试等待可见结果，避免固定延时，结束前清理订阅和未完成请求。`pnpm typecheck`、`pnpm lint`、`pnpm test` 和 Tauri Windows bundle 只证明相应兼容路径。独立验证 [GPUI 桌面](index.md)。

## 运行时日志与 IPC 失败

- 生产代码中仅 `src/lib/runtimeLogger.ts` 可调用 `invokeRaw`。在 Tauri 环境用它写入 `record_frontend_runtime_log`，绕过 fixture 和失败记录器，吞掉日志写入自身的失败，避免递归或干扰原操作。每次 IPC 失败独立记录，禁止用全局忙锁丢弃并发或后续事件。
- IPC 适配器原样传递已有的 `IpcInvokeError`，将有效的结构化错误包装为该类型。把合法的后端 UUID `correlationId` 原样写入日志的 `operationId`，标记 `correlationOrigin=backend`。缺少有效 ID 时（含旧版、fixture 或未知错误），生成前端 UUID 并标记 `correlationOrigin=frontend`。
- 未知失败与未列入 `GENERATED_REVIEWED_IPC_ERROR_CODES` 的日志错误码均使用 `internal.unexpected`。新增稳定错误码先更新 Rust 清单并重新生成绑定。日志参数仅保留结构和非字符串标量，替换字符串并将对象键改为固定序号。
- `window.error` 和 `unhandledrejection` 只保留白名单错误名，前者可附非负行列号。消息使用固定文本，不记录原始消息、文件名、堆栈、拒绝原因或动态错误码。回归见 `src/test/runtime/ipc.test.ts` 和 `src/test/runtime/runtimeLogger.test.ts`。
