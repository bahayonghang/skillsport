//! Window chrome: the app shell (title bar, sidebar, content canvas), routes
//! and the route content.

pub mod app_shell;
pub mod ballast;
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
mod skill_audit;
mod skills_cli;
pub mod startup_view;
pub mod target_switcher;
pub mod title_bar;

pub use app_shell::{bind_keys, AppShell, ShellDeps};
mod usage;

use gpui::{InteractiveElement as _, ParentElement as _};

/// Search wait of the Central, platform and project pages: keys typed closer
/// together than this share one search. Keep it below one Windows timer tick
/// (~15.6 ms): the wait ends on a tick, so a longer one spans two and spends
/// most of the 50 ms search budget.
const SEARCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(10);

/// `element` under a debug selector (tests click it).
fn tagged(selector: &'static str, element: impl gpui::IntoElement) -> gpui::Div {
    gpui::div()
        .debug_selector(move || selector.into())
        .child(element)
}
