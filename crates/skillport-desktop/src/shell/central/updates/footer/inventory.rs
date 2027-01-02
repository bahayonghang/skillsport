//! Inventory action row: bucket actions, the selection note and Apply.
//!
//! Only the button group on the left may wrap. The note takes the space that
//! is left on Apply's row and truncates, so Apply never leaves the bar.

use super::*;
use crate::ui::KubaiIcon;
use crate::views::central::updates::{decision_count, mirror_request, selection_summary};
use gpui::Role;

fn selection_note(text: SharedString, failed: bool, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    let label = div()
        .truncate()
        .text_role(TextRole::Meta)
        .text_color(if failed { tokens.danger } else { tokens.muted })
        .child(text.clone());
    div()
        .flex()
        .flex_1()
        .justify_end()
        .min_w(size::UPDATE_SELECTION_NOTE_MIN_W)
        .child(
            ui::with_tooltip("update-selection-summary", text.clone(), label)
                .debug_selector(|| "update-selection-summary".into())
                .role(Role::Label)
                .aria_value(text)
                .min_w_0(),
        )
}

impl Center {
    pub(super) fn inventory_footer(
        &self,
        review: &Review,
        d: &Draft,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let locked = self.is_locked();
        let mut actions = Vec::new();
        if self.tab == Tab::Updates && !review.data.updatable.is_empty() {
            let n = d.updates.len();
            actions.push(self.toggle_selection(n, review.data.updatable.len(), cx));
            actions.push(tagged(
                "force-update",
                Button::new("force-update", count(u::forceUpdateSelected, n))
                    .warning_soft()
                    .icon(KubaiIcon::TriangleAlert)
                    .disabled(locked || n == 0)
                    .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Force, w, cx))),
            ));
        }
        if !review.repository && mirror_request(&self.scope).is_some() {
            actions.push(tagged(
                "force-mirror",
                Button::new("force-mirror", t(u::forceMirrorRepositories))
                    .warning_soft()
                    .icon(KubaiIcon::TriangleAlert)
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::PreviewMirror, w, cx))),
            ));
        }
        if can_clear_inventory(&self.opener, &self.scope, review) {
            actions.push(tagged(
                "clear-inventory",
                Button::new("clear-inventory", t(u::clearInventory))
                    .danger_ghost()
                    .icon(KubaiIcon::Trash)
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Clear, w, cx))),
            ));
        }

        let (n, summary, failed) = match d.decisions(review, false) {
            Ok(plan) => (decision_count(&plan), selection_summary(&plan), false),
            Err(e) => (0, t(e), true),
        };
        let mut row = line().w_full();
        if !actions.is_empty() {
            row = row.child(line().flex_wrap().children(actions));
        }
        row = row.child(selection_note(summary, failed, cx)).child(
            tagged(
                "apply-decisions",
                Button::new("apply-decisions", count(u::applySelected, n))
                    .primary()
                    .disabled(locked || n == 0)
                    .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Apply, w, cx))),
            )
            .flex_shrink_0(),
        );
        action_bar_container(cx).child(row).into_any_element()
    }
}
