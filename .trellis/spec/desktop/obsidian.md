# Obsidian Vault

## 选择与搜索

`Route::Obsidian` 默认显示首个 Vault。`Route::Vault(id)` 按 id 精确匹配，失效时不自动改选。列表使用 `VaultCard` 和 `CardList`，按页保存 `skill_list_presentation_v2.obsidian`。搜索只匹配技能名称与描述，去除查询前后空白，忽略大小写。

## 来源与导入

- 仅在 Local 已解析且未切换时加载。切换目标会清空缓存并使旧结果失效。已发出的写入允许完成，后续平台写入须再次核对目标。
- `models/obsidian/source.rs` 通过 core operations 查询 Vault。行键含 Vault 标识，Central 详情和已有中文摘要按技能目录名查找。不主动生成摘要。
- `operations/obsidian/source.rs` 重扫并核对 Vault、行键和来源目录。读取原文时校验规范化路径和文件大小。导入前拒绝嵌套符号链接。导入始终取所选来源，即使 Central 已有同名记录。
- Central 导入与平台批次分开提交。同一行防重复提交，平台逐个反馈，失败项可重试。扫描和导入使用 `agents.global_skills_dir` 指向的当前 Central。写锁内解析目录，导入后按技能 ID、Central 标记、目录和文档路径回读。Central 导入后清空各 Vault 的同名技能缓存，重新加载当前 Vault。

## 验证

从仓库根目录运行 `cargo test -p skillport-desktop --lib obsidian` 和 `cargo test -p skillport-desktop --test obsidian_page`。原生测试与手工验证均使用隔离 HOME、USERPROFILE 和数据目录。测试通过独立子进程写入临时 SQLite、Vault 和平台目录。
