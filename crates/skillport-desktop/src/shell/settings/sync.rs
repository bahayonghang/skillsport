//! Local-to-remote snapshots. A preview from the reviewed core operation is
//! mandatory. The user must explicitly apply the eligible items.
use gpui::{
    App, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Window,
};
use skillport_core::services::local_remote_sync::{
    LocalRemoteSyncItemPreview, LocalRemoteSyncItemStatus as Status,
};
use skillport_core::targets::TargetSummary;

use super::{connections::Model, shared::*};
use crate::i18n::{
    keys::{common, settings::localRemoteSync as k, settingsPage},
    t, t_with,
};
use crate::models::settings_data::SyncState;
use crate::ui::{Button, Dialog, DialogAction};
use crate::views::settings::targets::has_changes;

struct Review {
    model: Model,
    id: String,
}

pub(super) fn open(model: &Model, target: &TargetSummary, window: &mut Window, cx: &mut App) {
    if matches!(model.read(cx).sync(), SyncState::Applying(_)) {
        return;
    }
    model.update(cx, |m, cx| m.close_sync(cx));
    let view = cx.new(|cx| {
        cx.observe(model, |_, _, cx| cx.notify()).detach();
        Review {
            model: model.clone(),
            id: target.id.clone(),
        }
    });
    let model = model.clone();
    Dialog::new("local-remote-sync", t(k::title))
        .text(t_with(k::desc, &[("target", &target.label)]))
        .body(view)
        .action(DialogAction::new("close", t(common::close), |_, _| {}))
        .on_close(move |_, cx| model.update(cx, |m, cx| m.close_sync(cx)))
        .open(window, cx);
}

fn status(s: &Status) -> SharedString {
    t(match s {
        Status::Add => k::status::add,
        Status::Update => k::status::update,
        Status::Skip => k::status::skip,
        Status::Error => k::status::error,
    })
}

fn item_row(item: &LocalRemoteSyncItemPreview, cx: &App) -> impl IntoElement {
    let bytes = t_with(
        settingsPage::syncBytes,
        &[("bytes", &item.byte_count.to_string())],
    );
    stack()
        .child(item.label.clone())
        .child(note(item.remote_path.clone().into(), false, cx))
        .child(note(
            t_with(
                k::itemSummary,
                &[
                    ("files", &item.file_count.to_string()),
                    ("bytes", &bytes),
                    ("status", &status(&item.status)),
                ],
            ),
            item.status == Status::Error,
            cx,
        ))
}

impl Render for Review {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.model.read(cx).sync();
        let model = self.model.clone();
        let id = self.id.clone();
        let mut body =
            stack()
                .debug_selector(|| "sync-dialog".into())
                .child(note(t(k::boundary), false, cx));
        let mut eligible = false;
        match state {
            SyncState::Closed => body = body.child(t(k::previewEmpty)),
            SyncState::Previewing { .. } => body = body.child(t(k::previewing)),
            SyncState::Failed { error, .. } => body = body.child(issue(error, cx)),
            SyncState::Preview(preview) | SyncState::Applying(preview) => {
                eligible = has_changes(preview);
                let errors = std::iter::once(&preview.repo)
                    .chain(&preview.skills)
                    .any(|s| s.status == Status::Error);
                body = body
                    .child(t(k::repoTitle))
                    .child(item_row(&preview.repo, cx))
                    .child(t_with(
                        k::skillsTitle,
                        &[("count", &preview.skills.len().to_string())],
                    ))
                    .children(preview.skills.iter().map(|item| item_row(item, cx)))
                    .children(errors.then(|| note(t(k::errorItemsWarning), true, cx)))
                    .children((!eligible && !errors).then(|| note(t(k::nothingToSync), false, cx)));
            }
            SyncState::Applied(result) => {
                if result.failed.is_empty() {
                    body = body.child(t_with(
                        k::applySuccess,
                        &[("skills", &result.synced_skills.len().to_string())],
                    ));
                } else {
                    body = body
                        .child(note(
                            t_with(
                                k::applyPartial,
                                &[("failed", &result.failed.len().to_string())],
                            ),
                            true,
                            cx,
                        ))
                        .children(
                            result
                                .failed
                                .iter()
                                .map(|f| note(f.label.clone().into(), true, cx)),
                        );
                }
            }
        }
        let previewing = matches!(state, SyncState::Previewing { .. });
        let applying = matches!(state, SyncState::Applying(_));
        let apply = model.clone();
        body.child(
            actions()
                .child(
                    Button::new("sync-preview", t(k::preview))
                        .loading(previewing)
                        .disabled(applying)
                        .on_click(move |_, _, cx| model.update(cx, |m, cx| m.open_sync(&id, cx))),
                )
                .child(
                    Button::new("sync-apply", t(k::apply))
                        .primary()
                        .loading(applying)
                        .disabled(!eligible || previewing)
                        .on_click(move |_, _, cx| apply.update(cx, |m, cx| m.apply_sync(cx))),
                ),
        )
    }
}
