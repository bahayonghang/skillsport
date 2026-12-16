use super::*;
use skillport_core::ipc_error::IpcError;
use std::collections::{BTreeMap, BTreeSet};

impl Manage {
    pub(super) fn preview_delete(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        let work = self
            .central
            .read(cx)
            .preview_delete(&self.library.target, self.ids(), cx);
        self.preview = Some(cx.spawn_in(w, async move |this, cx| {
            let result = work.await;
            this.update_in(cx, |m, w, cx| {
                m.preview = None;
                match result {
                    Ok(preview) => m.form = Form::Delete(Delete::default(), Some(preview)),
                    Err(e) => {
                        let message = t_with(
                            c::batchDeletePreviewError,
                            &[("error", &i18n::format_backend_error(&e))],
                        );
                        Toast::error(message.clone()).push(w, cx);
                        m.error = Some(message);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn delete(&mut self, force: bool, cx: &mut Context<Self>) {
        if let Form::Delete(form, Some(preview)) = &mut self.form {
            if force && !form.armed {
                form.armed = true;
                cx.notify();
                return;
            }
            let requests = form.requests(&preview.previews, force);
            form.armed = false;
            if !requests.is_empty() {
                self.submit(Change::Delete(requests), cx);
            }
        }
    }

    pub(super) fn force_button(&self, cx: &Context<Self>) -> Option<Button> {
        let Form::Delete(form, Some(preview)) = &self.form else {
            return None;
        };
        let allowed = preview.previews.iter().any(|item| {
            item.pending_recovery
                .as_ref()
                .is_some_and(|r| r.force_delete_eligible)
        });
        allowed.then(|| {
            Button::new(
                "force-delete",
                t(if form.armed {
                    keys::common::confirm
                } else {
                    c::forceDeleteSkill
                }),
            )
            .destructive()
            .disabled(self.locked.get() || self.report.is_some())
            .on_click(cx.listener(|m, _, _, cx| m.delete(true, cx)))
        })
    }

    pub(super) fn render_delete(
        &self,
        form: &Delete,
        preview: Option<&BatchDeleteCentralSkillPreviewResult>,
        cx: &Context<Self>,
    ) -> Div {
        let Some(preview) = preview else {
            if self.preview.is_some() {
                return stack().child(t(c::batchDeletePreviewLoading));
            }
            return stack().child(
                Button::new("retry-delete", t(keys::common::retry))
                    .on_click(cx.listener(|m, _, w, cx| m.preview_delete(w, cx))),
            );
        };
        let mut body = stack()
            .child(t(c::batchDeleteDesc))
            .child(count(c::batchDeleteCentralRequired, preview.previews.len()));
        let mut auto = BTreeSet::new();
        let mut copies = BTreeMap::<&str, usize>::new();
        for item in &preview.previews {
            auto.extend(item.auto_removed_agent_ids.iter().map(String::as_str));
            for copy in &item.copy_installations {
                *copies.entry(&copy.agent_id).or_default() += 1;
            }
            if let Some(pending) = &item.pending_recovery {
                let message = i18n::format_backend_error(&IpcError::from(format!(
                    "{}:",
                    pending
                        .error_code
                        .as_deref()
                        .unwrap_or("central_operation.delete_restore_collision")
                )));
                body = body.child(note(format!("{}  {message}", item.skill_name), cx));
                if !pending.force_delete_eligible {
                    body = body.child(t(c::forceDeleteBlocked));
                }
            }
        }
        if form.armed {
            body = body.child(
                div()
                    .text_color(theme::tokens(cx).danger)
                    .child(t(c::forceDeleteHint)),
            );
        }
        if !auto.is_empty() {
            body = body.child(t_with(
                c::batchDeleteAutoCleanup,
                &[(
                    "platforms",
                    &auto.into_iter().collect::<Vec<_>>().join(", "),
                )],
            ));
        }
        if !copies.is_empty() {
            body = body.child(t(c::batchDeletePlatformCopies));
        }
        for (i, (id, total)) in copies.into_iter().enumerate() {
            let agent = id.to_owned();
            let label = t_with(c::batchDeletePlatformCopyLabel, &[("platform", id)]);
            let selector = format!("remove-copy-{agent}");
            let view = cx.weak_entity();
            let check = Checkbox::new(("delete-copy", i), form.copies.contains(id))
                .label(label)
                .disabled(self.locked.get() || self.report.is_some())
                .on_change(move |on, _, cx| {
                    view.update(cx, |m, cx| {
                        if let Form::Delete(form, _) = &mut m.form {
                            form.armed = false;
                            if on {
                                form.copies.insert(agent.clone());
                            } else {
                                form.copies.remove(&agent);
                            }
                            cx.notify();
                        }
                    })
                    .ok();
                });
            body = body.child(
                line()
                    .child(div().debug_selector(move || selector).child(check))
                    .child(note(count(c::batchDeletePlatformCopyCount, total), cx)),
            );
        }
        if !preview.failed.is_empty() {
            body = body.child(t(c::batchDeletePreviewFailures));
            for item in preview.failed.iter().take(10) {
                let error = IpcError::from(format!(
                    "{}:",
                    item.error_code.as_deref().unwrap_or_default()
                ));
                body = body.child(note(
                    format!("{}  {}", item.skill_id, i18n::format_backend_error(&error)),
                    cx,
                ));
            }
        }
        body
    }
}
