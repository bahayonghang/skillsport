//! SkillPort 1.x Tauri shell: IPC command adapters, window and plugin wiring.
//!
//! Domain logic and the registered operations live in `skillport_core`; this
//! crate only translates Tauri inputs and owns window-bound behaviour.

pub mod commands;
pub mod event_bridge;
#[cfg(feature = "ipc-codegen")]
pub mod ipc_codegen;
pub mod ipc_registry;
pub mod services;
pub mod startup_host;

use skillport_core::{logging, paths};
use tauri::Manager;
use tauri_plugin_deep_link::DeepLinkExt;

use event_bridge::TauriEventSink;

fn focus_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        tracing::warn!(
            code = "main_window_unavailable",
            "Could not focus the main window"
        );
        return;
    };

    if window.is_minimized().unwrap_or(false) && window.unminimize().is_err() {
        tracing::warn!(
            code = "main_window_unminimize_failed",
            "Could not restore the main window"
        );
    }
    if window.show().is_err() {
        tracing::warn!(
            code = "main_window_show_failed",
            "Could not show the main window"
        );
    }
    if window.set_focus().is_err() {
        tracing::warn!(
            code = "main_window_focus_failed",
            "Could not focus the main window"
        );
    }
    #[cfg(target_os = "windows")]
    if !force_windows_foreground(&window) {
        tracing::warn!(
            code = "main_window_foreground_failed",
            "Could not bring the main window to the foreground"
        );
    }
}

#[cfg(target_os = "windows")]
fn force_windows_foreground(window: &tauri::WebviewWindow) -> bool {
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(window: isize, process_id: *mut u32) -> u32;
        fn AttachThreadInput(attach: u32, attach_to: u32, value: i32) -> i32;
        fn BringWindowToTop(window: isize) -> i32;
        fn SetForegroundWindow(window: isize) -> i32;
        fn SetFocus(window: isize) -> isize;
        fn GetCurrentThreadId() -> u32;
    }

    let Ok(handle) = window.hwnd() else {
        return false;
    };
    let target = handle.0 as isize;

    // Windows normally rejects focus stealing across input queues. Temporarily
    // attach to the foreground queue so a user-initiated URI activation can
    // restore the already-running primary window.
    unsafe {
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, std::ptr::null_mut());
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, 1) != 0;
        let brought_to_top = BringWindowToTop(target) != 0;
        let focused = SetForegroundWindow(target) != 0;
        SetFocus(target);
        if attached {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
        brought_to_top && focused && GetForegroundWindow() == target
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[allow(deprecated)]
pub fn run() {
    tauri::Builder::default()
        .manage(skillport_core::services::deep_link::ImportIntentState::default())
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            focus_main_window(app);

            let state = app.state::<skillport_core::services::deep_link::ImportIntentState>();
            match skillport_core::services::deep_link::parse_import_intent_from_argv(&argv)
                .and_then(|intent| {
                    skillport_core::services::deep_link::submit_import_intent(
                        &TauriEventSink::new(app),
                        state.inner(),
                        intent,
                    )
                }) {
                Ok(()) => {}
                Err(error) => tracing::warn!(
                    code = error.code(),
                    argument_count = argv.len(),
                    "Rejected warm-instance import intent"
                ),
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_sql::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            logging::init_file_logging().map_err(std::io::Error::other)?;

            match app.deep_link().get_current() {
                Ok(Some(urls)) => {
                    let state =
                        app.state::<skillport_core::services::deep_link::ImportIntentState>();
                    for url in urls {
                        if let Err(error) =
                            skillport_core::services::deep_link::submit_import_deep_link(
                                &TauriEventSink::new(app.handle()),
                                state.inner(),
                                url.as_str(),
                            )
                        {
                            tracing::warn!(
                                code = error.code(),
                                "Rejected cold-start import intent"
                            );
                        }
                    }
                }
                Ok(None) => {}
                Err(_) => tracing::warn!(
                    code = "deep_link_current_unavailable",
                    "Could not inspect the cold-start deep link"
                ),
            }

            let db_path = paths::app_database_path();
            if !app.manage(skillport_core::services::startup::StartupCoordinator::new(
                db_path,
            )) {
                return Err(
                    std::io::Error::other("Startup coordinator is already installed").into(),
                );
            }
            let app_handle = app.handle().clone();
            tauri::async_runtime::block_on(async {
                let coordinator =
                    app_handle.state::<skillport_core::services::startup::StartupCoordinator>();
                let _operation = coordinator.lock_operation().await;
                skillport_core::services::startup::run_startup_attempt(
                    &startup_host::TauriStartupHost::new(app_handle.clone()),
                    coordinator.inner(),
                    false,
                )
                .await;
            });
            Ok(())
        })
        .invoke_handler(crate::runtime_command_handler!())
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    /// Same guard as skillport-core: the 1.x shell must be tested with the
    /// serde_json feature set it ships with (no gpui-pre `preserve_order`).
    #[test]
    fn serde_json_maps_keep_the_sorted_key_order_of_the_shipped_binary() {
        let value = serde_json::json!({ "b": 1, "a": { "d": 2, "c": 3 } });
        assert_eq!(value.to_string(), r#"{"a":{"c":3,"d":2},"b":1}"#);
    }
}
