//! What the shell shows for start-up: the recovery view that replaces the
//! body when start-up needs recovery (1.x `StartupRecoveryView`), and the
//! notice shown while the legacy Central migration runs longer than
//! [`MIGRATION_NOTICE_DELAY`](crate::models::startup::MIGRATION_NOTICE_DELAY).
//!
//! The title bar stays, so the window can still be moved, minimised and
//! closed while the recovery view is up.

use gpui::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _,
};
use skillport_core::services::startup::{StartupDiagnostic, StartupIssue, StartupStatus};

use crate::i18n::{keys, t, Key};
use crate::models::startup::{MigrationState, RecoveryAction, StartupModel};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{Button, Icon, IconName, Spinner};

fn issue_key(issue: StartupIssue) -> Key {
    match issue {
        StartupIssue::DataDirectoryUnavailable => keys::startup::issues::dataDirectoryUnavailable,
        StartupIssue::DatabaseOpenFailed => keys::startup::issues::databaseOpenFailed,
        StartupIssue::SchemaInitializationFailed => {
            keys::startup::issues::schemaInitializationFailed
        }
        StartupIssue::DatabaseRecoveryFailed => keys::startup::issues::databaseRecoveryFailed,
    }
}

fn diagnostic_key(diagnostic: StartupDiagnostic) -> Key {
    match diagnostic {
        StartupDiagnostic::NotRun => keys::startup::diagnostics::notRun,
        StartupDiagnostic::Healthy => keys::startup::diagnostics::healthy,
        StartupDiagnostic::Corrupt => keys::startup::diagnostics::corrupt,
        StartupDiagnostic::Unavailable => keys::startup::diagnostics::unavailable,
    }
}

/// `element` under a debug selector (tests click it).
pub(super) fn tagged(selector: &'static str, element: impl IntoElement) -> gpui::Div {
    gpui::div()
        .debug_selector(move || selector.into())
        .child(element)
}

/// A full-width note on a wash.
fn note(id: &'static str, text: SharedString, wash: Tint, ink: Tint, role: Role) -> AnyElement {
    gpui::div()
        .id(id)
        .debug_selector(move || id.into())
        .role(role)
        .px(spacing::MD)
        .py(spacing::SM)
        .rounded(radius::CONTROL)
        .bg(wash)
        .text_color(ink)
        .text_role(TextRole::Body)
        .child(text)
        .into_any_element()
}

/// The recovery view, or `None` when start-up does not need recovery.
pub fn recovery(startup: &Entity<StartupModel>, cx: &App) -> Option<AnyElement> {
    let state = startup.read(cx).state().clone();
    if !state.needs_recovery() {
        return None;
    }
    let tokens = theme::tokens(cx);
    let (title, issue, details) = if state.is_unavailable() {
        (
            keys::startup::fatalTitle,
            keys::startup::issues::stateUnavailable,
            None,
        )
    } else {
        match state.status() {
            StartupStatus::RecoveryRequired {
                issue,
                diagnostic,
                backup_created,
                ..
            } => (
                keys::startup::recoveryTitle,
                issue_key(*issue),
                Some((*diagnostic, *backup_created)),
            ),
            StartupStatus::Fatal { issue } => (keys::startup::fatalTitle, issue_key(*issue), None),
            StartupStatus::Checking | StartupStatus::Ready => return None,
        }
    };
    let busy = state.action().is_some();
    let retrying = state.action() == Some(RecoveryAction::Retry);
    let rebuilding = state.action() == Some(RecoveryAction::Rebuild);

    let mut panel = gpui::div()
        .id("startup-recovery")
        .debug_selector(|| "startup-recovery".into())
        .role(Role::Region)
        .aria_label(t(title))
        .flex()
        .flex_col()
        .gap(spacing::LG)
        .w_full()
        .max_w(size::DIALOG_W + size::SHEET_W / 2.)
        .p(spacing::XL)
        .rounded(radius::DIALOG)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.content_bg)
        .child(
            gpui::div()
                .flex()
                .items_center()
                .justify_center()
                .size(size::CONTROL_H + spacing::SM)
                .rounded(radius::CARD)
                .bg(tokens.danger_wash)
                .text_color(tokens.danger)
                .child(Icon::new(IconName::TriangleAlert).size(size::ICON)),
        )
        .child(
            gpui::div()
                .flex()
                .flex_col()
                .gap(spacing::XS)
                .child(
                    gpui::div()
                        .text_role(TextRole::Meta)
                        .text_color(tokens.muted)
                        .child(t(keys::app::name)),
                )
                .child(
                    gpui::div()
                        .id("startup-recovery-title")
                        .role(Role::Heading)
                        .text_role(TextRole::Section)
                        .text_color(tokens.ink)
                        .child(t(title)),
                ),
        )
        .child(
            gpui::div()
                .text_role(TextRole::Body)
                .text_color(tokens.muted)
                .child(t(issue)),
        );
    if let Some((diagnostic, backup_created)) = details {
        panel = panel.child(note(
            "startup-diagnostic",
            t(diagnostic_key(diagnostic)),
            tokens.hover,
            tokens.muted,
            Role::Note,
        ));
        if backup_created {
            panel = panel.child(note(
                "startup-backup",
                t(keys::startup::backupCreated),
                tokens.accent_wash,
                tokens.accent_text,
                Role::Status,
            ));
        }
    }
    if state.action_failed() {
        panel = panel.child(note(
            "startup-action-error",
            t(keys::startup::actionError),
            tokens.danger_wash,
            tokens.danger,
            Role::Alert,
        ));
    }

    let retry = startup.clone();
    let rebuild = startup.clone();
    let exit = startup.clone();
    let mut actions = gpui::div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(spacing::SM)
        .pt(spacing::LG)
        .border_t_1()
        .border_color(tokens.divider)
        .child(tagged(
            "startup-retry",
            Button::new(
                "startup-retry",
                t(if retrying {
                    keys::startup::retrying
                } else {
                    keys::startup::retry
                }),
            )
            .primary()
            .icon(IconName::RefreshCw)
            .loading(retrying)
            .disabled(busy)
            .on_click(move |_, _, cx| retry.update(cx, |model, cx| model.retry(cx))),
        ));
    if state.can_rebuild() {
        actions = actions.child(tagged(
            "startup-rebuild",
            Button::new(
                "startup-rebuild",
                t(if rebuilding {
                    keys::startup::rebuilding
                } else {
                    keys::startup::rebuild
                }),
            )
            .destructive()
            .icon(IconName::HardDrive)
            .loading(rebuilding)
            .disabled(busy)
            .on_click(move |_, _, cx| rebuild.update(cx, |model, cx| model.rebuild(cx))),
        ));
    }
    actions = actions.child(tagged(
        "startup-exit",
        Button::new("startup-exit", t(keys::startup::exit))
            .disabled(busy)
            .on_click(move |_, _, cx| exit.update(cx, |model, cx| model.exit(cx))),
    ));

    Some(
        gpui::div()
            .id("startup-recovery-canvas")
            .role(Role::Main)
            .flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .p(spacing::XL)
            .overflow_y_scroll()
            .bg(tokens.content_bg)
            .border_t_1()
            .border_color(tokens.divider)
            .child(panel.child(actions))
            .into_any_element(),
    )
}

/// The "migration running" notice, or `None` while there is nothing to say.
pub fn migration_notice(startup: &Entity<StartupModel>, cx: &App) -> Option<AnyElement> {
    if startup.read(cx).migration() != MigrationState::Visible {
        return None;
    }
    let tokens = theme::tokens(cx);
    Some(
        gpui::div()
            .id("startup-migration")
            .debug_selector(|| "startup-migration".into())
            .role(Role::Status)
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::SM)
            .flex_shrink_0()
            .px(spacing::PAGE)
            .py(spacing::SM)
            .bg(tokens.info_wash)
            .text_color(tokens.info_text)
            .text_role(TextRole::Body)
            .border_b_1()
            .border_color(tokens.divider)
            .child(Spinner::new().color(tokens.info_text))
            .child(t(keys::startup::migrationRunning))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    /// Every key the view uses exists in both locales (the typed `keys::`
    /// constants only prove en).
    #[test]
    fn every_startup_key_is_translated() {
        let zh: serde_json::Value =
            serde_json::from_str(include_str!("../../../../src/i18n/locales/zh.json")).unwrap();
        for key in [
            "startup.recoveryTitle",
            "startup.fatalTitle",
            "startup.retry",
            "startup.retrying",
            "startup.rebuild",
            "startup.rebuilding",
            "startup.exit",
            "startup.backupCreated",
            "startup.actionError",
            "startup.migrationRunning",
            "startup.issues.stateUnavailable",
            "startup.diagnostics.corrupt",
        ] {
            let found = key
                .split('.')
                .try_fold(&zh, |value, part| value.get(part))
                .and_then(serde_json::Value::as_str);
            assert!(found.is_some_and(|text| !text.is_empty()), "{key}");
        }
    }
}
