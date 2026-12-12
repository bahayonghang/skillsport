use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{div, size, Context, Entity, IntoElement, Render, TestAppContext, Window, WindowHandle};

use super::{
    resolve, AppearanceDeps, AppearanceModel, AppearanceStore, StoreFuture, StoredAppearance,
    SyncMoment, ThemePreference,
};
use crate::platform::material::{Backdrop, BackdropPreference, HostOs, OpaqueReason};
use crate::platform::{SystemOverrides, SystemSettings, WindowCommand};
use crate::theme::tokens::{size as metrics, Mode, Tokens};
use crate::theme::{self, Appearance};

const CAPABLE: SystemSettings = SystemSettings::WINDOWS_11_DEFAULTS;

// ---- pure ---------------------------------------------------------------

#[test]
fn stored_values_parse_with_defaults_and_the_legacy_fallback() {
    use BackdropPreference::{Mica, MicaAlt, Solid};
    use ThemePreference::{Dark, Light, System};
    type Stored<'a> = (Option<&'a str>, Option<&'a str>, Option<&'a str>);
    let cases: [(Stored, ThemePreference, BackdropPreference); 10] = [
        ((None, None, None), System, Mica),
        ((Some("light"), None, None), Light, Mica),
        ((Some("dark"), Some("mica_alt"), None), Dark, MicaAlt),
        ((Some("system"), Some("solid"), Some("mica")), System, Solid),
        // 1.x keys and junk never select a theme (`black` is 2.1).
        ((Some("glass-dark"), None, None), System, Mica),
        ((Some("black"), None, None), System, Mica),
        // Legacy material only when `backdrop` is absent or invalid.
        ((None, None, Some("off")), System, Solid),
        ((None, None, Some("mica")), System, Mica),
        ((None, Some("acrylic"), Some("off")), System, Solid),
        ((None, Some("mica"), Some("off")), System, Mica),
    ];
    for ((theme_v2, backdrop, legacy), theme, expected) in cases {
        assert_eq!(
            StoredAppearance::from_settings(theme_v2, backdrop, legacy),
            StoredAppearance {
                theme,
                backdrop: expected
            },
            "{theme_v2:?} {backdrop:?} {legacy:?}"
        );
    }
    assert_eq!(
        StoredAppearance::READ_KEYS,
        ["theme_v2", "backdrop", "window_material_v1"]
    );
}

#[test]
fn theme_preference_round_trips_and_resolves_against_the_system() {
    for theme in [
        ThemePreference::System,
        ThemePreference::Light,
        ThemePreference::Dark,
    ] {
        assert_eq!(
            ThemePreference::from_setting(theme.as_setting()),
            Some(theme)
        );
    }
    assert_eq!(ThemePreference::System.resolve(Mode::Dark), Mode::Dark);
    assert_eq!(ThemePreference::System.resolve(Mode::Light), Mode::Light);
    assert_eq!(ThemePreference::Light.resolve(Mode::Dark), Mode::Light);
    assert_eq!(ThemePreference::Dark.resolve(Mode::Light), Mode::Dark);
}

#[test]
fn resolve_combines_theme_material_and_motion() {
    let stored = StoredAppearance {
        theme: ThemePreference::Dark,
        backdrop: BackdropPreference::MicaAlt,
    };
    let resolved = resolve(stored, CAPABLE, Mode::Light);
    assert_eq!(
        resolved.mode,
        Mode::Dark,
        "a fixed theme ignores the system"
    );
    assert_eq!(resolved.material.backdrop, Backdrop::MicaAlt);
    assert!(!resolved.reduce_motion);

    let reduced = SystemSettings {
        client_area_animation: Some(false),
        transparency_effects: Some(false),
        ..CAPABLE
    };
    let resolved = resolve(stored, reduced, Mode::Light);
    assert!(resolved.reduce_motion);
    assert_eq!(resolved.material.backdrop, Backdrop::Opaque);
    assert_eq!(
        resolved.material.opaque_reason,
        Some(OpaqueReason::TransparencyOff)
    );
    // An unanswered animation query keeps motion on.
    let unknown = SystemSettings {
        client_area_animation: None,
        ..CAPABLE
    };
    assert!(!resolve(stored, unknown, Mode::Light).reduce_motion);
}

#[test]
fn overrides_replace_only_what_they_set() {
    let overrides = SystemOverrides {
        os_build: Some(22000),
        high_contrast: Some(true),
        transparency_effects: None,
        client_area_animation: Some(false),
    };
    let applied = overrides.apply(CAPABLE);
    assert_eq!(applied.os, HostOs::Windows { build: Some(22000) });
    assert!(applied.high_contrast);
    assert_eq!(applied.transparency_effects, Some(true));
    assert_eq!(applied.client_area_animation, Some(false));
    assert_eq!(SystemOverrides::default().apply(CAPABLE), CAPABLE);
    let other = SystemSettings {
        os: HostOs::Other,
        ..CAPABLE
    };
    assert_eq!(overrides.apply(other).os, HostOs::Other);
}

// ---- model --------------------------------------------------------------

#[derive(Default)]
struct MemoryStore {
    values: Mutex<HashMap<&'static str, &'static str>>,
    writes: Mutex<Vec<(&'static str, &'static str)>>,
    fail_load: bool,
}

impl AppearanceStore for MemoryStore {
    fn load(&self) -> StoreFuture<StoredAppearance> {
        let values = self.values.lock().unwrap().clone();
        let fail = self.fail_load;
        Box::pin(async move {
            // Needs the tokio reactor: proves the load runs on the core runtime.
            tokio::time::sleep(Duration::from_millis(1)).await;
            if fail {
                return Err("settings unavailable".into());
            }
            let get = |key: &str| values.get(key).copied();
            Ok(StoredAppearance::from_settings(
                get("theme_v2"),
                get("backdrop"),
                get("window_material_v1"),
            ))
        })
    }

    fn save(&self, key: &'static str, value: &'static str) -> StoreFuture<()> {
        self.writes.lock().unwrap().push((key, value));
        self.values.lock().unwrap().insert(key, value);
        Box::pin(async { Ok(()) })
    }
}

type Sent = Rc<RefCell<Vec<(WindowCommand, SyncMoment)>>>;

struct Harness {
    model: Entity<AppearanceModel>,
    store: Arc<MemoryStore>,
    system: Rc<Cell<SystemSettings>>,
    sent: Sent,
}

fn install(cx: &mut TestAppContext, store: MemoryStore, system_mode: Mode) -> Harness {
    cx.executor().allow_parking();
    let store = Arc::new(store);
    let system = Rc::new(Cell::new(CAPABLE));
    let sent: Sent = Rc::default();
    let deps = AppearanceDeps {
        store: store.clone(),
        probe: {
            let system = system.clone();
            Rc::new(move || system.get())
        },
        sink: {
            let sent = sent.clone();
            Rc::new(move |_, command, moment| sent.borrow_mut().push((command, moment)))
        },
        overrides: SystemOverrides::default(),
    };
    let model = cx.update(|cx| {
        gpui_kit::init(cx);
        let model = AppearanceModel::install(deps, cx);
        // The test platform has no system mode to read; set it explicitly.
        model.update(cx, |model, _| model.system_mode = system_mode);
        model
    });
    Harness {
        model,
        store,
        system,
        sent,
    }
}

fn wait_loaded(harness: &Harness, cx: &mut TestAppContext) {
    for _ in 0..500 {
        cx.run_until_parked();
        if harness.model.read_with(cx, |model, _| model.is_loaded()) {
            cx.run_until_parked();
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("appearance never loaded");
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn open_window(harness: &Harness, cx: &mut TestAppContext) -> WindowHandle<Empty> {
    let model = harness.model.clone();
    let window_size = size(metrics::WINDOW_MIN_W, metrics::WINDOW_MIN_H);
    let handle = cx.open_window(window_size, move |window, cx| {
        model.update(cx, |model, cx| model.attach_window(window, cx));
        Empty
    });
    cx.run_until_parked();
    handle
}

fn appearance(cx: &mut TestAppContext) -> Appearance {
    cx.update(|cx| *cx.global::<Appearance>())
}

fn last_sent(harness: &Harness) -> (WindowCommand, SyncMoment) {
    *harness.sent.borrow().last().expect("a window command")
}

fn take_sent(harness: &Harness) -> Vec<(WindowCommand, SyncMoment)> {
    std::mem::take(&mut *harness.sent.borrow_mut())
}

#[gpui::test]
fn stored_choices_apply_after_load(cx: &mut TestAppContext) {
    let store = MemoryStore::default();
    store
        .values
        .lock()
        .unwrap()
        .extend([("theme_v2", "dark"), ("window_material_v1", "off")]);
    let harness = install(cx, store, Mode::Light);
    wait_loaded(&harness, cx);

    let model = harness
        .model
        .read_with(cx, |model, _| (model.stored(), model.resolved()));
    assert_eq!(model.0.theme, ThemePreference::Dark);
    assert_eq!(
        model.0.backdrop,
        BackdropPreference::Solid,
        "legacy off -> solid"
    );
    assert_eq!(model.1.material.backdrop, Backdrop::Opaque);
    assert_eq!(
        appearance(cx),
        Appearance {
            backdrop: Backdrop::Opaque,
            mode: Mode::Dark
        }
    );
    assert_eq!(cx.update(|cx| theme::tokens(cx)), Tokens::dark().opaque());
    // Reading the legacy key never writes anything.
    assert!(harness.store.writes.lock().unwrap().is_empty());
}

#[gpui::test]
fn a_failed_load_keeps_the_defaults_and_reports_it(cx: &mut TestAppContext) {
    let store = MemoryStore {
        fail_load: true,
        ..Default::default()
    };
    let harness = install(cx, store, Mode::Light);
    wait_loaded(&harness, cx);
    harness.model.read_with(cx, |model, _| {
        assert_eq!(model.stored(), StoredAppearance::default());
        assert_eq!(model.last_error(), Some("settings unavailable"));
    });
    assert_eq!(appearance(cx).backdrop, Backdrop::Mica);
}

#[gpui::test]
fn the_window_gets_its_state_before_the_first_frame(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Mode::Dark);
    wait_loaded(&harness, cx);
    take_sent(&harness);
    open_window(&harness, cx);
    let sent = take_sent(&harness);
    assert_eq!(
        sent.first(),
        Some(&(
            WindowCommand {
                dark: true,
                background: Some(Backdrop::Mica)
            },
            SyncMoment::FirstFrame
        ))
    );
}

#[gpui::test]
fn every_theme_and_material_switches_without_a_restart(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Mode::Light);
    wait_loaded(&harness, cx);
    open_window(&harness, cx);

    for theme in [ThemePreference::Light, ThemePreference::Dark] {
        for (backdrop, expected) in [
            (BackdropPreference::Mica, Backdrop::Mica),
            (BackdropPreference::MicaAlt, Backdrop::MicaAlt),
            (BackdropPreference::Solid, Backdrop::Opaque),
        ] {
            harness.model.update(cx, |model, cx| {
                model.set_theme(theme, cx);
                model.set_backdrop(backdrop, cx);
            });
            cx.run_until_parked();
            let mode = theme.resolve(Mode::Light);
            assert_eq!(
                appearance(cx),
                Appearance {
                    backdrop: expected,
                    mode
                }
            );
            let base = Tokens::for_mode(mode);
            let tokens = if expected == Backdrop::Opaque {
                base.opaque()
            } else {
                base
            };
            assert_eq!(
                cx.update(|cx| theme::tokens(cx)),
                tokens,
                "{theme:?} {backdrop:?}"
            );
            let (command, moment) = last_sent(&harness);
            assert_eq!(moment, SyncMoment::SettingsChange);
            assert_eq!(command.dark, mode == Mode::Dark);
        }
    }
    let writes = harness.store.writes.lock().unwrap().clone();
    assert!(writes.contains(&("theme_v2", "dark")));
    assert!(writes.contains(&("backdrop", "mica_alt")));
    assert_eq!(writes.last(), Some(&("backdrop", "solid")));
    assert!(writes.iter().all(|(key, _)| *key != "window_material_v1"));
}

#[gpui::test]
fn the_window_background_is_sent_only_when_the_material_changes(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Mode::Light);
    wait_loaded(&harness, cx);
    open_window(&harness, cx);
    take_sent(&harness);

    harness.model.update(cx, |model, cx| {
        model.set_backdrop(BackdropPreference::Solid, cx)
    });
    cx.run_until_parked();
    assert_eq!(last_sent(&harness).0.background, Some(Backdrop::Opaque));

    harness
        .model
        .update(cx, |model, cx| model.set_theme(ThemePreference::Dark, cx));
    cx.run_until_parked();
    assert_eq!(
        last_sent(&harness).0,
        WindowCommand {
            dark: true,
            background: None
        },
        "theme change: DWM mode only"
    );
}

#[gpui::test]
fn a_fixed_theme_keeps_its_tint_when_the_system_flips(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Mode::Light);
    wait_loaded(&harness, cx);
    open_window(&harness, cx);
    harness
        .model
        .update(cx, |model, cx| model.set_theme(ThemePreference::Dark, cx));
    cx.run_until_parked();
    take_sent(&harness);

    for system in [Mode::Dark, Mode::Light] {
        harness
            .model
            .update(cx, |model, cx| model.system_mode_changed(system, cx));
        cx.run_until_parked();
        assert_eq!(appearance(cx).mode, Mode::Dark);
        assert_eq!(
            last_sent(&harness),
            (
                WindowCommand {
                    dark: true,
                    background: None
                },
                SyncMoment::SystemAppearance
            ),
            "the app's mode is re-written after GPUI's OS write"
        );
    }

    // Following the system does follow it.
    harness
        .model
        .update(cx, |model, cx| model.set_theme(ThemePreference::System, cx));
    harness
        .model
        .update(cx, |model, cx| model.system_mode_changed(Mode::Dark, cx));
    cx.run_until_parked();
    assert_eq!(appearance(cx).mode, Mode::Dark);
    harness
        .model
        .update(cx, |model, cx| model.system_mode_changed(Mode::Light, cx));
    cx.run_until_parked();
    assert_eq!(appearance(cx).mode, Mode::Light);
    assert!(!last_sent(&harness).0.dark);
}

#[gpui::test]
fn activation_rereads_the_system_and_rewrites_the_window(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Mode::Light);
    wait_loaded(&harness, cx);
    let window = open_window(&harness, cx);
    take_sent(&harness);

    harness.system.set(SystemSettings {
        high_contrast: true,
        ..CAPABLE
    });
    window
        .update(cx, |_, window, cx| {
            harness
                .model
                .update(cx, |model, cx| model.window_activated(window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    let sent = take_sent(&harness);
    assert_eq!(
        sent.first(),
        Some(&(
            WindowCommand {
                dark: false,
                background: Some(Backdrop::Opaque)
            },
            SyncMoment::Activation
        ))
    );
    let resolved = harness.model.read_with(cx, |model, _| model.resolved());
    assert_eq!(
        resolved.material.opaque_reason,
        Some(OpaqueReason::HighContrast)
    );
    assert_eq!(appearance(cx).backdrop, Backdrop::Opaque);
}

#[gpui::test]
fn a_setting_change_message_rereads_transparency_and_motion(cx: &mut TestAppContext) {
    let store = MemoryStore::default();
    store.values.lock().unwrap().insert("theme_v2", "dark");
    let harness = install(cx, store, Mode::Light);
    wait_loaded(&harness, cx);
    open_window(&harness, cx);
    assert!(!cx.update(|cx| cx.reduce_motion()));

    harness.system.set(SystemSettings {
        transparency_effects: Some(false),
        client_area_animation: Some(false),
        ..CAPABLE
    });
    // What the WM_SETTINGCHANGE hook does.
    let sender = harness
        .model
        .read_with(cx, |model, _| model.settings_changed.clone());
    sender.try_send(()).unwrap();
    cx.run_until_parked();

    assert!(
        cx.update(|cx| cx.reduce_motion()),
        "animations off -> reduced motion"
    );
    assert_eq!(appearance(cx).backdrop, Backdrop::Opaque);
    assert_eq!(
        last_sent(&harness),
        (
            WindowCommand {
                dark: true,
                background: Some(Backdrop::Opaque)
            },
            SyncMoment::SystemSettingChange
        )
    );

    // Back on: Mica and motion return without a restart.
    harness.system.set(CAPABLE);
    sender.try_send(()).unwrap();
    cx.run_until_parked();
    assert!(!cx.update(|cx| cx.reduce_motion()));
    assert_eq!(appearance(cx).backdrop, Backdrop::Mica);
}

#[gpui::test]
fn a_choice_made_before_the_load_finishes_wins(cx: &mut TestAppContext) {
    let store = MemoryStore::default();
    store.values.lock().unwrap().insert("theme_v2", "light");
    let harness = install(cx, store, Mode::Light);
    harness
        .model
        .update(cx, |model, cx| model.set_theme(ThemePreference::Dark, cx));
    wait_loaded(&harness, cx);
    assert_eq!(
        harness.model.read_with(cx, |model, _| model.stored().theme),
        ThemePreference::Dark
    );
}

#[gpui::test]
fn debug_overrides_simulate_the_system_without_touching_it(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Mode::Light);
    wait_loaded(&harness, cx);
    harness.model.update(cx, |model, cx| {
        model.set_overrides(
            SystemOverrides {
                os_build: Some(22000),
                ..Default::default()
            },
            cx,
        )
    });
    cx.run_until_parked();
    harness.model.read_with(cx, |model, _| {
        assert!(!model.mica_supported(), "Mica options hidden below 22621");
        assert_eq!(
            model.resolved().material.opaque_reason,
            Some(OpaqueReason::UnsupportedBuild)
        );
    });
}

// ---- core store ---------------------------------------------------------

fn run_core<T: Send + 'static>(
    cx: &mut TestAppContext,
    future: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    let task = skillport_core::runtime::spawn(future);
    cx.foreground_executor()
        .block_test(task)
        .expect("core task")
}

#[gpui::test]
fn core_store_round_trips_through_the_settings_operations(cx: &mut TestAppContext) {
    use super::CoreAppearanceStore;
    use crate::core_state::CoreState;
    use skillport_core::operations::settings;

    cx.executor().allow_parking();
    let dir = tempfile::tempdir().expect("temp dir");
    let core = CoreState::new(dir.path().join("db.sqlite"));
    let store = CoreAppearanceStore::new(core.clone());

    // A 1.x user who turned Mica off and never ran 2.0.
    let legacy = core.clone();
    run_core(cx, async move {
        let state = legacy.get().await.unwrap();
        settings::set_setting(&state, "window_material_v1".into(), "off".into())
            .await
            .unwrap();
    });
    assert_eq!(
        run_core(cx, store.load()),
        Ok(StoredAppearance {
            theme: ThemePreference::System,
            backdrop: BackdropPreference::Solid,
        })
    );

    run_core(cx, store.save("theme_v2", "dark")).unwrap();
    run_core(cx, store.save("backdrop", "mica_alt")).unwrap();
    assert_eq!(
        run_core(cx, store.load()),
        Ok(StoredAppearance {
            theme: ThemePreference::Dark,
            backdrop: BackdropPreference::MicaAlt,
        })
    );
    // The legacy key stays for a rollback to 1.x.
    let legacy = core.clone();
    let value = run_core(cx, async move {
        let state = legacy.get().await.unwrap();
        settings::get_setting(&state, "window_material_v1".into())
            .await
            .unwrap()
    });
    assert_eq!(value.as_deref(), Some("off"));
    // The policy rejects anything else.
    assert!(run_core(cx, store.save("backdrop", "acrylic")).is_err());
}
