//! A test window with the real `AppShell` over in-memory models: settings,
//! targets (Local + a WSL distro), platforms and projects.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{size, AppContext as _, Entity, TestAppContext, VisualTestContext};
use skillport_core::services::agents::AgentWithStatus;
use skillport_core::services::projects::ProjectDto;
use skillport_core::targets::{TargetKind, TargetSummary};
use skillport_desktop::i18n::Language;
use skillport_desktop::models::appearance::StoreFuture;
use skillport_desktop::models::central::CentralModel;
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::import_intent::ImportIntentModel;
use skillport_desktop::models::platforms::{PlatformModel, PlatformSnapshot, PlatformSource};
use skillport_desktop::models::projects::{ProjectsModel, ProjectsSource};
use skillport_desktop::models::settings::{
    SettingWrites, SettingsDeps, SettingsModel, SettingsStore,
};
use skillport_desktop::models::target::{local_target, TargetModel, TargetSource};
use skillport_desktop::shell::route::Route;
use skillport_desktop::shell::{self, AppShell, ShellDeps};

use super::ui::{mount, redraw};

pub const WIDE: (f32, f32) = (1200., 800.);

/// Settings kept in memory; every write is recorded.
#[derive(Default)]
pub struct MemoryStore {
    pub writes: Mutex<Vec<(String, String)>>,
}

impl MemoryStore {
    pub fn take(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.writes.lock().unwrap())
    }
}

impl SettingsStore for MemoryStore {
    fn load(&self) -> StoreFuture<HashMap<String, String>> {
        Box::pin(async { Ok(HashMap::new()) })
    }

    fn save(&self, writes: SettingWrites) -> StoreFuture<()> {
        let mut log = self.writes.lock().unwrap();
        for (key, value) in writes {
            log.push((key.to_string(), value));
        }
        Box::pin(async { Ok(()) })
    }
}

fn wsl_target(active: bool) -> TargetSummary {
    TargetSummary {
        id: "wsl-ubuntu".into(),
        kind: TargetKind::Wsl,
        label: "Ubuntu".into(),
        is_active: active,
        ..local_target()
    }
}

#[derive(Default)]
pub struct Targets {
    active_wsl: Mutex<bool>,
}

impl TargetSource for Targets {
    fn list(&self) -> CoreFuture<Vec<TargetSummary>> {
        let wsl = *self.active_wsl.lock().unwrap();
        Box::pin(async move {
            let mut local = local_target();
            local.is_active = !wsl;
            Ok(vec![local, wsl_target(wsl)])
        })
    }

    fn activate(&self, target: String) -> CoreFuture<TargetSummary> {
        *self.active_wsl.lock().unwrap() = target == "wsl-ubuntu";
        Box::pin(async move {
            Ok(if target == "wsl-ubuntu" {
                wsl_target(true)
            } else {
                local_target()
            })
        })
    }

    fn probe_ssh(&self, _: String) -> CoreFuture<bool> {
        Box::pin(async { Ok(true) })
    }
}

fn agent(id: &str, name: &str) -> AgentWithStatus {
    AgentWithStatus {
        id: id.into(),
        display_name: name.into(),
        category: "coding".into(),
        global_skills_dir: format!("C:/fixture/{id}"),
        project_skills_dir: None,
        icon_name: None,
        is_detected: true,
        is_builtin: true,
        is_enabled: true,
    }
}

/// Claude Code (5), Codex (3) and Cursor (0) folded into Universal, Kiro (0).
pub struct Platforms {
    pub snapshots: AtomicUsize,
    /// While `false`, snapshots wait (the first-load skeleton).
    pub open: Arc<Mutex<bool>>,
}

impl Default for Platforms {
    fn default() -> Self {
        Self {
            snapshots: AtomicUsize::new(0),
            open: Arc::new(Mutex::new(true)),
        }
    }
}

impl PlatformSource for Platforms {
    fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        let open = self.open.clone();
        Box::pin(async move {
            while !*open.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            Ok(PlatformSnapshot {
                agents: vec![
                    agent("central", "Central"),
                    agent("claude-code", "Claude Code"),
                    agent("codex", "Codex"),
                    agent("cursor", "Cursor"),
                    agent("kiro", "Kiro"),
                ],
                counts: HashMap::from([
                    ("central".to_string(), 12),
                    ("claude-code".to_string(), 5),
                    ("codex".to_string(), 3),
                    ("cursor".to_string(), 0),
                    ("kiro".to_string(), 0),
                ]),
                collection_count: 2,
                visibility: None,
            })
        })
    }

    fn scan(&self) -> CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

fn project(id: &str, pinned: bool, count: u32) -> ProjectDto {
    ProjectDto {
        id: id.into(),
        path: format!("C:/work/{id}"),
        name: id.into(),
        pinned,
        added_at: "2026-01-01".into(),
        last_scanned_at: None,
        skill_count: count,
    }
}

/// alpha (2), beta (7, pinned), gamma (9).
#[derive(Default)]
pub struct Projects;

impl ProjectsSource for Projects {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        Box::pin(async {
            Ok(vec![
                project("alpha", false, 2),
                project("beta", true, 7),
                project("gamma", false, 9),
            ])
        })
    }

    fn set_pinned(&self, _: String, _: bool) -> CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn rescan(&self, _: String) -> CoreFuture<u32> {
        Box::pin(async { Ok(4) })
    }
}

pub struct Harness {
    pub view: Entity<AppShell>,
    pub settings: Entity<SettingsModel>,
    pub target: Entity<TargetModel>,
    pub platforms: Entity<PlatformModel>,
    pub projects: Entity<ProjectsModel>,
    pub store: Arc<MemoryStore>,
    pub platform_source: Arc<Platforms>,
}

/// Mount the shell at 1200 x 800 and wait until every model has loaded
/// (unless `platforms` is held closed).
pub fn mount_shell(
    cx: &mut TestAppContext,
    platforms: Platforms,
) -> (Harness, &mut VisualTestContext) {
    cx.executor().allow_parking();
    let store = Arc::new(MemoryStore::default());
    let platform_source = Arc::new(platforms);
    let wait_for_platforms = *platform_source.open.lock().unwrap();
    let (settings, target, platform_model, projects, central, intents) = cx.update(|cx| {
        let settings = SettingsModel::install(
            SettingsDeps {
                store: store.clone(),
                system_language: Language::En,
                apply_language: Rc::new(|_, _| {}),
                apply_fonts: Rc::new(|_, _| {}),
            },
            cx,
        );
        shell::bind_keys(cx);
        let target = TargetModel::create(Arc::new(Targets::default()), cx);
        let platform_model = PlatformModel::create(platform_source.clone(), cx);
        let projects = ProjectsModel::create(Arc::new(Projects), cx);
        let central = cx.new(|cx| {
            CentralModel::new(
                Arc::new(|| Box::pin(async { Ok(vec!["alpha-skill".to_string()]) })),
                cx,
            )
        });
        let intents = cx.new(|_| ImportIntentModel::default());
        (settings, target, platform_model, projects, central, intents)
    });
    let deps = ShellDeps {
        central,
        import_intents: intents,
        target: target.clone(),
        platforms: platform_model.clone(),
        projects: projects.clone(),
        start: Route::Central,
    };
    let (view, vcx) = mount(cx, move |window, cx| AppShell::new(deps, window, cx));
    vcx.simulate_resize(size(gpui::px(WIDE.0), gpui::px(WIDE.1)));
    let harness = Harness {
        view,
        settings,
        target,
        platforms: platform_model,
        projects,
        store,
        platform_source,
    };
    settle(vcx, |cx| {
        let settings = harness.settings.read(cx).is_loaded();
        let target = harness.target.read(cx).state().is_resolved();
        let projects = !harness.projects.read(cx).projects().is_empty();
        let platforms = !wait_for_platforms || harness.platforms.read(cx).central_count().is_some();
        settings && target && projects && platforms
    });
    harness.store.take();
    (harness, vcx)
}

/// Run the executor (and the core runtime) until `done` holds.
pub fn settle(cx: &mut VisualTestContext, done: impl Fn(&gpui::App) -> bool) {
    for _ in 0..400 {
        redraw(cx);
        if cx.update(|_, cx| done(cx)) {
            redraw(cx);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the shell did not settle");
}
