// No console window for release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `--perf-report <path>` (spec §8); nothing is installed without it.
    if let Err(error) = skillport_desktop::perf::install_from_process() {
        eprintln!("skillport-desktop: {error}");
        std::process::exit(2);
    }
    // Before anything resolves an app-data path (see data_dir.rs).
    if let Err(error) = skillport_desktop::data_dir::install_from_process() {
        eprintln!("skillport-desktop: {error}");
        std::process::exit(2);
    }
    skillport_desktop::app::run();
}
