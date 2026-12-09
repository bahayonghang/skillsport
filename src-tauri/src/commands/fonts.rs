//! Thin Tauri adapters over `skillport_core::operations::fonts`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::operations;
use skillport_core::operations::fonts::InstalledFontList;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub fn list_installed_font_families() -> InstalledFontList {
    operations::fonts::list_installed_font_families()
}
