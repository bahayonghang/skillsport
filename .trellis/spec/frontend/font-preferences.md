# 字体偏好与可选回退字体契约

> 建立于 2026-07-12，于 2026-12-02 收敛为全局单一界面字体 + 可选回退字体（`v3`）。字体偏好统一由 `src/lib/displayFont.ts` 管理；Source Han 只查找系统字体，不进入仓库或安装包。

## 1. Scope / Trigger

修改全局界面字体预设、自定义 family、可选回退字体、字号或对应设置项时适用。组件不得自行拼接 CSS font stack，也不得直接调用 Tauri `invoke()`。

## 2. Signatures

```ts
type UiFontKey = "system" | "geist" | "inter" | "jetbrains" | "serif" | "custom";
type FallbackFontKey = "system" | "sourceHanSerif" | "custom";

interface UiFontProfile {
  font: UiFontKey;
  fontCustom: string;
  fallback: FallbackFontKey;
  fallbackCustom: string;
}

interface FontPreferences extends UiFontProfile {
  scale: number;
}

loadFontPreferences(legacySourceMode?: FontThemeMode): Promise<FontPreferences>;
applyFontPreferences(prefs: FontPreferences): void;
applyUiFont(key, custom, fallback, fallbackCustom): void;
saveUiFont(key, custom): Promise<void>;
saveFallbackFont(key, custom): Promise<void>;
saveFontScale(scale): Promise<void>;
resolveUiFontFamily(profile: UiFontProfile): string;
```

## 3. Contracts

| 字段 | setting key | 允许值 | 默认值 |
| --- | --- | --- | --- |
| 界面主字体 | `ui_font_v3` | `system \| geist \| inter \| jetbrains \| serif \| custom` | `system` |
| 界面自定义字体族 | `ui_font_custom_v3` | 最长 256 字节、无控制字符（允许空串） | 空 |
| 回退字体（可选） | `ui_font_fallback_v3` | `system \| sourceHanSerif \| custom` | `system` |
| 回退自定义字体族 | `ui_font_fallback_custom_v3` | 最长 256 字节、无控制字符（允许空串） | 空 |
| 字号缩放 | `font_scale_v1` | 1.x 界面写 `0.875 \| 1 \| 1.125`；core policy 接受 0.8–1.5 的普通小数（2.0 缩放 80%–150%） | `1` |

- 不再区分亮色 / 暗色主题字体，不再区分标题 Display / 正文 Body 角色；单一 `--font-ui` 同时驱动 `--font-display`（`--font-heading`）与 `--font-body`（`--font-sans`）；代码等宽 `--font-mono` 保持独立。
- 四个 `v3` key 均注册在 `crates/skillport-core/src/services/settings/policy.rs` 的 `SettingCategory::Font` 白名单中；旧 `_v1` / `_light_v2` / `_dark_v2` key 保留只读迁移兼容，不删除数据库旧行。
- 首次加载若 `ui_font_v3` 有效，则直接按 `v3` 加载并补全缺失字段，不执行旧配置迁移。
- 若 `ui_font_v3` 缺失（全新安装或旧版升级），按当前主题 `legacySourceMode` 从 `body_*_{mode}_v2 → body_*_v1` 读取旧正文配置：
  - 若旧主字体为历史默认（`geist` 或 `jetbrains` 且 custom 为空）或缺失，迁为新默认 `system`。
  - 若旧主字体为非空 `custom` 或显式非默认预设（如 `inter` / `serif` / `system`），保留其选择。
  - 若旧回退字体为 `sourceHanSerif` 或非空 `custom`，完整保留。
  - 迁移结果落盘到 4 个 `v3` key；加载期间用户通过 UI 保存的字段受 revision 保护并走同 key 串行写入队列，用户最新值永远胜出。
- 字体链顺序固定为 `Primary -> optional Fallback -> system tail`；不通过 `unicode-range` 强制切换脚本。
- 当主字体为 `system`（或空 `custom`）且设置了非空回退字体时，使用 `-apple-system, "Segoe UI", <fallback>, ui-sans-serif, system-ui, sans-serif`，避免 Windows WebView2 下前置 `ui-sans-serif` 吞掉用户指定的 CJK 回退字体。
- 自定义 family 的反斜线、引号和控制字符必须经 `quoteFontFamily()` 清洗序列化，不能把输入解释成任意 CSS stack。
- specimen 与 DOM apply 必须复用 `resolveUiFontFamily()`；禁止为 fallback 新增 `@font-face`、字体二进制、下载/安装逻辑或 Tauri resource。
- 外观页两个字体选择器使用 `FontFamilyPicker`（`presetNamespace`: `"uiFontOption" | "fallbackFontOption"`），本机列表只经 `src/lib/systemFonts.ts` 获取。

- 2.0 桌面（`crates/skillport-desktop/src/models/settings.rs` 的 `SettingsModel`）只读 `v3` 与 `font_scale_v1`：`geist` / `inter` / `jetbrains` / `serif` 预设映射为系统字体，`sourceHanSerif` 回退保留为系统已安装的 Source Han Serif；写入沿用同一组 key（`custom` + `*_custom_v3`，`system`），不读旧 `_v1` / `_v2` 正文 key。

## 4. Validation & Error Matrix

| 条件 | 行为 |
| --- | --- |
| `ui_font_v3` 有效 | 直接使用 `v3` 值，不读旧 key |
| `ui_font_v3` 缺失或非法 | 执行一次性 `v2/v1 → v3` 迁移并持久化 `v3` |
| `custom` 仅空白 | 应用时按 `system` 处理，清空内联 `--font-ui` |
| `custom` 含引号、反斜线或控制字符 | 序列化为单个安全加引号 family，防止 CSS 注入 |
| `scale` 非数字 | 回落默认值 `1`；有效数字钳制在 `0.75..1.5` |
| 加载或迁移写回期间用户保存某字段 | revision 保护 + per-key 串行队列确保用户新值最终获胜 |

## 5. Tests Required

- `crates/skillport-core/src/services/settings/policy.rs`：4 个 `v3` key 白名单校验与拒绝非法值测试。
- `src/test/lib/displayFont.test.ts`：默认 `system`、`system + fallback` 链、自定义转义、一次性迁移（旧默认 `geist`/`jetbrains` → `system`、自定义与显式预设保留、`v3` 不重复迁移）、并发编辑保护与克隆返回。
- `src/test/pages/SettingsView.test.tsx`：无亮/暗主题字体切换与标题/正文拆分、单预览卡、切换主题不改字体、预设/手输写入 `v3` key。
- `src/test/contracts/fontContract.test.ts`：CSS `--font-ui` 默认系统栈并驱动 `--font-display` / `--font-body`，无 fallback `@font-face`。
