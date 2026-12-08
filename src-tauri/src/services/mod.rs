//! Shell view of the service layer.
//!
//! Every domain service lives in `skillport_core::services` and is re-exported
//! here so `crate::services::<name>` keeps resolving in `commands/*`. Only
//! services that need a Tauri window stay in this crate.

pub use skillport_core::services::*;

pub mod window_material;
