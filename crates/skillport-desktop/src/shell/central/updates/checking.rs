//! Progress of a running check: the count and bar on top, one status row per
//! repository below. The scope and count lines stay short enough for six rows
//! in the compact frame.

use super::*;
use crate::models::central::progress::{RepositoryProgress, RepositoryStatus};
use mode::progress as p;

fn row(i: usize, repository: &RepositoryProgress, cx: &App) -> gpui::AnyElement {
    let tokens = theme::tokens(cx);
    let (label, tone, icon) = match repository.status {
        RepositoryStatus::Checking => (p::status::checking, tokens.muted, None),
        RepositoryStatus::Failed => (p::status::failed, tokens.danger, Some(IconName::CircleX)),
        RepositoryStatus::Completed => (
            p::status::completed,
            tokens.accent_text,
            Some(IconName::CircleCheck),
        ),
    };
    let label = t(label);
    let icon = match icon {
        Some(icon) => ui::Icon::new(icon).size(size::SPINNER).into_any_element(),
        None => ui::Spinner::new().into_any_element(),
    };
    div()
        .id(SharedString::from(format!("check-row-{i}")))
        .debug_selector(move || format!("check-row-{i}"))
        .role(Role::ListItem)
        .aria_label(t_with(
            p::repositoryStatus,
            &[("repository", &repository.name), ("status", &label)],
        ))
        .flex()
        .items_center()
        .gap(spacing::SM)
        .w_full()
        .h(size::UPDATE_PROGRESS_ROW_H)
        .border_b_1()
        .border_color(tokens.divider)
        .text_color(tone)
        .child(div().flex_shrink_0().child(icon))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(tokens.ink)
                .child(repository.name.clone()),
        )
        .child(
            div()
                .debug_selector(move || format!("check-row-{i}-status"))
                .flex_shrink_0()
                .text_role(TextRole::Meta)
                .child(label),
        )
        .into_any_element()
}

impl Center {
    /// `None` unless a refresh or a retry is running.
    pub(super) fn checking_frame(&mut self, cx: &mut Context<Self>) -> Option<BodyFrame> {
        let central = self.central.read(cx);
        let current = central.tasks().inventory()?;
        let mut top = vec![div()
            .truncate()
            .child(self.scope_label())
            .into_any_element()];
        let mut status = line().justify_between().w_full();
        if current.total > 0 {
            let args = [
                ("completed", current.completed.to_string()),
                ("total", current.total.to_string()),
            ];
            let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
            let label = t_with(p::checking, &args);
            let failed = current.failed();
            let (completed, total) = (current.completed, current.total);
            status = status.child(
                line()
                    .debug_selector(move || format!("check-count:{completed}/{total}"))
                    .child(div().min_w_0().truncate().child(label))
                    .children((failed > 0).then(|| {
                        div()
                            .debug_selector(move || format!("check-failed-count:{failed}"))
                            .flex_shrink_0()
                            .text_color(theme::tokens(cx).danger)
                            .child(count(p::failedCount, failed))
                    })),
            );
            if current.finalizing {
                status = status.child(note(t(p::finalizing), cx).flex_shrink_0());
            }
            top.push(status.into_any_element());
            top.push(
                ui::ProgressBar::new(
                    "inventory-progress",
                    current.completed as f32 / current.total as f32,
                    t_with(p::aria, &args),
                )
                .into_any_element(),
            );
        } else {
            let label = if current.finalizing {
                p::finalizing
            } else {
                p::preparing
            };
            top.push(status.child(t(label)).into_any_element());
        }

        let len = current.rows().len();
        if len == 0 {
            return Some(BodyFrame {
                top,
                middle: div().flex_1().min_h_0().into_any_element(),
            });
        }
        let sizes = self.check_rows.sizes(len);
        let list = ui::virtual_list(cx.entity(), "check-rows", sizes, |m, range, _, cx| {
            let central = m.central.read(cx);
            let rows = central.tasks().inventory().map(|i| i.rows());
            let rows = rows.unwrap_or_default();
            range
                .filter_map(|i| Some(row(i, rows.get(i)?, cx)))
                .collect()
        })
        .track_scroll(&self.check_scroll)
        .size_full();
        Some(BodyFrame {
            top,
            middle: list::list_region("check-list", list, cx).into_any_element(),
        })
    }
}
