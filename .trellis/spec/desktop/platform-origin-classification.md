# 平台安装来源

`src/ui/skill_card/model.rs::platform_origin` 优先读取 core 给出的 `install_origin`，缺失时才按链接类型回退。Skills CLI 创建的链接不能算作 Central 安装。`installed_at` 与 `repository` 都不能证明来源。

平台卡片的来源标记优先显示已知仓库的名称，色点与中央技能页使用同一个 `repo_color_index`，tooltip 同时写明来源类别和安装方式；没有仓库时显示来源类别。仓库名只用于显示，不改变上面的来源判定。

`src/views/platform.rs` 先过滤用户与插件，再汇总来源导航。只有 Central 安装进入仓库统计，未知或缺失仓库归入未指派。搜索、排序和分组不改变导航计数。回归见 `src/views/platform/tests.rs`。
