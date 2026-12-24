# 平台安装来源

`src/ui/skill_card/model.rs::platform_origin` 优先读取 core 给出的 `install_origin`，缺失时才按链接类型回退。Skills CLI 创建的链接不能算作 Central 安装。`installed_at` 与 `repository` 都不能证明来源。

平台卡片的来源标记优先显示已知仓库的名称，色点与中央技能页使用同一个 `repo_color_index`，tooltip 同时写明来源类别和安装方式；没有仓库时显示来源类别。仓库名只用于显示，不改变上面的来源判定。

平台页只有「可管理」与只读两个标签，归属只由 `src/views/platform/batch.rs::writable` 决定：不是只读且来源不是插件即可管理，来源字段缺失也算可管理。每一行只属于一个标签，两个标签的数量之和等于全部行，不按技能 ID 合并。只读行全部来自插件时标签叫「只读插件」，否则叫「只读」；没有只读行时不显示标签。可管理数量与侧栏一致，唯一例外是同一技能在该平台有多个可写位置：侧栏数安装记录，页面数位置。

`src/views/platform.rs` 先按标签划分，再汇总来源导航。可管理标签按安装来源与仓库筛选，只读标签按插件包筛选，非插件的只读行归入「其他只读来源」。只有 Central 安装进入仓库统计，未知或缺失仓库归入未指派。除「全部」外，数量为 0 的行与空分组不显示。搜索、排序和分组不改变导航计数。切换标签会清除来源与仓库筛选并保留搜索词；刷新后当前筛选不再存在时，`Rows::settle` 退回「全部」。回归见 `src/views/platform/tests.rs` 与 `tests/platform_page/classes.rs`。
