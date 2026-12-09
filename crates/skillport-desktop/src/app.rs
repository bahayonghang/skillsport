//! Application start-up: single instance, deep links, GPUI, theme, material,
//! the skeleton window.

use gpui::{
    size, App, AppContext as _, Entity, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions,
};

use crate::bridge;
use crate::i18n::{self, keys, t};
use crate::launch::{
    self, Dispatched, ForwardOpenUrls as _, LaunchRouter, ShellMessage, ShellReceiver,
};
use crate::models::central::{core_source, CentralModel};
use crate::models::import_intent::ImportIntentModel;
use crate::platform::protocol::{self, ProtocolRegistration};
use crate::platform::single_instance::{self, Acquired, InstanceName, PrimaryInstance};
use crate::platform::{self, launch_args, material::resolve_backdrop};
use crate::shell::skeleton::SkeletonView;
use crate::theme::{self, tokens::size as metrics};
use crate::ui;

/// Same identifier as 1.x (spec §6.1).
pub const APP_ID: &str = "com.bahayonghang.skillport";

pub fn run() {
    // Debug builds: `--gallery` shows the component gallery instead, before
    // any single-instance, registry or database work.
    #[cfg(debug_assertions)]
    if let Some(options) = crate::gallery::GalleryOptions::from_args(std::env::args()) {
        crate::gallery::run(options);
        return;
    }

    // W1-06 passes the stored `ui_language_v2` setting here.
    let language = i18n::resolve_language(None, i18n::system_language());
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

    let backdrop = resolve_backdrop(platform::material_inputs());
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .forward_open_urls(router.sender())
        .run(move |cx| {
            i18n::switch_language(language, cx);
            gpui_kit::init(cx);
            theme::init(backdrop, theme::mode_for(cx.window_appearance()), cx);
            ui::init(cx);
            bridge::install_quit_hook(cx);

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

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
            let import_intents = cx.new(|_| ImportIntentModel::default());
            start_shell_pump(receiver, router, import_intents.clone(), cx);

            let database = skillport_core::paths::app_database_path();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let central = cx.new(|cx| CentralModel::new(core_source(database), cx));
                cx.new(|cx| SkeletonView::new(central, import_intents, window, cx))
            })
            .detach_and_log_err(cx);
        });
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
    let outcome = ProtocolRegistration::for_current_exe(launch_args::SCHEME, APP_ID)
        .and_then(|registration| protocol::ensure_registered(&registration));
    match outcome {
        Ok(protocol::RepairOutcome::Repaired(status)) => tracing::info!(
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
    import_intents: Entity<ImportIntentModel>,
    cx: &mut App,
) {
    router.mark_ready();
    cx.spawn(async move |cx| {
        while let Ok(message) = receiver.recv().await {
            cx.update(|cx| {
                if launch::dispatch(message, &router, &import_intents, cx) == Dispatched::Activate {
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
