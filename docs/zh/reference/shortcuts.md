# 快捷键

在输入框外按 `?` 或使用 `Ctrl+/` 打开快捷键面板。应用会显示当前平台的快捷键。

| 范围 | Windows / Linux | 操作 |
| --- | --- | --- |
| 外壳 | `Ctrl+K` | 开关命令面板 |
| 外壳 | `Ctrl+B` | 展开或收起侧栏 |
| 外壳 | `Alt+←` / `Alt+→` | 后退或前进 |
| 命令面板 | `↑` / `↓`、`Enter` | 选择并执行 |
| 命令面板或目标菜单 | `Esc` | 关闭 |
| 日志 | `/`、`R`、`E` | 聚焦搜索、刷新或导出 |
| 日志 | `↑` / `↓` | 移动焦点 |

绑定见 `crates/skillport-desktop/src/shell/shortcuts.rs`，冲突测试见同一 crate 下的 `tests/shortcuts_keymap.rs`。
