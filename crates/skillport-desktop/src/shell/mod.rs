//! Window chrome: the app shell (title bar, sidebar, content canvas), routes
//! and the route content.

pub mod app_shell;
pub mod central;
pub(crate) mod collections;
pub mod dashboard;
pub mod facet_panel;
pub mod import_notice;
pub mod layout;
mod logs;
mod marketplace;
pub mod nav_entries;
mod obsidian;
pub mod onboarding;
pub mod pages;
pub mod palette;
mod platform;
mod projects;
mod repository_tree;
pub mod route;
mod rules;
pub mod search;
pub mod settings;
pub mod shortcuts;
pub mod shortcuts_sheet;
mod sidebar;
mod skills_cli;
pub mod startup_view;
pub mod target_switcher;
pub mod title_bar;

pub use app_shell::{bind_keys, AppShell, ShellDeps};
mod usage;
