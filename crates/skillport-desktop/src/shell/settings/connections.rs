//! Connection status, shell target selection and the SSH / WSL editors.
use super::{shared::*, sync, target_form, SettingsPage};
use crate::i18n::{
    keys::{common, settings::localRemoteSync as s, targets as k},
    t, t_with,
};
use crate::models::settings_data::{Load, RemoteTargetsModel, TargetTest};
use crate::theme::{
    self,
    tokens::{radius, settings as geo, spacing},
    typography::{TextRole, TypographyExt as _},
};
use crate::ui::{ring, Button, Glyph, Icon, SettingCard, SettingRow, StatusChip, Tone};
use crate::views::settings::{
    catalog::section::REMOTE_TARGETS,
    targets::{credential_status, ssh_address},
};
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _,
};
use skillport_core::targets::{TargetCredentialStatus, TargetKind, TargetSummary};

pub(super) type Model = Entity<RemoteTargetsModel>;

fn standalone_card(content: impl IntoElement, cx: &App) -> gpui::Div {
    let tokens = theme::tokens(cx);
    gpui::div()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_w_0()
        .rounded(radius::CARD)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.card_bg)
        .overflow_hidden()
        .child(content)
}

fn targets_header(page: &SettingsPage, cx: &App) -> AnyElement {
    let tokens = theme::tokens(cx);
    let title = t(k::title);
    let mut header = gpui::div()
        .id("setting-remote-targets")
        .debug_selector(|| "setting-remote-targets".into())
        .role(Role::Group)
        .aria_label(title.clone())
        .flex()
        .flex_row()
        .items_center()
        .gap(geo::CARD_ICON_GAP)
        .w_full()
        .px(geo::CARD_PAD_X)
        .py(spacing::SM)
        .rounded(radius::CARD)
        .child(
            gpui::div()
                .flex_shrink_0()
                .text_color(tokens.ink)
                .child(Icon::new(Glyph::Cable).size(geo::CARD_ICON)),
        )
        .child(
            gpui::div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    gpui::div()
                        .text_role(TextRole::Body)
                        .semibold()
                        .text_color(tokens.ink)
                        .child(title),
                )
                .child(
                    gpui::div()
                        .text_role(TextRole::Meta)
                        .text_color(tokens.muted)
                        .child(t(k::description)),
                ),
        );
    if page.is_highlighted(REMOTE_TARGETS) {
        header = header.bg(tokens.selection).shadow(ring(tokens.accent));
    }
    page.anchor(REMOTE_TARGETS, header)
}

fn layout_target_cards(cards: Vec<AnyElement>, wide: bool) -> Vec<AnyElement> {
    if !wide || cards.len() < 2 {
        return cards;
    }
    let mut out = Vec::with_capacity(cards.len().div_ceil(2));
    let mut iter = cards.into_iter();
    while let Some(first) = iter.next() {
        if let Some(second) = iter.next() {
            out.push(card_pair(first, second, true));
        } else {
            out.push(first);
        }
    }
    out
}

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
    rows.push(targets_header(page, cx));

    let build_add = |id: &'static str, button: &'static str, title, action, desc, kind| {
        let source = source.clone();
        let add = Button::new(button, t(action))
            .on_click(move |_, w, cx| target_form::open(source.clone(), kind, None, w, cx));
        let mut card = SettingCard::new(id, t(title))
            .description(t(desc))
            .control(
                gpui::div().debug_selector(move || button.into()).child(add),
                geo::CONTROL_BUTTON_W,
            )
            .highlighted(page.is_highlighted(id));
        if wide {
            card = card.fill_height();
        }
        page.anchor(id, card)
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
        rows.push(card_pair(ssh_add, wsl_add, true));
    } else {
        rows.push(ssh_add);
        rows.push(wsl_add);
    }

    let state = m.target_model().read(cx).state();
    let target_cards: Vec<AnyElement> = state
        .targets()
        .iter()
        .map(|target| target_card(target, &source, cx))
        .collect();
    rows.extend(layout_target_cards(target_cards, wide));

    let mut sync_row = SettingRow::new("target-sync", t(s::title))
        .description(t(s::boundary))
        .no_top_border()
        .compact_indent()
        .highlighted(page.is_highlighted("target-sync"));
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
    rows.push(page.anchor("target-sync", standalone_card(sync_row, cx)));
    rows
}

fn target_card(target: &TargetSummary, source: &Model, cx: &App) -> AnyElement {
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
    let trailing = if active {
        let badge_selector = format!("target-active-badge-{}", target.id);
        let badge_id = SharedString::from(badge_selector.clone());
        let label = t(k::active);
        gpui::div()
            .id(badge_id)
            .debug_selector(move || badge_selector)
            .role(Role::Status)
            .aria_label(label.clone())
            .child(StatusChip::new(Tone::Success, label))
            .into_any_element()
    } else {
        let id = target.id.clone();
        let selector = format!("use-{id}");
        let switching_this = state.switching() == Some(target.id.as_str());
        let switching_other = state.switching().is_some() && !switching_this;
        let button = Button::new(SharedString::from(selector.clone()), t(k::activate))
            .loading(switching_this)
            .disabled(switching_other)
            .on_click(move |_, _, cx| shell.update(cx, |m, cx| m.switch(&id, cx)));
        gpui::div()
            .debug_selector(move || selector)
            .child(button)
            .into_any_element()
    };
    let mut row = SettingRow::new(format!("target-{}", target.id), title)
        .description(desc)
        .no_top_border()
        .compact_indent()
        .fill_height()
        .control(trailing, geo::CONTROL_BUTTON_W);
    if !local {
        let mut body = stack();
        let testing = matches!(model.test(&target.id), Some(TargetTest::Testing));
        let deleting_any = model.deleting().is_some();
        let deleting_this = model.deleting() == Some(target.id.as_str());
        if let Some(status) = credential_status(target) {
            let (tone, key) = match status {
                TargetCredentialStatus::Stored => (Tone::Neutral, k::credentialStatus::stored),
                TargetCredentialStatus::Session => (Tone::Info, k::credentialStatus::session),
                TargetCredentialStatus::Missing => (Tone::Warning, k::credentialStatus::missing),
                TargetCredentialStatus::Unreadable => {
                    (Tone::Danger, k::credentialStatus::unreadable)
                }
            };
            let label = t(key);
            let badge_selector = format!("target-credential-badge-{}", target.id);
            let badge_id = SharedString::from(badge_selector.clone());
            body = body.child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(spacing::SM)
                    .child(
                        gpui::div()
                            .id(badge_id)
                            .debug_selector(move || badge_selector)
                            .role(Role::Status)
                            .aria_label(label.clone())
                            .child(StatusChip::new(tone, label)),
                    ),
            );
        }
        let editor = source.clone();
        let saved = target.clone();
        let test = source.clone();
        let probe = target.clone();
        let remove = source.clone();
        let id = target.id.clone();
        let edit_selector = format!("edit-{id}");
        let test_selector = format!("test-{id}");
        let delete_selector = format!("delete-{id}");
        let delete = t_with(k::deleteLabel, &[("label", &target.label)]);
        let mut safe_actions = actions()
            .child(
                gpui::div().debug_selector(move || edit_selector).child(
                    Button::new(SharedString::from(format!("edit-{id}")), t(common::edit))
                        .accessible_name(t_with(k::editLabel, &[("label", &target.label)]))
                        .disabled(deleting_any)
                        .on_click(move |_, w, cx| {
                            target_form::open(editor.clone(), saved.kind, Some(&saved), w, cx)
                        }),
                ),
            )
            .child(
                gpui::div().debug_selector(move || test_selector).child(
                    Button::new(SharedString::from(format!("test-{id}")), t(k::test))
                        .loading(testing)
                        .disabled(deleting_any)
                        .on_click(move |_, _, cx| {
                            test.update(cx, |m, cx| m.test_saved(&probe, cx))
                        }),
                ),
            );
        if credential_status(target).is_some() {
            let source = source.clone();
            let target = target.clone();
            let pw_selector = format!("password-{}", target.id);
            safe_actions = safe_actions.child(
                gpui::div().debug_selector(move || pw_selector).child(
                    Button::new(
                        SharedString::from(format!("password-{}", target.id)),
                        t(k::updatePassword),
                    )
                    .disabled(testing || deleting_any)
                    .on_click(move |_, w, cx| {
                        target_form::password(source.clone(), &target, w, cx)
                    }),
                ),
            );
        }
        let delete_button = gpui::div().debug_selector(move || delete_selector).child(
            Button::new(
                SharedString::from(format!("delete-{}", target.id)),
                t(common::delete),
            )
            .danger_ghost()
            .accessible_name(delete.clone())
            .loading(deleting_this)
            .disabled((deleting_any && !deleting_this) || testing)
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
        let action_bar = gpui::div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(spacing::MD)
            .w_full()
            .child(safe_actions)
            .child(delete_button);
        body = body
            .child(action_bar)
            .children(result(model.test(&target.id), cx));
        row = row.body(body);
    }
    standalone_card(row, cx).into_any_element()
}

pub(super) fn result(status: Option<&TargetTest>, cx: &App) -> Option<gpui::Div> {
    Some(match status? {
        TargetTest::Testing => note(t(common::loading), false, cx),
        TargetTest::Passed(msg) => note(msg.clone().into(), false, cx),
        TargetTest::Failed(msg) => note(msg.clone().into(), true, cx),
    })
}
