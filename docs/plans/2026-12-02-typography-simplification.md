# 设置页字体选择简化优化计划

- **状态**：已实施（`just ci` 全量门禁通过）
- **日期**：2026-12-02
- **影响页面**：`Settings → Appearance → Typography`（`AppearanceSettingsSection.tsx`）及全局字体偏好链路
- **关联规范**：
  - `.trellis/spec/frontend/font-preferences.md`
  - `.trellis/spec/frontend/typography-tokens.md`
  - `.trellis/spec/frontend/settings-structure.md`

---

## 1. 背景与当前痛点

当前 **设置 → 外观 → 字体（Typography）** 卡片存在明显过度复杂与心智负担：

1. **四维正交组合过多**：需要分别选择「亮色 / 暗色主题」×「标题（Display）/ 正文（Body）」×「主字体 / 中文 fallback」，一共对应 **16 个 v2 setting key**（加 8 个旧 v1 key），绝大多数桌面用户只需要一套统一、清晰的界面字体。
2. **默认非系统字体**：当前新安装默认使用内置 `Geist Sans`（`geist`），并覆盖 `.startup-shell` 与 `--font-display` / `--font-body`，不符合用户期望的原生系统字体优先体验。
3. **旧迁移标记存在隐患**：源码核验发现 `src/lib/displayFont.ts` 中的 `font_defaults_v1_1_applied` 并未注册在 `src-tauri/src/commands/settings_policy.rs` 的白名单中，导致该标记的 `set_setting` 调用被静默拒绝。

---

## 2. 已确认的产品与迁移决策

| 决策项 | 确认结论 |
| --- | --- |
| **模型简化** | 取消「亮色 / 暗色主题字体」拆分，取消「标题 Display / 正文 Body」双角色拆分；收敛为**全局单一界面字体**，同时驱动 `--font-display`（`--font-heading`）与 `--font-body`（`--font-sans`）；代码/路径/ID 使用的等宽 `--font-mono` 保持不变 |
| **默认值** | 默认主字体改为 **系统字体（`system`）**；回退字体（Fallback）为**可选**，默认「跟随系统（`system`，不追加额外字体族）」 |
| **卡片布局与预设** | **单卡片双列 + 单预览条**：左列「界面字体」（`System` 排首位，仍保留 `Geist Sans`、`Inter`、`JetBrains Mono`、`Instrument Serif` 预设与本机已安装/手输），右列「回退字体（可选）」（默认跟随系统，保留 `Source Han Serif SC VF` 与本机已安装/手输），下方一条共享的中英混合预览栏 |
| **存储与迁移策略** | 新增全局 **4 个 `v3` setting key**（同步注册进 Rust `settings_policy.rs` 白名单）。首次升级加载时，若 `ui_font_v3` 缺失：检查当前主题的旧正文字体，**仅在老用户主动选过自定义或非旧默认预设时迁移过来**；若只是旧默认值（`geist` / `jetbrains` 且 custom 为空）则平滑切换为新默认 `system`。旧 `_v1` / `_v2` key 保留不动以支持安全回滚 |

---

## 3. 新数据模型与持久化契约（`v3`）

### 3.1 Setting Key 规范

| 字段 | Setting Key | 允许值（前后端一致） | 默认值 |
| --- | --- | --- | --- |
| 界面主字体 | `ui_font_v3` | `"system" \| "geist" \| "inter" \| "jetbrains" \| "serif" \| "custom"` | `"system"` |
| 界面自定义字体族 | `ui_font_custom_v3` | 最长 256 字节、不含控制字符（允许空串） | `""` |
| 回退字体（可选） | `ui_font_fallback_v3` | `"system" \| "sourceHanSerif" \| "custom"` | `"system"` |
| 回退自定义字体族 | `ui_font_fallback_custom_v3` | 最长 256 字节、不含控制字符（允许空串） | `""` |
| 字号缩放（沿用） | `font_scale_v1` | `"0.875" \| "1" \| "1.125"` | `"1"` |

> **自含迁移标记**：由于 `ui_font_v3` 是全新 key，它在 SQLite 中一旦落盘即代表已完成一次性迁移，不再需要单独的 `font_defaults_v1_1_applied` 标记 key，彻底消除标记未入白名单的历史问题。

### 3.2 Rust 白名单同步（`src-tauri/src/commands/settings_policy.rs`）

- 在 `font_key_kind(key)` 新增对 4 个 `v3` key 的显式匹配：
  - `ui_font_v3` → `FontKeyKind::UiFont`（校验 `"system" | "geist" | "inter" | "jetbrains" | "serif" | "custom"`）
  - `ui_font_fallback_v3` → `FontKeyKind::Fallback`（校验 `"system" | "sourceHanSerif" | "custom"`）
  - `ui_font_custom_v3` | `ui_font_fallback_custom_v3` → `FontKeyKind::Custom`（`validate_bounded_text(value, 256, true)`）
- 保留旧 `_v1` / `_light_v2` / `_dark_v2` 的策略兼容（不破坏旧版本数据读写或审计测试）。

### 3.3 老用户一次性迁移矩阵（当 `ui_font_v3` 缺失或非法时）

以启动时当前主题对应的 `activeMode = fontThemeModeForFlavor(flavor)` 为源，按字段回退优先级 `v2(activeMode) → v1 → 默认` 读取旧正文偏好 `(legacyBody, legacyBodyCustom, legacyFallback, legacyFallbackCustom)`：

| 旧配置情况 | 迁移结果（落盘 `v3`） | 说明 |
| --- | --- | --- |
| 全新安装（无任何旧 key） | `font="system", custom="", fallback="system", fallbackCustom=""` | 直接启用新默认系统字体 |
| 旧正文为 `geist` 或 `jetbrains` 且 `bodyCustom` 去空为空 | `font="system", custom=""` | 视为历史默认（1.1.x 为 `geist`、1.0.x 为 `jetbrains`），平滑迁至系统字体 |
| 旧正文为 `inter` / `serif` / `system` | 保留该预设，`custom=""` | 尊重老用户主动选择的非默认预设 |
| 旧正文为 `custom` 且 `bodyCustom.trim()` 非空 | `font="custom", custom=bodyCustom.trim()` | 完整保留本机已安装或手输字体 |
| 旧正文 fallback 为 `sourceHanSerif` 或非空 `custom` | 完整迁移至 `ui_font_fallback_v3` / `ui_font_fallback_custom_v3` | 保留老用户主动配置的中文字体回退 |
| 旧正文 fallback 为 `system` 或空白 `custom` | `fallback="system", fallbackCustom=""` | 默认跟随系统 |
| 加载/迁移并发期间用户在设置页主动保存 | 按字段 revision 合并 + 同 key 串行写入队列，**用户最新保存永远获胜** | 保持既有并发安全契约 |

---

## 4. 字体链与 CSS Token 设计

### 4.1 CSS 变量收敛（`src/index.css`）

- 引入单一语义底层变量 `--font-ui`，并让 `--font-display` 与 `--font-body` 均引用它（保持 `--font-heading: var(--font-display)`、`--font-sans: var(--font-body)`、`.font-display`、`.font-body` 全部有效，避免全仓 50+ 组件改动）：

```css
:root {
  --font-ui: ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  --font-display: var(--font-ui);
  --font-body: var(--font-ui);
  --font-scale: 1;
}

html[data-ui-font="system"] {
  --font-ui: ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
}
html[data-ui-font="geist"] {
  --font-ui: "Geist Variable", ui-sans-serif, system-ui, sans-serif;
}
html[data-ui-font="inter"] {
  --font-ui: "Inter Variable", ui-sans-serif, system-ui, sans-serif;
}
html[data-ui-font="jetbrains"] {
  --font-ui: "JetBrains Mono Variable", ui-monospace, monospace;
}
html[data-ui-font="serif"] {
  --font-ui: "Instrument Serif", Georgia, "Times New Roman", serif;
}
```

- **冷启动零闪烁**：`.startup-shell` 的 `font-family` 同步改为 `ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;`。
- **等宽字体不动**：`--font-mono: "JetBrains Mono Variable", ui-monospace, monospace;` 保持原样。
- **内置字体包保留**：因预设列表仍保留 `Geist Sans` / `Inter` / `JetBrains Mono` / `Instrument Serif`，4 条 `@fontsource` import 保留不变；不新增任何 fallback `@font-face` 或字体二进制资源。

### 4.2 字体链拼接规则（`src/lib/displayFont.ts`）

- 顺序：`Primary → optional Fallback → system tail`。
- **Windows 上 `system` + 可选回退字体的关键细节**：
  - 当 `primary === "system"` 且 `fallback === "system"`（默认）时：清除内联 `--font-ui`，完全走 `html[data-ui-font="system"]` 的原生系统栈 `ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif`。
  - 当 `primary === "system"` 且用户主动选了回退字体（如 `Source Han Serif SC VF` 或自定义中文字体）时：生成 `-apple-system, "Segoe UI", <fallback>, ui-sans-serif, system-ui, sans-serif`，避免 Windows WebView2 下前置的 `ui-sans-serif` 泛族提前截获 CJK 字符导致可选回退字体不生效。
  - 当 `primary` 为命名预设（`geist` / `inter` / `jetbrains` / `serif`）或非空 `custom` 时：保持 `<Primary>, <optional Fallback>, <tail>`；所有自定义字体族名仍经 `quoteFontFamily()` 转义引号、反斜线并剔除控制字符，杜绝 CSS 注入。
- `applyUiFont()` 同步清理旧 `data-display-font` / `data-body-font` 与旧内联 `--font-display` / `--font-body`，确保 DOM 状态唯一干净。

---

## 5. 前端 UI 与启动链路设计

### 5.1 `src/components/settings/AppearanceSettingsSection.tsx`

- 删除 `editorFontMode` 状态、`Theme fonts` 明暗分段切换器，以及 `Display font` / `Body font` 两栏拆分。
- 在 `Typography` 分组内渲染简洁的单一配置块：
  - 顶部说明文案更新为：设置全局界面字体与可选回退字体（所有主题共享）。
  - 响应式双列（`grid gap-4 sm:grid-cols-2`）：
    - 左列：**界面字体（Interface font）** → `FontFamilyPicker`（`presetNamespace="uiFontOption"`，预设顺序：`system`、`geist`、`inter`、`jetbrains`、`serif`、`custom`）。
    - 右列：**回退字体（可选）（Fallback font (optional)）** → `FontFamilyPicker`（`presetNamespace="fallbackFontOption"`，预设顺序：`system`「跟随系统 / System default」、`sourceHanSerif`、`custom`）。
  - 下方单条实时预览卡（`min-h-14 rounded-inner bg-accent px-4 py-3`），复用 `resolveUiFontFamily(prefs)` 渲染中英混合标题样式文本 + 正文/数字示例（如 `SkillPort 技能管理` 与 `Aa 0123`），确保预览与全局 DOM 渲染 100% 同源。

### 5.2 `src/components/ui/font-family-picker.tsx`

- `PresetNamespace` 收敛为 `"uiFontOption" | "fallbackFontOption"`。
- 保留搜索过滤、分组展示（内置 / 已保存 / 本机已安装）、碰撞去重（`system` 不吞 `"Segoe UI"`，`sourceHanSerif` 去重思源宋体 VF）、手输「使用 `<name>`」及刷新按钮；组件内依然不直接调用 `invoke()`。

### 5.3 `src/main.tsx` 与 `src/stores/themeStore.ts`

- `src/main.tsx` 移除 `useThemeStore.subscribe(...)` 的主题切字体回调；启动时同步 `applyFontPreferences(DEFAULT_FONT_PREFERENCES)`，再异步 `loadFontPreferences(initialMode)` 并应用。
- `themeStore.ts` 保留 `fontThemeModeForFlavor()`（因 `src/components/ui/toaster.tsx` 仍需用它给 Sonner 传递 `"light" | "dark"` 主题）。

---

## 6. 逐文件改动清单

| 文件 | 改动内容 |
| --- | --- |
| `src-tauri/src/commands/settings_policy.rs` | 为 `ui_font_v3`、`ui_font_custom_v3`、`ui_font_fallback_v3`、`ui_font_fallback_custom_v3` 加入校验白名单与对应单元测试 |
| `src/lib/displayFont.ts` | 收敛为单一 `UiFontKey` / `FallbackFontKey` / `UiFontPreferences` 模型（默认 `system` + `system`）；实现 `v3` 加载、受 revision 保护的一次性旧配置迁移、Windows `system + fallback` 链顺序与 `applyUiFont` / `saveUiFont` / `saveFallbackFont` / `saveFontScale` |
| `src/index.css` | `:root` 与 `.startup-shell` 默认切为系统字体栈；以 `--font-ui` + `html[data-ui-font="..."]` 统一驱动 `--font-display` 与 `--font-body` |
| `src/main.tsx` | 改为加载并应用全局 `FontPreferences`，移除主题切换时的 `activateFontTheme` 订阅 |
| `src/components/ui/font-family-picker.tsx` | 适配 `"uiFontOption" | "fallbackFontOption"` 命名空间与预览函数 |
| `src/components/settings/AppearanceSettingsSection.tsx` | 移除明暗主题字体切换与标题/正文双列，重构为「界面字体 + 回退字体（可选）+ 单预览条」 |
| `src/i18n/locales/en.json` & `src/i18n/locales/zh.json` | 更新 `settings.appearance` 字体标题、说明、`uiFontOption`、`fallbackFontOption` 等双语文案，清理不再使用的旧键 |
| `.trellis/spec/frontend/font-preferences.md` | 更新契约文档为全局单字体 `v3` 规范、新默认值与迁移矩阵 |
| `docs/guide/i18n-and-themes.md`、`docs/zh/guide/i18n-and-themes.md`、`docs/guide/introduction.md`、`docs/zh/guide/introduction.md` | 同步公开文档中关于默认系统字体与简化字体设置的说明 |
| `src/test/lib/displayFont.test.ts`、`src/test/contracts/fontContract.test.ts`、`src/test/pages/SettingsView.test.tsx` | 更新并补全单测与 CSS 契约测试 |

---

## 7. 验证与测试计划

1. **Rust 单测（`cargo test settings_policy`）**：
   - 验证 4 个 `v3` key 合法值通过、非法 preset/超长/含控制字符值被拒绝且不回显输入；确认审计 category 仍为 `font` 且不泄露明文值；旧 `_v1` / `_v2` 兼容测试持续通过。
2. **前端单测（Vitest）**：
   - `src/test/lib/displayFont.test.ts`：
     - 全新安装默认值：`font="system"`、`fallback="system"`、`scale=1`。
     - `system + fallback` 链把 `"Segoe UI"` 置于自定义回退之前；命名预设保持 `Primary → Fallback → tail`；引号/反斜线/控制字符安全转义；空白 custom 回退为 `system`。
     - 迁移全矩阵：旧默认 `geist`/`jetbrains`（空 custom）→ 迁为 `system`；旧自定义/显式 `inter` 字体 → 保留；旧 `sourceHanSerif`/自定义 fallback → 保留；`ui_font_v3` 已存在时不重复迁移；加载期间并发编辑与写回期间并发编辑均由用户值胜出。
   - `src/test/contracts/fontContract.test.ts`：
     - 断言 `--font-heading: var(--font-display)`、`--font-sans: var(--font-body)`、`--font-display: var(--font-ui)`、`--font-body: var(--font-ui)`、默认 `--font-ui` 为系统字体栈、`--font-mono` 不变、无 fallback `@font-face`。
   - `src/test/pages/SettingsView.test.tsx`：
     - 断言不再渲染明暗「主题字体」切换器和独立「标题字体 / 正文字体」分组；渲染「界面字体」与「回退字体（可选）」两个选择器及单个预览区；切换主题不改变已选字体；选择预设 / 本机字体 / 手输字体正确写入 `v3` key 并即时更新预览与 DOM。
3. **全量门禁与手工检查**：
   - 执行 `pnpm typecheck`、`pnpm lint`、`pnpm build`、`just ci`。
   - Windows 客户端实测：明暗主题切换字体稳定不变、默认系统字体清晰无闪烁、选择内置/本机字体与可选中文字体回退即时生效且重启持久化。
