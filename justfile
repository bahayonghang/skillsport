set windows-shell := ["powershell.exe", "-NoProfile", "-Command"]

# ========================================================================
# 步骤1：同步应用版本
# ========================================================================
# 目标：
# 1) 以 package.json 为唯一版本源
# 2) 同步 Cargo 元数据中的应用版本
# 把 package.json 的版本写入 Cargo.toml 与 Cargo.lock
sync-version:
    node scripts/check/sync-version.mjs

# 只读检查版本元数据，不修改工作树
version-check:
    pnpm version:check

# 只读诊断本机工具链；不会安装、切换或修改任何环境变量
doctor:
    node scripts/check/doctor.mjs

# 快速反馈入口；先自动同步版本元数据，再运行 quick lane
# 提交前仍必须运行 just ci 与 just audit
# 同步版本后运行 quick lane
check: sync-version
    node scripts/check/run-ci.mjs --lane quick

# ========================================================================
# 步骤2：检查工作流
# ========================================================================
# 目标：
# 1) 本地入口先自动同步版本元数据（与 sync-version 相同），避免 version:check 因漂移中断
# 2) common 与当前平台 Rust lane 并行运行
# 3) 生成物检查保持只读，漂移时失败而不修改工作树
# 4) GitHub Actions 直接调用 run-ci.mjs，不经过 just，因此 CI 侧版本检查仍然只读
# 5) common 负责版本、文档、脚本契约、格式与静态合同；Rust lane 负责 Clippy 与测试
# 同步版本后运行完整本地门禁
ci: sync-version
    node scripts/check/run-ci.mjs

# ========================================================================
# 步骤2.1：审计生产依赖
# ========================================================================
# 目标：
# 1) 阻断未批准的 npm high/critical advisory
# 2) 阻断无精确例外的 Cargo vulnerability
# 审计生产依赖
audit:
    pnpm audit:dependencies

# ========================================================================
# 步骤3：构建桌面应用（GPUI 2.0）
# ========================================================================
# 目标：
# 1) 独立构建 GPUI 桌面与配套 CLI，避免 Cargo feature unification
# 2) 按当前平台复用 scripts/release/ 打包管线并复制安装包到 outputs/
# 构建当前平台 GPUI 安装包并复制到 outputs/
build *args: sync-version
    node scripts/build/gpui.mjs build {{args}}

# ========================================================================
# 步骤4：构建并安装桌面应用（GPUI 2.0）
# ========================================================================
# 目标：
# 1) macOS 上提示并转为构建
# 2) Windows 上以 passive 模式运行 GPUI NSIS 安装器
# 构建并安装 GPUI 桌面应用
install *args: sync-version
    node scripts/build/gpui.mjs install {{args}}

# ========================================================================
# 步骤5：启动开发模式（GPUI 2.0）
# ========================================================================
# 启动 GPUI 原生桌面开发应用
dev *args:
    node scripts/build/gpui.mjs dev {{args}}

# ========================================================================
# 步骤5.1：GPUI 兼容别名（与 dev / build / install 等价）
# ========================================================================
# 启动 GPUI 原生桌面开发应用
gpui-dev *args:
    node scripts/build/gpui.mjs dev {{args}}

# 构建当前平台 GPUI 安装包并复制到 outputs/
gpui-build *args: sync-version
    node scripts/build/gpui.mjs build {{args}}

# 构建并安装 GPUI 桌面应用
gpui-install *args: sync-version
    node scripts/build/gpui.mjs install {{args}}

# ========================================================================
# 步骤6：本地预览文档站
# ========================================================================
# 目标：
# 1) 先按当前 Rust/数据库源码刷新 schema 表（pnpm docs:gen）
# 2) 启动 VitePress 开发服务器，srcDir 为仓库根 docs/
# 生成本地文档并启动预览
docs:
    pnpm docs:dev

# 列出全部公开配方
help:
    @just --list
