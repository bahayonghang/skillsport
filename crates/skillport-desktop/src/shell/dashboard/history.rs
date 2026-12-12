use super::panels::{meter, Meter};
use super::*;
use crate::i18n::keys::{
    logs::status,
    skillsCli::{census, census::bucket},
};
use crate::views::dashboard::Census;
use skillport_core::services::skills_cli::SkillsCliSourceTypeBucket as Bucket;

fn source_name(source: Bucket) -> SharedString {
    t(match source {
        Bucket::Github => bucket::github,
        Bucket::Gitlab => bucket::gitlab,
        Bucket::Git => bucket::git,
        Bucket::Mintlify => bucket::mintlify,
        Bucket::Huggingface => bucket::huggingface,
        Bucket::Local => bucket::local,
        Bucket::WellKnown => bucket::wellKnown,
        Bucket::Unknown => bucket::unknown,
    })
}

fn log_badge(raw: &str) -> StatusChip {
    let (tone, key) = match raw {
        "succeeded" => (Tone::Success, status::succeeded),
        "failed" => (Tone::Danger, status::failed),
        "partial" => (Tone::Warning, status::partial),
        "interrupted" => (Tone::Warning, status::interrupted),
        "cancelled" => (Tone::Info, status::cancelled),
        "started" => (Tone::Info, status::started),
        _ => (Tone::Info, status::unknown),
    };
    StatusChip::new(tone, t(key))
}

impl DashboardPage {
    pub(super) fn logs(&self, data: &DashboardModel, cx: &Context<Self>) -> Div {
        let mut panel = card(cx).child(
            row()
                .justify_between()
                .child(title(t(k::recentLogs)))
                .child(action(
                    "dashboard-all-logs",
                    t(k::viewAllLogs),
                    Action::Navigate(Route::OperationLogs),
                    cx,
                )),
        );
        let Some(logs) = data.logs.data() else {
            return panel.child(self.notice(&data.logs, Section::Logs, cx));
        };
        if logs.entries.is_empty() {
            return panel.child(muted(t(k::noRecentLogs), cx));
        }
        panel = panel.child(muted(
            t_with(k::recentLogsDesc, &[("count", &logs.total.to_string())]),
            cx,
        ));
        panel.children(logs.entries.iter().map(|log| {
            let target = log.target_label.as_ref().unwrap_or(&log.target_kind);
            let id = format!("dashboard-log-{}", log.id);
            row()
                .debug_selector(move || id)
                .child(
                    stack()
                        .gap(spacing::XS)
                        .flex_1()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(log.summary.clone()),
                        )
                        .child(
                            muted(format!("{} · {target}", log.action), cx)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis(),
                        ),
                )
                .child(log_badge(&log.status))
                .child(muted(timestamp(&log.created_at, "%H:%M"), cx))
        }))
    }

    pub(super) fn census(&self, panel: &Panel<Census>, cx: &App) -> Div {
        let shell = card(cx)
            .debug_selector(|| "dashboard-census".into())
            .child(title(t(keys::skillsCli::dashboardHeading)));
        let Some(census) = panel.data() else {
            return shell.child(self.notice(panel, Section::Census, cx));
        };
        if census.installed == 0 {
            return shell.child(muted(t(census::empty), cx));
        }
        let (metrics, sources, platforms) = inventory_metrics(census, cx);
        shell
            .child(metrics)
            .child(self.pair(sources, div().min_w_0().child(platforms)))
    }
}

pub(in crate::shell) fn inventory_metrics(
    census: &Census,
    cx: &App,
) -> (impl IntoElement, Div, impl IntoElement) {
    let metrics = row()
        .id("inventory-kpis")
        .role(Role::Group)
        .aria_label(t(census::kpiAria))
        .flex_wrap()
        .gap(spacing::XL)
        .children(
            [
                (census::kpiInstalled, census.installed),
                (census::kpiLinked, census.linked),
                (census::kpiSourceKinds, census.sources.len()),
            ]
            .into_iter()
            .map(|(key, value)| {
                row()
                    .child(muted(t(key), cx))
                    .child(div().text_role(TextRole::Title).child(value.to_string()))
            }),
        );
    let sources = stack()
        .debug_selector(|| "cli-source-stats".into())
        .child(title(t(census::sourceHeading)))
        .children(
            census
                .sources
                .iter()
                .enumerate()
                .map(|(i, (bucket, count))| {
                    meter(
                        ("source", i),
                        source_name(*bucket),
                        *count,
                        census.installed,
                        Meter::Share,
                        cx,
                    )
                }),
        );
    let max = census
        .platforms
        .iter()
        .map(|(_, count)| *count)
        .max()
        .unwrap_or(1);
    let platforms = stack()
        .debug_selector(|| "cli-platform-stats".into())
        .id("inventory-platforms")
        .role(Role::Group)
        .aria_label(t_with(
            census::platformAria,
            &[("count", &census.platforms.len().to_string())],
        ))
        .child(title(t(census::platformHeading)))
        .children(
            census
                .platforms
                .iter()
                .enumerate()
                .map(|(i, (name, count))| {
                    meter(
                        ("platform", i),
                        name.clone().into(),
                        *count,
                        max,
                        Meter::Count,
                        cx,
                    )
                }),
        );

    (metrics, sources, platforms)
}
