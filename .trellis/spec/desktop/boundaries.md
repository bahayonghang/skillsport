# 桌面模型与控件

- App 持有领域 `Entity`。`src/shell/` 组合页面、绑定交互并观察模型。筛选、搜索、分组、布局等纯计算放在 `src/views/`，不依赖窗口。`src/models/` 持有读取状态、选中项、任务与来源快照。
- 通过 [core 运行时桥接](../backend/core-runtime-bridge.md) 发起后台操作。调用 `skillport-core` 中共享的操作入口，沿用 `OperationRunner`、目标解析、日志和脱敏策略。页面不能直调服务、SQLite 或阻塞文件操作。模型只在前台线程提交结果并 `cx.notify()`。目标变更、页面销毁和晚到响应不能恢复旧状态。
- 只让 `src/ui/` 与 `src/theme/` 适配组件库。复用 `ui` 的菜单、提示、对话框、导航与卡片。颜色、字号、字体、行高、间距和动效取自 [DESIGN.md](../../../DESIGN.md) 对应 token。小图标控件保留命中区、可见键盘焦点、可访问名称和关闭后的焦点恢复。
- 页面文案用类型化 i18n 键，源文件位于 `crates/skillport-desktop/assets/locales/{en,zh}.json`。保持键、插值、复数和稳定错误码一致。展示数据不得含秘密，凭据只经 `SecretStore`。
- 纯逻辑用 Rust 测试，交互用 `#[gpui::test]`。运行 `cargo test -p skillport-desktop --locked`，包含样式守卫、设计漂移、对比度和键盘测试。截图与安装另验，见 [构建与测试](../../../docs/agents/build-and-test.md)。
