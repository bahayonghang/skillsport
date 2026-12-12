use super::*;
use crate::i18n::keys::dashboard::{activity, queue, readiness, topTags};

#[test]
fn inventory_descriptions_include_zero_large_counts_and_source_shares() {
    let label = SharedString::from("A very long platform name");
    let (_, zero) = Meter::Count.describe(&label, 0, 0);
    assert!(zero.contains(&*label) && zero.ends_with('0'));
    let (value, title) = Meter::Share.describe(&label, 10_000, 15_000);
    assert_eq!(value, "10000");
    assert!(title.contains(&value) && title.contains("67%"));
}

pub(super) enum Meter {
    Percent,
    Count,
    Share,
}

impl Meter {
    fn describe(&self, label: &str, n: usize, max: usize) -> (String, SharedString) {
        use keys::skillsCli::census;
        let value = if matches!(self, Self::Percent) {
            format!("{n}%")
        } else {
            n.to_string()
        };
        let title = if matches!(self, Self::Share) {
            let share = (100. * n as f64 / max.max(1) as f64).round();
            t_with(
                census::donutTitle,
                &[
                    ("label", label),
                    ("count", &value),
                    ("percent", &share.to_string()),
                ],
            )
        } else {
            t_with(census::barTitle, &[("label", label), ("count", &value)])
        };
        (value, title)
    }
}

/// Identical non-interactive meter scale across a panel, with an explicit
/// text value. The plot itself stays opaque over both window materials.
pub(super) fn meter(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    n: usize,
    max: usize,
    meter: Meter,
    cx: &App,
) -> gpui::Stateful<Div> {
    let (value, title) = meter.describe(&label, n, max);
    row()
        .id(id)
        .role(Role::Image)
        .aria_label(title.clone())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(ui::with_tooltip(
                    "hint",
                    title,
                    div().overflow_hidden().text_ellipsis().child(label),
                )),
        )
        .child(track(n, max, cx))
        .child(div().min_w(size::CONTROL_H).text_right().child(value))
}

pub(super) fn track(n: usize, max: usize, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .flex_1()
        .h(size::PROGRESS_H)
        .rounded(radius::PILL)
        .overflow_hidden()
        .bg(tokens.pressed.over(tokens.chart_canvas()))
        .child(
            div()
                .h_full()
                .w(gpui::relative(n as f32 / max.max(1) as f32))
                .bg(tokens.accent),
        )
}

impl DashboardPage {
    pub(super) fn queue(&self, view: &Overview, cx: &Context<Self>) -> Div {
        let mut entries = Vec::new();
        for (queue, count) in view.queues {
            let (id, label, description) = match queue {
                Queue::Updates => ("dashboard-updates", queue::updates, queue::updatesDesc),
                Queue::Review => ("dashboard-review", queue::aiReviews, queue::aiReviewsDesc),
                Queue::Uncategorized => (
                    "dashboard-uncategorized",
                    queue::uncategorized,
                    queue::uncategorizedDesc,
                ),
                Queue::Unassigned => (
                    "dashboard-unassigned",
                    queue::unassigned,
                    queue::unassignedDesc,
                ),
            };
            let page = cx.entity();
            let text = t(label);
            let button = Button::new(id, text.clone())
                .full_width()
                .accessible_name(format!("{text}, {count}"))
                .trailing(ui::Badge::count(count))
                .on_click(move |_, _, cx| page.update(cx, |_, cx| cx.emit(Action::Queue(queue))));
            let hint = t(description);
            entries.push(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(move || id.into())
                    .child(ui::with_tooltip(
                        SharedString::from(format!("{id}-hint")),
                        hint,
                        button,
                    )),
            );
        }
        let mut panel = card(cx).child(title(t(k::workQueues)));
        let columns = if self.wide { 4 } else { 2 };
        while !entries.is_empty() {
            panel = panel.child(row().children(entries.drain(..columns)));
        }
        if let Some((done, total)) = self.job {
            let label = t_with(
                k::jobProgress,
                &[
                    ("completed", &done.to_string()),
                    ("total", &total.to_string()),
                ],
            );
            panel = panel.child(
                row()
                    .debug_selector(move || format!("dashboard-job-{done}-{total}"))
                    .child(t(k::activeJobs))
                    .child(div().flex_1().child(ui::ProgressBar::new(
                        "dashboard-job",
                        done as f32 / total.max(1) as f32,
                        label.clone(),
                    )))
                    .child(label),
            );
        }
        panel
    }

    pub(super) fn health(&self, view: &Overview, cx: &App) -> Div {
        use readiness::factors as f;
        let (tone, status) = match view.status() {
            Health::Ready => (Tone::Success, readiness::status::ready),
            Health::Review => (Tone::Warning, readiness::status::review),
            Health::Triage => (Tone::Danger, readiness::status::triage),
        };
        let score = view.score;
        card(cx)
            .child(
                row()
                    .justify_between()
                    .child(title(t(readiness::label)))
                    .child(StatusChip::new(tone, t(status))),
            )
            .child(
                row()
                    .debug_selector(move || format!("dashboard-readiness-{score}"))
                    .child(div().text_role(TextRole::Display).child(score.to_string()))
                    .child(muted(t(readiness::scoreHint), cx)),
            )
            .children(
                [f::categorized, f::described, f::sourced, f::installHealth]
                    .into_iter()
                    .zip(view.factors)
                    .enumerate()
                    .map(|(i, (key, n))| {
                        meter(("factor", i), t(key), n as usize, 100, Meter::Percent, cx)
                    }),
            )
    }

    pub(super) fn tags(&self, data: &DashboardModel, cx: &App) -> Div {
        let panel = card(cx).child(title(t(topTags::title)));
        let Some(tags) = data.tags.data() else {
            return panel.child(self.notice(&data.tags, Section::Tags, cx));
        };
        if tags.is_empty() {
            return panel.child(muted(t(topTags::empty), cx));
        }
        let max = tags.iter().map(|tag| tag.count).max().unwrap_or_default() as usize;
        panel.children(tags.iter().map(|tag| {
            let id = format!("dashboard-tag-{}", tag.id);
            meter(
                SharedString::from(id.clone()),
                tag.name.clone().into(),
                tag.count as usize,
                max,
                Meter::Count,
                cx,
            )
            .debug_selector(move || id)
        }))
    }

    pub(super) fn activity(&self, data: &DashboardModel, cx: &Context<Self>) -> Div {
        let panel = card(cx).child(
            row()
                .justify_between()
                .child(title(t(activity::title)))
                .child(action(
                    "dashboard-activity-logs",
                    t(activity::logs),
                    Action::Navigate(Route::OperationLogs),
                    cx,
                )),
        );
        let Some(days) = data.daily.data() else {
            return panel.child(self.notice(&data.daily, Section::Activity, cx));
        };
        let (Some(first), Some(last)) = (days.first(), days.last()) else {
            return panel.child(muted(t(activity::empty), cx));
        };
        let today = chrono::Local::now().date_naive().to_string();
        let total = days
            .iter()
            .map(|day| u64::from(day.count))
            .sum::<u64>()
            .to_string();
        let description = t_with(
            activity::chartAria,
            &[("total", &total), ("days", &days.len().to_string())],
        );
        let points = days
            .iter()
            .map(|day| {
                let label = t_with(
                    activity::barTitle,
                    &[("date", &day.date), ("count", &day.count.to_string())],
                );
                (day.date.clone(), day.count, label)
            })
            .collect();
        let last_label = if last.date == today {
            format!("{} · {}", t(keys::logs::groups::today), last.count)
        } else {
            last.date.clone()
        };
        panel
            .child(row().child(total).child(muted(t(activity::ops), cx)))
            .child(
                div()
                    .debug_selector(|| "dashboard-activity-plot".into())
                    .child(ui::activity_chart(points, description, cx)),
            )
            .child(
                row()
                    .justify_between()
                    .child(muted(first.date.clone(), cx))
                    .child(muted(last_label, cx)),
            )
    }
}
