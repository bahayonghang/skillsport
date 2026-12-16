# 首次启动

SkillPort 会先准备数据存储，再显示原生工作区。

## 会创建什么

| 路径 | 用途 |
|------|------|
| `~/.skillsmanage/` | 应用数据根目录 |
| `~/.skillsmanage/db.sqlite` | SQLite 数据库（WAL 模式） |
| `~/.skillsmanage/skills/` | 中央技能库 — 唯一真实源 |
| `~/.skillsmanage/targets/<id>/db.sqlite` | SSH 目标的独立缓存（按需创建） |

数据库会自动初始化。该目录名保留是为了让已有安装继续使用旧数据。

## 启动

常规启动进入 **Dashboard**。启动时还可能出现迁移提示、首次引导或待处理的导入请求。存储无法打开时先按恢复页提示处理，变更前备份数据。

## 检查内容

打开「中央技能库」浏览技能，或在侧栏选择平台。标题栏显示当前目标。列表为空时先核对目标、启用的平台和来源目录，再重新扫描。通过本机的「项目」页发现项目。

## 下一步

- 浏览和安装：[中央技能库](./central-skills)。
- 管理各平台安装：[平台](./platforms)。
- 从网络拉取：[Marketplace](./marketplace) 或 [GitHub 导入](./github-import)。

---

Last reviewed: 2026-05-04
