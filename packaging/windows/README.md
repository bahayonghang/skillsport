# Windows packaging (2.0 GPUI shell)

W3-01 (#119) installer pipeline: NSIS installer, MSI and portable ZIP for the GPUI binary, built
from the tauri-bundler templates 1.x used, so 2.0 replaces an installed 1.x in place
(spec §6.3, D28).

## Layout

| Path | Role |
| --- | --- |
| `nsis/` | Vendored tauri-bundler 2.11.0 NSIS template (`installer.nsi`, `includes/`, `languages/`) |
| `wix/` | Vendored tauri-bundler 2.11.0 WiX template (`main.wxs`, `default-locale-strings.xml`, `languages.json`) |
| `installer-hooks.nsh` | SkillPort NSIS hooks: delete the 1.x WebView2 data and the 1.x `release-signature-verifier.exe` on install / upgrade |
| `wix-fragments/legacy-webview-cleanup.wxs` | The same cleanup for the MSI (`util:RemoveFolderEx`) |
| `skillport.json` | Release identity: the 1.x values (`src-tauri/tauri.conf.json`) |
| `smoke-identity.json` | Test identity for local install runs; shares no machine-state name with the release |

## Vendored templates

`nsis/` and `wix/` are byte-for-byte copies of `src/bundle/windows/nsis/` and
`src/bundle/windows/msi/` from **tauri-bundler 2.11.0**, the bundler the 1.x toolchain uses:
`@tauri-apps/cli` 2.13.0 ships tauri-cli 2.13.0, which depends on `tauri-bundler = "=2.11.0"`
(`release/1.x` locks the same CLI).

- Source: crates.io `tauri-bundler` 2.11.0 (https://github.com/tauri-apps/tauri).
- License: `Apache-2.0 OR MIT`. The upstream texts are `LICENSE-APACHE.md` and `LICENSE-MIT.md`
  in both directories.
- `.gitattributes` marks both directories `-text` so Git keeps the upstream bytes. Do not edit
  them; SkillPort behaviour goes into the hook / fragment files. To upgrade, replace the
  directories with the new bundler's copy and rerun the renderer tests.
- `scripts/release/bundler-template.mjs` renders both. It supports only the Handlebars subset the
  templates use and throws on anything else. Its output matched handlebars-rs 6.4.4 with tauri's
  helpers and escape functions byte for byte for both identities (W0-06 and W3-01 notes).

## Building

Build the desktop and CLI separately to keep GPUI's `serde_json` ordering feature out of the CLI.

```sh
cargo build -p skillport-desktop --release --locked
cargo build -p skillport-cli --release --locked
node scripts/release/build-windows-artifacts.mjs \
  [--identity packaging/windows/smoke-identity.json] [--only nsis,msi,zip] \
  [--binary <exe>] [--cli-binary <exe>] [--version <semver>] [--out <dir>]
```

Output (default `target/release/bundle/windows/`), named by `windowsReleaseAssetNames` in
`scripts/release/release-artifacts.mjs` with the identity's `artifactPrefix`:
`skillport_<v>_windows_x64_nsis.exe`, `skillport_<v>_windows_x64.msi`,
`skillport_<v>_windows_x64.zip`. Nothing is signed here; the release workflow keeps the order
exe / installers Authenticode → NSIS updater `.sig` → `latest.json` (spec §7.2, W3-04).

On a fresh release runner, `prepare-windows-toolchain.ps1` checks the archive digests
pinned by the locked Tauri CLI before extracting the tools. `windows-signing-evidence.ps1`
records the verified desktop and companion CLI digests before packaging, checks the
ZIP payload and installer signatures, then records all five SHA-256 hashes after
independent updater verification. The CLI is bundled without separate Authenticode.
The 2.x preflight rejects NSIS files above 25,000,000 bytes. See the
[release process](../../docs/reference/release-process.md) and
[offline staging check](../../docs/reference/updater-staging-runbook.md).

- **NSIS** (`build-nsis-installer.mjs`): tauri-bundler's `build_nsis_app_installer` data with the
  1.x config, `deep_link_protocols`, `installer_hooks`, and WebView2 compiled out. makensis is the
  NSIS 3.13 toolset and `nsis_tauri_utils` 0.6.1 plugin the tauri CLI caches in
  `%LOCALAPPDATA%\tauri\`, checked against tauri-bundler's hashes (`NSIS_PATH` overrides).
  makensis prints the upstream `choowHowToInstall` warning (a deliberate fallback).
- **MSI** (`build-msi-installer.mjs`): tauri-bundler's `build_wix_app_installer` data (same
  upgrade code, product name, `Path` component GUID derived from the identifier, RTF license,
  `locale.wxl`, candle / light arguments and cleared environment) plus the cleanup fragment as a
  `componentRefs` entry. WiX 3.14.1 comes from the tauri cache (`WixTools-3.14.1` or the older
  `WixTools314`) or `WIX_PATH` / `%WIX%bin`; `candle.exe` must report 3.14.1. light prints the
  upstream ICE40 / ICE57 / ICE61 warnings.
- **ZIP** (`portable-zip.mjs`): `skillport.exe` at the archive root, the 1.x layout.

Both installers put `skillport-cli.exe` (from `crates/skillport-cli`) next to `skillport.exe`, as
the 1.x installers did, and remove it on uninstall. 1.x also installed `release-signature-verifier.exe`
(a release tool that was a bin of the Tauri package); 2.0 does not ship it. An `/UPDATE` or silent
NSIS upgrade does not run the 1.x uninstaller, so `installer-hooks.nsh` deletes that 1.x copy; the
MSI `MajorUpgrade` removes it with the old product. The MSI component GUID for `skillport-cli` is
derived from the identifier instead of tauri's random one.

## App updates

The GPUI shell checks the [release feed](https://github.com/bahayonghang/skillsport/releases/latest/download/latest.json)
once after startup. A newer SemVer version adds a title bar action that opens Settings → About → Updates.
Only user action starts a download. On macOS and Linux the action opens the releases page.
Performance runs skip the startup check.

For Windows x64, supply the same Base64-wrapped minisign **public** key as 1.x in
`TAURI_UPDATER_PUBLIC_KEY` when **compiling** `skillport-desktop` (release workflow handoff to #122).
An absent or invalid build key skips automatic requests and disables installation.
Manual checks and the releases page remain available. The feed cannot change the key.

The updater prefers `windows-x86_64-nsis` and accepts the `windows-x86_64` alias.
The unsigned metadata must name the repository's versioned NSIS asset. The client caps
metadata at 512 KiB and the installer at 128 MiB, independently of the packaging size budget.
It verifies the signature over the complete download, checks the staged bytes under a read
lock and starts NSIS with `/P /UPDATE /R`. Only successful process creation exits the app.
NSIS restarts it. The installer remains in the OS temporary directory for that handoff.

With Node, Rust and cached NSIS 3.13 (or `NSIS_PATH` pointing to its directory), run from the root:

```sh
cargo test --locked -p skillport-desktop --lib updater::tests::nsis -- --ignored --nocapture
```

This opt-in test builds a disposable application and a user-level NSIS fixture, signs it
with an in-memory test key and serves `latest.json` over loopback. It verifies the arguments,
replacement executable and restarted version in a temporary folder. The fixture has no registry
or shortcut actions. Authenticating release artifacts and upgrading an installed 1.x copy
remain separate checks (#124, #126).

## Identity

`scripts/release/windows-identity.mjs` loads an identity and classifies it. The release identity
must equal `skillport.json` exactly. Any other identity must differ in every machine-state name
(product name → install dir, uninstall key, shortcuts; identifier → AUMID and the WebView2 data
dir; deep-link schemes; MSI upgrade code; artifact prefix), otherwise the build refuses it.
`src/test/scripts/windowsPackaging.test.ts` checks `skillport.json` against
`src-tauri/tauri.conf.json` while that file exists; spec §6.3 records the values.

Only build-and-install the release identity on a disposable machine: it overwrites or upgrades an
installed SkillPort. Local install runs use `smoke-identity.json` through
`scripts/release/windows-installer-smoke.ps1 -IdentityPath`, which refuses the release identity
without `-AllowReleaseIdentity`. NSIS stores the SHA-256 digest of the normalized identity JSON
in the PE `Comments` resource and MSI in the `SkillPortIdentityHash` property. Before any setup,
the smoke helper matches this digest, product name and version, plus the MSI manufacturer and
upgrade code. Renaming the installer has no effect. Rebuild any unstamped 2.0 artifacts before use.
Authenticode remains a separate signing requirement.

The isolated smoke launch skips protocol repair. The helper checks the production scheme in
both registry hives during test runs and checks that the other hive's registration did not
change for the installed scheme. It reports unexpected changes without deleting those keys.

## Executable

`crates/skillport-desktop/build.rs` gives `skillport.exe` what tauri-build gave the 1.x exe:
`VERSIONINFO` (version, product, company), the app icon as resource 1 (GPUI's window icon and the
shell icon for shortcuts, the uninstall entry and `skillport://`), and a static VC runtime with a
dynamic UCRT, so neither the installers nor the ZIP need `vcruntime140.dll`.

While `src-tauri` still has its own `skillport` bin, the desktop bin is `skillport-desktop`; the
packaging step installs it as `skillport.exe` (spec §6.1). W3-08 renames the bin and moves the
icon out of `src-tauri/icons/`.
