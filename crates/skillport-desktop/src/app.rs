//! Application start-up: single instance, deep links, GPUI, theme, material,
//! the shell window.

use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    size, App, AppContext as _, Entity, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions,
};

use crate::bridge;
use crate::core_state::CoreState;
use crate::i18n::{keys, t};
use crate::launch::{
    self, Dispatched, ForwardOpenUrls as _, LaunchRouter, ShellConsumers, ShellMessage,
    ShellReceiver,
};
use crate::models::appearance::{AppearanceDeps, AppearanceModel};
use crate::models::central::CentralModel;
use crate::models::data_watch::{CoreMarkerSource, DataWatchModel};
use crate::models::import_intent::ImportIntentModel;
use crate::models::platforms::{CorePlatformSource, PlatformModel};
use crate::models::projects::{CoreProjectsSource, ProjectsModel};
use crate::models::settings::{SettingsDeps, SettingsModel};
use crate::models::startup::{CoreStartup, StartupModel};
use crate::models::target::{CoreTargetSource, TargetModel};
use crate::platform::protocol::{self, ProtocolRegistration};
use crate::platform::single_instance::{self, Acquired, InstanceName, PrimaryInstance};
use crate::platform::{self, launch_args};
use crate::shell::route::Route;
use crate::shell::settings::SettingsPageDeps;
use crate::shell::{self, AppShell, ShellDeps};
use crate::theme::tokens::size as metrics;
use crate::ui;

/// Same identifier as 1.x (spec §6.1).
pub const APP_ID: &str = "com.bahayonghang.skillport";

/// How long the first window waits for the stored theme / material, language
/// and fonts, so it does not open with the defaults and then flip. On timeout
/// it opens with the defaults and switches when the settings arrive.
const APPEARANCE_WAIT: Duration = Duration::from_millis(600);

pub fn run() {
    // Debug builds: `--gallery` shows the component gallery instead, before
    // any single-instance, registry or database work.
    #[cfg(debug_assertions)]
    if let Some(options) = crate::gallery::GalleryOptions::from_args(std::env::args()) {
        crate::gallery::run(options);
        return;
    }

    // `main` has already installed any `--data-dir` / `SKILLPORT_DATA_DIR`
    // override, so this is the directory the whole process uses.
    let data_dir = skillport_core::paths::app_data_dir();
    let argv: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let (sender, receiver) = launch::shell_channel();

    // A second launch forwards its argv to the primary and exits before any
    // window, database or registry work.
    let _instance = become_primary_or_exit(&data_dir, &argv, sender.clone());
    check_protocol_registration();

    let router = LaunchRouter::new(sender);
    // Cold start: queued in core until the import model is ready.
    router.submit_args(&argv);

    // The database opens, migrates and recovers on the core runtime while
    // GPUI creates the GPU device and the window (W1-09); every model waits
    // on `core` until the attempt installs the ready state.
    let core = CoreState::pending();
    let startup_source = CoreStartup::begin(
        core.clone(),
        skillport_core::paths::app_database_path(),
        router.event_sink(),
    );
    // The palette needs Central on every route. Overlap that first read with
    // device creation, but keep its owner until the entity takes over.
    let central = CentralModel::preload(core.clone());
    crate::perf::mark("pre-gpui");

    crate::platform::application()
        .with_assets(ui::AppAssets)
        .forward_open_urls(router.sender())
        .run(move |cx| {
            crate::perf::mark("gpui-run");
            // Validate the snapshot during kit/theme initialization rather
            // than racing the synchronous creation of the first window.
            let central = cx.new(|cx| central(cx).with_events(router.event_sink()));
            // Resolve the live-target gate in the same window as validation.
            let target = TargetModel::create(
                Arc::new(CoreTargetSource::new(core.clone(), router.event_sink())),
                cx,
            );
            // Names the code family first so gpui-component skips its
            // ~0.4 s monospace probe (theme/kit.rs).
            crate::theme::preinstall(cx);
            gpui_kit::init(cx);
            crate::perf::mark("kit-init");
            let startup = StartupModel::create(startup_source, cx);
            // Runs `theme::init`, so `ui::init` comes after it.
            let appearance = AppearanceModel::install(AppearanceDeps::production(core.clone()), cx);
            crate::perf::mark("theme-init");
            ui::init(cx);
            shell::bind_keys(cx);
            // Applies the system language now and the stored `ui_language_v2`
            // (spec §6.2) and font preference once read, before the first
            // window when the read beats `APPEARANCE_WAIT`.
            let settings = SettingsModel::install(SettingsDeps::production(core.clone()), cx);
            #[cfg(debug_assertions)]
            crate::models::appearance::debug::install(cx);
            // Registered before the core shutdown hook; a no-op without
            // `--perf-report`.
            crate::perf::install(cx);
            bridge::install_quit_hook(cx);

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let import_intents = cx.new(|_| ImportIntentModel::default());
            let models = ShellModels::create(&core, &router, startup, central, target, cx);
            let consumers = ShellConsumers {
                usage: Some(models.usage.clone()),
                skills_cli: Some(models.skills_cli.clone()),
                central: Some(models.central.clone()),
                import_intents: import_intents.clone(),
                projects: Some(models.projects.clone()),
                startup: Some(models.startup.clone()),
            };
            start_shell_pump(receiver, router, consumers, cx);

            let ready =
                futures_util::future::join(appearance.read(cx).ready(), settings.read(cx).ready());
            // A failed start-up cannot load settings: show recovery at once.
            let recovery = models.startup.read(cx).recovery_needed();
            crate::perf::mark("models-created");
            cx.spawn(async move |cx| {
                let timeout = cx.background_executor().timer(APPEARANCE_WAIT);
                let (ready, recovery) = (pin!(ready), pin!(recovery));
                let settled = futures_util::future::select(ready, recovery);
                futures_util::future::select(settled, pin!(timeout)).await;
                crate::perf::mark("appearance-wait-done");
                cx.update(|cx| open_main_window(appearance, import_intents, core, models, cx));
            })
            .detach();
        });
}

/// The per-target models behind the title bar and sidebar, start-up and the
/// external-change watcher.
struct ShellModels {
    usage: Entity<crate::models::usage::UsageModel>,
    marketplace: Entity<crate::models::marketplace::MarketplaceModel>,
    skills_cli: Entity<crate::models::skills_cli::SkillsCliModel>,
    central: Entity<CentralModel>,
    target: Entity<TargetModel>,
    platforms: Entity<PlatformModel>,
    projects: Entity<ProjectsModel>,
    startup: Entity<StartupModel>,
    data_watch: Entity<DataWatchModel>,
}

impl ShellModels {
    fn create(
        core: &CoreState,
        router: &LaunchRouter,
        startup: Entity<StartupModel>,
        central: Entity<CentralModel>,
        target: Entity<TargetModel>,
        cx: &mut App,
    ) -> Self {
        let events = router.event_sink();
        Self {
            usage: cx.new(|_| {
                use crate::models::usage::{CoreSource, UsageModel};
                UsageModel::new(Arc::new(CoreSource(core.clone(), events.clone())))
            }),
            marketplace: cx.new(|_| {
                use crate::models::marketplace::{CoreSource, MarketplaceModel};
                MarketplaceModel::new(Arc::new(CoreSource(core.clone())))
            }),
            skills_cli: cx.new(|_| {
                use crate::models::skills_cli::{CoreSource, SkillsCliModel};
                SkillsCliModel::new(Arc::new(CoreSource(core.clone(), events.clone())))
            }),
            startup,
            central,
            data_watch: DataWatchModel::create(Arc::new(CoreMarkerSource::new(core.clone())), cx),
            target,
            platforms: PlatformModel::create(Arc::new(CorePlatformSource::new(core.clone())), cx),
            projects: ProjectsModel::create(
                Arc::new(CoreProjectsSource::new(core.clone(), events)),
                cx,
            ),
        }
    }
}

fn open_main_window(
    appearance: Entity<AppearanceModel>,
    import_intents: Entity<ImportIntentModel>,
    core: CoreState,
    models: ShellModels,
    cx: &mut App,
) {
    let backdrop = appearance.read(cx).resolved().material.backdrop;
    let window_size = size(metrics::WINDOW_W, metrics::WINDOW_H);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, window_size, cx)),
        window_min_size: Some(size(metrics::WINDOW_MIN_W, metrics::WINDOW_MIN_H)),
        titlebar: Some(TitlebarOptions {
            title: Some(t(keys::app::name)),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_background: backdrop.window_background(),
        app_id: Some(APP_ID.to_string()),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        crate::perf::mark("window-created");
        appearance.update(cx, |model, cx| model.attach_window(window, cx));
        crate::models::detail::DetailServices::install(
            core.clone(),
            models.platforms.clone(),
            models.central.clone(),
            models.target.clone(),
            cx,
        );
        let dashboard = cx.new(|_| {
            crate::models::dashboard::DashboardModel::new(std::sync::Arc::new(core.clone()))
        });
        let obsidian = cx.new(|_| {
            use crate::models::obsidian::{CoreSource, ObsidianModel};
            ObsidianModel::new(Arc::new(CoreSource(core.clone())))
        });
        let rules = cx.new(|_| crate::models::rules::RulesModel::new(Arc::new(core.clone())));
        let skill_audit = cx.new(|_| {
            use crate::models::skill_audit::{LiveSkillAuditSource, SkillAuditModel};
            SkillAuditModel::new(Arc::new(LiveSkillAuditSource(core.clone())))
        });
        let settings =
            SettingsPageDeps::production(core, models.platforms.clone(), models.target.clone(), cx);
        let deps = ShellDeps {
            obsidian,
            rules,
            marketplace: models.marketplace,
            usage: models.usage,
            skill_audit,
            skills_cli: models.skills_cli,
            dashboard,
            central: models.central,
            import_intents,
            target: models.target,
            platforms: models.platforms,
            projects: models.projects,
            startup: models.startup,
            data_watch: models.data_watch,
            start: Route::startup(crate::perf::scenario()),
            settings,
        };
        cx.new(|cx| AppShell::new(deps, window, cx))
    })
    .detach_and_log_err(cx);
}

/// Acquire the single-instance lock, or forward `argv` to the running
/// instance and exit. If the lock cannot be set up at all the app still
/// starts (as a lone instance) rather than refusing to run.
fn become_primary_or_exit(
    data_dir: &std::path::Path,
    argv: &[String],
    sender: launch::ShellSender,
) -> Option<PrimaryInstance> {
    let name = InstanceName::for_data_dir(APP_ID, data_dir);
    let on_forward = move |forwarded| {
        let _ = sender.try_send(ShellMessage::Forwarded(forwarded));
    };
    match single_instance::acquire(&name, on_forward) {
        Ok(Acquired::Primary(instance)) => Some(instance),
        Ok(Acquired::Secondary) => {
            match single_instance::forward(&name, argv, single_instance::FORWARD_TIMEOUT) {
                Ok(_) => std::process::exit(0),
                Err(error) => {
                    tracing::warn!(
                        code = "single_instance_forward_failed",
                        error = %error,
                        "Could not reach the running instance"
                    );
                    std::process::exit(1)
                }
            }
        }
        Err(error) => {
            tracing::warn!(
                code = "single_instance_unavailable",
                kind = ?error.kind(),
                "Single-instance lock unavailable; continuing alone"
            );
            None
        }
    }
}

/// Start-up self-check of `HKCU\Software\Classes\skillport` (Windows).
fn check_protocol_registration() {
    let outcome = ProtocolRegistration::for_startup(
        launch_args::SCHEME,
        APP_ID,
        skillport_core::paths::app_data_dir_override(),
    )
    .and_then(|registration| {
        registration
            .as_ref()
            .map(protocol::ensure_registered)
            .transpose()
    });
    match outcome {
        Ok(Some(protocol::RepairOutcome::Repaired(status))) => tracing::info!(
            code = "protocol_registration_repaired",
            previous = ?status,
            "Repaired the skillport:// registration"
        ),
        Ok(_) => {}
        Err(error) => tracing::warn!(
            code = "protocol_registration_check_failed",
            kind = ?error.kind(),
            "Could not check the skillport:// registration"
        ),
    }
}

/// Drain the shell channel on the UI thread for the app's lifetime. The import
/// model exists before this runs, so marking the queue ready here is the 2.0
/// counterpart of 1.x `mark_import_intent_frontend_ready`.
fn start_shell_pump(
    receiver: ShellReceiver,
    router: LaunchRouter,
    consumers: ShellConsumers,
    cx: &mut App,
) {
    router.mark_ready();
    cx.spawn(async move |cx| {
        while let Ok(message) = receiver.recv().await {
            cx.update(|cx| {
                if launch::dispatch(message, &router, &consumers, cx) == Dispatched::Activate {
                    raise_main_window(cx);
                }
            });
        }
    })
    .detach();
}

fn raise_main_window(cx: &mut App) {
    let Some(window) = cx.windows().into_iter().next() else {
        return;
    };
    let _ = window.update(cx, |_, window, _| platform::raise_window(window));
}
