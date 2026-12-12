# SkillPort 2.0 性能基线（1.x 对照）

本文记录 [spec](./spec.md) §8 的 1.x 基线，以及 2.0 侧的测量方法。工单：W0-07（#91，ready-for-human）。

> 状态：**工具已交付，1.x 基线待维护者在真实硬件上测量。** 下表所有数值位都是「待维护者测量」，不得填入估算值。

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

## 3. 工具

| 工具 | 位置 | 作用 |
| --- | --- | --- |
| fixture 生成器 | `crates/skillport-core/examples/perf_fixture/` | 按种子生成 5k / 10k Central 技能与完整隔离的 app data 目录（core 迁移 + 真实扫描器入库） |
| `--perf-report` | `crates/skillport-desktop/src/perf.rs` | 2.0 应用内计时，输出 JSON 与 §8 格式的 Markdown 摘要 |
| PresentMon 脚本 | `scripts/perf/measure-presentmon.ps1`（解析：`PresentMonParse.psm1`） | 空闲 present 上界、present 间隔、private working set、冷启动首个 present |

### 3.1 fixture 目录

```text
<out>/fixture.json                     种子、数量、content_sha256、路径
<out>/home/                            假 USERPROFILE / HOME（没有任何 agent 目录）
<out>/home/.skillsmanage/              app data（2.0 的 --data-dir）
<out>/home/.skillsmanage/db.sqlite
<out>/home/.skillsmanage/skills/<name>/SKILL.md（约 1/10 另有 references/notes.md）
```

- 同一种子与数量生成逐字节相同的技能文件（`content_sha256` 相同）；数据库时间戳不在此承诺内。默认种子 `20261209`。
- 数据库中 Central 路径是绝对路径：fixture 生成后**不要移动或复制到别处使用**；需要新位置就用同一种子重新生成。
- `<out>` 必须为空或不存在，生成器拒绝写入非空目录。

### 3.2 `--perf-report`

```sh
skillport-desktop --data-dir <fixture>/home/.skillsmanage --perf-report <dir>/run1.json
```

- W2-02 起，普通启动打开 Dashboard。测首页首帧时，在上面的命令末尾加 `--perf-manual`，不指定 `--perf-cards`。等首页显示后直接关窗，读取 `startup_first_frame_ms`。未打开 Central 时列表指标为空。
- Central 列表场景使用同一应用外壳。默认脚本进入 Central，等待列表首屏出现后自动滚动 10 s，预热 5 s，再统计 60 s 空闲帧，写报表并退出。该场景的首帧单独标为 Central，不能代替 Dashboard 的启动数据。
- 可选：`--perf-scroll-secs N`、`--perf-idle-secs N`（缩短调试运行）、`--perf-manual`（不自动滚动，手动滚轮，关窗时写报表，不统计空闲帧）。
- 可选参数 `--perf-cards list|grid` 进入 Central 并指定真实列表的显示方式，也适用于手动模式。报表 `scenario.cards` 记录所选布局。W2-03 起，技能、标签、平台链接与更新状态均来自当前目标。测量 5k 默认列表时运行脚本化场景，省略该参数，使用全新的 fixture。
- 可选：`--perf-search`（W1-08）：不跑滚动 / 空闲时间线；Central 加载并建好搜索索引后打开命令面板，经窗口真实按键分发逐字输入一组固定查询（键间隔 120 ms，查询之间清空），每次文本变化记一个搜索样本（输入 → 显示该输入结果的首帧），完成后写报表并退出；报表 `scenario.search = true`。查询脚本见 `crates/skillport-desktop/src/shell/palette/perf_drive.rs`。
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

### 4.1 让 1.x 读取 fixture（维护者选择一种方式；本工单的 agent 没有执行任何一种）

1.x 没有 `--data-dir`。它按 `USERPROFILE`（再回退 `HOMEDRIVE`+`HOMEPATH`、`HOME`）找家目录，app data 为 `<家目录>/.skillsmanage`。

**方式 A：环境变量指向假家目录（推荐先试）**

1. 先完整备份真实数据：复制 `%USERPROFILE%\.skillsmanage` 到别处并记录文件数、总字节数与 SHA-256 清单；记录 `db.sqlite*` 的修改时间。
2. 另外备份 `%LOCALAPPDATA%\com.bahayonghang.skillport`（WebView2 用户数据，含 localStorage 中的界面偏好）：WebView2 数据目录按系统已知文件夹解析，**不受** `USERPROFILE` 影响，1.x 会和真实使用共享它。
3. 在一个新的 PowerShell 窗口中：

   ```powershell
   $env:USERPROFILE = 'D:\perf\fixture-5k\home'; $env:HOME = $env:USERPROFILE
   & "$env:LOCALAPPDATA\SkillPort\skillport.exe"   # 以实际安装路径为准
   ```

   或用脚本的 `-IsolatedHome D:\perf\fixture-5k\home`（startup 模式）。
4. 验证隔离生效后再开始计数：1.x 列表应显示 5000 个 fixture 技能；`D:\perf\fixture-5k\home\.skillsmanage\db.sqlite-wal` 出现或更新；真实 `%USERPROFILE%\.skillsmanage\db.sqlite*` 修改时间不变。任何一条不成立就停止并恢复备份。
5. 结束后关闭 1.x，再次核对真实目录的清单与修改时间。

已知差异：Windows 凭据管理器按 Windows 用户共享（fixture 库中没有 PAT 或 AI 密钥，正常不会读写）；`HKCU\Software\Classes\skillport` 的自检只会写入同一 exe 路径。

**方式 B：临时替换真实目录**

1. 退出 1.x；把 `%USERPROFILE%\.skillsmanage` **重命名**为 `.skillsmanage.real-<日期>`（不要删除），另做一份完整备份与 SHA-256 清单。
2. 把 `D:\perf\fixture-5k\home\.skillsmanage` 复制为 `%USERPROFILE%\.skillsmanage`（Central 路径仍指向 fixture 原位置，可用）。
3. 测量。注意：此方式下 1.x 会扫描真实的 agent 目录（如 `~/.claude/skills`），把真实平台技能也写入替换后的库，数据集不再纯净；并且结束前任何崩溃都会让真实目录处于被替换状态。
4. 结束后退出 1.x，删除替换进来的目录，把 `.skillsmanage.real-<日期>` 改回原名，核对清单。

**方式 C：单独的 Windows 用户或虚拟机**

在新的本地用户（或同配置的虚拟机）中安装 1.x，在该用户会话里生成 fixture 并用方式 A 或 B 的步骤指向它。最干净，但机器配置必须与 2.0 测量一致才能对比。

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
