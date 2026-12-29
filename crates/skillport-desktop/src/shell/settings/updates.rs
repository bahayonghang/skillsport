//! About > Updates (spec §7.3). Only the fixed releases page is clickable.
use gpui::{
    App, InteractiveElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _,
};

use super::{about::RELEASES_URL, SettingsPage};
use crate::i18n::{keys::settingsPage::about as k, t, t_with};
use crate::models::app_update::State;
use crate::theme::{
    self,
    tokens::{settings as geo, spacing},
    typography::{TextRole, TypographyExt as _},
};
use crate::ui::{Button, ExternalLink, ProgressBar, SettingRow};
use crate::updater::{Delivery, Progress, UpdateError};

fn failure(error: UpdateError) -> SharedString {
    t(match error {
        UpdateError::Task => k::errorTask,
        UpdateError::Network => k::errorNetwork,
        UpdateError::Download => k::errorDownload,
        UpdateError::Interrupted => k::errorInterrupted,
        UpdateError::TooLarge => k::errorSize,
        UpdateError::Stage => k::errorStage,
        UpdateError::Launch => k::errorLaunch,
        UpdateError::Metadata => k::errorMetadata,
        UpdateError::PublicKey => k::errorKey,
        UpdateError::Signature => k::errorSignature,
    })
}

fn bytes(n: u64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1} MiB", n as f64 / (1024. * 1024.))
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}

fn progress(value: Progress) -> (SharedString, Option<f32>) {
    let downloaded = bytes(value.downloaded);
    let Some(total) = value.total.filter(|n| *n > 0) else {
        return (t_with(k::downloading, &[("downloaded", &downloaded)]), None);
    };
    let percent = value.downloaded.saturating_mul(100) / total;
    (
        t_with(
            k::progress,
            &[
                ("downloaded", &downloaded),
                ("total", &bytes(total)),
                ("percent", &percent.to_string()),
            ],
        ),
        Some(value.downloaded as f32 / total as f32),
    )
}

pub(super) fn row(page: &SettingsPage, cx: &App) -> SettingRow {
    let updates = page.deps.updates.clone();
    let state = updates.read(cx).state();
    let tokens = theme::tokens(cx);
    let busy = matches!(
        state,
        State::Checking | State::Downloading(_) | State::HandedOff
    );
    let check = updates.clone();
    let actions = gpui::div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(spacing::SM)
        .child(
            gpui::div()
                .debug_selector(|| "settings-open-releases".into())
                .child(ExternalLink::new(
                    "settings-open-releases",
                    t(k::openReleases),
                    RELEASES_URL,
                )),
        )
        .child(
            gpui::div()
                .debug_selector(|| "settings-check-update".into())
                .child(
                    Button::new("settings-check-update", t(k::checkUpdate))
                        .disabled(busy)
                        .on_click(move |_, _, cx| check.update(cx, |model, cx| model.check(cx))),
                ),
        );
    let row = SettingRow::new("about-updates", t(k::updates))
        .highlighted(page.is_highlighted("about-updates"))
        .control(actions, geo::CONTROL_SEGMENTED_W);
    let summary = gpui::div().text_role(TextRole::Body);
    let row = match state {
        State::Idle => row.description(t(k::updatesDesc)),
        State::Checking => row.description(t(k::checking)),
        State::HandedOff => row.description(t(k::starting)),
        State::Current => row.body(
            summary
                .id("settings-update-current")
                .role(Role::Status)
                .debug_selector(|| "settings-update-current".into())
                .text_color(tokens.muted)
                .child(t(k::current)),
        ),
        State::Failed(error) => row.body(
            summary
                .id("settings-update-error")
                .role(Role::Alert)
                .debug_selector(|| "settings-update-error".into())
                .text_color(tokens.danger)
                .child(failure(*error)),
        ),
        State::Downloading(value) => {
            let (text, fraction) = progress(*value);
            row.body(
                summary
                    .id("update-progress")
                    .debug_selector(|| "update-progress".into())
                    .role(Role::Status)
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(spacing::SM)
                    .child(text.clone())
                    .children(fraction.map(|ratio| {
                        gpui::div()
                            .debug_selector(|| "settings-update-progress".into())
                            .w_full()
                            .child(ProgressBar::new("settings-update-progress", ratio, text))
                    })),
            )
        }
        State::Available(release) => {
            let version = release.version.as_str();
            let offer = match release
                .pub_date
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            {
                Some(date) => t_with(
                    k::updateDated,
                    &[
                        ("version", version),
                        ("date", &date.date_naive().to_string()),
                    ],
                ),
                None => t_with(k::updateReady, &[("version", version)]),
            };
            let mut details = summary
                .flex()
                .flex_col()
                .items_start()
                .w_full()
                .gap(spacing::SM)
                .child(
                    gpui::div()
                        .id("update-offer")
                        .debug_selector(|| "update-offer".into())
                        .role(Role::Status)
                        .text_color(tokens.warning_text)
                        .semibold()
                        .child(offer),
                );
            if let Some(notes) = release
                .notes
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let (preview, more) =
                    skillport_core::services::bounded_ingestion::truncate_chars(notes, 240);
                let text = preview.split_whitespace().collect::<Vec<_>>().join(" ");
                details = details.child(
                    gpui::div()
                        .debug_selector(|| "settings-update-notes".into())
                        .text_color(tokens.muted)
                        .child(if more { format!("{text}…") } else { text }),
                );
            }
            row.body(match release.delivery {
                Delivery::Windows(_) => {
                    let install = updates.clone();
                    details.child(
                        gpui::div()
                            .debug_selector(|| "settings-install-update".into())
                            .child(
                                Button::new("settings-install-update", t(k::install))
                                    .primary()
                                    .on_click(move |_, _, cx| {
                                        install.update(cx, |model, cx| model.install(cx))
                                    }),
                            ),
                    )
                }
                Delivery::DownloadPage => details.child(
                    gpui::div()
                        .debug_selector(|| "settings-update-manual".into())
                        .text_color(tokens.muted)
                        .child(t(k::manual)),
                ),
                Delivery::MissingKey => details.child(
                    gpui::div()
                        .debug_selector(|| "settings-update-missing-key".into())
                        .text_color(tokens.danger)
                        .child(failure(UpdateError::PublicKey)),
                ),
            })
        }
    };
    row
}
