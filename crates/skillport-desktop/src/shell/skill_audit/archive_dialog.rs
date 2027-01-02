//! Skill Archive History frosted glass dialog (SkillPort 2.11, SA-05).
//!
//! Lists `<app_data_dir>/archive/skills/` records with original agent,
//! `affected_agents`, skill name, archived timestamp, byte size, and original
//! path. Supports one-click Restore (non-destructive `destination_exists`
//! conflict banner without overwriting) and Move to Trash gated behind a
//! secondary confirmation `ui::Dialog`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Window,
};
use skillport_core::services::skill_audit::{AuditLinkType, SkillArchiveRecord};

use super::{muted, row, spoken, stack};
use crate::{
    i18n::{keys::common, keys::skillAudit as k, t, t_with},
    models::skill_audit::{ArchiveNotice, ArchivesState, SkillAuditModel},
    theme::{
        self,
        tokens::{radius, size, skill_audit as geo, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self, Badge, Button, Dialog, DialogAction, EmptyState, Icon, IconName, Skeleton,
        StatusChip, Toast, Tone,
    },
    views::skill_audit::format::{format_bytes, format_timestamp},
};

pub(super) const ARCHIVE_DIALOG_KEY: &str = "audit-archive-dialog";
const TRASH_CONFIRM_KEY: &str = "audit-archive-trash-confirm";

fn modal_card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .w_full()
        .p(spacing::MD)
        .gap(spacing::SM)
        .rounded(radius::WELL)
        .border_1()
        .border_color(tokens.surface_hairline(tokens.dialog_ground()))
        .bg(tokens.modal_card_surface())
        .shadow_none()
}

pub(super) fn open_archive_dialog(
    model: Entity<SkillAuditModel>,
    window: &mut Window,
    cx: &mut App,
) {
    model.update(cx, |m, cx| {
        m.clear_archive_error(cx);
        m.load_archives(cx);
    });
    let locked = Rc::new(Cell::new(model.read(cx).archive_busy_id().is_some()));
    let locked_for_view = locked.clone();
    let model_for_close = model.clone();
    let view = cx.new(|cx| ArchiveDialogView::new(model, locked_for_view, window, cx));

    Dialog::new(ARCHIVE_DIALOG_KEY, t(k::archive::title))
        .fixed_height()
        .width(geo::ARCHIVE_DIALOG_W)
        .max_height(geo::ARCHIVE_DIALOG_H)
        .lock_while(locked)
        .body(view)
        .on_close(move |_, cx| {
            model_for_close.update(cx, |m, cx| m.clear_archive_error(cx));
        })
        .open(window, cx);
}

fn open_trash_confirm(
    model: Entity<SkillAuditModel>,
    archive_id: String,
    skill_name: String,
    window: &mut Window,
    cx: &mut App,
) {
    let body_text = t_with(
        k::archive::trashConfirmBody,
        &[("name", skill_name.as_str())],
    );
    Dialog::new(TRASH_CONFIRM_KEY, t(k::archive::trashConfirmTitle))
        .alert(true)
        .text(body_text)
        .action(DialogAction::cancel())
        .action(
            DialogAction::new(
                "audit-archive-trash-confirm-btn",
                t(k::archive::trashConfirmAction),
                move |_, cx| {
                    model.update(cx, |m, cx| {
                        m.trash_archive(archive_id.clone(), skill_name.clone(), cx)
                    });
                },
            )
            .destructive(),
        )
        .open(window, cx);
}

struct ArchiveDialogView {
    model: Entity<SkillAuditModel>,
    locked: Rc<Cell<bool>>,
    scroll: ScrollHandle,
}

impl ArchiveDialogView {
    fn new(
        model: Entity<SkillAuditModel>,
        locked: Rc<Cell<bool>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&model, window, |this, model, window, cx| {
            let busy = model.read(cx).archive_busy_id().is_some();
            if this.locked.get() != busy {
                this.locked.set(busy);
                ui::notify_modal(window, cx);
            }
            let notice = model.update(cx, |m, _| m.take_archive_notice());
            if let Some(notice) = notice {
                let message = match notice {
                    ArchiveNotice::Restored { skill_name } => {
                        t_with(k::archive::restoredToast, &[("name", skill_name.as_str())])
                    }
                    ArchiveNotice::Trashed { skill_name } => {
                        t_with(k::archive::trashedToast, &[("name", skill_name.as_str())])
                    }
                };
                Toast::success(message).push(window, cx);
            }
            cx.notify();
        })
        .detach();
        Self {
            model,
            locked,
            scroll: ScrollHandle::new(),
        }
    }

    fn archive_row(&self, idx: usize, record: &SkillArchiveRecord, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let m = &record.manifest;
        let busy_id = self.model.read(cx).archive_busy_id();
        let any_busy = busy_id.is_some();
        let this_busy = busy_id == Some(m.archive_id.as_str());
        let missing_payload = !record.payload_exists && m.original_link_type == AuditLinkType::Copy;

        let id_for_restore = m.archive_id.clone();
        let name_for_restore = m.skill_name.clone();
        let restore_btn = div()
            .debug_selector(move || format!("audit-archive-restore-{idx}"))
            .child(
                Button::new(("audit-archive-restore-btn", idx), t(k::archive::restore))
                    .primary()
                    .loading(this_busy)
                    .disabled(any_busy || missing_payload)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |model, cx| {
                            model.restore_archive(
                                id_for_restore.clone(),
                                name_for_restore.clone(),
                                cx,
                            )
                        });
                    })),
            );

        let id_for_trash = m.archive_id.clone();
        let name_for_trash = m.skill_name.clone();
        let trash_btn = div()
            .debug_selector(move || format!("audit-archive-trash-{idx}"))
            .child(
                Button::new(("audit-archive-trash-btn", idx), t(k::archive::trash))
                    .danger_ghost()
                    .icon(IconName::Delete)
                    .disabled(any_busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        open_trash_confirm(
                            this.model.clone(),
                            id_for_trash.clone(),
                            name_for_trash.clone(),
                            window,
                            cx,
                        );
                    })),
            );

        let archived_time = t_with(
            k::archive::archivedAt,
            &[("time", &format_timestamp(m.archived_at_ms))],
        );
        let agents = m
            .affected_agents
            .iter()
            .map(|a| Badge::new(a.clone()).tone(Tone::Info));

        modal_card(cx)
            .debug_selector(move || format!("audit-archive-row-{idx}"))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap(spacing::SM)
                    .child(
                        row()
                            .flex_wrap()
                            .gap(spacing::SM)
                            .child(div().semibold().child(m.skill_name.clone()))
                            .child(muted(format_bytes(m.byte_size), cx))
                            .child(muted(archived_time, cx))
                            .children(missing_payload.then(|| {
                                StatusChip::new(Tone::Danger, t(k::archive::missingPayload))
                            })),
                    )
                    .child(row().gap(spacing::XS).child(restore_btn).child(trash_btn)),
            )
            .child(row().flex_wrap().gap(spacing::XS).children(agents))
            .child(
                stack()
                    .gap(spacing::XS)
                    .child(muted(t(k::archive::originalPath), cx))
                    .child(
                        div()
                            .text_role(TextRole::Code)
                            .text_color(tokens.ink)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(m.original_path.clone()),
                    ),
            )
            .child(muted(m.reason.clone(), cx))
    }
}

impl Render for ArchiveDialogView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let model = self.model.read(cx);
        let any_busy = model.archive_busy_id().is_some();
        let error_banner = model.archive_error().map(|err| {
            row()
                .debug_selector(|| "audit-archive-error".into())
                .p(spacing::MD)
                .rounded(radius::WELL)
                .bg(tokens.danger_wash)
                .border_1()
                .border_color(tokens.surface_hairline(tokens.dialog_ground()))
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(size::ICON)
                        .text_color(tokens.danger),
                )
                .child(
                    spoken(
                        "audit-archive-error-text",
                        Role::Alert,
                        err.to_owned().into(),
                    )
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.danger),
                )
        });

        let main = match model.archives_state() {
            ArchivesState::Idle | ArchivesState::Loading => stack()
                .gap(spacing::SM)
                .child(Skeleton::new(geo::INSPECTOR_SKELETON_H)),
            ArchivesState::Error(msg) => {
                let retry = Button::new("audit-archive-retry", t(k::error::retry))
                    .icon(IconName::RefreshCw)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.load_archives(cx));
                    }));
                stack().child(
                    EmptyState::new("audit-archive-load-error", t(k::archive::loadFailed))
                        .description(msg.clone())
                        .error(true)
                        .action(retry),
                )
            }
            ArchivesState::Ready(records) if records.is_empty() => stack()
                .debug_selector(|| "audit-archive-empty".into())
                .child(
                    EmptyState::new("audit-archive-empty-state", t(k::archive::emptyTitle))
                        .description(t(k::archive::emptyDescription)),
                ),
            ArchivesState::Ready(records) => stack()
                .debug_selector(|| "audit-archive-list".into())
                .gap(spacing::SM)
                .children(
                    records
                        .iter()
                        .enumerate()
                        .map(|(i, rec)| self.archive_row(i, rec, cx)),
                ),
        };

        let close_btn = div().debug_selector(|| "audit-archive-close".into()).child(
            Button::new("audit-archive-close-btn", t(common::close))
                .disabled(any_busy)
                .on_click(|_, window, cx| {
                    ui::close_dialog(ARCHIVE_DIALOG_KEY, window, cx);
                }),
        );

        stack()
            .size_full()
            .gap_0()
            .child(
                div()
                    .id("audit-archive-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(spacing::XL)
                    .gap(spacing::MD)
                    .child(muted(t(k::archive::subtitle), cx))
                    .children(error_banner)
                    .child(main),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(spacing::XL)
                    .py(spacing::LG)
                    .border_t_1()
                    .border_color(tokens.divider)
                    .child(row().justify_end().child(close_btn)),
            )
    }
}
