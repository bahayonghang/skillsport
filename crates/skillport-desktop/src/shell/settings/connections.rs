//! Connection status, shell target selection and the SSH / WSL editors.
use super::{shared::*, sync, target_form, SettingsPage};
use crate::i18n::{
    keys::{common, settings::localRemoteSync as s, targets as k},
    t, t_with,
};
use crate::models::settings_data::{Load, RemoteTargetsModel, TargetTest};
use crate::theme::tokens::settings as geo;
use crate::ui::{Button, SettingRow};
use crate::views::settings::{
    catalog::expander::REMOTE_TARGETS,
    targets::{credential_status, ssh_address},
};
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString,
};
use skillport_core::targets::{TargetCredentialStatus, TargetKind, TargetSummary};

pub(super) type Model = Entity<RemoteTargetsModel>;

pub(super) fn render(page: &SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let source = page.connections.clone();
    source.update(cx, |m, cx| m.ensure_loaded(cx));
    let m = source.read(cx);
    let mut rows = Vec::new();
    if let Some(error) = m.last_error() {
        rows.push(issue(error, cx));
    }
    if matches!(m.load(), Load::Failed(_)) {
        rows.push(note(t(k::quarantine::statusUnavailable), true, cx).into_any_element());
    }
    if let Some(status) = m
        .quarantine()
        .filter(|s| !s.incidents.is_empty() || s.active_target_reset)
    {
        rows.push(
            stack()
                .child(t(k::quarantine::title))
                .child(note(t(k::quarantine::description), true, cx))
                .children(
                    status
                        .active_target_reset
                        .then(|| note(t(k::quarantine::localFallback), true, cx)),
                )
                .into_any_element(),
        );
    }
    let wide = page.is_wide();
    let mut section = page.section(REMOTE_TARGETS, cx);
    let build_add = |id: &'static str, button: &'static str, title, action, desc, kind| {
        let source = source.clone();
        let add = Button::new(button, t(action))
            .on_click(move |_, w, cx| target_form::open(source.clone(), kind, None, w, cx));
        SettingRow::new(id, t(title)).description(t(desc)).control(
            gpui::div().debug_selector(move || button.into()).child(add),
            geo::CONTROL_BUTTON_W,
        )
    };
    let ssh_add = build_add(
        "target-ssh",
        "add-ssh",
        k::addSshTitle,
        k::addSsh,
        k::addSshDescription,
        TargetKind::Ssh,
    );
    let wsl_add = build_add(
        "target-wsl",
        "add-wsl",
        k::addWslTitle,
        k::addWsl,
        k::addWslDescription,
        TargetKind::Wsl,
    );
    if wide {
        section = section.row(row_pair(
            page.item("target-ssh", ssh_add.no_top_border().fill_height()),
            page.item(
                "target-wsl",
                wsl_add.no_top_border().compact_indent().fill_height(),
            ),
            cx,
        ));
    } else {
        section = section
            .row(page.item("target-ssh", ssh_add))
            .row(page.item("target-wsl", wsl_add));
    }
    let state = m.target_model().read(cx).state();
    let target_rows: Vec<SettingRow> = state
        .targets()
        .iter()
        .map(|target| target_row(target, &source, cx))
        .collect();
    section = section.rows(layout_expander_rows(target_rows, wide, cx));
    let mut sync_row = SettingRow::new("target-sync", t(s::title)).description(t(s::boundary));
    let remote: Vec<_> = state
        .targets()
        .iter()
        .filter(|t| t.kind != TargetKind::Local)
        .collect();
    sync_row = if remote.is_empty() {
        sync_row.body(note(t(s::noRemoteTarget), false, cx))
    } else {
        sync_row.body(
            actions()
                .child(t(s::open))
                .children(remote.into_iter().map(|target| {
                    let source = source.clone();
                    let target = target.clone();
                    let selector = format!("sync-{}", target.id);
                    gpui::div().debug_selector(move || selector).child(
                        Button::new(
                            SharedString::from(format!("sync-{}", target.id)),
                            target.label.clone(),
                        )
                        .on_click(move |_, w, cx| sync::open(&source, &target, w, cx)),
                    )
                })),
        )
    };
    section = section.row(page.item("target-sync", sync_row));
    rows.push(page.anchor(REMOTE_TARGETS, section));
    rows
}

fn target_row(target: &TargetSummary, source: &Model, cx: &App) -> SettingRow {
    let model = source.read(cx);
    let shell = model.target_model().clone();
    let state = shell.read(cx).state();
    let active = target.id == state.active().id;
    let local = target.kind == TargetKind::Local;
    let title = if local {
        t(k::local)
    } else {
        SharedString::from(target.label.clone())
    };
    let desc = match target.kind {
        TargetKind::Local => t(k::localDescription),
        TargetKind::Ssh => SharedString::from(ssh_address(target)),
        TargetKind::Wsl => t_with(
            k::wslDistributionValue,
            &[(
                "distribution",
                target.distribution.as_deref().unwrap_or(&target.label),
            )],
        ),
    };
    let id = target.id.clone();
    let selector = format!("use-{id}");
    let button = Button::new(
        SharedString::from(selector.clone()),
        t(if active { k::active } else { k::activate }),
    )
    .disabled(active || state.switching().is_some())
    .on_click(move |_, _, cx| shell.update(cx, |m, cx| m.switch(&id, cx)));
    let mut row = SettingRow::new(format!("target-{}", target.id), title)
        .description(desc)
        .control(
            gpui::div().debug_selector(move || selector).child(button),
            geo::CONTROL_BUTTON_W,
        );
    if !local {
        let mut controls = actions();
        let testing = matches!(model.test(&target.id), Some(TargetTest::Testing));
        let editor = source.clone();
        let saved = target.clone();
        let test = source.clone();
        let probe = target.clone();
        let remove = source.clone();
        let id = target.id.clone();
        let delete = t_with(k::deleteLabel, &[("label", &target.label)]);
        controls = controls
            .child(
                Button::new(SharedString::from(format!("edit-{id}")), t(common::edit))
                    .accessible_name(t_with(k::editLabel, &[("label", &target.label)]))
                    .on_click(move |_, w, cx| {
                        target_form::open(editor.clone(), saved.kind, Some(&saved), w, cx)
                    }),
            )
            .child(
                Button::new(SharedString::from(format!("test-{id}")), t(k::test))
                    .loading(testing)
                    .on_click(move |_, _, cx| test.update(cx, |m, cx| m.test_saved(&probe, cx))),
            )
            .child(
                Button::new(
                    SharedString::from(format!("delete-{id}")),
                    t(common::delete),
                )
                .ghost()
                .accessible_name(delete.clone())
                .disabled(model.deleting().is_some() || testing)
                .on_click(move |_, window, cx| {
                    let remove = remove.clone();
                    let id = id.clone();
                    confirm(
                        delete.clone(),
                        common::delete,
                        move |cx| remove.update(cx, |m, cx| m.delete(&id, cx)),
                        window,
                        cx,
                    );
                }),
            );
        if let Some(status) = credential_status(target) {
            let status = match status {
                TargetCredentialStatus::Stored => k::credentialStatus::stored,
                TargetCredentialStatus::Session => k::credentialStatus::session,
                TargetCredentialStatus::Unreadable => k::credentialStatus::unreadable,
                TargetCredentialStatus::Missing => k::credentialStatus::missing,
            };
            let source = source.clone();
            let target = target.clone();
            controls = controls.child(note(t(status), false, cx)).child(
                Button::new(
                    SharedString::from(format!("password-{}", target.id)),
                    t(k::updatePassword),
                )
                .disabled(testing)
                .on_click(move |_, w, cx| target_form::password(source.clone(), &target, w, cx)),
            );
        }
        row = row.body(controls.children(result(model.test(&target.id), cx)));
    }
    row
}

pub(super) fn result(status: Option<&TargetTest>, cx: &App) -> Option<gpui::Div> {
    Some(match status? {
        TargetTest::Testing => note(t(common::loading), false, cx),
        TargetTest::Passed(msg) => note(msg.clone().into(), false, cx),
        TargetTest::Failed(msg) => note(msg.clone().into(), true, cx),
    })
}
