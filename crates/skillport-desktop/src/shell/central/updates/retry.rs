//! 只有报告里的不透明引用可发起重试。清单选择和错误展示文本不参与授权。
use super::*;
use crate::ui::KubaiIcon;
use skillport_core::services::central_updates::inventory::{
    RecoveryAction, RetryWrites, UpdateCenterJobKind as Kind,
};

pub(super) const OVERWRITE: &str = "retry-overwrite";
type Key = (u128, usize);
fn key(r: &WriteReference) -> Key {
    (r.request().as_u128(), r.index())
}

#[derive(Default)]
pub(super) struct State {
    selected: HashSet<Key>,
    pub(super) running: bool,
    pub(super) earlier: usize,
}

impl Center {
    pub(super) fn accept_write_report(&mut self, report: &Report) {
        let retry = std::mem::take(&mut self.retry.running);
        let mut next = self
            .session
            .accept(report, &self.library.target, self.epoch, retry);
        let latest = next.failures.len();
        // 已处理项由核心撤销，未选和取消时尚未开始的项仍持有原引用。
        if let Some(old) = self.report.take().filter(|_| retry) {
            next.failures.extend(old.failures.into_iter().filter(|f| {
                f.reference
                    .as_ref()
                    .is_none_or(|r| r.is_current(&self.library.target, self.epoch))
            }));
        }
        self.retry.earlier = next.failures.len() - latest;
        self.retry.selected.clear();
        self.inline_rows = None;
        self.report = Some(next);
    }

    fn retry_ready(&self, cx: &App) -> bool {
        let model = self.central.read(cx);
        !self.is_locked()
            && self.pending.is_none()
            && !model.mutating()
            && model.target_epoch() == self.epoch
    }

    fn available(&self, r: &WriteReference) -> bool {
        r.is_current(&self.library.target, self.epoch) && r.can_retry()
    }

    fn retry_ref(&self, id: Key) -> Option<&WriteReference> {
        self.report
            .as_ref()?
            .failures
            .iter()
            .filter_map(|f| f.reference.as_ref())
            .find(|r| key(r) == id && self.available(r))
    }

    pub(super) fn retry_action(
        &self,
        index: usize,
        r: &WriteReference,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if !self.available(r) || self.is_locked() {
            return None;
        }
        let id = key(r);
        let label = match r.action() {
            RecoveryAction::ResumeCopies => u::retryCopies,
            RecoveryAction::FinishCleanup => u::retryCleanup,
            _ if r.kind() == Kind::ForceUpdate => u::retryOverwrite,
            RecoveryAction::Recover => u::retryRecovery,
            _ => u::retryWrite,
        };
        Some(
            div()
                .debug_selector(move || format!("retry-write-{index}"))
                .child(
                    Button::new(("retry-write", index), t(label))
                        .accent_soft()
                        .icon(KubaiIcon::RotateCw)
                        .disabled(!self.retry_ready(cx))
                        .on_click(cx.listener(move |m, _, w, cx| m.retry_one(id, w, cx))),
                ),
        )
    }

    fn retry_one(&mut self, id: Key, w: &mut Window, cx: &mut Context<Self>) {
        if !self.retry_ready(cx) {
            return;
        }
        let Some(r) = self.retry_ref(id) else { return };
        if r.kind() == Kind::Apply {
            self.submit_retry(RetryWrites::Apply(vec![r.clone()]), w, cx);
            return;
        }
        let impact = match r.action() {
            RecoveryAction::ResumeCopies => u::retryCopiesImpact,
            RecoveryAction::FinishCleanup => u::retryCleanupImpact,
            _ if r.refresh_copies() => u::overwriteWithCopies,
            _ => u::overwriteOnly,
        };
        let text = t_with(
            impact,
            &[
                ("skill", r.skill()),
                ("source", r.repository_key().unwrap_or(r.repository())),
            ],
        );
        let view = cx.weak_entity();
        let title = match r.action() {
            RecoveryAction::ResumeCopies => u::retryCopies,
            RecoveryAction::FinishCleanup => u::retryCleanup,
            _ => u::retryOverwrite,
        };
        Dialog::new(OVERWRITE, t(title))
            .alert(true)
            .closable()
            .text(text)
            .action(DialogAction::cancel())
            .action(
                DialogAction::new(
                    "confirm-retry-overwrite",
                    t(u::confirmRetry),
                    move |w, cx| {
                        view.update(cx, |m, cx| {
                            if let Some(r) = m.retry_ref(id) {
                                m.submit_retry(RetryWrites::ConfirmOverwrite(r.clone()), w, cx);
                            }
                        })
                        .ok();
                    },
                )
                .destructive(),
            )
            .open(w, cx);
    }

    fn submit_retry(&mut self, selection: RetryWrites, w: &mut Window, cx: &mut Context<Self>) {
        if self.retry_ready(cx) {
            self.run(Command::RetryWrites(selection), w, cx);
        }
    }

    pub(super) fn retry_controls(&self, index: usize, cx: &Context<Self>) -> Option<Div> {
        let r = self
            .report
            .as_ref()?
            .failures
            .get(index)?
            .reference
            .as_ref()?;
        let action = self.retry_action(index, r, cx);
        let inspect = self.can_inspect_holders(r);
        if action.is_none() && !inspect {
            return None;
        }
        let mut controls = line().flex_wrap();
        if action.is_some() && r.kind() == Kind::Apply {
            let id = key(r);
            let view = cx.weak_entity();
            let check =
                ui::Checkbox::new(("retry-select", index), self.retry.selected.contains(&id))
                    .label(t(u::selectRetry))
                    .disabled(!self.retry_ready(cx))
                    .on_change(move |on, _, cx| {
                        view.update(cx, |m, cx| {
                            if !m.retry_ready(cx) || m.retry_ref(id).is_none() {
                                return;
                            }
                            if on {
                                m.retry.selected.insert(id);
                            } else {
                                m.retry.selected.remove(&id);
                            }
                            cx.notify();
                        })
                        .ok();
                    });
            controls = controls.child(
                div()
                    .debug_selector(move || format!("retry-select-{index}"))
                    .child(check),
            );
        }
        controls = controls.children(action);
        if !inspect {
            return Some(controls);
        }
        Some(
            stack()
                .gap(spacing::XS)
                .child(controls.child(self.holder_button(index, r, cx)))
                .children(self.holder_details(index, r, cx)),
        )
    }

    fn retry_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.retry_ready(cx) {
            return;
        }
        let Some(report) = &self.report else { return };
        let selected: Vec<_> = report
            .failures
            .iter()
            .filter_map(|f| f.reference.as_ref())
            .filter(|r| {
                r.kind() == Kind::Apply
                    && self.available(r)
                    && self.retry.selected.contains(&key(r))
            })
            .cloned()
            .collect();
        if !selected.is_empty() {
            self.submit_retry(RetryWrites::Apply(selected), w, cx);
        }
    }

    pub(super) fn retry_batch(&self, report: &Report, cx: &Context<Self>) -> Option<Div> {
        if self.is_locked() || (report.failures.is_empty() && report.batch_failures.is_empty()) {
            return None;
        }
        if report.kind == Some(Kind::ForceMirror)
            && crate::views::central::updates::mirror_request(&self.scope).is_some()
        {
            return Some(tagged(
                "retry-mirror",
                Button::new("retry-mirror", t(u::retryMirror))
                    .warning_soft()
                    .icon(KubaiIcon::RotateCw)
                    .disabled(!self.retry_ready(cx))
                    .on_click(cx.listener(|m, _, w, cx| {
                        if m.retry_ready(cx) {
                            m.run(Command::PreviewMirror, w, cx);
                        }
                    })),
            ));
        }
        if !self.expanded
            || !report
                .failures
                .iter()
                .filter_map(|f| f.reference.as_ref())
                .any(|r| r.kind() == Kind::Apply && self.available(r))
        {
            return None;
        }
        Some(tagged(
            "retry-selected",
            Button::new(
                "retry-selected",
                count(u::retrySelected, self.retry.selected.len()),
            )
            .accent_soft()
            .icon(KubaiIcon::RotateCw)
            .disabled(self.retry.selected.is_empty() || !self.retry_ready(cx))
            .on_click(cx.listener(|m, _, w, cx| m.retry_selected(w, cx))),
        ))
    }
}
