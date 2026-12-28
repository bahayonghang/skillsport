use super::*;
use crate::models::logs::recovery::{Action, Recovery};
use k::recovery as labels;

impl Page {
    pub(super) fn banner(&self, cx: &Context<Self>) -> Option<Div> {
        let state = self.recovery.read(cx);
        if state.rows.is_empty() && !state.failed && !state.loading {
            return None;
        }
        let info = if state.loading {
            t(labels::loading)
        } else if state.failed {
            t_with(
                labels::error,
                &[("error", &t(k::diagnostics::reasons::unavailable))],
            )
        } else {
            t_count(labels::summary, state.rows.len(), &[])
        };
        let model = self.recovery.clone();
        let page_focus = self.focus.clone();
        Some(
            row()
                .child(tagged(
                    "logs-recovery",
                    Button::new("recovery", t(labels::title)).on_click(move |_, w, cx| {
                        model.update(cx, |state, cx| state.select(0, cx));
                        let panel = cx.new(|cx| {
                            cx.observe(&model, |_, _, cx| cx.notify()).detach();
                            RecoveryPanel(model.clone(), cx.focus_handle())
                        });
                        let fallback = page_focus.clone();
                        Dialog::new("logs-recovery", t(labels::title))
                            .closable()
                            .dismiss_on_backdrop()
                            .body(panel)
                            .on_close(move |w, cx| w.focus(&fallback, cx))
                            .action(DialogAction::new("close", t(common::close), |_, _| {}))
                            .open(w, cx);
                    }),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_ellipsis()
                        .text_color(theme::tokens(cx).warning_text)
                        .child(info),
                ),
        )
    }
}
struct RecoveryPanel(Entity<Recovery>, FocusHandle);
impl Render for RecoveryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.0.read(cx);
        let button = |tag: &'static str, key: Key, action| {
            let model = self.0.clone();
            let focus = self.1.clone();
            tagged(
                tag,
                Button::new(tag, t(key))
                    .disabled(state.loading)
                    .on_click(move |_, w, cx| {
                        w.focus(&focus, cx);
                        model.update(cx, |s, cx| s.run(action, cx));
                    }),
            )
        };
        let mut body = column().child(button("logs-reload", common::refresh, Action::List));
        if state.loading {
            body = body.child(t(labels::loading));
        }
        if state.failed {
            body = body.child(t_with(
                labels::error,
                &[("error", &t(k::diagnostics::reasons::unavailable))],
            ));
        }
        if state.completed {
            body = body.child(tagged("logs-recovered", t(k::recoveryComplete)));
        }
        if let Some(item) = state.rows.get(state.index) {
            let model = self.0.clone();
            let choices = state.rows.iter().enumerate().map(|(i, item)| {
                let id = correlation_id(&item.operation_id).unwrap_or("—");
                format!("{} · {}", i + 1, id).into()
            });
            body = body
                .child(
                    ui::Select::new("pending", t(k::fields::operationId))
                        .options(choices)
                        .selected(Some(state.index))
                        .disabled(state.loading)
                        .on_change(move |i, _, cx| model.update(cx, |s, cx| s.select(i, cx))),
                )
                .child(button("logs-retry-pending", common::retry, Action::Retry));
            if item.operation_kind == "central_delete" && item.phase == "prepared" {
                body = body.child(button("logs-preview", labels::reconcile, Action::Preview));
            }
            if let Some(preview) = &state.preview {
                if preview.eligible {
                    body = body
                        .child(t_with(
                            labels::reconcileEligible,
                            &[
                                ("duplicates", &preview.duplicate_path_count.to_string()),
                                ("missing", &preview.missing_unowned_path_count.to_string()),
                            ],
                        ))
                        .child(button(
                            "logs-reconcile",
                            labels::reconcileConfirm,
                            Action::Reconcile,
                        ));
                } else {
                    body = body
                        .child(tagged("logs-blocked", t(labels::reconcileBlocked)))
                        .children(
                            preview
                                .blocker_codes
                                .iter()
                                .map(|code| div().child(detail::reason(code))),
                        );
                }
            }
        }
        body.id("recovery-body").track_focus(&self.1)
    }
}
