//! Help & About (`#193`): unwrapped section header + balanced 2-column peer
//! cards for version, onboarding re-open (`onboarding_completed_v2`: re-opening
//! never rewrites the flag), data folder, repository external link and updates.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _,
};

use super::shared::card_pair;
use super::SettingsPage;
use crate::i18n::{keys, t};
use crate::shell::onboarding::ShowOnboarding;
use crate::theme;
use crate::theme::tokens::{radius, settings as geo, spacing, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{ring, Button, ExternalLink, Glyph, Icon, SettingRow};
use crate::views::settings::catalog::section;

use keys::settingsPage::about as k;

use crate::updater::REPO_URL;
/// Its releases page.
pub const RELEASES_URL: &str = "https://github.com/bahayonghang/skillsport/releases";

fn about_card(row: SettingRow, fill_height: bool, tokens: &Tokens) -> AnyElement {
    let mut row = row.no_top_border().compact_indent();
    let mut frame = gpui::div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .min_h(geo::CARD_MIN_H)
        .rounded(radius::CARD)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.card_bg)
        .overflow_hidden();
    if fill_height {
        row = row.fill_height();
        frame = frame.flex_1();
    }
    frame.child(row).into_any_element()
}

pub(super) fn render(page: &mut SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let tokens = theme::tokens(cx);
    let wide = page.is_wide();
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

    let mut header = gpui::div()
        .id("setting-about")
        .debug_selector(|| "setting-about".into())
        .role(Role::Heading)
        .aria_label(title.clone())
        .flex()
        .flex_row()
        .items_center()
        .gap(geo::CARD_ICON_GAP)
        .w_full()
        .px(spacing::XS)
        .py(spacing::XS)
        .rounded(radius::CARD)
        .child(
            gpui::div()
                .flex_shrink_0()
                .text_color(tokens.ink)
                .child(Icon::new(Glyph::Info).size(geo::CARD_ICON)),
        )
        .child(
            gpui::div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    gpui::div()
                        .text_role(TextRole::Title)
                        .text_color(tokens.ink)
                        .child(title),
                )
                .child(
                    gpui::div()
                        .text_role(TextRole::Meta)
                        .text_color(tokens.muted)
                        .child(t(k::desc)),
                ),
        );
    if page.is_highlighted(section::ABOUT) {
        header = header.bg(tokens.selection).shadow(ring(tokens.accent));
    }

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
        .child(page.anchor(section::ABOUT, header));

    container = if wide {
        container
            .child(card_pair(
                page.anchor("about-version", about_card(version_row, true, &tokens)),
                page.anchor(
                    "about-onboarding",
                    about_card(onboarding_row, true, &tokens),
                ),
                true,
            ))
            .child(card_pair(
                page.anchor("about-data-dir", about_card(data_dir_row, true, &tokens)),
                page.anchor("about-repository", about_card(repo_row, true, &tokens)),
                true,
            ))
            .child(page.anchor("about-updates", about_card(updates_row, false, &tokens)))
    } else {
        container
            .child(page.anchor("about-version", about_card(version_row, false, &tokens)))
            .child(page.anchor("about-data-dir", about_card(data_dir_row, false, &tokens)))
            .child(page.anchor("about-repository", about_card(repo_row, false, &tokens)))
            .child(page.anchor("about-updates", about_card(updates_row, false, &tokens)))
            .child(page.anchor(
                "about-onboarding",
                about_card(onboarding_row, false, &tokens),
            ))
    };
    vec![container.into_any_element()]
}
