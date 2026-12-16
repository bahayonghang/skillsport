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
    pub(super) fn logs(
        &self,
        data: &DashboardModel,
        cache: &DashboardRenderCache,
        cx: &Context<Self>,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let panel = panel_card(cx)
            .debug_selector(|| "dashboard-logs-panel".into())
            .child(panel_header(
                t(k::recentLogs),
                cache.logs_desc.clone(),
                Some(header_link(
                    "dashboard-all-logs",
                    t(k::viewAllLogs),
                    Action::Navigate(Route::OperationLogs),
                    cx,
                )),
                cx,
            ));
        if data.logs.data().is_none() {
            return panel.child(panel_body().child(self.notice(&data.logs, Section::Logs, cx)));
        }
        if cache.log_rows.is_empty() {
            return panel
                .child(panel_body().child(panel_well(cx).child(muted(t(k::noRecentLogs), cx))));
        }
        let list = panel_well(cx).p_0().gap_0().overflow_hidden().children(
            cache.log_rows.iter().enumerate().map(|(index, log)| {
                let selector = log.id.clone();
                let mut item = row()
                    .debug_selector(move || selector.to_string())
                    .px(spacing::MD)
                    .py(spacing::SM)
                    .gap(spacing::MD);
                if index > 0 {
                    item = item.border_t_1().border_color(tokens.divider);
                }
                item.child(
                    stack()
                        .gap(spacing::XS)
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .semibold()
                                .text_color(tokens.ink)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(log.summary.clone()),
                        )
                        .child(
                            row()
                                .gap(spacing::SM)
                                .child(
                                    div()
                                        .text_role(TextRole::Code)
                                        .text_color(tokens.muted)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(log.action.clone()),
                                )
                                .child(muted("·", cx))
                                .child(
                                    muted(log.target_name.clone(), cx)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis(),
                                ),
                        ),
                )
                .child(log_badge(&log.status))
                .child(
                    muted(log.time.clone(), cx)
                        .min_w(geo::TIME_MIN_W)
                        .text_right(),
                )
            }),
        );
        panel.child(panel_body().child(list))
    }

    pub(super) fn census(&self, panel: &Panel<Census>, cx: &Context<Self>) -> Div {
        let shell = panel_card(cx)
            .debug_selector(|| "dashboard-census".into())
            .child(panel_header(
                t(keys::skillsCli::dashboardHeading),
                Some(t(keys::skillsCli::subtitle)),
                Some(header_link(
                    "dashboard-census-open",
                    t(keys::sidebar::skillsCli),
                    Action::Navigate(Route::SkillsCli),
                    cx,
                )),
                cx,
            ));
        let Some(census) = panel.data() else {
            return shell.child(panel_body().child(self.notice(panel, Section::Census, cx)));
        };
        if census.installed == 0 {
            return shell
                .child(panel_body().child(panel_well(cx).child(muted(t(census::empty), cx))));
        }
        let (metrics, sources, platforms) = inventory_metrics(census, cx);
        shell.child(
            panel_body()
                .child(metrics)
                .child(self.pair_equal(sources, div().min_w_0().child(platforms))),
        )
    }
}

pub(in crate::shell) fn inventory_metrics(
    census: &Census,
    cx: &App,
) -> (impl IntoElement, Div, impl IntoElement) {
    let tokens = theme::tokens(cx);
    let metrics = row()
        .id("inventory-kpis")
        .role(Role::Group)
        .aria_label(t(census::kpiAria))
        .flex_wrap()
        .gap(spacing::MD)
        .children(
            [
                (census::kpiInstalled, census.installed),
                (census::kpiLinked, census.linked),
                (census::kpiSourceKinds, census.sources.len()),
            ]
            .into_iter()
            .map(|(key, value)| {
                panel_well(cx)
                    .flex_1()
                    .gap(spacing::XS)
                    .child(muted(t(key), cx))
                    .child(
                        div()
                            .text_role(TextRole::Display)
                            .text_color(tokens.ink)
                            .child(value.to_string()),
                    )
            }),
        );
    let sources = panel_well(cx)
        .debug_selector(|| "cli-source-stats".into())
        .gap(spacing::SM)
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
    let platforms = panel_well(cx)
        .debug_selector(|| "cli-platform-stats".into())
        .id("inventory-platforms")
        .role(Role::Group)
        .aria_label(t_with(
            census::platformAria,
            &[("count", &census.platforms.len().to_string())],
        ))
        .gap(spacing::SM)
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
