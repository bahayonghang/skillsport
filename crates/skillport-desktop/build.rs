//! Build script for the desktop shell. Each concern lives in its own module
//! under `build-support/` so build steps from parallel tickets merge as one line each.

#[path = "build-support/windows_resources.rs"]
mod windows_resources;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    windows_resources::embed();
}
