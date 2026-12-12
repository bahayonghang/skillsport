//! SkillPort 2.0 GPUI desktop shell (spec `docs/specs/2.0-gpui/spec.md` §4).
//!
//! W0 walking skeleton: one window that reads the Central list through
//! `OperationRunner` on the core runtime and shows the names in a virtual list,
//! on Mica (Windows 11 >= 22621) or an opaque `window-bg`.

pub mod app;
pub mod bridge;
pub mod core_state;
pub mod data_dir;
#[cfg(debug_assertions)]
pub mod gallery;
pub mod i18n;
pub mod launch;
pub mod models;
pub mod perf;
pub mod platform;
pub mod shell;
pub mod theme;
pub mod ui;
pub mod updater;
pub mod views;
