//! Pure real-runtime state resolution for the Zone 4 sidebar Ballast status bar.
//!
//! Reads only models already held and observed by [`super::AppShell`]:
//! `AppUpdateModel`, `TargetModel`, `ProjectsModel`, and `PlatformModel`.
//! Never fabricates metrics, never adds polling timers, never invents a fake
//! "verifying update" phase, and never uses decorative middots (`·`).

use gpui::SharedString;

use super::route::Route;
use super::target_switcher::target_label;
use crate::i18n::{keys::sidebar as k, t, t_with};
use crate::models::app_update::State as UpdateState;
use crate::models::target::{Reachability, TargetState};
use crate::theme::tokens::BallastTone;
use crate::ui::{BallastIndicator, KubaiIcon};
use crate::updater::Progress;

/// Click destination of the Zone 4 sidebar Ballast status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BallastTarget {
    /// Navigate directly to a top-level route (`Route::Project`, `Route::Projects`,
    /// or `Route::Dashboard`).
    Route(Route),
    /// Open Settings and reveal a stable entry id (`about-updates`,
    /// `remote-targets`, `about-version`) compatible with both the legacy
    /// 6-category catalog and the 2.8 3-tab catalog.
    SettingsAnchor(&'static str),
}

/// Snapshot of real observed shell models needed to derive the Ballast bar.
pub struct BallastInput<'a> {
    pub app_version: &'a str,
    pub update: &'a UpdateState,
    pub target: &'a TargetState,
    /// Currently scanning projects as `(id, name)` pairs in deterministic order.
    pub scanning_projects: &'a [(&'a str, &'a str)],
    pub platforms_refreshing: bool,
}

/// Resolved presentation and click target of the Zone 4 Ballast status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BallastView {
    pub tone: BallastTone,
    pub indicator: BallastIndicator,
    pub primary: SharedString,
    pub detail: SharedString,
    pub accessible: SharedString,
    pub target: BallastTarget,
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn format_download_detail(progress: Progress) -> SharedString {
    let downloaded = format_bytes(progress.downloaded);
    match progress.total.filter(|&total| total > 0) {
        Some(total) => {
            let percent = (progress.downloaded.saturating_mul(100) / total).min(100);
            t_with(
                k::ballastDownloadProgress,
                &[
                    ("percent", &percent.to_string()),
                    ("downloaded", &downloaded),
                    ("total", &format_bytes(total)),
                ],
            )
        }
        None => t_with(k::ballastDownloadUnknown, &[("downloaded", &downloaded)]),
    }
}

fn make_view(
    tone: BallastTone,
    indicator: BallastIndicator,
    primary: SharedString,
    detail: SharedString,
    target: BallastTarget,
) -> BallastView {
    let accessible = t_with(
        k::ballastAccessible,
        &[("primary", primary.as_ref()), ("detail", detail.as_ref())],
    );
    BallastView {
        tone,
        indicator,
        primary,
        detail,
        accessible,
        target,
    }
}

/// Resolve the Zone 4 Ballast bar deterministically from real shell models:
///
/// 1. App update (`Available` / `Downloading` / `HandedOff`) -> Settings updates
/// 2. Target unreachable / checking / switching -> Settings targets
/// 3. Project scanning -> `Route::Project(id)` (single) or `Route::Projects` (multiple)
/// 4. Platform global refresh -> `Route::Dashboard`
/// 5. Idle ready -> current app version + active target state -> Settings about
pub fn resolve_ballast(input: BallastInput<'_>) -> BallastView {
    // Priority 1: actionable or in-flight application update (never `Checking`).
    match input.update {
        UpdateState::Available(release) => {
            let detail = t_with(k::ballastVersion, &[("version", release.version.as_str())]);
            return make_view(
                BallastTone::Accent,
                BallastIndicator::Kubai(KubaiIcon::Download),
                t(k::ballastUpdateAvailable),
                detail,
                BallastTarget::SettingsAnchor("about-updates"),
            );
        }
        UpdateState::Downloading(progress) => {
            return make_view(
                BallastTone::Accent,
                BallastIndicator::Spinner,
                t(k::ballastDownloading),
                format_download_detail(*progress),
                BallastTarget::SettingsAnchor("about-updates"),
            );
        }
        UpdateState::HandedOff => {
            return make_view(
                BallastTone::Accent,
                BallastIndicator::Kubai(KubaiIcon::Package),
                t(k::ballastInstallerLaunched),
                t(k::ballastInstallerDetail),
                BallastTarget::SettingsAnchor("about-updates"),
            );
        }
        UpdateState::Idle
        | UpdateState::Checking
        | UpdateState::Current
        | UpdateState::Failed(_) => {}
    }

    // Priority 2: active target unreachable / checking / switching.
    let active = input.target.active();
    let active_label = target_label(active);
    if let Some(switching_id) = input.target.switching() {
        let label = input
            .target
            .targets()
            .iter()
            .find(|t| t.id == switching_id)
            .map(target_label)
            .unwrap_or_else(|| active_label.clone());
        return make_view(
            BallastTone::Warning,
            BallastIndicator::Spinner,
            t(k::ballastTargetSwitching),
            label,
            BallastTarget::SettingsAnchor("remote-targets"),
        );
    }
    match input.target.reachability() {
        Reachability::Unreachable(id) if id == &active.id => {
            return make_view(
                BallastTone::Danger,
                BallastIndicator::Kubai(KubaiIcon::CircleAlert),
                t(k::ballastTargetUnreachable),
                active_label,
                BallastTarget::SettingsAnchor("remote-targets"),
            );
        }
        Reachability::Checking(id) if id == &active.id => {
            return make_view(
                BallastTone::Warning,
                BallastIndicator::Spinner,
                t(k::ballastTargetChecking),
                active_label,
                BallastTarget::SettingsAnchor("remote-targets"),
            );
        }
        _ => {}
    }

    // Priority 3: project scanning (single -> Project(id), multiple -> Projects).
    match input.scanning_projects {
        [(id, name)] => {
            return make_view(
                BallastTone::Info,
                BallastIndicator::Spinner,
                t(k::ballastScanningProject),
                SharedString::from((*name).to_string()),
                BallastTarget::Route(Route::Project(SharedString::from((*id).to_string()))),
            );
        }
        many if many.len() > 1 => {
            let detail = t_with(
                k::ballastScanningProjectsCount,
                &[("count", &many.len().to_string())],
            );
            return make_view(
                BallastTone::Info,
                BallastIndicator::Spinner,
                t(k::ballastScanningProjects),
                detail,
                BallastTarget::Route(Route::Projects),
            );
        }
        _ => {}
    }

    // Priority 4: global platform refresh in progress.
    if input.platforms_refreshing {
        return make_view(
            BallastTone::Info,
            BallastIndicator::Spinner,
            t(k::ballastRefreshingPlatforms),
            active_label,
            BallastTarget::Route(Route::Dashboard),
        );
    }

    // Priority 5: resting idle state (version + real target status).
    let primary = t_with(k::ballastVersion, &[("version", input.app_version)]);
    let detail = if input.target.is_resolved() {
        t_with(k::ballastTargetReady, &[("target", active_label.as_ref())])
    } else {
        t(k::ballastStarting)
    };
    make_view(
        BallastTone::Neutral,
        BallastIndicator::Dot,
        primary,
        detail,
        BallastTarget::SettingsAnchor("about-version"),
    )
}

#[cfg(test)]
mod tests {
    use skillport_core::targets::{TargetKind, TargetSummary};

    use super::*;
    use crate::models::target::local_target;
    use crate::updater::{Delivery, Release, UpdateError};

    fn resolved_local() -> TargetState {
        let mut state = TargetState::default();
        state.apply_list(vec![local_target()]);
        state
    }

    fn ssh_target(id: &str, label: &str, active: bool) -> TargetSummary {
        TargetSummary {
            id: id.into(),
            kind: TargetKind::Ssh,
            label: label.into(),
            host: Some("example.internal".into()),
            is_active: active,
            ..local_target()
        }
    }

    fn sample_release(version: &str) -> Release {
        Release {
            version: version.into(),
            notes: None,
            pub_date: None,
            delivery: Delivery::DownloadPage,
        }
    }

    fn assert_no_middot(view: &BallastView) {
        assert!(
            !view.primary.contains('·'),
            "primary contains middot: {}",
            view.primary
        );
        assert!(
            !view.detail.contains('·'),
            "detail contains middot: {}",
            view.detail
        );
        assert!(
            !view.accessible.contains('·'),
            "accessible contains middot: {}",
            view.accessible
        );
    }

    #[test]
    fn priority_1_updates_override_all_lower_states_and_handle_unknown_download_total() {
        let mut target = TargetState::default();
        let (_, serial) = target
            .apply_list(vec![ssh_target("ssh-lab", "Test Lab", true)])
            .expect("ssh probe started");
        target.finish_probe("ssh-lab", serial, false);

        // Available beats unreachable target + project scan + platform refresh.
        let available = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Available(sample_release("2.9.0")),
            target: &target,
            scanning_projects: &[("alpha", "Alpha")],
            platforms_refreshing: true,
        });
        assert_eq!(available.tone, BallastTone::Accent);
        assert_eq!(
            available.indicator,
            BallastIndicator::Kubai(KubaiIcon::Download)
        );
        assert!(available.detail.contains("2.9.0"));
        assert_eq!(
            available.target,
            BallastTarget::SettingsAnchor("about-updates")
        );
        assert_no_middot(&available);

        // Downloading with known total shows percentage and sizes.
        let known = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Downloading(Progress {
                downloaded: 5 * 1024 * 1024,
                total: Some(10 * 1024 * 1024),
            }),
            target: &target,
            scanning_projects: &[],
            platforms_refreshing: false,
        });
        assert_eq!(known.tone, BallastTone::Accent);
        assert_eq!(known.indicator, BallastIndicator::Spinner);
        assert!(known.detail.contains("50%"), "detail={}", known.detail);
        assert!(known.detail.contains("5.0 MiB"), "detail={}", known.detail);
        assert_eq!(known.target, BallastTarget::SettingsAnchor("about-updates"));
        assert_no_middot(&known);

        // Downloading with total = None falls back gracefully without 0%/NaN.
        let unknown = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Downloading(Progress {
                downloaded: 2048,
                total: None,
            }),
            target: &target,
            scanning_projects: &[],
            platforms_refreshing: false,
        });
        assert_eq!(unknown.tone, BallastTone::Accent);
        assert_eq!(unknown.indicator, BallastIndicator::Spinner);
        assert!(
            unknown.detail.contains("2.0 KiB"),
            "detail={}",
            unknown.detail
        );
        assert!(!unknown.detail.contains('%'), "detail={}", unknown.detail);
        assert_eq!(
            unknown.target,
            BallastTarget::SettingsAnchor("about-updates")
        );
        assert_no_middot(&unknown);

        // HandedOff stays in Priority 1.
        let handed_off = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::HandedOff,
            target: &target,
            scanning_projects: &[],
            platforms_refreshing: false,
        });
        assert_eq!(handed_off.tone, BallastTone::Accent);
        assert_eq!(
            handed_off.indicator,
            BallastIndicator::Kubai(KubaiIcon::Package)
        );
        assert_eq!(
            handed_off.target,
            BallastTarget::SettingsAnchor("about-updates")
        );
        assert_no_middot(&handed_off);

        // UpdateState::Checking and Failed do NOT invent a fake update state;
        // they fall through to target/task/idle priorities.
        for state in [
            UpdateState::Checking,
            UpdateState::Current,
            UpdateState::Failed(UpdateError::Network),
        ] {
            let view = resolve_ballast(BallastInput {
                app_version: "2.8.0",
                update: &state,
                target: &resolved_local(),
                scanning_projects: &[],
                platforms_refreshing: false,
            });
            assert_eq!(view.tone, BallastTone::Neutral, "for {state:?}");
            assert_eq!(view.target, BallastTarget::SettingsAnchor("about-version"));
        }
    }

    #[test]
    fn priority_2_target_states_override_scanning_and_refreshing() {
        // Checking SSH target.
        let mut checking_target = TargetState::default();
        let (_, serial) = checking_target
            .apply_list(vec![ssh_target("ssh-lab", "Test Lab", true)])
            .expect("probe started");
        let checking = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &checking_target,
            scanning_projects: &[("alpha", "Alpha")],
            platforms_refreshing: true,
        });
        assert_eq!(checking.tone, BallastTone::Warning);
        assert_eq!(checking.indicator, BallastIndicator::Spinner);
        assert_eq!(checking.detail, "Test Lab");
        assert_eq!(
            checking.target,
            BallastTarget::SettingsAnchor("remote-targets")
        );
        assert_no_middot(&checking);

        // Unreachable SSH target.
        checking_target.finish_probe("ssh-lab", serial, false);
        let unreachable = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &checking_target,
            scanning_projects: &[("alpha", "Alpha")],
            platforms_refreshing: true,
        });
        assert_eq!(unreachable.tone, BallastTone::Danger);
        assert_eq!(
            unreachable.indicator,
            BallastIndicator::Kubai(KubaiIcon::CircleAlert)
        );
        assert_eq!(unreachable.detail, "Test Lab");
        assert_eq!(
            unreachable.target,
            BallastTarget::SettingsAnchor("remote-targets")
        );
        assert_no_middot(&unreachable);

        // Switching target.
        let mut switching_target = TargetState::default();
        switching_target.apply_list(vec![
            local_target(),
            ssh_target("ssh-lab", "Test Lab", false),
        ]);
        switching_target.begin_switch("ssh-lab");
        let switching = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &switching_target,
            scanning_projects: &[("alpha", "Alpha")],
            platforms_refreshing: true,
        });
        assert_eq!(switching.tone, BallastTone::Warning);
        assert_eq!(switching.indicator, BallastIndicator::Spinner);
        assert_eq!(switching.detail, "Test Lab");
        assert_eq!(
            switching.target,
            BallastTarget::SettingsAnchor("remote-targets")
        );
        assert_no_middot(&switching);
    }

    #[test]
    fn priority_3_and_4_route_single_project_multi_project_and_platform_refresh() {
        let target = resolved_local();

        // Single project scanning beats platform refresh and routes to Route::Project(id).
        let single = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &target,
            scanning_projects: &[("alpha", "Alpha")],
            platforms_refreshing: true,
        });
        assert_eq!(single.tone, BallastTone::Info);
        assert_eq!(single.indicator, BallastIndicator::Spinner);
        assert_eq!(single.detail, "Alpha");
        assert_eq!(
            single.target,
            BallastTarget::Route(Route::Project("alpha".into()))
        );
        assert_no_middot(&single);

        // Multiple projects scanning routes to Route::Projects.
        let multi = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &target,
            scanning_projects: &[("alpha", "Alpha"), ("beta", "Beta")],
            platforms_refreshing: true,
        });
        assert_eq!(multi.tone, BallastTone::Info);
        assert_eq!(multi.indicator, BallastIndicator::Spinner);
        assert!(multi.detail.contains('2'), "detail={}", multi.detail);
        assert_eq!(multi.target, BallastTarget::Route(Route::Projects));
        assert_no_middot(&multi);

        // Platform global refresh routes to Route::Dashboard.
        let refresh = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &target,
            scanning_projects: &[],
            platforms_refreshing: true,
        });
        assert_eq!(refresh.tone, BallastTone::Info);
        assert_eq!(refresh.indicator, BallastIndicator::Spinner);
        assert_eq!(refresh.target, BallastTarget::Route(Route::Dashboard));
        assert_no_middot(&refresh);
    }

    #[test]
    fn priority_5_idle_shows_version_and_real_target_status_without_fabricated_counts() {
        let resolved = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &resolved_local(),
            scanning_projects: &[],
            platforms_refreshing: false,
        });
        assert_eq!(resolved.tone, BallastTone::Neutral);
        assert_eq!(resolved.indicator, BallastIndicator::Dot);
        assert!(resolved.primary.contains("2.8.0"));
        assert_eq!(
            resolved.target,
            BallastTarget::SettingsAnchor("about-version")
        );
        assert_no_middot(&resolved);

        // Before target list resolves, never falsely claim ready.
        let unresolved = resolve_ballast(BallastInput {
            app_version: "2.8.0",
            update: &UpdateState::Idle,
            target: &TargetState::default(),
            scanning_projects: &[],
            platforms_refreshing: false,
        });
        assert_eq!(unresolved.tone, BallastTone::Neutral);
        assert_ne!(unresolved.detail, resolved.detail);
        assert_no_middot(&unresolved);
    }
}
