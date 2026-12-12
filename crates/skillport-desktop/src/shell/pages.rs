//! Page entities are retained across navigation.

pub use super::central::CentralPage;
use super::nav_entries::route_title;
use super::onboarding::ShowOnboarding;
use super::palette::PaletteAction;
use super::route::Route;
use crate::i18n::{keys, t};
use crate::models::{
    central::CentralModel, import_intent::ImportIntentModel, platforms::PlatformModel,
    target::TargetModel,
};
use crate::ui::{Button, EmptyState, PageHeader};
use gpui::{
    AnyElement, App, AppContext as _, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window,
};

/// The page views the shell keeps alive.
pub struct Pages {
    pub central: Entity<CentralPage>,
}

impl Pages {
    pub fn new(
        central: Entity<CentralModel>,
        target: Entity<TargetModel>,
        platforms: Entity<PlatformModel>,
        import_intents: Entity<ImportIntentModel>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self {
            central: cx
                .new(|cx| CentralPage::new(central, target, platforms, import_intents, window, cx)),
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
            other => placeholder(other, title).into_any_element(),
        }
    }
}

fn placeholder(route: &Route, title: Option<SharedString>) -> impl IntoElement {
    let id = SharedString::from(format!("page-{}", route.slug()));
    let mut empty = EmptyState::new(id.clone(), t(keys::shell::placeholderTitle))
        .description(t(keys::shell::placeholderDescription));
    // Until the Settings page (W2) lands, its placeholder keeps the one
    // Settings entry W1-09 adds: re-open the onboarding.
    if *route == Route::Settings {
        empty = EmptyState::new(id.clone(), t(keys::onboarding::reopen))
            .description(t(keys::onboarding::reopenDescription))
            .action(
                gpui::div()
                    .debug_selector(|| "settings-show-onboarding".into())
                    .child(
                        Button::new("settings-show-onboarding", t(keys::onboarding::reopen))
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(ShowOnboarding), cx)
                            }),
                    ),
            );
    }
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
