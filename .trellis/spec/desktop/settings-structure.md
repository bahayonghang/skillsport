# 设置和外观

- `src/views/settings/catalog.rs` 定义左栏六类稳定 ID。`appearance` 管外观与语言，`connections` 管 SSH 和 WSL，`platforms` 管平台，`integrations` 管集成，`skill-sources` 管技能来源，`about` 管版本与更新。`src/shell/settings/` 通过 `ui::setting_card` 组织详情。窄窗允许换行。搜索覆盖中英文、设置键、卡片及折叠行，命中后展开并定位。
- `SettingsModel` 保存语言、各页列表或网格偏好、侧栏、日志密度、折叠状态和字体。缺失或非法偏好逐项回退，晚到的初始化读取不能覆盖用户刚做的改动。语言默认跟随系统，中文以外回退英文。更新页和标题栏共享 `models/app_update.rs`。
- 字体读写 `ui_font_v3` 和 `ui_font_fallback_v3` 及对应 `*_custom_v3`，保留 `font_scale_v1` 的 80%–150% 范围。1.x Geist、Inter、JetBrains、Serif 预设回退系统字体，Source Han Serif 回退依赖系统安装。自定义字体名需校验，回退仅补缺字。
- `AppearanceModel` 管跟随系统、浅色和深色，支持 Mica、Mica Alt 与不透明。Windows 11 build 22621 以上且系统允许时可用 Mica，禁用透明、高对比度、旧 Windows 和其他平台使用不透明降级。首帧、窗口激活和设置变化时同步外观，保留用户固定的明暗选择。动效尊重减动效偏好。
- 验证 `tests/shell_settings.rs`、`tests/font_preference.rs`、`tests/theme_mapping.rs` 和 [设计契约](../../../DESIGN.md)，升级偏好映射见 [规格 §6.2](../../../docs/specs/2.0-gpui/spec.md)。
