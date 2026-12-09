//! Desktop-bundle entry for `skillport-cli`.
//!
//! Tauri bundles every binary target of this package, so the 1.x installers
//! ship `skillport-cli` next to the app from this shim. The CLI itself lives in
//! `crates/skillport-cli`. The shim only builds with the `bundle-cli` feature,
//! which `tauri.conf.json` (`build.features`) enables for `tauri build` and
//! `tauri dev`; workspace builds therefore produce a single `skillport-cli`.

use std::process::ExitCode;

fn main() -> ExitCode {
    skillport_cli::run()
}
