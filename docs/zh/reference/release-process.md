# 桌面发布流程

SkillPort 桌面发布由 `.github/workflows/release-desktop.yml` 中的
`Release Desktop` workflow 完成构建、验证和原子公开。

## 唯一发布入口

- 触发方式：推送已存在的 `v<semver>` tag 执行 publish，或手动以 `rehearsal` 和精确 40 位、位于 `origin/main` 的 `rehearsal_ref` 演练。
- 可复用的 `just-ci` 和所有构建都使用冻结 SHA。手动演练时选择 `main` 上的工作流和已合入 `origin/main` 的提交。
- Release body 来源：`scripts/release/prepare-release-body.mjs`。
- Updater metadata 来源：`scripts/release/generate-latest-json.mjs`。
- Windows updater 必需 secrets：
  - `TAURI_UPDATER_PUBLIC_KEY`
  - `TAURI_SIGNING_PRIVATE_KEY`
  - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`

不要为同一批桌面产物再新增另一套 release workflow。发布链路需要调整时，
同时更新 `release-desktop.yml` 和这些脚本，保证 Windows 签名与 `latest.json`
保持一致。

## 发布检查清单

1. 修改 `package.json` 版本。
2. 运行 `node scripts/check/sync-version.mjs`。
3. 核对以下版本字段：
   - `package.json`
   - `src-tauri/tauri.conf.json`
   - `Cargo.toml` (`[workspace.package] version`)
   - `Cargo.lock`
4. 增加 `release-notes/<version>.md`，或提供
   `release-notes/<major>.<minor>.md` 作为版本线 fallback。
5. 运行本地检查：
   - `pnpm typecheck`
   - `pnpm lint`
   - `pnpm test`
   - `pnpm sizecheck`
   - `cargo test --workspace --exclude skillport-desktop --locked` and `cargo test -p skillport-desktop --locked`
   - `cargo clippy --workspace --exclude skillport-desktop --all-targets --locked -- -D warnings` and `cargo clippy -p skillport-desktop --all-targets --locked -- -D warnings`
6. 通过审核后的晋级 PR 将候选提交合入 `main`，再对该 SHA 手动运行 `rehearsal`。演练保留验证过的产物和证据 14 天，不创建或修改 GitHub Release。
7. Authenticode 与 Tauri updater `.sig` 是两项独立检查。Windows 文件先做 Authenticode，之后才对最终 NSIS 字节生成并验证 updater 签名；`.sig` 不证明 Windows Authenticode。
8. Tauri 壳仍存在时禁止发布 2.x。版本解析器要求锁定的 Cargo 工作区包含 GPUI 桌面端和 CLI，并检查所有成员同版。切换和真实升级由维护者验收，以下步骤仅在完成切换并获授权后执行。
9. 在该 `main` commit 创建并推送 `v<version>`。重试时可手动触发
   `Release Desktop` 并填写同一个已存在 tag。
10. 等待 frozen context、可复用 CI 和所有必需平台构建完成。workflow 在创建
   或复用 draft 前验证完整产物清单、updater 签名、metadata 和
   `SHA256SUMS`。
11. 确认原子公开后的 GitHub Release 包含：
   - `latest.json`
   - `skillport_<version>_windows_x64_nsis.exe`
   - `skillport_<version>_windows_x64_nsis.exe.sig`
   - Windows MSI / ZIP 产物
   - macOS universal 的 DMG、ZIP 和 tar.gz，Linux x64 的 DEB、RPM 和 AppImage
   - 可选的 Linux arm64 产物，DEB、RPM 和 AppImage 必须齐全
   - `SHA256SUMS`
12. 请求
   `https://github.com/bahayonghang/skillsport/releases/latest/download/latest.json`，
   确认 version、Windows URL 和 signature 符合预期。

若上传或上传后回验失败，Release 必须保持 private draft。修复原因后用同一
tag 重跑；workflow 会先清理 draft 中的旧附件。fresh download checksum
验证通过前不得手工公开 draft。若同 tag 已有 public release，workflow 会
fail closed，不覆盖公开版本。

## Updater 不变量

- Windows 将 Base64 包装的公钥编入 `skillport-desktop`，单独编译 CLI。工作流先验证桌面程序的 Authenticode，再打包并验证 NSIS 和 MSI 的 Authenticode，随后执行 `npx @tauri-apps/cli signer sign`，最后生成 `latest.json`。只有签名步骤接收私钥。
- 预检核对 Windows 五件产物的 SHA-256、两个 Windows 平台键和 NSIS 的 25 MB 上限，用 `skillport-release-verifier` 独立验签。ZIP 只含验证过的桌面程序。托管安装测试分别比对安装后的桌面程序及 CLI 与打包输入的哈希。
- rehearsal 可报告 `authenticode=not-configured`；publish 必须取得 Azure Artifact Signing 为 EXE、NSIS 和 MSI 生成的含 timestamp 的有效 Authenticode，否则 fail closed。只有 publish 创建 provenance attestation，并在 fresh download 后验证。
- 真实的旧版到候选版 updater smoke 等待 staging feed 获批；执行时遵循 [staging 手册](updater-staging-runbook.md)。
- 发布时冻结 SHA 来自 tag 指向的提交。只有全部必需前置成功
  后才能创建 draft，唯一公开动作是最后的 `draft=false` API 更新。
- 在 release metadata 包含 macOS / Linux 平台项之前，应用内更新仅支持
  Windows x64。
- `/releases/latest/download/latest.json` endpoint 假设 GitHub 最新 release
  始终是包含 `latest.json` 的桌面发布。

Last reviewed: 2026-12-12
