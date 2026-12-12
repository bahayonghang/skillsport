# 技能卡片与选择

`src/ui/skill_card/scenario.rs` 定义 Central、Platform、Project、Marketplace、Skills CLI、Collection 和 Vault 场景。每种场景只暴露适用的字段和动作枚举，`Scenario::model` 负责投影，`SkillCard` 统一渲染。避免拼装可选字段或跨页分支。例如集合只移除成员，市场卡片不接受安装点列表。

- 只有实现 `SelectableScenario` 的场景允许多选。`CardList` 复用行身份、选择、分组折叠和虚拟滚动。列表与网格使用同一组数据与操作，切换视图不得改变业务状态。
- 安装状态以回读结果为准。只读来源不能暴露破坏性动作。批处理区分成功、跳过和失败，保留可重试项。
- 新场景补充非法组合的编译失败用例，并验证 `tests/ui_skill_card.rs` 中的选择、焦点、滚动和操作派发。
