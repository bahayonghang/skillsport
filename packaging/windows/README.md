# Windows packaging (2.0 GPUI shell)

W0-06 packaging spike. W3-01 turns it into the release installer pipeline.

## Vendored NSIS template

`nsis/` is a byte-for-byte copy of `src/bundle/windows/nsis/` from **tauri-bundler 2.11.0**:
`installer.nsi`, `includes/` and `languages/`. Version 2.11.0 is the bundler that the 1.x
toolchain uses: `@tauri-apps/cli` 2.13.0 ships tauri-cli 2.13.0, which depends on
`tauri-bundler = "=2.11.0"`.

- Source: crates.io `tauri-bundler` 2.11.0 (https://github.com/tauri-apps/tauri).
- License: `Apache-2.0 OR MIT`. The upstream texts are in `nsis/LICENSE-APACHE.md` and
  `nsis/LICENSE-MIT.md`.
- `.gitattributes` marks `packaging/windows/nsis/**` as `-text` so Git keeps the upstream bytes
  unchanged. Do not edit these files by hand. To upgrade, replace the directory with the new
  bundler's copy and rerun the renderer tests.

## How the installer is built

`scripts/release/build-nsis-installer.mjs` does the same steps as tauri-bundler's
`build_nsis_app_installer`, without the tauri CLI:

1. It checks the NSIS 3.13 toolset and the `nsis_tauri_utils` 0.6.1 plugin that the tauri CLI caches
   in `%LOCALAPPDATA%\tauri\`, using the hashes tauri-bundler checks (or uses `NSIS_PATH`).
2. It stages `target/release/nsis-skeleton/x64/`. The includes, the language file and the license
   are written as UTF-8 with a BOM. `target/release/skillport-desktop.exe` is copied as
   `skillport.exe`, because NSIS `File` installs a file under its source name.
3. It renders `installer.nsi` with `scripts/release/nsis-template.mjs`. That renderer supports
   only the Handlebars subset the template uses and throws on anything else. Its output matched
   handlebars-rs 6.4.4 (tauri's renderer) byte for byte on the skeleton data and on a stress data
   set.
4. It runs `makensis -INPUTCHARSET UTF8 -OUTPUTCHARSET UTF8 -V3 installer.nsi` and writes
   `target/release/bundle/nsis-skeleton/<product>_<version>_x64-setup.exe`.

```sh
cargo build -p skillport-desktop --release --locked
node scripts/release/build-nsis-installer.mjs   # --config <json> --binary <exe> --version <semver>
```

GPUI does not use WebView2, so `install_webview2_mode` is empty and the WebView2 section is
compiled out. makensis prints one warning about the `choowHowToInstall` LangString. The upstream
template does this on purpose, as a fallback for older language files.

## Identity

`skeleton.json` uses the product name **SkillPort Skeleton** and the identifier
`com.bahayonghang.skillport.skeleton`. Its install directory, uninstall key
(`HKCU\...\Uninstall\SkillPort Skeleton`), shortcuts and AUMID never collide with an installed
SkillPort 1.x. The script refuses the real identity (`SkillPort` /
`com.bahayonghang.skillport`):

- The real-identity installer, which overwrites 1.x in place under the same product name and
  install directory, is W3-01.
- The real-machine in-place upgrade check is W3-06 (#124, human).

## Binary name

While `src-tauri` still has its own `skillport` bin, the desktop bin is `skillport-desktop`. Two
bins with the same name in one workspace would overwrite each other in `target/`. The packaging
step installs the desktop bin as `skillport.exe`, which is the executable name spec §6.1 keeps.
W3-08 deletes the Tauri shell and renames the bin back to `skillport`.
`pnpm entrypointcheck` enforces the interim name.
