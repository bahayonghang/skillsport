# 平台分组与多选

`src/views/platform_targets.rs` 的 `UNIVERSAL_REGISTRY` 定义共享组成员、顺序和安装代表偏好。切换前与仓库根 `src/lib/platformRegistry.ts` 逐项比对。全局和项目级分组分别计算，不能把所有项目成员都列入全局组。

- 平台可见性规则（`platform_category_visibility` 与启用状态）在 `skillport-core` 的 `services/agents/visibility.rs`，`platform_targets.rs` 转出给页面使用。
- 侧栏先应用可见性，合并 Universal 为一行，隐藏空平台不影响首页统计。Universal 路由使用实际安装代表，直达可见成员保留其 ID。组内任一成员已安装或锁定时避免重复写入共享目录。
- 安装对话框沿用 Central 的目标选择。批量中转默认排除整个来源组并按技能 ID 去重。平台列表按 `row_id` 多选，插件和只读行不能进入选集，因此「选择」菜单与底部操作条只在「可管理」标签下出现。卸载保留行身份，部分失败只保留失败行；中转按技能去重，某个技能失败时保留它已选的全部行。非 coding 平台不提供中转安装。
- 回归见 `tests/platform_page.rs`、`tests/platform_page/menus.rs` 和 `tests/ui_skill_card.rs`。
