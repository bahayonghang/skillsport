use gpui::SharedString;

use crate::i18n::{
    self,
    keys::{self, dashboard as k},
    t, t_with, Language,
};
use crate::models::dashboard::DashboardModel;
use crate::models::platforms::PlatformModel;
use crate::models::target::TargetState;
use crate::shell::route::Route;
use crate::views::platform_targets::platform_groups;

use super::{migration_target, timestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CacheKey {
    pub platforms_rev: u64,
    pub target_rev: u64,
    pub data_rev: u64,
    pub language: Language,
}

pub(super) struct CachedPlatformRow {
    pub id: SharedString,
    pub route: Route,
    pub name: SharedString,
    pub hint: SharedString,
    pub accessible_name: SharedString,
    pub count: usize,
    pub count_text: SharedString,
}

pub(super) struct CachedActivity {
    pub total: SharedString,
    pub first_date: SharedString,
    pub last_label: SharedString,
    pub accessibility: SharedString,
    pub points: Vec<(SharedString, u32, SharedString)>,
}

pub(super) struct CachedLogRow {
    pub id: SharedString,
    pub summary: SharedString,
    pub subtitle: SharedString,
    pub status: SharedString,
    pub time: SharedString,
}

pub(super) struct DashboardRenderCache {
    pub key: CacheKey,
    pub agents_title: SharedString,
    pub agents_max: usize,
    pub platform_rows: Vec<CachedPlatformRow>,
    pub last_scan_text: SharedString,
    pub migration_hint: SharedString,
    pub totals_text: Option<SharedString>,
    pub activity: Option<CachedActivity>,
    pub logs_desc: Option<SharedString>,
    pub log_rows: Vec<CachedLogRow>,
}

impl DashboardRenderCache {
    pub(super) fn build(
        key: CacheKey,
        platforms: &PlatformModel,
        target: &TargetState,
        data: &DashboardModel,
    ) -> Self {
        let pending = !target.is_resolved() || target.switching().is_some();
        let groups = if pending {
            Vec::new()
        } else {
            platform_groups(
                platforms.agents(),
                platforms.visibility(),
                platforms.counts(),
            )
        };
        let group_count = groups.len();
        let group_count_str = group_count.to_string();
        let agents_title = t_with(
            k::agents::title,
            &[("enabled", &group_count_str), ("total", &group_count_str)],
        );
        let agents_max = groups
            .iter()
            .filter_map(|group| group.count)
            .max()
            .unwrap_or(0);
        let platform_rows = groups
            .iter()
            .take(7)
            .map(|group| {
                let name = group
                    .name
                    .clone()
                    .map(SharedString::from)
                    .unwrap_or_else(|| t(keys::platformTargets::universalShortLabel));
                let path = if group.is_universal() {
                    group.members.join(", ")
                } else {
                    platforms
                        .agents()
                        .iter()
                        .find(|a| a.id == group.id)
                        .map(|a| a.global_skills_dir.clone())
                        .unwrap_or_default()
                };
                let hint = if path.is_empty() {
                    t(k::agents::noPath)
                } else {
                    path.into()
                };
                let id = SharedString::from(format!("dashboard-platform-{}", group.id));
                let route = Route::Platform(group.id.clone().into());
                let count = group.count.unwrap_or_default();
                let open_label = t_with(k::agents::openLabel, &[("name", &name)]);
                CachedPlatformRow {
                    id,
                    route,
                    name,
                    hint,
                    accessible_name: SharedString::from(format!("{open_label}, {count}")),
                    count,
                    count_text: SharedString::from(count.to_string()),
                }
            })
            .collect();

        let last_scan_time: SharedString = platforms
            .last_scan_at()
            .filter(|_| !pending)
            .map(|s| timestamp(s, "%m/%d %H:%M").into())
            .unwrap_or_else(|| t(k::neverScanned));
        let last_scan_text = t_with(k::statusHeader::lastScan, &[("time", &last_scan_time)]);

        let migration_hint = migration_target(target)
            .map(|remote| {
                t_with(
                    k::hero::ctaQuickMigrateRemoteDesc,
                    &[("target", &remote.label)],
                )
            })
            .unwrap_or_else(|| t(k::hero::ctaQuickMigrateSetupDesc));

        let totals_text = data.summary.data().map(|view| {
            t_with(
                k::statusHeader::totals,
                &[
                    ("central", &view.central.to_string()),
                    ("sources", &view.sources.to_string()),
                    ("agents", &group_count_str),
                ],
            )
        });

        let activity = data.daily.data().and_then(|days| {
            let (first, last) = (days.first()?, days.last()?);
            let today = chrono::Local::now().date_naive().to_string();
            let total_str = days
                .iter()
                .map(|day| u64::from(day.count))
                .sum::<u64>()
                .to_string();
            let description = t_with(
                k::activity::chartAria,
                &[("total", &total_str), ("days", &days.len().to_string())],
            );
            let points: Vec<(SharedString, u32, SharedString)> = days
                .iter()
                .map(|day| {
                    let label = t_with(
                        k::activity::barTitle,
                        &[("date", &day.date), ("count", &day.count.to_string())],
                    );
                    (SharedString::from(day.date.clone()), day.count, label)
                })
                .collect();
            let values = points
                .iter()
                .map(|(_, _, value)| value.as_ref())
                .collect::<Vec<_>>()
                .join(", ");
            let accessibility = SharedString::from(format!("{description}. {values}"));
            let last_label = if last.date == today {
                SharedString::from(format!("{} · {}", t(keys::logs::groups::today), last.count))
            } else {
                SharedString::from(last.date.clone())
            };
            Some(CachedActivity {
                total: SharedString::from(total_str),
                first_date: SharedString::from(first.date.clone()),
                last_label,
                accessibility,
                points,
            })
        });

        let (logs_desc, log_rows) = match data.logs.data() {
            Some(logs) if !logs.entries.is_empty() => {
                let desc = t_with(k::recentLogsDesc, &[("count", &logs.total.to_string())]);
                let rows = logs
                    .entries
                    .iter()
                    .map(|log| {
                        let target_name = log.target_label.as_ref().unwrap_or(&log.target_kind);
                        CachedLogRow {
                            id: SharedString::from(format!("dashboard-log-{}", log.id)),
                            summary: SharedString::from(log.summary.clone()),
                            subtitle: SharedString::from(format!("{} · {target_name}", log.action)),
                            status: SharedString::from(log.status.clone()),
                            time: SharedString::from(timestamp(&log.created_at, "%H:%M")),
                        }
                    })
                    .collect();
                (Some(desc), rows)
            }
            _ => (None, Vec::new()),
        };

        Self {
            key,
            agents_title,
            agents_max,
            platform_rows,
            last_scan_text,
            migration_hint,
            totals_text,
            activity,
            logs_desc,
            log_rows,
        }
    }

    pub(super) fn matches(&self, key: CacheKey) -> bool {
        self.key == key && key.language == i18n::language()
    }
}
