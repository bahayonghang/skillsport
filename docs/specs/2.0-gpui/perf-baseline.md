# SkillPort 2.0 性能基线（1.x 对照）

本文记录 [spec](./spec.md) §8 的 1.x 基线，以及 2.0 侧的测量方法。工单：W0-07（#91，ready-for-human）。

> 状态：**1.x 安装版与同机正式对照待验收。** 第 2.1 节单列 #123 本机诊断，不用推算结果填正式基线。

## 1. 测量环境（维护者填写）

| 字段 | 值 |
| --- | --- |
| 机器（CPU / 内存 / GPU / 磁盘） | 待维护者测量 |
| 系统版本（`winver`，含 build） | 待维护者测量 |
| 显示缩放（spec 要求 125%）与分辨率 / 刷新率 | 待维护者测量 |
| 电源模式 / 是否接电源 | 待维护者测量 |
| 1.x 构建类型与版本（安装版 release，如 1.1.x） | 待维护者测量 |
| 2.0 构建类型与提交（`cargo build -p skillport-desktop --release` 的 SHA） | 待维护者测量 |
| PresentMon 版本 | 待维护者测量 |
| 数据集（种子 / 数量 / `content_sha256`，见 `fixture.json`） | 待维护者测量 |
| 测量日期 | 待维护者测量 |

## 2. 基线表

预算与口径同 spec §8。「1.x 基线」列由维护者按第 4 节测量；「2.0」列在页面票交付后由 `--perf-report` 与脚本填写。每格写中位数（5 次测量）并注明样本数。

| 指标 | 预算 | 数据集 | 1.x 基线 | 1.x 测量方式 | 2.0 | 2.0 测量方式 |
| --- | --- | --- | --- | --- | --- | --- |
| 冷启动 → 外壳首帧 | ≤ 350 ms | 5k | 待维护者测量 | `measure-presentmon.ps1 -Mode startup -IncludeChildren`（进程创建 → 进程树首个 present） | 应用内首帧 335.99 ms（313.50–412.21 ms，n=5，2 次超过 350 ms），进程首个 present 待测 | `--perf-report` 的 `startup_first_frame_ms`；同一脚本 startup 模式交叉核对 |
| 5k 技能 Central 列表可交互 | ≤ 800 ms | 5k | 待维护者测量 | 无应用内计时：≥ 120 fps 录屏，数首个窗口内容帧到列表首屏行出现的帧数 × (1000 / fps) | 79.39 ms（75.35–81.46 ms，n=5） | `--perf-report` 的 `central_list_interactive_ms` |
| 空闲帧 | 预热 5 s 后 60 s 内 present ≤ 1 帧 | 5k | 待维护者测量 | `measure-presentmon.ps1 -Mode idle -IncludeChildren`，取 `idle_frames_upper` = max(displayed_v1, dxgi_present) | 应用内 0 帧（5 次均为 0），PresentMon 待测 | 同一脚本；`--perf-report` 的 `idle.frames`（应用内绘制计数）作交叉核对 |
| 滚动 10k 技能列表 | p95 帧时间 ≤ 8 ms | 10k | 待维护者测量 | 无应用内帧计时：连续滚轮 10 s 时用 `-Mode idle -WarmupSeconds 0 -WindowSeconds 10` 取 `present_interval.p95_ms`（present 间隔，口径与 2.0 不同，仅作参考） | 3.24 ms（3.11–3.29 ms，5 次各 299–300 帧） | `--perf-report` 的 `scroll.p95_ms`（CPU 帧时间，自动滚动 10 s）；同时记录同一脚本的 present 间隔以便同口径对比 |
| 搜索输入 → 结果更新（10k） | p95 ≤ 50 ms | 10k | 待维护者测量 | ≥ 120 fps 录屏，数按键帧到结果变化帧（至少 10 次输入） | W1-08 命令面板在 125 % 缩放的独立 Windows 桌面复测，p95 中位数 42.0 ms（39.3–42.8 ms）。此前 150 % 缩放测得 12.4 ms（11.3–12.9 ms）。两组均为 Windows build 26300，各 5 次 release 运行，每次 71 个样本。W2-03 在 125 % 复测为 41.99 ms（40.88–43.89 ms，5 次各 71 个样本） | `--perf-report --perf-search` 的 `search.p95_ms` |
| 5k 技能常驻内存 | ≤ 200 MB（private working set） | 5k | 待维护者测量 | 列表加载并空闲 60 s 后 `measure-presentmon.ps1 -Mode memory -IncludeChildren`，取 `last_total_private_ws_mb`（含 WebView2 子进程） | 5 轮中位数待测。单进程静置 63 s 后第 5 个样本 54.9 MB（一次诊断） | 同一脚本（2.0 无子进程） |
| NSIS 安装包体积 | ≤ 25 MB | — | 待维护者测量 | 1.x 发布资产 `SkillPort_<版本>_x64-setup.exe` 的字节数 | 待测 | CI 产物大小检查 |

W2-03 的 Windows build 26300 本机样本来自 125 % 缩放的独立桌面，窗口 1200 × 800 逻辑像素，release、暖盘、种子 `20261209`。5k 默认列表和 10k 搜索测于 `b9538ee7`，10k 默认列表测于 `2cb69bdf`，其间只调整了展开的筛选侧栏图标和选择折叠项的行为。各保留连续 5 次结果，后台编译可能与部分搜索和滚动样本重叠。参考机、1.x 和 PresentMon 对照仍待 #91、#123 验证。

单独诊断中央库筛选：从仓库根目录运行 `cargo run --release --locked -p skillport-desktop --example central_projection`。输出 CSV（轮次、查询、微秒、命中数），第 0 轮预热，第 1 至 10 轮各对相同的 10k 行执行一次完整投影并校验有序结果和分面计数。数据构造和校验不计时。该值不包含数据加载、输入防抖、卡片和绘制，不能替代应用内搜索 p95。

### 2.1 #123 本机诊断

Windows 11 build 26300、Core Ultra 9 275HX、63.5 GiB、RTX 5090 Laptop，2560 × 1440、125%，窗口 1200 × 800 逻辑像素。接电，平衡电源方案，系统动画关闭，独立 Windows 桌面。基于 `f241e470` 加本地测量改动的 release，暖盘，PresentMon 2.6.1，种子 `20261209`。预热 1 轮后保留连续 5 轮。**未达到参考机验收条件。**

| 项目 | 中位数 | 说明 |
| --- | ---: | --- |
| 进程至 PresentMon 首条记录 | 354.84 ms | 332.34–394.84 ms，3/5 超过 350 ms，检查失败 |
| 应用内首帧 | 318.14 ms | 295.18–358.31 ms，2/5 超过 350 ms |
| 5k 列表可交互 | 75.42 ms | 74.87–76.41 ms |
| 5k 空闲 | 0 帧 | 启动约 10 s 后观测 60 s，5 次上界均为 0 |
| 5k 私有工作集 | 56.4 MB | 56.0–56.5 MB |
| 10k 滚动 10 s | 3.56 ms | 每轮 299–300 个 CPU 帧样本的 p95 |
| 10k 搜索 | 42.30 ms | 每轮 71 个样本的 p95 |
| 同一 GPUI 二进制的 NSIS 冒烟包 | 23,092,743 字节 | 测试身份、未签名，低于 25,000,000 字节 |

每轮 CSV 首条 DXGI 记录已有非零 `msBetweenPresents`（34.59–36.75 ms）。按该间隔回推上一帧约 318.61 ms（中位数），仅作诊断。检查仍按首条可观测记录判定。正式复核时保留 CSV 和应用内记录，核实首个 present 的时间边界。正式包大小须按签名后的实际候选重新核对。

## 3. 工具

| 工具 | 位置 | 作用 |
| --- | --- | --- |
| fixture 生成器 | `crates/skillport-core/examples/perf_fixture/` | 按种子生成 5k / 10k Central 技能与完整隔离的 app data 目录（core 迁移 + 真实扫描器入库） |
| `--perf-report` | `crates/skillport-desktop/src/perf.rs` | 2.0 应用内计时，输出 JSON 与 §8 格式的 Markdown 摘要 |
| PresentMon 脚本 | `scripts/perf/measure-presentmon.ps1`（解析：`PresentMonParse.psm1`） | 空闲 present 上界、present 间隔、private working set、冷启动首个 present |

### 3.1 fixture 目录

```text
<out>/fixture.json                     种子、数量、content_sha256、路径
<out>/home/                            假 USERPROFILE / HOME（默认没有任何 agent 目录）
<out>/home/.skillsmanage/              app data（2.0 的 --data-dir）
<out>/home/.skillsmanage/db.sqlite
<out>/home/.skillsmanage/skills/<name>/SKILL.md（约 1/10 另有 references/notes.md）
```

- 同一种子与数量生成逐字节相同的技能文件（`content_sha256` 相同）；数据库时间戳不在此承诺内。默认种子 `20261209`。
- 数据库中 Central 路径是绝对路径：fixture 生成后**不要移动或复制到别处使用**；需要新位置就用同一种子重新生成。
- 可选 `--platform-installs N`：把前 N 个技能链接到 `<out>/home/.claude/skills`；`--project-installs N`：新增项目 `<out>/home/projects/perf-project`，并把前 N 个技能装入其 `.agents/skills`。N 不超过 `--count`，创建链接需要 Windows 符号链接权限。清单相应增加 `platform` / `project`；不带这两个参数时，生成内容不变。
- `<out>` 必须为空或不存在，生成器拒绝写入非空目录。

### 3.2 `--perf-report`

```sh
skillport-desktop --data-dir <fixture>/home/.skillsmanage --perf-report <dir>/run1.json
```

- W2-02 起，普通启动打开 Dashboard。测首页首帧时，在上面的命令末尾加 `--perf-manual`，不指定 `--perf-cards`。等首页显示后直接关窗，读取 `startup_first_frame_ms`。未打开 Central 时列表指标为空。
- Central 列表场景使用同一应用外壳。默认脚本进入 Central，等待列表首屏出现后自动滚动 10 s，预热 5 s，再统计 60 s 空闲帧，写报表并退出。该场景的首帧单独标为 Central，不能代替 Dashboard 的启动数据。
- 在 `startup_marks` 中用 `central-read-start` → `central-skills-ready` → `central-metadata-ready` → `central-rows-ready` 区分技能和关联、元数据、行构造。`central-prefetch-used` 只表示本地预读通过变更标记与目标复核；`central-index-ready` → `central-published` 记录搜索摘要准备完到模型发布，不等于行已可操作。启动读取和 GPUI 初始化并行，不能相加。列表加载仍用 `central_list_interactive_ms`，进程创建到行就绪用同一样本的该值加 `startup_first_frame_ms`。
- `central-default-ready` 表示本地默认排序、计数与列表键已备好，`central-default-installed` 表示当前目标和视图接受了该结果。两者都不能替代首屏行绘制。手动从 Dashboard 打开 Central 时，`central_list_interactive_ms` 包含首页停留时间，须扣除点击前的间隔，并另核验列表及详情操作可用。
- 可选：`--perf-scroll-secs N`、`--perf-idle-secs N`（缩短调试运行）、`--perf-manual`（不自动滚动，手动滚轮，关窗时写报表，不统计空闲帧）。
- 可选参数 `--perf-page central|platform|project`：选择被测页面，不指定时测 Central。`platform` / `project` 自动打开技能最多的平台或项目，找不到时说明原因并退出；行数与列表可交互时间写入报表 `page_list`，Central 两项留空。选定页面后不弹出首次引导，不能与 `--perf-dashboard` 同用。
- 可选参数 `--perf-cards list|grid` 指定被测页面真实列表的显示方式，未选页面时进入 Central，也适用于手动模式。报表 `scenario.cards` 记录所选布局。W2-03 起，技能、标签、平台链接与更新状态均来自当前目标。测量 5k 默认列表时运行脚本化场景，省略该参数，使用全新的 fixture。
- 可选：`--perf-search`（W1-08）：不跑滚动 / 空闲时间线；Central 加载并建好搜索索引后打开命令面板，经窗口真实按键分发逐字输入一组固定查询（键间隔 120 ms，查询之间清空），每次文本变化记一个搜索样本（输入 → 显示该输入结果的首帧），完成后写报表并退出；报表 `scenario.search = true`。查询脚本见 `crates/skillport-desktop/src/shell/palette/perf_drive.rs`。与 `--perf-page` 同用时，改在该页自己的搜索框输入同一脚本。项目页等 Central 读完后才打开，因此 `page_list.rows` 含已安装和尚未安装两组的技能。
- 后台窗口的搜索样本受限帧影响：GPUI 对非活动窗口按上一帧起算每 33.3 ms 最多画一帧，而每次按键先画一帧。结果在约 35 ms 内就绪时样本约为 40 ms，否则约为 75 ms，p95 会在两档之间跳变。比较两个版本时要在同一负载下交替测量，不能用不同时间的单次结果判断回归。前台窗口没有这个限制。
- 输出：`run1.json`（`schema = skillport.perf-report.v1`）与 `run1.md`（§8 七行表，含状态：通过 / 超预算 / 未测）。
- 不带 `--perf-report` 时不安装任何计时器、探针或监听（D17）。
- 时间起点：Windows 上为内核记录的进程创建时间（`GetProcessTimes`），因此包含 `main` 之前的加载时间。
- 滚动帧时间是 CPU 帧时间（根视图 render 开始 → 帧探针 paint 结束），不含 GPU 与 present。

## 4. 可复现步骤

### 4.0 共同前提

1. 使用 release 构建；显示缩放 125%；接电源、高性能电源模式；关闭其他重负载程序。
2. 退出正在运行的 SkillPort（1.x 有单实例：若已在运行，新启动会把参数转交给它并退出）。
3. 生成数据集（每种数量一次；之后多次运行复用，即 spec 的「热磁盘」）：

   ```sh
   cargo run -p skillport-core --example perf_fixture --release --locked -- --count 5000  --out D:/perf/fixture-5k
   cargo run -p skillport-core --example perf_fixture --release --locked -- --count 10000 --out D:/perf/fixture-10k
   ```

4. PresentMon：从 GameTechDev/PresentMon 的 GitHub Releases 下载控制台版 `PresentMon-<版本>-x64.exe`，放到 PATH、`%LOCALAPPDATA%\Programs\PresentMon\` 或用 `-PresentMonPath` 指定。脚本不会下载它。在**管理员** PowerShell 中运行脚本。
5. 每项测 1 次预热（丢弃）+ 5 次正式，取中位数。空闲测量期间不要移动鼠标到窗口上，不要切换焦点。

### 4.1 隔离运行 1.x

在同一台参考机的全新 Windows 测试账户中安装待测 1.x Release，使用空白 WebView2 配置、空凭据库和合成数据。1.x 没有 `--data-dir`，改 `USERPROFILE` 和 `HOME` 可以重定向技能库，但 WebView2 已知文件夹、系统凭据和协议注册仍属于当前账户。不要在日常账户运行、替换真实目录，或用 #124 的改版安装包填正式发布资产大小。

先按 [Windows 发布前检查](../../agents/build-and-test.md#windows-pre-release-check-91-and-123) 准备 Python、PresentMon、release 数据生成器。以测试账户启动录屏（≥120 fps），仅录测试画面。以下路径替换为实测版本和全新输出目录。

```powershell
python -B scripts/perf/windows_check.py --phase legacy --out D:/lab/legacy --legacy-exe D:/lab/installed/skillport.exe --presentmon D:/tools/PresentMon.exe --disposable-account --record-inputs
python -B scripts/perf/windows_check.py --phase legacy --out D:/lab/legacy --summarize-legacy --nsis D:/lab/official/SkillPort_1.1.4_x64-setup.exe
```

1. 第一条命令生成两套数据并启动 5k 场景。预热轮完成引导。每轮从 Dashboard 立即进 Central，确认 5,000 行，在启动后 5 秒内完成操作，此后保持静止。如未满足就重测。录下从窗口首帧到列表首屏出现的帧数，保留手动导航因素说明。脚本从进程启动约 10 秒后观察 60 秒，计入 WebView2 子进程，最后取 private working set。
2. 10k 阶段每轮进入 Central，按提示回车，在 3 秒倒计时后连续滚动 10 秒。随后记录至少 10 次按键到结果变化的帧数。完成后回车。首轮预热，另测 5 轮。
3. 在 `observations.json` 按轮补齐 `fps`、`list_frames` 和 `search_frames` 数组。确认 `scroll_p95_ms` 来自对应 PresentMon 记录。第二条命令按最近秩计算每轮 p95，汇总后 5 轮中位数。缺样、本机条件不符或非正式安装包须在报告注明，不得签收。
4. 将 1.x 与同机 GPUI 的 `environment.json`、`datasets.json`、`summary.json` 及原始报告对应到上表。显示、签收、安装包来源由维护者确认。

### 4.2 1.x 各行

```powershell
cd <仓库>\scripts\perf
# 冷启动 → 首个 present（每次运行前关闭 1.x）
.\measure-presentmon.ps1 -Mode startup -Launch "$env:LOCALAPPDATA\SkillPort\skillport.exe" -IsolatedHome D:\perf\fixture-5k\home -IncludeChildren -OutDir D:\perf\1x
# 空闲帧（列表已显示后启动；脚本内含 5 s 预热 + 60 s 窗口）
.\measure-presentmon.ps1 -Mode idle -ProcessName skillport -IncludeChildren -OutDir D:\perf\1x
# 内存（空闲 60 s 后）
.\measure-presentmon.ps1 -Mode memory -ProcessName skillport -IncludeChildren -OutDir D:\perf\1x
# 滚动参考：启动后立即开始连续滚轮 10 s（10k 数据集）
.\measure-presentmon.ps1 -Mode idle -ProcessName skillport -IncludeChildren -WarmupSeconds 0 -WindowSeconds 10 -OutDir D:\perf\1x
```

列表可交互与搜索两行用录屏法（第 2 节）。安装包体积取 1.x 发布资产字节数。

### 4.3 2.0 各行

```powershell
cargo build -p skillport-desktop --release --locked
$env:USERPROFILE = 'D:\perf\fixture-5k\home'; $env:HOME = $env:USERPROFILE   # 与 1.x 同一假家目录
.\target\release\skillport-desktop.exe --data-dir D:\perf\fixture-5k\home\.skillsmanage --perf-report D:\perf\2.0\run1.json
# 进程运行期间（自动滚动结束后进入空闲阶段）另开管理员窗口：
.\scripts\perf\measure-presentmon.ps1 -Mode idle -ProcessName skillport-desktop -OutDir D:\perf\2.0
.\scripts\perf\measure-presentmon.ps1 -Mode memory -ProcessName skillport-desktop -OutDir D:\perf\2.0
```

滚动与搜索行用 10k 数据集重复运行。PresentMon idle 的窗口需落在应用的空闲阶段内（自动滚动 10 s 之后）。

## 5. 2.0 骨架测量记录

W0-07 在 W0 骨架上做过一次 `--perf-report` 骨架测量，用于证明工具可用，**不是 1.x 基线，也不是 2.0 验收数据**；报表保存在工单笔记中（仓库外）。
