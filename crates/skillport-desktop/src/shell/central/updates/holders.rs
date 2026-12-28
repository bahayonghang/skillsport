use super::*;
use skillport_core::services::central_updates::inventory::{HolderArea, HolderStatus};
use u::holders as labels;

impl Center {
    pub(super) fn clear_holders(&mut self, cx: &mut Context<Self>) {
        if self.holders.read(cx).active() {
            self.holders.update(cx, |model, cx| model.clear(cx));
            self.inline_rows = None;
        }
    }

    pub(super) fn can_inspect_holders(&self, reference: &WriteReference) -> bool {
        self.local
            && !self.is_locked()
            && self.pending.is_none()
            && reference.can_inspect_holders(self.epoch)
    }

    fn inspect(&mut self, index: usize, reference: &WriteReference, cx: &mut Context<Self>) {
        let original = self
            .report
            .as_ref()
            .and_then(|report| report.failures.get(index))
            .and_then(|failure| failure.reference.as_ref());
        if self.can_inspect_holders(reference)
            && original.is_some_and(|item| {
                item.request() == reference.request() && item.index() == reference.index()
            })
        {
            self.holders.update(cx, |model, cx| {
                model.inspect(&self.central, reference.clone(), cx)
            });
        }
    }

    pub(super) fn holder_button(
        &self,
        index: usize,
        reference: &WriteReference,
        cx: &Context<Self>,
    ) -> Div {
        let expanded = self.holders.read(cx).showing(reference);
        let item = reference.clone();
        let label = if expanded {
            labels::collapse
        } else {
            labels::view
        };
        div()
            .debug_selector(move || format!("view-holders-{index}"))
            .child(
                Button::new(("view-holders", index), t(label))
                    .ghost()
                    .expanded(expanded)
                    .on_click(cx.listener(move |center, _, _, cx| {
                        if expanded {
                            center.clear_holders(cx);
                        } else {
                            center.inspect(index, &item, cx);
                        }
                    })),
            )
    }

    pub(super) fn holder_details(
        &self,
        index: usize,
        reference: &WriteReference,
        cx: &Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let model = self.holders.read(cx);
        if !model.showing(reference) {
            return None;
        }
        let result = model.result();
        let (key, selector) = match result.map(|r| r.status) {
            None => (labels::checking, "holders-checking"),
            Some(HolderStatus::Complete) if result.is_some_and(|r| r.entries.is_empty()) => {
                (labels::empty, "holders-empty")
            }
            Some(HolderStatus::Complete) => (labels::found, "holders-found"),
            Some(HolderStatus::Partial) => (labels::partial, "holders-partial"),
            Some(HolderStatus::Restricted) => (labels::restricted, "holders-restricted"),
            Some(HolderStatus::Unsupported) => (labels::unsupported, "holders-unsupported"),
            Some(HolderStatus::TimedOut) => (labels::timeout, "holders-timeout"),
            Some(HolderStatus::Cancelled) => (labels::cancelled, "holders-cancelled"),
            Some(HolderStatus::Expired) => (labels::expired, "holders-expired"),
        };
        let action = if result.is_some() {
            let item = reference.clone();
            tagged(
                "recheck-holders",
                Button::new("recheck-holders", t(labels::again))
                    .ghost()
                    .on_click(cx.listener(move |m, _, _, cx| m.inspect(index, &item, cx))),
            )
        } else {
            tagged(
                "stop-holders",
                Button::new("stop-holders", t(labels::stop))
                    .ghost()
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.holders.update(cx, |model, cx| model.cancel(cx))
                    })),
            )
        };
        let message = t(key);
        let status = div()
            .id(selector)
            .debug_selector(move || selector.into())
            .role(Role::Label)
            .aria_value(message.clone())
            .text_role(TextRole::Meta)
            .text_color(theme::tokens(cx).muted)
            .min_w_0()
            .flex_1()
            .child(message);
        let mut panel = stack()
            .gap(spacing::XS)
            .child(line().child(status).child(action));
        if let Some(result) = result {
            for (i, entry) in result.entries.iter().enumerate() {
                let area = t(match entry.area {
                    HolderArea::Current => labels::current,
                    HolderArea::Staging => labels::staging,
                    HolderArea::Backup => labels::backup,
                });
                let label = t_with(
                    labels::entry,
                    &[
                        ("program", &entry.program),
                        ("pid", &entry.pid.to_string()),
                        ("area", &area),
                        ("location", &entry.location),
                    ],
                );
                panel = panel.child(
                    div()
                        .id(SharedString::from(format!("holder-entry-{i}")))
                        .debug_selector(move || format!("holder-entry-{i}"))
                        .role(Role::Label)
                        .aria_value(label.clone())
                        .text_role(TextRole::Body)
                        .text_color(theme::tokens(cx).ink)
                        .min_w_0()
                        .w_full()
                        .child(label),
                );
            }
        }
        // 对加载、结果和收起前的最后一帧使用同一排除边界。
        Some(ui::sensitive_content(panel))
    }
}
