# Installation

SkillPort 2.0 is in development. [GitHub Releases](https://github.com/bahayonghang/skillsport/releases/latest) lists the published version. Check the version and available assets before downloading.

## Packages planned for 2.0

- **Windows x64** — run the NSIS `.exe` for normal setup or the MSI for managed deployment. Both install `skillport.exe` and `skillport-cli.exe`. To run without installation, extract the ZIP and open `skillport.exe`. The ZIP contains the desktop app only. GPUI does not require WebView2.
- **macOS Universal** — open the DMG and drag SkillPort to Applications, or extract the ZIP or tar.gz archive. The build is unsigned and not notarized.
- **Linux x86_64** — install the DEB or RPM with your package manager, or mark the AppImage executable and open it. Check Releases for arm64 availability.

## Upgrades

Back up `~/.skillsmanage/` and any custom Central directory. The 1.1.4 bridge is intended to preserve interface preferences. Earlier versions may leave some settings at their defaults. Real in-place upgrades from 1.x still require validation.

When update checks are enabled, open **Settings → About → Updates** to review an available version. Windows verifies the final NSIS download against its updater signature. On macOS and Linux, download a new build from Releases.

## Build from source

Use Rust 1.100.0, Node 26, latest stable pnpm and just. On Windows install the MSVC C++ toolchain, Windows SDK and CMake. Full CI still checks the 1.x shell, which needs [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
pnpm install --frozen-lockfile
just doctor
cargo build -p skillport-desktop --locked
cargo test -p skillport-desktop --locked
just ci
```

Use [an isolated home and data directory](../agents/build-and-test.md#desktop-build) for development. The [just reference](../reference/cli-just.md) distinguishes native builds from compatibility commands.
