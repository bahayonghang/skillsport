//! Help & About: version, data folder, repository, updates and the
//! onboarding re-open (spec §6.2 `onboarding_completed_v2`: re-opening never
//! rewrites the flag).

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _,
};

use super::shared::row_pair;
use super::SettingsPage;
use crate::i18n::{keys, t};
use crate::shell::onboarding::ShowOnboarding;
use crate::theme;
use crate::theme::tokens::settings as geo;
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{Button, Glyph, SettingExpander, SettingRow};
use crate::views::settings::catalog::expander;

use keys::settingsPage::about as k;

use crate::updater::REPO_URL;
/// Its releases page.
pub const RELEASES_URL: &str = "https://github.com/bahayonghang/skillsport/releases";

pub(super) fn render(page: &mut SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let tokens = theme::tokens(cx);
    let wide = page.is_wide();
    let open = page.expander_open(expander::ABOUT, cx);
    let title = t(k::title);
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

    let version_row = SettingRow::new("about-version", t(k::version))
        .control(code(version.clone()), geo::CONTROL_BUTTON_W)
        .highlighted(page.is_highlighted("about-version"));
    let data_dir_row = SettingRow::new("about-data-dir", t(k::dataDir))
        .description(t(k::dataDirDesc))
        .control(
            Button::new("settings-open-data-dir", t(k::openFolder))
                .on_click(move |_, _, cx| cx.reveal_path(&data_dir)),
            geo::CONTROL_BUTTON_W,
        )
        .body(code(path_text))
        .highlighted(page.is_highlighted("about-data-dir"));
    let repo_row = SettingRow::new("about-repository", t(k::repository))
        .description(t(k::repositoryDesc))
        .control(
            Button::new("settings-open-repository", t(k::openRepository))
                .on_click(|_, _, cx| cx.open_url(REPO_URL)),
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

    let mut about = SettingExpander::new(
        expander::ABOUT,
        title.clone(),
        page.toggle_label(&title, open),
        open,
    )
    .icon(Glyph::Info)
    .description(t(k::desc))
    .summary(version)
    .highlighted(page.is_highlighted(expander::ABOUT))
    .on_toggle(page.toggle_handler(expander::ABOUT));

    about = if wide {
        about
            .row(row_pair(
                page.anchor("about-version", version_row.no_top_border().fill_height()),
                page.anchor(
                    "about-onboarding",
                    onboarding_row
                        .no_top_border()
                        .compact_indent()
                        .fill_height(),
                ),
                cx,
            ))
            .row(row_pair(
                page.anchor("about-data-dir", data_dir_row.no_top_border().fill_height()),
                page.anchor(
                    "about-repository",
                    repo_row.no_top_border().compact_indent().fill_height(),
                ),
                cx,
            ))
            .row(updates_row)
    } else {
        about
            .row(page.anchor("about-version", version_row))
            .row(page.anchor("about-data-dir", data_dir_row))
            .row(page.anchor("about-repository", repo_row))
            .row(updates_row)
            .row(page.anchor("about-onboarding", onboarding_row))
    };
    vec![about.into_any_element()]
}
