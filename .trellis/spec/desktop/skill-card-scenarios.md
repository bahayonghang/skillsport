# 技能卡片与选择

`src/ui/skill_card/scenario.rs` 定义 Central、Platform、Project、Marketplace、Skills CLI、Collection 和 Vault 场景。每种场景只暴露适用的字段和动作枚举，`Scenario::model` 负责投影，`SkillCard` 统一渲染。避免拼装可选字段或跨页分支。例如集合只移除成员，市场卡片不接受安装点列表。

- 只有实现 `SelectableScenario` 的场景允许多选。`CardList` 复用行身份、选择、分组折叠和虚拟滚动。列表与网格使用同一组数据与操作，切换视图不得改变业务状态。
- 2.1 Central Grid 卡片几何与四层结构由 `src/theme/tokens/skill_card.rs` 与 `src/ui/skill_card/render_grid.rs` 约定：最小宽 `320 px`、上限 `4` 列、双轴间距 `20 px`、内边距 `16 px`，固定虚拟行高 `grid_height(scale)` 及标签/状态胶囊宽度上限（`tag_max_w(scale)`、`status_max_w(scale)`）随 `FontScale`（80%–150%）缩放且徽章使用 `.min_h(size::BADGE_H)` 防止高字号裁切下伸部。四段依次为：Band 1（勾选框 + 完整技能标题 + 动作菜单，状态与来源不挤占首行标题）、Band 2（3 行省略摘要）、Band 3（状态胶囊 + 至多 2 个标签/`+N` + `+` 快捷加标签按钮）、Band 4（1 px 顶分隔底栏，左为仓库色点与来源名，右为可点击切换安装/卸载的圆形真实 `PlatformIcon` 开关，区分已安装/未安装/锁定/忙碌态）。
- 2.2 Central 左侧 Facet 面板（`src/shell/central/facets.rs` + `src/ui/facet/`）退居次级 `216 px` 工作台面板（`content-bg` + 右侧 `1 px` `divider`，无 `card-bg` 卡片框且不绘制左缘 `3 px` 竖条），顶部左侧提供「折叠/展开全部分组」、右侧提供 `32 px` 固定按钮，页头通过 `central-facets-toggle` 切换；被动库存总数与非零可操作待办胶囊（`warning-wash`/`secondary-wash` 独立预合成）解耦，GitHub 呈三级树（`owner` 右对齐动态筛选计数 + `1 px` 竖向树引导线 + 剥离 `owner/` 短名）而 Local 呈两级列表，行尾 `...` 仅在悬停或键盘聚焦时浮层显现且不引起标签宽度抖动。页头操作区按「Facets | 视图切换 | 添加 | 更新中心 | 检查更新（唯一主 CTA） | 刷新 | 更多」五档实测宽降级，来源筛选采用 `Segmented::filter_tabs`，未知/未分配来源回退标签使用界面字体（仅真实仓库标识用等宽字体）；窄宽下工具栏搜索与筛选行允许自动换行且搜索框保留 `>= 140 px` 最小可用宽度，`PageHeader` 副标题弹性截断。
- 安装状态以 Core 回读结果为准。只读或锁定来源不能暴露破坏性动作。批处理区分成功、跳过和失败，保留可重试项。
- 新场景补充非法组合的编译失败用例，并验证 `tests/ui_skill_card.rs`、`tests/central_page.rs`、`tests/central_facets.rs` 与 `tests/central_updates.rs` 中的选择、焦点、滚动、高字号适配和操作派发。
