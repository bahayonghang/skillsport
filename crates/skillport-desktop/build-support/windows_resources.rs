//! Windows resources and CRT linking for `skillport.exe` (ticket W3-01).
//!
//! The 1.x executable got these from `tauri-build`; the GPUI binary has to
//! provide them itself so installers, shortcuts and the uninstall entry look
//! the same after the in-place upgrade (spec §6.3):
//!
//! - `VERSIONINFO` with the fields `tauri-build` 2.8 writes: `FileVersion`,
//!   `ProductVersion`, `ProductName`, `CompanyName`, `FileDescription`. The
//!   installer smoke (`scripts/release/windows-installer-smoke.ps1`) checks
//!   the installed exe version against the release version.
//! - The app icon as icon resource 1. GPUI loads resource 1 as the window
//!   icon (`gpui_platform_windows` `load_icon`), and Explorer uses the first icon
//!   for the exe, the Start menu / desktop shortcuts, `DisplayIcon` and the
//!   `skillport://` `DefaultIcon` (`"skillport.exe",0`).
//! - A statically linked VC runtime with the UCRT left dynamic, which is the
//!   `tauri-build` default (`staticVCRuntime`): the portable ZIP and the
//!   installers do not ship or require `vcruntime140.dll`.
//!
//! Identity values mirror `packaging/windows/skillport.json`; the script test
//! `scripts/tests/scripts/windowsPackaging.test.mjs` checks that they agree.

use std::env;
use std::fs;
use std::path::PathBuf;

const PRODUCT_NAME: &str = "SkillPort";
const COMPANY_NAME: &str = "bahayonghang";
const ORIGINAL_FILENAME: &str = "skillport.exe";
/// App icon shared across packaging configs under `packaging/icons/`.
const ICON_PATH: &str = "../../packaging/icons/icon.ico";

pub fn embed() {
    println!("cargo:rerun-if-changed=build-support/windows_resources.rs");
    println!("cargo:rerun-if-changed={ICON_PATH}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    static_vcruntime::metabuild();

    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let icon = manifest_dir.join(ICON_PATH);
    let icon = icon
        .canonicalize()
        .unwrap_or_else(|error| panic!("app icon {} not found: {error}", icon.display()));
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let rc_path = out_dir.join("skillport-desktop.rc");
    fs::write(
        &rc_path,
        resource_script(&version, &icon.display().to_string()),
    )
    .expect("write the resource script");
    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_required()
        .expect("compile the Windows resources for skillport.exe");
}

/// `major,minor,patch,build` like `tauri-build`'s `to_winres_version`: the
/// build number is numeric semver build metadata, otherwise 0.
fn numeric_version(version: &str) -> [u16; 4] {
    let (core, build) = match version.split_once('+') {
        Some((core, build)) => (core, build.parse::<u16>().unwrap_or(0)),
        None => (version, 0),
    };
    let core = core.split_once('-').map_or(core, |(core, _)| core);
    let mut parts = core.split('.').map(|part| {
        part.parse::<u16>()
            .unwrap_or_else(|_| panic!("version {version} is not major.minor.patch"))
    });
    let mut next = || {
        parts
            .next()
            .unwrap_or_else(|| panic!("version {version} is not major.minor.patch"))
    };
    [next(), next(), next(), build]
}

fn rc_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\"\"")
}

fn resource_script(version: &str, icon_path: &str) -> String {
    let [major, minor, patch, build] = numeric_version(version);
    let numeric = format!("{major},{minor},{patch},{build}");
    let strings = [
        ("CompanyName", COMPANY_NAME),
        ("FileDescription", PRODUCT_NAME),
        ("FileVersion", version),
        ("OriginalFilename", ORIGINAL_FILENAME),
        ("ProductName", PRODUCT_NAME),
        ("ProductVersion", version),
    ]
    .iter()
    .map(|(key, value)| format!("      VALUE \"{key}\", \"{}\"\n", rc_string(value)))
    .collect::<String>();
    format!(
        "1 ICON \"{icon}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {numeric}\n\
         PRODUCTVERSION {numeric}\n\
         FILEFLAGSMASK 0x3F\n\
         FILEFLAGS 0x0\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         FILESUBTYPE 0x0\n\
         BEGIN\n\
         \x20 BLOCK \"StringFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   BLOCK \"040904B0\"\n\
         \x20   BEGIN\n\
         {strings}\
         \x20   END\n\
         \x20 END\n\
         \x20 BLOCK \"VarFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   VALUE \"Translation\", 0x409, 1200\n\
         \x20 END\n\
         END\n",
        icon = rc_string(icon_path),
    )
}
