use super::*;
use crate::i18n::keys::collection as messages;
use crate::models::collections::Change;
use crate::ui::{CommandBar, CommandItem, IconName, Toast};

impl Page {
    pub(super) fn commands(&self, cx: &Context<Self>) -> CommandBar {
        let model = self.model.read(cx);
        let disabled = self.choosing || model.busy || !model.live(cx);
        let page = cx.entity().downgrade();
        let mut bar = CommandBar::new("collection").item(
            CommandItem::new(
                "add",
                t(messages::addSkill),
                IconName::Plus,
                move |w, cx| {
                    let _ = page.update(cx, |page, cx| page.add(w, cx));
                },
            )
            .disabled(disabled || model.pane.data().is_none()),
        );
        for (key, label, icon, export) in [
            ("import", keys::common::import, IconName::FolderOpen, false),
            ("export", messages::export, IconName::ArrowUp, true),
        ] {
            let page = cx.entity().downgrade();
            bar = bar.item(
                CommandItem::new(key, t(label), icon, move |w, cx| {
                    let _ = page.update(cx, |page, cx| page.choose(export, w, cx));
                })
                .disabled(disabled || (export && model.pane.data().is_none())),
            );
        }
        bar
    }
    fn choose(&mut self, export: bool, w: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let binding = model.binding();
        let current = model.pane.id().map(str::to_owned);
        if self.choosing || model.busy || !model.live(cx) || (export && current.is_none()) {
            return;
        }
        self.choosing = true;
        cx.notify();
        let save = export
            .then(|| cx.prompt_for_new_path(std::path::Path::new("."), Some("collection.json")));
        let open = (!export).then(|| {
            cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(t(keys::common::import)),
            })
        });
        cx.spawn_in(w, async move |this, cx| {
            let selection = match (open, save) {
                (Some(prompt), _) => prompt
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .map(|paths| paths.and_then(|paths| paths.into_iter().next())),
                (_, Some(prompt)) => prompt.await.ok().and_then(Result::ok),
                _ => None,
            };
            let Ok(Some(task)) = this.update_in(cx, |this, w, cx| {
                this.choosing = false;
                cx.notify();
                let Some(path) = selection else {
                    Toast::error(t(keys::shell::operationFailed)).push(w, cx);
                    return None;
                };
                let path = path?;
                let change = if export {
                    Change::Export(current?, path)
                } else {
                    Change::Import(path)
                };
                this.model
                    .update(cx, |m, cx| m.submit(change, &binding, cx))
            }) else {
                return;
            };
            let outcome = task.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if this.model.read(cx).binding() != binding {
                    return;
                }
                if outcome.is_ok() {
                    Toast::success(t(if export {
                        messages::exported
                    } else {
                        messages::imported
                    }))
                    .push(w, cx);
                } else {
                    Toast::error(t(if export {
                        messages::fileWriteError
                    } else {
                        messages::fileReadError
                    }))
                    .push(w, cx);
                }
            });
        })
        .detach();
    }
}
