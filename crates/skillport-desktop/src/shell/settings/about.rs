//! Help & About (`#193`): unwrapped section header + balanced 2-column peer
//! cards for version, onboarding re-open (`onboarding_completed_v2`: re-opening
//! never rewrites the flag), data folder, repository external link and updates.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _,
};

use super::shared::card_pair;
use super::SettingsPage;
use crate::i18n::{keys, t};
use crate::shell::onboarding::ShowOnboarding;
use crate::theme;
use crate::theme::tokens::settings as geo;
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{settings_icon, Button, ExternalLink, SettingCard, SettingRow};
use crate::views::settings::catalog::section;

use keys::settingsPage::about as k;

use crate::updater::REPO_URL;
/// Its releases page.
pub const RELEASES_URL: &str = "https://github.com/bahayonghang/skillsport/releases";

pub(super) fn render(page: &mut SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let tokens = theme::tokens(cx);
    let wide = page.is_wide();
    let version = SharedString::from(format!("v{}", env!("CARGO_PKG_VERSION")));
    let data_dir = page.deps.data_dir.clone();
    let path_text = SharedString::from(data_dir.display().to_string());
    let code = |text: SharedString| {
        gpui::div()
            .min_w_0()
            .w_full()
            .text_role(TextRole::Code)
            .text_color(tokens.muted)
            .child(text)
    };

    let header = page.section_header(
        section::ABOUT,
        Some(settings_icon(section::ABOUT).expect("about icon")),
        t(k::title),
        t(k::desc),
        cx,
    );

    let version_row = SettingRow::new("about-version", t(k::version))
        .control(code(version), geo::CONTROL_BUTTON_W)
        .highlighted(page.is_highlighted("about-version"));
    let data_dir_row = SettingRow::new("about-data-dir", t(k::dataDir))
        .description(t(k::dataDirDesc))
        .control(
            gpui::div()
                .debug_selector(|| "settings-open-data-dir".into())
                .child(
                    Button::new("settings-open-data-dir", t(k::openFolder))
                        .on_click(move |_, _, cx| cx.reveal_path(&data_dir)),
                ),
            geo::CONTROL_BUTTON_W,
        )
        .body(code(path_text))
        .highlighted(page.is_highlighted("about-data-dir"));
    let repo_row = SettingRow::new("about-repository", t(k::repository))
        .description(t(k::repositoryDesc))
        .control(
            gpui::div()
                .debug_selector(|| "settings-open-repository".into())
                .child(ExternalLink::new(
                    "settings-open-repository",
                    t(k::openRepository),
                    REPO_URL,
                )),
            geo::CONTROL_BUTTON_W,
        )
        .body(code(SharedString::from(REPO_URL)))
        .highlighted(page.is_highlighted("about-repository"));
    let updates_row = super::updates::row(page, cx);
    let onboarding_row = SettingRow::new("about-onboarding", t(k::onboarding))
        .description(t(k::onboardingDesc))
        .control(
            gpui::div()
                .debug_selector(|| "settings-show-onboarding".into())
                .child(
                    Button::new("settings-show-onboarding", t(k::onboardingAction)).on_click(
                        |_, window, cx| window.dispatch_action(Box::new(ShowOnboarding), cx),
                    ),
                ),
            geo::CONTROL_BUTTON_W,
        )
        .highlighted(page.is_highlighted("about-onboarding"));

    let mut container = gpui::div()
        .debug_selector(|| "settings-about-section".into())
        .flex()
        .flex_col()
        .w_full()
        .pt(geo::GROUP_GAP)
        .gap(if wide { geo::GRID_GAP } else { geo::CARD_GAP })
        .child(header);

    container = if wide {
        container
            .child(card_pair(
                page.anchor(
                    "about-version",
                    SettingCard::row_card(version_row).fill_height(),
                ),
                page.anchor(
                    "about-onboarding",
                    SettingCard::row_card(onboarding_row).fill_height(),
                ),
                true,
            ))
            .child(card_pair(
                page.anchor(
                    "about-data-dir",
                    SettingCard::row_card(data_dir_row).fill_height(),
                ),
                page.anchor(
                    "about-repository",
                    SettingCard::row_card(repo_row).fill_height(),
                ),
                true,
            ))
            .child(page.anchor("about-updates", SettingCard::row_card(updates_row)))
    } else {
        container
            .child(page.anchor("about-version", SettingCard::row_card(version_row)))
            .child(page.anchor("about-data-dir", SettingCard::row_card(data_dir_row)))
            .child(page.anchor("about-repository", SettingCard::row_card(repo_row)))
            .child(page.anchor("about-updates", SettingCard::row_card(updates_row)))
            .child(page.anchor("about-onboarding", SettingCard::row_card(onboarding_row)))
    };
    vec![container.into_any_element()]
}
