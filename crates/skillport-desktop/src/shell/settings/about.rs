//! Help & About: version, data folder, repository, updates and the
//! onboarding re-open (spec §6.2 `onboarding_completed_v2`: re-opening never
//! rewrites the flag). The update check itself is the 2.0 updater (W3-03,
//! spec §7.3), which adds its card here; until then the row only points to
//! the releases page.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _,
};

use super::SettingsPage;
use crate::i18n::{keys, t};
use crate::shell::onboarding::ShowOnboarding;
use crate::theme;
use crate::theme::tokens::settings as geo;
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{Button, Glyph, SettingExpander, SettingRow};
use crate::views::settings::catalog::expander;

use keys::settingsPage::about as k;

/// The project repository (1.x `REPO_URL`).
pub const REPO_URL: &str = "https://github.com/bahayonghang/skillsport";
/// Its releases page.
pub const RELEASES_URL: &str = "https://github.com/bahayonghang/skillsport/releases";

pub(super) fn render(page: &mut SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let tokens = theme::tokens(cx);
    let open = page.expander_open(expander::ABOUT, cx);
    let title = t(k::title);
    let version = SharedString::from(format!("v{}", env!("CARGO_PKG_VERSION")));
    let data_dir = page.deps.data_dir.clone();
    let path_text = SharedString::from(data_dir.display().to_string());
    let code = |text: SharedString| {
        gpui::div()
            .text_role(TextRole::Code)
            .text_color(tokens.muted)
            .child(text)
    };

    let about = SettingExpander::new(
        expander::ABOUT,
        title.clone(),
        page.toggle_label(&title, open),
        open,
    )
    .icon(Glyph::Info)
    .description(t(k::desc))
    .summary(version.clone())
    .highlighted(page.is_highlighted(expander::ABOUT))
    .on_toggle(page.toggle_handler(expander::ABOUT))
    .row(
        page.anchor(
            "about-version",
            SettingRow::new("about-version", t(k::version))
                .control(code(version), geo::CONTROL_BUTTON_W)
                .highlighted(page.is_highlighted("about-version")),
        ),
    )
    .row(
        page.anchor(
            "about-data-dir",
            SettingRow::new("about-data-dir", t(k::dataDir))
                .description(t(k::dataDirDesc))
                .control(
                    Button::new("settings-open-data-dir", t(k::openFolder))
                        .on_click(move |_, _, cx| cx.reveal_path(&data_dir)),
                    geo::CONTROL_BUTTON_W,
                )
                .body(code(path_text))
                .highlighted(page.is_highlighted("about-data-dir")),
        ),
    )
    .row(
        page.anchor(
            "about-repository",
            SettingRow::new("about-repository", t(k::repository))
                .description(t(k::repositoryDesc))
                .control(
                    Button::new("settings-open-repository", t(k::openRepository))
                        .on_click(|_, _, cx| cx.open_url(REPO_URL)),
                    geo::CONTROL_BUTTON_W,
                )
                .body(code(SharedString::from(REPO_URL)))
                .highlighted(page.is_highlighted("about-repository")),
        ),
    )
    .row(
        page.anchor(
            "about-updates",
            SettingRow::new("about-updates", t(k::updates))
                .description(t(k::updatesDesc))
                .control(
                    Button::new("settings-open-releases", t(k::openReleases))
                        .on_click(|_, _, cx| cx.open_url(RELEASES_URL)),
                    geo::CONTROL_BUTTON_W,
                )
                .highlighted(page.is_highlighted("about-updates")),
        ),
    )
    .row(
        page.anchor(
            "about-onboarding",
            SettingRow::new("about-onboarding", t(k::onboarding))
                .description(t(k::onboardingDesc))
                .control(
                    gpui::div()
                        .debug_selector(|| "settings-show-onboarding".into())
                        .child(
                            Button::new("settings-show-onboarding", t(k::onboardingAction))
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(Box::new(ShowOnboarding), cx)
                                }),
                        ),
                    geo::CONTROL_BUTTON_W,
                )
                .highlighted(page.is_highlighted("about-onboarding")),
        ),
    );
    vec![about.into_any_element()]
}
