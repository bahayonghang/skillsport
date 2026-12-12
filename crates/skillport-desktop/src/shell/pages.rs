//! Page entities are retained across navigation.

pub use super::central::CentralPage;
use super::nav_entries::route_title;
use super::palette::PaletteAction;
use super::route::Route;
use super::settings::{SettingsPage, SettingsPageDeps};
use crate::i18n::{keys, t};
use crate::models::{central::CentralModel, platforms::PlatformModel, target::TargetModel};
use crate::ui::{EmptyState, PageHeader};
use gpui::{
    AnyElement, App, AppContext as _, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window,
};

/// The page views the shell keeps alive.
pub struct Pages {
    pub central: Entity<CentralPage>,
    pub settings: Entity<SettingsPage>,
}

impl Pages {
    pub fn new(
        central: Entity<CentralModel>,
        target: Entity<TargetModel>,
        platforms: Entity<PlatformModel>,
        settings: SettingsPageDeps,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self {
            central: cx.new(|cx| CentralPage::new(central, target, platforms, window, cx)),
            settings: cx.new(|cx| SettingsPage::new(settings, cx)),
        }
    }

    /// The palette commands of the page shown for `route` (W1-08). A W2 page
    /// adds an arm returning its own [`PaletteAction`]s.
    pub fn palette_actions(&self, route: &Route, cx: &App) -> Vec<PaletteAction> {
        match route {
            Route::Central => CentralPage::palette_actions(&self.central, cx),
            _ => Vec::new(),
        }
    }

    /// The content for `route`. `title` overrides the route title (a platform
    /// or project name).
    pub fn render(&self, route: &Route, title: Option<SharedString>) -> AnyElement {
        match route {
            Route::Central => self.central.clone().into_any_element(),
            Route::Settings => self.settings.clone().into_any_element(),
            other => placeholder(other, title).into_any_element(),
        }
    }
}

fn placeholder(route: &Route, title: Option<SharedString>) -> impl IntoElement {
    let id = SharedString::from(format!("page-{}", route.slug()));
    let empty = EmptyState::new(id.clone(), t(keys::shell::placeholderTitle))
        .description(t(keys::shell::placeholderDescription));
    gpui::div()
        .flex()
        .flex_col()
        .size_full()
        .child(PageHeader::new(
            SharedString::from(format!("{id}-header")),
            title.unwrap_or_else(|| route_title(route)),
        ))
        .child(gpui::div().flex_1().min_h_0().child(empty))
}
