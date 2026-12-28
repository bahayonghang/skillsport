# Marketplace 和 GitHub 导入

- 推荐、官方源与 1.x 的 `src/data/officialSources.ts` 共用 `src/data/marketplace.json`。列表 / 网格偏好沿用 `ListPage::Marketplace`。推荐按标签、名称、描述和发布者筛选，官方目录按发布者或组织名筛选。
- 入口由 `ImportIntentModel` 管理。深链只预填，已编辑或处理中的导入保留当前会话，新的不同来源进入 FIFO。Central、Marketplace 和深链共享居中毛玻璃弹窗，先聚焦仓库地址，预览、确认和结果在同一弹窗展开，提交期间锁定关闭。仅在用户确认后写入。
- `MarketplaceModel` 独占预览令牌、目标、提交预览时的 URL 和独立分支。确认失败保留令牌，成功后立即清空，回读 Central、平台和注册表。关闭、重置、切换目标及晚到的预览都由快照所有者触发原目标清理。只读目录缓存不保留令牌。
- 文件清单只读，选择单位是技能。分组只影响展示，提交使用原始 source path。清单缺失、缺少根 SKILL.md、重复或冲突路径、无效字节数和空重命名都阻止进入确认，全部跳过和缺 SSH 密码阻止写入。
- skills.sh 与 Registry 安装后用返回的 Central ID 打开平台设置。同目标清单成功回读时移除已删除技能的安装标记，失败或旧目标的回读不得清空标记。
- GitHub 和 skills.sh 的鉴权与回退沿用 [core 导入契约](../backend/github-import-preview-contract.md) 和 [远程传输契约](../backend/remote-github-import-transfer.md)。视图不读取凭据或构造下载请求，错误分流使用 IpcError.code。
