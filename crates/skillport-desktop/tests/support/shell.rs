//! A test window with the real `AppShell` over in-memory models: settings,
//! targets (Local + a WSL distro), platforms and projects.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{size, AppContext as _, Entity, TestAppContext, VisualTestContext};
use skillport_core::services::agents::AgentWithStatus;
use skillport_core::services::projects::{
    ProjectDto, ProjectInstallTarget, ProjectLocationMember, ProjectSkillLayout, SkillLocationId,
    SkillsDirId,
};
use skillport_core::services::startup::StartupStatus;
use skillport_core::targets::{TargetKind, TargetSummary};
use skillport_desktop::i18n::Language;
use skillport_desktop::models::app_update::{AppUpdateModel, UpdateFuture, UpdateSource};
use skillport_desktop::models::appearance::{
    AppearanceDeps, AppearanceModel, AppearanceStore, StoreFuture, StoredAppearance,
};
use skillport_desktop::models::central::{library::Library, CentralModel};
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::data_watch::{DataWatchModel, MarkerSource};
use skillport_desktop::models::import_intent::ImportIntentModel;
use skillport_desktop::models::platforms::{PlatformModel, PlatformSnapshot, PlatformSource};
use skillport_desktop::models::projects::{
    Change, Changed, Details, Preview, ProjectsModel, ProjectsSource,
};
use skillport_desktop::models::settings::{
    SettingWrites, SettingsDeps, SettingsModel, SettingsStore,
};
use skillport_desktop::models::startup::{StartupFuture, StartupModel, StartupSource};
use skillport_desktop::models::target::{local_target, TargetModel, TargetSource};
use skillport_desktop::models::usage::UsageModel;
use skillport_desktop::platform::fonts::build_font_entries;
use skillport_desktop::platform::{SystemOverrides, SystemSettings};
use skillport_desktop::shell::route::Route;
use skillport_desktop::shell::settings::{FontCatalog, SettingsPageDeps};
use skillport_desktop::shell::{self, AppShell, ShellDeps};
use skillport_desktop::theme::typography::FontPreference;
use skillport_desktop::updater::{Progress, Release, UpdateError};

use super::ui::{mount, redraw};

pub const WIDE: (f32, f32) = (1200., 800.);

/// Settings kept in memory; every write is recorded.
#[derive(Default)]
pub struct MemoryStore {
    pub writes: Mutex<Vec<(String, String)>>,
    /// What `load` returns.
    pub stored: HashMap<String, String>,
}

impl MemoryStore {
    pub fn take(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.writes.lock().unwrap())
    }
}

impl SettingsStore for MemoryStore {
    fn load(&self) -> StoreFuture<HashMap<String, String>> {
        let stored = self.stored.clone();
        Box::pin(async move { Ok(stored) })
    }

    fn save(&self, writes: SettingWrites) -> StoreFuture<()> {
        let mut log = self.writes.lock().unwrap();
        for (key, value) in writes {
            log.push((key.to_string(), value));
        }
        Box::pin(async { Ok(()) })
    }
}

/// Theme / material kept in memory; every write is recorded.
#[derive(Default)]
pub struct AppearanceMemory {
    pub writes: Mutex<Vec<(&'static str, &'static str)>>,
}

impl AppearanceMemory {
    pub fn take(&self) -> Vec<(&'static str, &'static str)> {
        std::mem::take(&mut *self.writes.lock().unwrap())
    }
}

impl AppearanceStore for AppearanceMemory {
    fn load(&self) -> StoreFuture<StoredAppearance> {
        Box::pin(async { Ok(StoredAppearance::from_settings(None, None, None)) })
    }

    fn save(&self, key: &'static str, value: &'static str) -> StoreFuture<()> {
        self.writes.lock().unwrap().push((key, value));
        Box::pin(async { Ok(()) })
    }
}

/// The installed families the Settings font pickers check against.
pub fn font_catalog() -> FontCatalog {
    let aliases = HashMap::from([
        (
            "microsoft yahei".into(),
            vec![
                ("en-US".into(), "Microsoft YaHei".into()),
                ("zh-CN".into(), "微软雅黑".into()),
            ],
        ),
        (
            "simsun".into(),
            vec![
                ("en-US".into(), "SimSun".into()),
                ("zh-CN".into(), "宋体".into()),
            ],
        ),
    ]);
    FontCatalog::from_entries(build_font_entries(
        vec![
            "Cascadia Code".into(),
            "Microsoft YaHei".into(),
            "Segoe UI".into(),
            "SimSun".into(),
        ],
        &aliases,
        true,
    ))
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
            let ssh = TargetSummary {
                id: "ssh-lab".into(),
                kind: TargetKind::Ssh,
                label: "Test Lab".into(),
                is_active: false,
                ..local_target()
            };
            Ok(vec![local, wsl_target(wsl), ssh])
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
        Box::pin(async { Ok(false) })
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
    pub scans: AtomicUsize,
    /// While `false`, snapshots wait (the first-load skeleton).
    pub open: Arc<Mutex<bool>>,
}

impl Default for Platforms {
    fn default() -> Self {
        Self {
            snapshots: AtomicUsize::new(0),
            scans: AtomicUsize::new(0),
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
                    AgentWithStatus {
                        project_skills_dir: Some(".kiro/skills".into()),
                        ..agent("kiro", "Kiro")
                    },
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
                ..PlatformSnapshot::default()
            })
        })
    }

    fn scan(&self) -> CoreFuture<()> {
        self.scans.fetch_add(1, Ordering::SeqCst);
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

/// Nothing installed; the shared directory and Kiro's to install into.
pub fn project_layout() -> ProjectSkillLayout {
    let target = |dir: &str, agent: &str, name: &str| {
        let path = format!("C:/work/alpha/{dir}/skills");
        let member = ProjectLocationMember {
            agent_id: agent.into(),
            display_name: name.into(),
            visible: true,
        };
        let id = SkillsDirId::of(std::path::Path::new(&path));
        ProjectInstallTarget::new(id, path, agent.into(), vec![member])
    };
    ProjectSkillLayout {
        installed: vec![],
        targets: vec![
            target(".agents", "codex", "Codex CLI"),
            target(".kiro", "kiro", "Kiro"),
        ],
    }
}

/// alpha (2), beta (7, pinned), gamma (9).
#[derive(Default)]
pub struct Projects(Option<Arc<Mutex<bool>>>);

impl ProjectsSource for Projects {
    fn details(&self, _: String) -> CoreFuture<Details> {
        Box::pin(async {
            Ok(Details {
                summaries: Default::default(),
                layout: project_layout(),
                last_scanned_at: None,
            })
        })
    }
    fn preview(&self, _: String, _: SkillLocationId) -> CoreFuture<Preview> {
        Box::pin(async { unreachable!("nothing is installed here") })
    }
    fn change(&self, change: Change) -> CoreFuture<Changed> {
        Box::pin(async move {
            Ok(match change {
                Change::Add(path) => Changed::Added(ProjectDto {
                    path: path.display().to_string(),
                    ..project("garden", false, 0)
                }),
                Change::Rename(id, name) => Changed::Renamed(id, name),
                Change::Remove(id, false) => Changed::Removed(id),
                _ => panic!("unexpected fixture write"),
            })
        })
    }
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        let open = self.0.clone();
        Box::pin(async move {
            while open.as_ref().is_some_and(|gate| !*gate.lock().unwrap()) {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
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

    fn rescan(&self, id: String) -> CoreFuture<u32> {
        Box::pin(async move {
            if id == "gamma" {
                Err(skillport_core::ipc_error::IpcError::new(
                    "input.invalid",
                    "Could not scan.",
                    true,
                ))
            } else {
                Ok(4)
            }
        })
    }
}

/// Start-up with a scripted initial status; retry / rebuild return the
/// scripted results and are counted.
pub struct ScriptedStartup {
    initial: Mutex<Option<StartupStatus>>,
    pub retry: Mutex<StartupStatus>,
    pub rebuild: Mutex<Option<StartupStatus>>,
    pub calls: Mutex<Vec<&'static str>>,
}

impl ScriptedStartup {
    pub fn new(initial: StartupStatus) -> Self {
        Self {
            initial: Mutex::new(Some(initial)),
            retry: Mutex::new(StartupStatus::Ready),
            rebuild: Mutex::new(Some(StartupStatus::Ready)),
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl StartupSource for ScriptedStartup {
    fn initial(&self) -> StartupFuture<Option<StartupStatus>> {
        let status = self.initial.lock().unwrap().take();
        Box::pin(async move { status })
    }

    fn retry(&self) -> StartupFuture<StartupStatus> {
        self.calls.lock().unwrap().push("retry");
        let status = self.retry.lock().unwrap().clone();
        Box::pin(async move { status })
    }

    fn rebuild(&self) -> StartupFuture<Option<StartupStatus>> {
        self.calls.lock().unwrap().push("rebuild");
        let status = self.rebuild.lock().unwrap().clone();
        Box::pin(async move { status })
    }
}

/// A data change marker the test moves.
#[derive(Default)]
pub struct Marker {
    pub value: Mutex<i64>,
}

impl MarkerSource for Marker {
    fn marker(&self) -> CoreFuture<i64> {
        let value = *self.value.lock().unwrap();
        Box::pin(async move { Ok(value) })
    }
}

pub struct Harness {
    pub view: Entity<AppShell>,
    pub settings: Entity<SettingsModel>,
    pub settings_core: skillport_desktop::core_state::CoreState,
    pub appearance: Entity<AppearanceModel>,
    pub appearance_store: Arc<AppearanceMemory>,
    /// Languages and font preferences `SettingsModel` applied, in order.
    pub applied_languages: Rc<std::cell::RefCell<Vec<Language>>>,
    pub applied_fonts: Rc<std::cell::RefCell<Vec<FontPreference>>>,
    pub target: Entity<TargetModel>,
    pub platforms: Entity<PlatformModel>,
    pub projects: Entity<ProjectsModel>,
    pub updates: Entity<AppUpdateModel>,
    pub central: Entity<CentralModel>,
    pub obsidian: Entity<skillport_desktop::models::obsidian::ObsidianModel>,
    pub usage: Entity<UsageModel>,
    pub skill_audit: Entity<skillport_desktop::models::skill_audit::SkillAuditModel>,
    pub intents: Entity<ImportIntentModel>,
    pub startup: Entity<StartupModel>,
    pub data_watch: Entity<DataWatchModel>,
    pub store: Arc<MemoryStore>,
    pub platform_source: Arc<Platforms>,
    pub startup_source: Arc<ScriptedStartup>,
    pub marker: Arc<Marker>,
    /// How many times the Central list was read.
    pub central_loads: Arc<AtomicUsize>,
    pub central_empty: Arc<AtomicBool>,
    /// While `Some`, Central loads fail with this message.
    pub central_error: Arc<Mutex<Option<&'static str>>>,
}

struct Updates(Mutex<Vec<Result<Option<Release>, UpdateError>>>);

impl UpdateSource for Updates {
    fn check(&self) -> UpdateFuture<Option<Release>> {
        let response = self.0.lock().unwrap().remove(0);
        Box::pin(async move { response })
    }

    fn install(&self, _: Release, _: async_channel::Sender<Progress>) -> UpdateFuture<()> {
        Box::pin(async { Err(UpdateError::Signature) })
    }
}

/// What [`mount_shell_with`] varies.
pub struct ShellOptions {
    pub usage: Option<Arc<dyn skillport_desktop::models::usage::Source>>,
    pub skill_audit: Option<Arc<dyn skillport_desktop::models::skill_audit::SkillAuditSource>>,
    pub obsidian: Option<Arc<dyn skillport_desktop::models::obsidian::Source>>,
    pub rules: Option<Arc<dyn skillport_desktop::models::rules::Source>>,
    pub marketplace: Option<Arc<dyn skillport_desktop::models::marketplace::Source>>,
    pub skills_cli: Option<Arc<dyn skillport_desktop::models::skills_cli::Source>>,
    pub dashboard: Option<Arc<dyn skillport_desktop::models::dashboard::DashboardSource>>,
    pub start: Route,
    pub pending_import: Option<skillport_core::services::deep_link::ImportIntent>,
    /// Use the already seeded pool. Reopening would reset built-in installation roots.
    pub central_core: Option<skillport_desktop::core_state::CoreState>,
    pub central_events: Option<Arc<dyn skillport_core::events::EventSink>>,
    pub updates: Vec<Result<Option<Release>, UpdateError>>,
    pub update_source: Option<Arc<dyn UpdateSource>>,
    pub central_db: Option<std::path::PathBuf>,
    pub early_migration: Option<skillport_core::events::MigrationProgress>,
    pub platforms: Platforms,
    pub platform_source: Option<Arc<dyn PlatformSource>>,
    pub target_source: Option<Arc<dyn TargetSource>>,
    pub project_source: Option<Arc<dyn ProjectsSource>>,
    pub projects_open: Option<Arc<Mutex<bool>>>,
    pub startup: StartupStatus,
    /// The stored `onboarding_completed_v2`; `true` keeps the first-run
    /// onboarding out of tests that are not about it.
    pub onboarding_completed: bool,
    /// What the host reports (material capability).
    pub system: SystemSettings,
    /// Central loads fail with this message (until the test clears it).
    pub central_error: Option<&'static str>,
    /// While `false`, Central loads wait.
    pub central_open: Option<Arc<Mutex<bool>>>,
    /// Override the installed font catalog for Settings › Appearance › Fonts.
    pub fonts: Option<FontCatalog>,
    /// Override the settings data source (for deterministic async / failure tests).
    pub settings_source:
        Option<Arc<dyn skillport_desktop::models::settings_data::SettingsDataSource>>,
    /// Extra persisted settings pre-seeded before `SettingsModel` loads.
    pub stored_settings: HashMap<String, String>,
    /// How long the models may take to load when that is longer than [`settle`]
    /// waits: a real database on a busy machine.
    pub patience: Duration,
}

impl Default for ShellOptions {
    fn default() -> Self {
        Self {
            updates: Vec::new(),
            update_source: None,
            platforms: Platforms::default(),
            platform_source: None,
            target_source: None,
            central_db: None,
            central_core: None,
            central_events: None,
            early_migration: None,
            projects_open: None,
            project_source: None,
            startup: StartupStatus::Ready,
            onboarding_completed: true,
            system: SystemSettings::WINDOWS_11_DEFAULTS,
            central_error: None,
            central_open: None,
            dashboard: None,
            usage: None,
            skill_audit: None,
            obsidian: None,
            rules: None,
            marketplace: None,
            skills_cli: None,
            start: Route::Central,
            pending_import: None,
            fonts: None,
            settings_source: None,
            stored_settings: HashMap::new(),
            patience: Duration::ZERO,
        }
    }
}

/// Mount the shell at 1200 x 800 and wait until every model has loaded
/// (unless `platforms` is held closed).
pub fn mount_shell(
    cx: &mut TestAppContext,
    platforms: Platforms,
) -> (Harness, &mut VisualTestContext) {
    mount_shell_with(
        cx,
        ShellOptions {
            platforms,
            ..ShellOptions::default()
        },
    )
}

/// [`mount_shell`] with a start-up status and the onboarding flag. On the
/// recovery surface the shell models never load (as in the app), so only the
/// start-up and settings models are waited for.
pub fn mount_shell_with(
    cx: &mut TestAppContext,
    options: ShellOptions,
) -> (Harness, &mut VisualTestContext) {
    cx.executor().allow_parking();
    let mut store = MemoryStore::default();
    store.stored.extend(options.stored_settings);
    store.stored.insert(
        "onboarding_completed_v2".into(),
        options.onboarding_completed.to_string(),
    );
    let store = Arc::new(store);
    let settings_core = options
        .central_core
        .clone()
        .unwrap_or_else(skillport_desktop::core_state::CoreState::pending);
    let platform_source = Arc::new(options.platforms);
    let startup_source = Arc::new(ScriptedStartup::new(options.startup.clone()));
    let marker = Arc::new(Marker::default());
    let central_loads = Arc::new(AtomicUsize::new(0));
    let central_error = Arc::new(Mutex::new(options.central_error));
    let central_empty = Arc::new(AtomicBool::new(false));
    let recovering = options.startup != StartupStatus::Ready;
    let wait_for_platforms = *platform_source.open.lock().unwrap() && !recovering;
    let wait_for_projects = options.projects_open.is_none();
    let patience = options.patience;
    let applied_languages: Rc<std::cell::RefCell<Vec<Language>>> = Rc::default();
    let applied_fonts: Rc<std::cell::RefCell<Vec<FontPreference>>> = Rc::default();
    let (languages, fonts) = (applied_languages.clone(), applied_fonts.clone());
    let (settings, target, platform_model, projects, central, intents, startup, data_watch) = cx
        .update(|cx| {
            let settings = SettingsModel::install(
                SettingsDeps {
                    store: store.clone(),
                    system_language: Language::En,
                    apply_language: Rc::new(move |language, _| {
                        languages.borrow_mut().push(language)
                    }),
                    apply_fonts: Rc::new(move |font, _| fonts.borrow_mut().push(font)),
                },
                cx,
            );
            let target = TargetModel::create(
                options
                    .target_source
                    .unwrap_or_else(|| Arc::new(Targets::default())),
                cx,
            );
            let platform_model = PlatformModel::create(
                options
                    .platform_source
                    .unwrap_or_else(|| platform_source.clone()),
                cx,
            );
            let projects = ProjectsModel::create(options.project_source.unwrap_or_else(||Arc::new(Projects(options.projects_open))), cx);
            let loads = central_loads.clone();
            let failing = central_error.clone();
            let empty = central_empty.clone();
            let open = options.central_open;
            let central = cx.new(|cx| {
                if let Some(core) = options.central_core {
                    let model=CentralModel::production(core,cx);
                    return if let Some(sink)=options.central_events {model.with_events(sink)}else{model};
                }
                if let Some(path) = options.central_db {
                    return CentralModel::production(skillport_desktop::core_state::CoreState::new(path), cx);
                }
                CentralModel::new(
                    Arc::new(move || {
                        loads.fetch_add(1, Ordering::SeqCst);
                        let error = *failing.lock().unwrap();
                        let empty = empty.load(Ordering::SeqCst);
                        let open = open.clone();
                        Box::pin(async move {
                            while open.as_ref().is_some_and(|gate| !*gate.lock().unwrap()) {
                                tokio::time::sleep(Duration::from_millis(2)).await;
                            }
                            match error {
                                Some(error) => Err(skillport_core::ipc_error::IpcError::new(
                                    "internal.unexpected",
                                    error,
                                    true,
                                )),
                                None if empty => Ok(Library{target:"local".into(),..Default::default()}),
                                None => {
                                    let skill=serde_json::from_value(serde_json::json!({
                                        "id":"alpha-skill","uid":"alpha-uid","name":"alpha-skill",
                                        "description":"Reviews pull requests","file_path":"/alpha",
                                        "is_central":true,"scanned_at":"","created_at":"","updated_at":"",
                                        "linked_agents":[],"shared_root_agents":[],"tags":[],"is_source_unknown":true
                                    })).unwrap();
                                    Ok(Library{target:"local".into(),rows:vec![skillport_desktop::views::central::Row::new(skill,None,false)],..Default::default()})
                                },
                            }
                        })
                    }),
                    cx,
                )
            });
            let intents = cx.new(|_| ImportIntentModel::default());
            let startup = StartupModel::create(startup_source.clone(), cx);
            let data_watch = DataWatchModel::create(marker.clone(), cx);
            (
                settings,
                target,
                platform_model,
                projects,
                central,
                intents,
                startup,
                data_watch,
            )
        });
    if let Some(progress) = options.early_migration {
        startup.update(cx, |model, cx| model.on_migration(&progress, cx));
    }
    if let Some(intent) = options.pending_import {
        intents.update(cx, |model, cx| model.deliver(&intent, cx));
    }
    let auto_check = !options.updates.is_empty();
    let update_source: Arc<dyn UpdateSource> = options
        .update_source
        .unwrap_or_else(|| Arc::new(Updates(Mutex::new(options.updates))));
    let updates = cx.new(|_| AppUpdateModel::new(update_source));
    let rules = cx.new(|_| {
        use skillport_desktop::{core_state::CoreState, models::rules::RulesModel};
        RulesModel::new(
            options
                .rules
                .unwrap_or_else(|| Arc::new(CoreState::pending())),
        )
    });
    let usage = cx.new(|_| {
        UsageModel::new(options.usage.unwrap_or_else(|| {
            Arc::new(skillport_desktop::models::usage::CoreSource(
                skillport_desktop::core_state::CoreState::pending(),
                Arc::new(skillport_core::events::NoopEventSink),
            ))
        }))
    });
    let skill_audit = cx.new(|_| {
        use skillport_desktop::models::skill_audit::{LiveSkillAuditSource, SkillAuditModel};
        SkillAuditModel::new(options.skill_audit.unwrap_or_else(|| {
            Arc::new(LiveSkillAuditSource(
                skillport_desktop::core_state::CoreState::pending(),
            ))
        }))
    });
    let obsidian = cx.new(|_| {
        use skillport_desktop::models::obsidian::{CoreSource, ObsidianModel};
        ObsidianModel::new(
            options
                .obsidian
                .unwrap_or_else(|| Arc::new(CoreSource(settings_core.clone()))),
        )
    });
    let deps = ShellDeps {
        usage: usage.clone(),
        skill_audit: skill_audit.clone(),
        obsidian: obsidian.clone(),
        rules,
        marketplace: cx.new(|_| {
            use skillport_desktop::models::marketplace::{CoreSource, MarketplaceModel};
            MarketplaceModel::new(
                options
                    .marketplace
                    .unwrap_or_else(|| Arc::new(CoreSource(settings_core.clone()))),
            )
        }),
        skills_cli: cx.new(|_| {
            use skillport_desktop::models::skills_cli::{CoreSource, SkillsCliModel};
            SkillsCliModel::new(options.skills_cli.unwrap_or_else(|| {
                Arc::new(CoreSource(
                    settings_core.clone(),
                    Arc::new(skillport_core::events::NoopEventSink),
                ))
            }))
        }),
        dashboard: cx.new(|_| {
            skillport_desktop::models::dashboard::DashboardModel::new(
                options.dashboard.unwrap_or_else(|| {
                    Arc::new(skillport_desktop::core_state::CoreState::pending())
                }),
            )
        }),
        central: central.clone(),
        import_intents: intents.clone(),
        target: target.clone(),
        platforms: platform_model.clone(),
        projects: projects.clone(),
        startup: startup.clone(),
        data_watch: data_watch.clone(),
        start: options.start,
        settings: SettingsPageDeps {
            updates: updates.clone(),
            auto_check,
            data_dir: std::env::temp_dir().join("skillport-shell-test"),
            fonts: options.fonts.unwrap_or_else(font_catalog),
            core: settings_core.clone(),
            data_source: options.settings_source,
            platforms: platform_model.clone(),
            target: target.clone(),
        },
    };
    let appearance_store = Arc::new(AppearanceMemory::default());
    let appearance_deps = AppearanceDeps {
        store: appearance_store.clone(),
        probe: {
            let system = options.system;
            Rc::new(move || system)
        },
        sink: Rc::new(|_, _, _| {}),
        overrides: SystemOverrides::default(),
    };
    let appearance_slot = Rc::new(std::cell::RefCell::new(None));
    let slot = appearance_slot.clone();
    // After `mount`'s `theme::init`, as the app installs it after
    // `gpui_kit::init`; `AppShell` reads the global.
    let (view, vcx) = mount(cx, move |window, cx| {
        *slot.borrow_mut() = Some(AppearanceModel::install(appearance_deps, cx));
        AppShell::new(deps, window, cx)
    });
    let appearance = appearance_slot
        .borrow_mut()
        .take()
        .expect("appearance installed");
    // After `mount` (which runs `gpui_kit::init`): the palette field's keys
    // must come after the library's `Input` keys, as in the app.
    vcx.update(|_, cx| shell::bind_keys(cx));
    vcx.simulate_resize(size(gpui::px(WIDE.0), gpui::px(WIDE.1)));
    let harness = Harness {
        view,
        settings,
        appearance,
        appearance_store,
        settings_core,
        applied_languages,
        applied_fonts,
        target,
        platforms: platform_model,
        projects,
        updates,
        central,
        obsidian,
        usage,
        skill_audit,
        intents,
        startup,
        data_watch,
        store,
        platform_source,
        startup_source,
        marker,
        central_loads,
        central_empty,
        central_error,
    };
    let settled = |cx: &gpui::App| {
        let settings =
            harness.settings.read(cx).is_loaded() && harness.appearance.read(cx).is_loaded();
        let startup = harness.startup.read(cx).state();
        if recovering {
            return settings && startup.needs_recovery();
        }
        let target = harness.target.read(cx).state().is_resolved();
        let is_local = harness.target.read(cx).state().active().kind
            == skillport_core::targets::TargetKind::Local;
        let projects =
            !wait_for_projects || !is_local || !harness.projects.read(cx).projects().is_empty();
        let platforms = !wait_for_platforms
            || (harness.platforms.read(cx).central_count().is_some()
                && !harness.platforms.read(cx).is_refreshing());
        let baseline = harness.data_watch.read(cx).baseline().last().is_some();
        settings && startup.is_ready() && target && projects && platforms && baseline
    };
    let start = std::time::Instant::now();
    let mut frames = 0;
    while frames < 400 || start.elapsed() < patience {
        frames += 1;
        redraw(vcx);
        if vcx.update(|_, cx| settled(cx)) {
            redraw(vcx);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    vcx.update(|_, cx| {
        assert!(
            settled(cx),
            "mount_shell_with did not settle after {frames} frames ({:?}): settings={} appearance={} startup={:?} target={} projects={} platforms=({:?}, refreshing={}) baseline={:?}",
            start.elapsed(),
            harness.settings.read(cx).is_loaded(),
            harness.appearance.read(cx).is_loaded(),
            harness.startup.read(cx).state(),
            harness.target.read(cx).state().is_resolved(),
            harness.projects.read(cx).projects().len(),
            harness.platforms.read(cx).central_count(),
            harness.platforms.read(cx).is_refreshing(),
            harness.data_watch.read(cx).baseline().last(),
        );
    });
    harness.store.take();
    harness.appearance_store.take();
    harness.applied_languages.borrow_mut().clear();
    harness.applied_fonts.borrow_mut().clear();
    (harness, vcx)
}

/// How long something that must happen may take: the tests share the machine
/// with others, so this is no measure of speed.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// Run the executor (and the core runtime) until `done` holds.
#[track_caller]
pub fn settle(cx: &mut VisualTestContext, done: impl Fn(&gpui::App) -> bool) {
    settle_for(cx, PATIENCE, done);
}

/// [`settle`] that does not give up before `patience` is over.
#[track_caller]
pub fn settle_for(
    cx: &mut VisualTestContext,
    patience: Duration,
    done: impl Fn(&gpui::App) -> bool,
) {
    let start = std::time::Instant::now();
    let mut frames = 0;
    while frames < 400 || start.elapsed() < patience {
        frames += 1;
        redraw(cx);
        if cx.update(|_, cx| done(cx)) {
            redraw(cx);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "the shell did not settle after {frames} frames ({:?})",
        start.elapsed()
    );
}
