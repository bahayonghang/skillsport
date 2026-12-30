# SkillPort 2.9（v2.1.0）设置页中轴排版精修、Kubai Icons 图标体系升级与 2.1.0 版本升级工单

> [本地 Spec](spec.md) · GitHub 父票 [#199](https://github.com/bahayonghang/skillsport/issues/199)（仅 `enhancement` 标签，不含 `ready-for-agent`）· 审阅报告 `reports/tickets-review/github-spec-199.md`（修前快照，仓库本地忽略）· [DESIGN.md](../../../DESIGN.md) · [CONTEXT.md](../../../CONTEXT.md) · [架构决策 0001](../../adr/0001-stay-on-gpui.md)。拆分已通过两轮 Grilling、用户核定及 Codex（`gpt-6.3-astra` / `xhigh`）独立审阅修订（`TKR-01`–`TKR-13`）。状态以各票为准。

## 拆分与依赖

| ID | 完成后能看到的结果 | 用户故事 | Blocked by | 分流标签 | GitHub Issue |
| --- | --- | --- | --- | --- | --- |
| SK-01 | 接入锁定版 `kubai-icons = "=0.39.0"`（MIT）渲染管线，`theme::tokens` 定义遮罩编码常量，明确 AA 描边/装饰柔填分工，根目录补齐 `THIRD-PARTY-NOTICES.txt` 并登记 `DESIGN.md` | 11–14、18 | 无 | `ready-for-agent` | [#200](https://github.com/bahayonghang/skillsport/issues/200) |
| SK-02 | 全局主侧边栏 10 项固定入口（选中态 `LineDuo`）、侧栏/Ballast、标题栏非系统控制按钮及 Central Smart views / Facet 迁至 Kubai `line`，双清单同步清理旧 Lucide 并迁移身份单测 | 11–15、17–19 | SK-01 | `ready-for-agent` | [#201](https://github.com/bahayonghang/skillsport/issues/201) |
| SK-03 | 设置页统一含 `24 px × 2` 内边距的 `1120 px` 居中外框（内宽 `1072 px`，外框判断点），14 个固定主卡/折叠卡/区段标题换装唯一语义 Kubai 图标（`SettingRowCard` 保持无图标） | 1–2、9–10、16–19 | SK-01 | `ready-for-agent` | [#202](https://github.com/bahayonghang/skillsport/issues/202) |
| SK-04 | `Window material` 拍平为单卡与 `Text size` 等高配对（保留窄窗换行、降级原因、旧 ID 别名与全材质词），`Fonts` 收紧至 `280–300 px`，`About` `2+2+1` 对称，`Scan Directories` 独立占满内宽（`1072 px`） | 3–10 | SK-03 | `ready-for-agent` | [#203](https://github.com/bahayonghang/skillsport/issues/203) |
| SK-05 | 升级 `2.1.0` + `just sync-version`，将 `THIRD-PARTY-NOTICES.txt` 打包进 Windows ZIP/NSIS/MSI 及 Unix 配置，终清旧 Lucide 双清单，同步双语日志、OLED 延期说明与长期契约 | 18–23、25 | SK-02、SK-04 | `ready-for-agent` | [#204](https://github.com/bahayonghang/skillsport/issues/204) |
| SK-06 | Windows 11 Release Track A/B 真机验收（含空闲展开态 Ballast `v2.1.0`、`smoke-identity.json` NSIS/MSI/ZIP 隔离冒烟、第三方声明与 `25 MB` 预算、60 s 空闲帧），回写 `DESIGN.md` Known Gaps | 24–25 | SK-05 | `ready-for-human` | [#205](https://github.com/bahayonghang/skillsport/issues/205) |

**并行波前结构**：`SK-01`（[#200](https://github.com/bahayonghang/skillsport/issues/200)）完成后，`SK-02`（[#201](https://github.com/bahayonghang/skillsport/issues/201)）与 `SK-03`（[#202](https://github.com/bahayonghang/skillsport/issues/202)）可并行推进；`SK-03` 完成后推进 `SK-04`（[#203](https://github.com/bahayonghang/skillsport/issues/203)）；`SK-02` 与 `SK-04` 合流至 `SK-05`（[#204](https://github.com/bahayonghang/skillsport/issues/204)），最后由真机验收 `SK-06`（[#205](https://github.com/bahayonghang/skillsport/issues/205)）收口。

**共同完成条件**：先为将要改变的行为补一条会失败的测试，再改生产代码。从仓库根目录运行各票列出的定向测试，最后运行 `just ci`，报告跳过或未验证的项目。可见文案同时更新中英文语言文件。现有用例与新交互冲突时，迁移操作路径并保留原有行为断言，允许替换已被新规格废止的几何与旧结构断言，不删除用例。改变了既有契约时，在同一票中更新 `DESIGN.md`、桌面契约与 `code_map.md` 的原文。遵守生产 Rust 文件 800 行上限与 Windows `400` / `600` 双字重约束，不魔改 GPUI 引擎。

## SK-01：接入 `kubai-icons` 渲染管线、Alpha-Mask 双调着色与许可合规

**What to build:** 在桌面端引入锁定版本的 `kubai-icons`（MIT）渲染管线，通过 GPUI 原生 `svg()` alpha-mask 机制同时支持 `Outline`（1.5 光学线宽）与 `LineDuo`（100% 主描边 + 42% 装饰性半透内填）两种静态变体，遮罩编码常量集中定义在主题 token 模块以遵守 `style_guard` 的 `color-literal` 门禁，在浅/深 × Mica/不透明全部四条主题链上自动随 `text_color` 着色且保持零额外纹理缓存和空闲零帧，并在仓库根目录补齐 `THIRD-PARTY-NOTICES.txt` 许可声明供后续分发打包使用。

**Blocked by:** 无，可独立开始。

**GitHub Issue:** [#200](https://github.com/bahayonghang/skillsport/issues/200)

### Acceptance criteria

- [ ] 先补充会失败的测试：覆盖 `kubai-icons` 静态路径解析与 `AppAssets` 加载、合法 `<svg>` 输出、无缺失/未注册回退空白，以及 `LineDuo` 光栅化后同时存在高 alpha 描边（约 255）和半透内层像素（约 42%），证实未因默认白底混色 `#RRGGBB` 而塌陷为单级实心遮罩。
- [ ] 允许新增并精确锁定依赖 `kubai-icons = "=0.39.0"`（MIT，Rust 1.82+，依赖仅 `miniz_oxide`、`serde`、`serde_json`）；严格保持 `docs/adr/0001-stay-on-gpui.md` 中所有 `gpui*` 依赖精确锁定不变。
- [ ] 在仓库根目录补充 `THIRD-PARTY-NOTICES.txt`（含 `kubai-icons` MIT 版权/许可文本及部分图标内嵌 Go 字体轮廓声明），符合 `design-atlas` `references/effects/icons.md` 要求，供 `#204` 同步打入分发包与 `#205` 验证。
- [ ] 在桌面端图标层提供 `kubai-icons` `line` 族静态资源映射与 `AppAssets` 分发接口（确定且互不冲突的路径前缀，如 `Outline` 与 `LineDuo` 独立键），严格使用 `1.5` 光学线宽并按需调用具名图标函数以保留链接器死代码裁剪能力（禁止引用 `ALL` 全量表膨胀体积）。
- [ ] 在 `src/theme/tokens.rs` 集中定义透明通道保留的遮罩编码常量（`ink: "#000000"`、`light: "rgba(0,0,0,0.42)"`、`fill: "rgba(0,0,0,0.20)"`、`badge: "#000000"`），由图标层引用构造 `kubai_icons::Paint`（`ids: ""`），不在 `src/ui/icon.rs` 写入任何十六进制颜色字面量且不新增 `style_guard` `ALLOW` 例外。交由 GPUI `text_color` 在全部四条主题链统一着色，明确 100% alpha 主描边与 `3 px` 竖条承担 WCAG 2.2 AA 识别门禁、42% 柔填仅作装饰性层次（不要求独立达到 `3:1`），不新增额外 `RenderImage` 纹理缓存或动画定时器（静置 60 s 空闲帧 `displayed_frames <= 1`）。
- [ ] 仅注册本规格迁移所需的 Kubai `line` 图标集合，校验每项图标与语义一一对应、在 16/18/20/24 px 尺寸下无裁切与 `<mask>` 异常。
- [ ] 在 `DESIGN.md` 中登记 Kubai Icons `line` 体系（`Outline` / `LineDuo`、`1.5` 线宽、alpha-mask 描边/柔填门禁分工、保留不迁移的图标边界及 `THIRD-PARTY-NOTICES.txt` 分发要求）；为后续跨区域与设置页 14 主卡/区段唯一性校验准备好枚举/常量接缝。
- [ ] 运行 `pnpm audit:dependencies` 验证新增依赖无阻断性漏洞。

**验证入口：** `cargo test -p skillport-desktop --locked --lib ui::icon`, `cargo test -p skillport-desktop --locked --test style_guard --test design_drift --test contrast`, `pnpm audit:dependencies`, `just ci`。

## SK-02：全局主侧边栏、标题栏与 Central 壳层图标迁移至 Kubai `line` 体系

**What to build:** 用户在全局主侧边栏、标题栏（非系统窗口控制按钮）、Ballast 状态条、Central Smart views 与页头/Facet 高频壳层操作中看到风格完全统一的 Kubai `line`（1.5 线宽）图标；全局侧边栏 10 个固定入口常态为 `Outline`、选中态自动切换为 `LineDuo` 双调态并与 `3 px` 左缘强调竖条协同表达当前位置；同步清理不再使用的旧 Lucide 宏注册表与声明数组（合流前保留设置页仍引用的条目），并将既有硬编码 Lucide 身份断言迁移至 Kubai 语义键与变体。

**Blocked by:** SK-01（[#200](https://github.com/bahayonghang/skillsport/issues/200)）。

**GitHub Issue:** [#201](https://github.com/bahayonghang/skillsport/issues/201)

### Acceptance criteria

- [ ] 先补充会失败的测试：验证全局侧边栏 10 个固定路由均有已服务的 Kubai `Outline` 与 `LineDuo` 图标且无碰撞、选中行渲染 `LineDuo` 变体并保留 `accent-text` 着色与 `3 px` 左缘竖条、Central Smart views 4 项与侧栏固定入口跨区域零碰撞，并对本票已确认退役的显式壳层 Lucide 资源路径增加 `AppAssets.load == Ok(None)` 反向断言。
- [ ] 全局主侧边栏 10 个固定导航入口（`Dashboard`、`Central Skills`、`Collections`、`Marketplace`、`Skills CLI`、`Obsidian`、`Rules`、`Skill Usage`、`Operation Logs`、`Settings`）全部迁移至 Kubai `line`（1.5 线宽）：未选中态 `Outline`、选中态 `LineDuo`。
- [ ] 侧边栏控制图标（`Projects` 排序、置顶标记、`Platforms` / `Projects` 选项菜单触发器）及底部 Ballast 状态条指示图标迁移至 Kubai `line` `Outline`。
- [ ] 标题栏非系统窗口控制图标（侧边栏收起/展开、全局搜索触发、更新提醒、明暗主题切换）迁移至 Kubai `line` `Outline`；严格保留 OS 原生最小化/最大化/还原/关闭窗口控制图标不变。
- [ ] Central Smart views 4 个固定语义图标（`All skills`、`Uncategorized`、`Updates available`、`AI review queue`）及页头/Facet 高频壳层图标（`Update Center`、`Check updates`、`Collapse/Expand all`、`Pin/Unpin` 等）全部迁移至 Kubai `line` `Outline`。
- [ ] 严禁误替换真实平台品牌图标（`PlatformIcon`）、项目字母 `Monogram` 以及底层 `gpui-component` 微控件符号（chevron、勾、spinner、关闭 `×` 等）。
- [ ] 同步清理 `icon_assets!(ShellGlyphs, [...])` 宏注册表与 `SHELL_GLYPHS` 声明数组（或改为单一来源宏生成），避免只删数组留下仍被 `AppAssets` 嵌入提供的旧资源；并行期保留仍被未迁移设置页引用的条目，剩余终清交由 `#204` 合流后完成。
- [ ] 同步迁移 `shell::nav_entries`、`shell::sidebar`（含 `Projects` 排序与 `Platforms` 选项菜单触发器）及 `shell::ballast` 中硬绑定旧 Lucide `Glyph` / `IconName` 身份的断言到实际使用的 Kubai 语义键与变体，保留全部状态优先级、点击路由与可加载行为断言。
- [ ] 在 `52 px` 图标 rail 与展开态下均验证无裁切、光学居中、100% 主描边与 `3 px` 竖条在浅/深 × Mica/不透明四链满足对比度（42% `LineDuo` 柔填仅作装饰性层次，不要求独立达到 `3:1`）且无 `DA15` 光标回归。

**验证入口：** `cargo test -p skillport-desktop --locked --lib shell::nav_entries`, `cargo test -p skillport-desktop --locked --lib shell::sidebar`, `cargo test -p skillport-desktop --locked --lib shell::ballast`, `cargo test -p skillport-desktop --locked --lib ui::icon`, `cargo test -p skillport-desktop --locked --test shell_sidebar --test style_guard --test contrast --test design_drift`, `just ci`。

## SK-03：设置页统一 `1120 px` 居中外框中轴骨架与全设置页语义 Kubai 图标重构

**What to build:** 用户在宽屏（1440 px / 1920 px / 2560 px）下打开设置页时，页头（`Settings` 标题 + 右侧 `Search settings` 内联搜索框）、3 分区下划线 Tabs 栏与可滚动详情列严格共用同一个**含左右各 `24 px` 页内边距的 `1120 px` 水平居中外框中轴**（卡片实际可用内宽封顶 `1072 px`），彻底消除右侧大片空白带以及搜索框与卡片右缘错位的问题；同时，设置页 **14 个固定带图标主卡、折叠卡与区段标题**换装专属语义 Kubai `line` `Outline`（1.5 线宽）图标，消除同分区内重复复用相同图标的现象。

**Blocked by:** SK-01（[#200](https://github.com/bahayonghang/skillsport/issues/200)）。

**GitHub Issue:** [#202](https://github.com/bahayonghang/skillsport/issues/202)

### Acceptance criteria

- [ ] 先补充会失败的测试：覆盖 `detail_width` / `1120 px` 外框上限纯计算、宽屏（`1440 / 1920 / 2560 px`）下 `PageHeader`（含 `settings-search`）、`settings-tabs-bar` 与 `settings-detail-column` 外框共用居中 `1120 px`（内卡宽 `1072 px`，`Search settings` 右缘与全宽卡片右缘误差 `<= 2 px`）、外层 `settings-detail` 滚动视口保持贴合画布全宽、标准/窄屏（外框 `<= 1120 px`，含 `760 / 1024 / 1280 px` 含侧栏）铺满可用宽度且无多余留白，以及设置页同分区 14 个固定主卡/区段 Kubai 图标唯一无重复且不回退共享 Tab 图标。
- [ ] 将设置页 `DETAIL_MAX_W` 由 `1440 px` 收紧为 **`1120 px`**，明确锁定为**含左右各 `24 px` `spacing::PAGE` 内边距的居中外框上限**（卡片可用内宽 `1072 px`），在 `PageHeader`、3 分区 `Segmented::tabs` 栏与 `settings-detail-column` 共用居中 `max_w(1120 px)` 外框（保留外层 `settings-detail` 滚动区铺满画布右缘的原生滚动条体验）。
- [ ] 完整保留窄窗响应式能力与外框度量口径：`detail_width` 与 `760 / 1080 px` 断点继续按**外框容器宽度**判定（确保 `1080..1120 px` 正常激活宽屏双列与 3 列网格）；搜索框在实测宽度不足时仍堆叠至标题下方、Tabs 开启 `.wraps()` 自动换行增高；保留平台开关网格互斥断点（`<= 760 px` 1 列 / `761..1079 px` 2 列 / `>= 1080 px` 3 列）。
- [ ] 明确唯一语义 Kubai `line` `Outline`（1.5 线宽）图标覆盖范围为全部 **14 个固定带图标主卡、折叠卡与区段标题**（含为当前传 `None` 的 `Platforms` 区段头补齐前置图标）：`Theme`、`Language`、`Text size`、`Window material`、`Fonts`、`About`（`SkillPort`）、`Central update check mode`、`Scan Directories`、`Platforms`、`Custom Platforms`、`Platform Visibility`、`Remote Targets`、`GitHub PAT`、`AI Provider` 各自拥有辨识度明确的唯一语义图标（不依赖 Tab 类别图标兜底）。明确 `SettingRowCard` 子卡（`About` 5 张子卡、`Local`/动态 SSH/WSL 目标卡、`target-sync`）保持无图标，不改动 `SettingRowCard` 增加动态实例图标接口。
- [ ] 新增自动化渲染覆盖检查：验证上述 14 个固定主卡/区段实际渲染并加载对应唯一 Kubai 图标，每个分区内零重复，且 `AppAssets` 可正常服务全部注册项。
- [ ] 允许替换 `settings_wide_layout` 中已被本规格废止的「`1440 px` 左对齐贴边无居中留沟」旧断言，迁移为统一 `1120 px` 居中外框与内缘对齐（`<= 2 px`）断言，同时保留全部 `380 / 760 / 1280 / 1536 / 1920 / 2560 px` 视口、`Ctrl+F`/`/` 搜索、`Esc` 焦点归还及 `1.8 s` 高亮回归。
- [ ] 同步更新 `DESIGN.md` 与 `.trellis/spec/desktop/settings-structure.md` 中关于设置页 `1440 px` 左对齐的旧表述，明确记录本次统一 `1120 px` 居中外框中轴（内宽 `1072 px`）契约取代 2.8 条款。

**验证入口：** `cargo test -p skillport-desktop --locked --lib views::settings`, `cargo test -p skillport-desktop --locked --test settings_wide_layout --test shell_settings --test style_guard --test contrast --test design_drift`, `just ci`。

## SK-04：设置页分区一/二消除高低错位空白坑与 `About`/`Fonts` 排版紧致化

**What to build:** 用户在 `General & Appearance` 中不再看到 `Text size` 下方约 130 px 的矩形空白坑（`Window material` 拍平为无折叠头标准 `SettingCard` 并与 `Text size` 在宽屏等高配对，窄窗/高缩放遵循 `< 120 px` 标签换行契约；描述区一体呈现说明与当前生效材质及强制不透明原因），`Fonts` 右侧预览栏收紧到 `280–300 px` 比例更协调，`About`（`SkillPort`）保持 `2 + 2 + 1` 对称排布且跨度紧致；在 `Skills & Platforms` 中不再看到 `Central update check mode` 下方的矩形空白坑（`Scan Directories` 改为独立占满内容列内宽）；全部旧搜索锚点、直接 `reveal` 旧 ID 与历史折叠偏好无损兼容。

**Blocked by:** SK-03（[#202](https://github.com/bahayonghang/skillsport/issues/202)）。

**GitHub Issue:** [#203](https://github.com/bahayonghang/skillsport/issues/203)

### Acceptance criteria

- [ ] 先补充会失败的测试：覆盖 `Window material` 无折叠头（无 `setting-appearance-material-toggle`）且与 `Text size` 宽屏等高配对（高度差 `<= 2 px`）、窄窗/高缩放（含 `760 px` 窗口 + `320 px` 侧栏 + `150%` 英文）按 `< 120 px` 标签规则换行、强制不透明原因完整显示于描述区、检索词命中（含 `mica alt` / `mica_alt` / `backdrop` / `backdrop-status` / `high contrast` / `transparency`）与直接 `reveal("backdrop")` / `reveal("backdrop-status")` 分别定位至唯一挂载的 `appearance-material` 单卡、按 `centered_offset` 夹紧边界居中且在挂载稳定后 `< 1.8 s` 仍保持高亮、`> 1.8 s` 后清除、不再写入 `appearance-material` 折叠键且静默容错历史残留键、`Fonts` 宽屏预览栏宽 `280–300 px`，以及 `Scan Directories` 位于 `Central update check mode` 下方并占满内容列实际内宽（宽屏 `1072 px`）。
- [ ] 在 `General & Appearance` 将 `Window material`（`appearance-material`）拍平为标准 `SettingCard`：宽度充足时（标签剩余 `>= 120 px`）材质选择 `Select` 下拉置于右侧；窄窗或高缩放时遵循标准 `SettingCard` 换行契约（保持无折叠头单卡且按钮文字不折行）。描述区一体展示简洁说明 + 当前生效材质状态（强制不透明时附原因，确保零能力与降级信息丢失），宽屏与 `Text size`（`font-scale`）通过等高双列配对。
- [ ] 更新设置目录与持久化契约：将 `appearance-material` 标记为非折叠静态单卡（`collapsible: false`），停止写入失效折叠键并静默兼容历史 `settings_sections_collapsed_v2` 中的 `appearance-material`；将全部原材质关键词（`backdrop`、`mica`、`mica_alt`、`solid`、`window_material_v1`、`high contrast`、`transparency`）合并入 `appearance-material` 的 `keywords`；同时在 `catalog::entry(id)` / `reveal(id)` 增加旧 ID `"backdrop"`、`"backdrop-status"` 到 `"appearance-material"` 的别名归一并移除未挂载孤儿行，确保搜索与直接跳转都绑定唯一挂载锚点（同步迁移原 `mica alt` 测试与中英文 locale 文案一致性）。
- [ ] 将 `Fonts` 宽屏右侧实时 Specimen 预览栏宽由 `320 px` 调整为 **`280–300 px`**，并验证在 `1120 px` 外框中轴（内宽 `1072 px`）与 `1080 px` 临界外框宽度下左侧字体选择器、重置按钮和右侧预览无挤压裁切。
- [ ] 保持 `About`（`SkillPort`）区 `2 + 2 + 1` 对称布局（`Version` + `Introduction`、`Data folder` + `Repository`、`Updates` 全宽），在 `1120 px` 中轴下卡片高度成对均衡且按钮与文案紧致清晰。
- [ ] 在 `Skills & Platforms` 取消 `Central update check mode` 与 `Scan Directories` 的左右并排，改为 `Central update check mode` 单行卡片居上、`Scan Directories` 展开卡独立占满内容列内宽居下（宽屏 `1072 px`），同时保留添加/删除确认/内置目录折叠与独立重试 ID 行为。
- [ ] 居中与高亮验收同时覆盖可居中与 `centered_offset` 顶/底边界夹紧两类场景（覆盖顶部附近的拍平材质卡），并从目标挂载稳定起算，分别在到期前（如 `HIGHLIGHT - 100 ms`）断言高亮仍在与到期后（`HIGHLIGHT + 50 ms`）断言清除。
- [ ] 回归覆盖 `760 / 1080 / 1120 / 1280 / 1920 / 2560 px` 与 `80%–150%` 字号缩放（含 `760 px` + `320 px` 侧栏 + `150%` 英文）：零横向溢出、单行按钮不折行、全部搜索跳转/折叠展开/高亮计时正常，保留 `appearance-material` 旧测试覆盖的所有材质能力、禁用条件与降级原因断言。

**验证入口：** `cargo test -p skillport-desktop --locked --lib views::settings`, `cargo test -p skillport-desktop --locked --test settings_wide_layout --test shell_settings --test font_preference --test ui_font_picker --test style_guard`, `just ci`。

## SK-05：版本号升级至 `2.1.0`、双语变更日志/发布说明、第三方声明打包与长期契约同步

**What to build:** 项目版本号完整、一致地升级至 **`2.1.0`**，桌面端关于页与侧边栏 Ballast 状态条自动显示 `v2.1.0`，Windows 可执行文件 `VERSIONINFO` 与全部工作区清单同步对齐；将 `THIRD-PARTY-NOTICES.txt` 打包进 Windows 便携 ZIP、NSIS/MSI 安装目录并登记于 macOS/Linux `cargo-packager.json`；中英文 `CHANGELOG` 与双语 `release-notes/2.1.0.md` 准确记录本次变更；同时完成 `SK-02` 与 `SK-04` 合流后的旧 Lucide 双清单终清、OLED `2.1.0` 延期说明同步与 `just ci` 收口（不打 tag、不推送、不发 Release）。

**Blocked by:** SK-02（[#201](https://github.com/bahayonghang/skillsport/issues/201)）、SK-04（[#203](https://github.com/bahayonghang/skillsport/issues/203)）。

**GitHub Issue:** [#204](https://github.com/bahayonghang/skillsport/issues/204)

### Acceptance criteria

- [ ] 先核对并补充/更新会失败的版本与打包相关断言（仅更新需要跟随当前产品版本而非历史固定 fixture 的用例；历史 `2.0.0` 升级回归 fixture 与 `release-notes/2.0.0.md` 保持不变）。
- [ ] 将 `package.json` 的 `version` 由 `2.0.0` 更新为 `2.1.0`，运行 `just sync-version` 自动同步 `Cargo.toml`（`[workspace.package] version`）及 `Cargo.lock` 全部工作区成员（`skillport-core`、`skillport-cli`、`skillport-desktop`、`skillport-release-verifier`）。
- [ ] 验证 `pnpm version:check` 与 `syncVersion.test.mjs`、`releaseContext.test.mjs` 全部通过；确认设置页 About 与侧栏 Ballast 通过 `CARGO_PKG_VERSION` 呈现 `v2.1.0` 且无遗留硬编码 `v2.0.0` 界面文案。
- [ ] 将 `#200` 创建的仓库根目录 `THIRD-PARTY-NOTICES.txt` 同步打包进分发产物：Windows 便携 ZIP（`portable-zip.mjs`）、Windows NSIS（`build-nsis-installer.mjs` / `installer.nsi`）与 MSI（`build-msi-installer.mjs` / `main.wxs`）安装目录，以及登记于 `packaging/macos/cargo-packager.json` 和 `packaging/linux/cargo-packager.json`；同步更新并跑通 `windowsPackaging.test.mjs`、`nsisInstaller.test.mjs`、`msiInstaller.test.mjs`、`unixPackaging.test.mjs` 单测。
- [ ] 在 `CHANGELOG.md` 与 `CHANGELOG.zh.md` 顶部补充 `## 2.1.0` 条目（保留 `2.0.0` 及更早历史原样），并参照 `release-notes/2.0.0.md` 双语结构新建 `release-notes/2.1.0.md`（English + 中文，清晰列出设置页 `1120 px` 居中外框中轴与零空白坑精修、Kubai Icons `line` 体系与 `LineDuo` 选中态、`THIRD-PARTY-NOTICES.txt` 合规声明及版本升级说明）。
- [ ] 在 `#201` 与 `#202`/`#203` 合流后，核查并同步清理 `icon_assets!(ShellGlyphs, [...])` 宏注册表与 `SHELL_GLYPHS` 声明数组中已无任何引用方的旧 Lucide 条目，补充退役显式路径的 `AppAssets.load == Ok(None)` 反向断言，确认全仓无多余图标家族残留碰撞。
- [ ] 同步更新 `DESIGN.md`（包括将 `Theme & Material Settings` 与 `Known Gaps` 中过时的「OLED 纯黑延后到 2.1」说明改为「2.1.0 继续保留 `-oled` token，暂不开放 `black` UI 选项」，保留历史记录且不擅自承诺新的开放版本）、`crates/skillport-desktop/tests/design_drift.rs` 对应注释、`.trellis/spec/desktop/settings-structure.md`、`.trellis/spec/desktop/boundaries.md`、`code_map.md` 与中英文 README 中过期的版本号、`1440 px` 左对齐或 Lucide 壳层描述。
- [ ] 运行全量 `just ci` 达 0 error；环境已安装 `design-atlas` 时补充运行 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .` 并要求 0 error（若 AFK 环境缺少外部脚本则明确标为未验证并移交 `#205` 补跑）。
- [ ] 严格遵守边界：**不创建 git tag、不自动推送远端分支、不发布 GitHub Release**。

**验证入口：** `just sync-version`, `pnpm version:check`, `node --test scripts/tests/scripts/syncVersion.test.mjs scripts/tests/scripts/releaseContext.test.mjs scripts/tests/scripts/windowsPackaging.test.mjs scripts/tests/scripts/nsisInstaller.test.mjs scripts/tests/scripts/msiInstaller.test.mjs scripts/tests/scripts/unixPackaging.test.mjs`, `just ci`；如环境具备 `design-atlas`，补充 `py -3 "<design-atlas-dir>/scripts/design_catalog.py" validate --root .`。

## SK-06：Windows 11 Release 双轨真机视觉验收（Track A/B）与 2.1.0 门禁收口

**What to build:** 维护者在 Windows 11 Release 构建与隔离数据目录下完成 Track A（无焦点截图 + `UIAutomationClient`）与 Track B（前景 Mica 视觉、125%/150% DPI 下 Kubai 图标锐度与四链对比度、设置页 `1120 px` 居中外框中轴与零空白坑、`v2.1.0` 界面与可执行文件 `VERSIONINFO`、60 s 空闲帧预算）双轨真机验收，并完成 Windows `smoke-identity.json` 本地 NSIS/MSI/ZIP 打包与隔离冒烟（核对 `THIRD-PARTY-NOTICES.txt` 分发声明与 `25,000,000` 字节 NSIS 预算），将实测结论与未验证项写入 `DESIGN.md` Known Gaps 并确认最终观感。

**Blocked by:** SK-05（[#204](https://github.com/bahayonghang/skillsport/issues/204)）。

**GitHub Issue:** [#205](https://github.com/bahayonghang/skillsport/issues/205)

### Acceptance criteria

- [ ] 使用 Windows 11 Release 构建（`skillport.exe`）与独立隔离数据目录启动，核对文件属性 `VERSIONINFO` 的 `FileVersion` / `ProductVersion` 均为 `2.1.0`，且设置页 About 显示 `v2.1.0`。在**侧栏展开、目标就绪且无更高优先级状态（更新可用/下载中/已交接、目标异常、项目扫描、平台刷新）**时核对 Ballast 显示 `v2.1.0`；另行验证更新可用态正确显示目标版本，以及 `52 px` rail 收起态下仅显示居中状态指示槽与可访问名称/tooltip。
- [ ] 使用 `packaging/windows/smoke-identity.json` 执行本地打包（`build-windows-artifacts.mjs --identity packaging/windows/smoke-identity.json`）与隔离安装冒烟（`windows-installer-smoke.ps1 -IdentityPath packaging/windows/smoke-identity.json`），完成安装 → 验证安装后 `skillport.exe` 版本 `2.1.0` → 启动 → 停止 → 卸载与残留清理，确认便携 ZIP 解压内容及 NSIS/MSI 安装目录均包含可读的 `THIRD-PARTY-NOTICES.txt`，并确认 NSIS 产物满足 `25,000,000` 字节预算（严禁在开发机使用正式发布身份、不打 tag、不发布）。若验收机缺少 NSIS/WiX 工具链，强制记入 `DESIGN.md` Known Gaps 标为 `未验证` 并写明收口条件；macOS/Linux 包内 `THIRD-PARTY-NOTICES.txt` 校验在 Windows 宿主机标注未本地实测。
- [ ] 在 `125%` DPI（并抽查 `150%` DPI）下覆盖浅色与深色、Mica / Mica Alt 与不透明降级，记录系统构建号与 DWM 材质读回值。
- [ ] 逐一核查设置页三个分区：确认宽屏（如 `1920×1080`）下 `PageHeader`（含 `Search settings`）、Tabs 与详情列严格共用 `1120 px` 居中外框中轴（内卡宽 `1072 px`），无右缘错位与右侧死白；`Text size` 与拍平的 `Window material` 宽屏等高无矩形空洞且降级原因清晰可见，窄窗/高缩放安全换行；`Scan Directories` 独立占满内宽无空白坑；`Fonts` 右侧预览栏比例舒适；`About` 保持 `2 + 2 + 1` 对称紧致布局；搜索 `backdrop` / `mica alt` / `high contrast` 正确定位并完整显示 `1.8 s` 高亮环。
- [ ] 逐一核查 Kubai Icons 视觉质量与对比度：侧边栏 10 个固定入口常态 `Outline`（1.5 线宽）锐利无毛边、选中态 `LineDuo` 双调层次清晰且未塌陷成实心色块（100% 主描边与 `3 px` 竖条清晰可辨）；标题栏非窗口控制图标、Central Smart views、Facet 与设置页 14 个固定主卡/区段唯一语义图标风格统一、无混用断层；`SettingRowCard` 子卡保持无图标；真实平台品牌图标、项目字母 `Monogram` 与 OS 原生窗口控制按钮完整保留。
- [ ] 核查 `52 px` 图标 rail（`< 760 px` 或 `Ctrl+B`）下侧边栏图标光学居中、无裁切且 tooltip 正确；核查 `DA15` 光标策略无回退（仅 `ExternalLink` 显示手型光标）。
- [ ] Track A 完成 `UIAutomationClient` 可访问性核对；Track B 完成前景无遮挡 Mica 像素采色及 PresentMon 静置 60 s 空闲帧预算验证（`displayed_frames <= 1`）；如 `#204` 在 AFK 环境未能执行 `design_catalog.py validate --root .`，在本票具备环境的机器上补跑并确认 0 error。
- [ ] 将全部实测数据、截图对照结论与任何未验证项如实写入 `DESIGN.md` Known Gaps，获维护者确认后收口关闭全部工单。

**验证入口：** Windows 11 真机 Track A / Track B 操作记录、截图对比、可执行文件 `VERSIONINFO` 读回、`smoke-identity.json` NSIS/MSI/ZIP 打包与隔离冒烟记录、`THIRD-PARTY-NOTICES.txt` 检查、`design_catalog.py validate`（若 `#204` 延期）与 `DESIGN.md` Known Gaps 更新。
