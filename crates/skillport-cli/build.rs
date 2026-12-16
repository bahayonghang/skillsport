//! Build script for `skillport-cli`.
//!
//! The 2.0 Windows installers ship `skillport-cli.exe` next to `skillport.exe`, as
//! the 1.x installers did (spec §6.3, ticket W3-01). The 1.x copy got a static VC
//! runtime from tauri-build; this keeps that, so the CLI does not need
//! `vcruntime140.dll` on machines without the Visual C++ redistributable.
//! `static_vcruntime` does nothing outside the MSVC toolchain.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    static_vcruntime::metabuild();
}
