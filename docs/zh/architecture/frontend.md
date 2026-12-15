# GPUI 桌面

桌面 crate 位于 `crates/skillport-desktop`。2.0 窗口使用原生 GPUI 元素，文档保留旧地址以兼容已有链接。

## 路由

`src/shell/app_shell.rs` 管理窗口外壳，`route.rs` 维护导航历史，`pages.rs` 选择页面。通常启动进入 Dashboard，启动恢复页优先。标题栏提供目标切换和命令面板。

## 模型

视图观察领域 `Entity`。`src/models/` 下的模型负责请求、选择、进度和失败状态。任务桥异步运行[核心操作](./backend.md)，只在目标和请求仍匹配时回到前台线程提交结果。筛选、排序、分组和格式化等纯计算位于 `src/views/`。

## 控件

页面复用 `src/ui/` 和 `src/theme/`。`SkillCard` 区分类型化场景，`CardList` 提供虚拟列表和网格。原生菜单、提示和浮层统一管理键盘焦点。调试版可用 `--gallery` 查看控件。

## 主题和语言

`AppearanceModel` 和 `SettingsModel` 管理[外观和语言](../guide/i18n-and-themes.md)。`build.rs` 从 `crates/skillport-desktop/assets/locales/{en,zh}.json` 生成类型化键。核心错误码映射为安全的本地化文案。
