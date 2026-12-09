//! `AppearanceModel`: theme, window material and reduced motion for every
//! window (spec D13, DESIGN.md "Theme & Material Settings" and "Motion").
//!
//! Inputs: the stored `theme_v2` / `backdrop` (legacy `window_material_v1`),
//! the system queries ([`SystemSettings`], re-read on every window activation
//! and `WM_SETTINGCHANGE`) and the system light/dark mode. [`resolve`] turns
//! them into one [`ResolvedAppearance`]; the model then
//!
//! - switches the app theme at runtime ([`theme::set_appearance`]: root fill,
//!   `opaque()` or Mica tokens, gpui-kit mapping), no restart;
//! - writes `cx.set_reduce_motion`;
//! - sends each window a [`WindowCommand`] (background on material change,
//!   `DWMWA_USE_IMMERSIVE_DARK_MODE` always) at the four [`SyncMoment`]s.
//!
//! Pages do not talk to it to render: they read `theme::tokens(cx)` in
//! `render`. Settings (W2-17) calls [`AppearanceModel::set_theme`] /
//! [`AppearanceModel::set_backdrop`] and reads [`AppearanceModel::mica_supported`].

mod store;

pub use store::{
    AppearanceStore, CoreAppearanceStore, StoreFuture, StoredAppearance, ThemePreference,
};

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Global, Subscription, Task, Window,
};

use crate::bridge::spawn_core;
use crate::core_state::CoreState;
use crate::platform::material::{resolve_material, Backdrop, BackdropPreference, Material};
use crate::platform::{self, SystemOverrides, SystemSettings, WindowCommand};
use crate::theme::{self, tokens::Mode, Appearance};

/// Everything the model decided for this moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedAppearance {
    pub mode: Mode,
    pub material: Material,
    pub reduce_motion: bool,
}

impl ResolvedAppearance {
    pub fn appearance(&self) -> Appearance {
        Appearance {
            backdrop: self.material.backdrop,
            mode: self.mode,
        }
    }
}

/// Pure decision: theme preference over the system mode, R1 over the system
/// queries and the backdrop preference, reduced motion from
/// `SPI_GETCLIENTAREAANIMATION`.
pub fn resolve(
    stored: StoredAppearance,
    system: SystemSettings,
    system_mode: Mode,
) -> ResolvedAppearance {
    ResolvedAppearance {
        mode: stored.theme.resolve(system_mode),
        material: resolve_material(system.material_inputs(stored.backdrop)),
        reduce_motion: system.reduce_motion(),
    }
}

/// Why a window is being synced (DESIGN.md "明暗同步" plus system settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMoment {
    /// While the window is built, before its first frame.
    FirstFrame,
    /// After GPUI's own system-appearance handler (which writes the OS mode).
    SystemAppearance,
    /// Every window activation.
    Activation,
    /// Every appearance settings change (in-app choice or stored load).
    SettingsChange,
    /// A `WM_SETTINGCHANGE` (high contrast, animation, transparency).
    SystemSettingChange,
}

/// Applies a command to a real window. Tests record instead.
pub type WindowSink = Rc<dyn Fn(&mut Window, WindowCommand, SyncMoment)>;
/// Reads the host settings (UI thread).
pub type SystemProbe = Rc<dyn Fn() -> SystemSettings>;

/// The model's seams.
pub struct AppearanceDeps {
    pub store: Arc<dyn AppearanceStore>,
    pub probe: SystemProbe,
    pub sink: WindowSink,
    /// Simulated system values (debug builds; see `platform::SystemOverrides`).
    pub overrides: SystemOverrides,
}

impl AppearanceDeps {
    pub fn production(core: CoreState) -> Self {
        Self {
            store: Arc::new(CoreAppearanceStore::new(core)),
            probe: Rc::new(platform::system_settings),
            sink: Rc::new(|window, command, _| platform::apply_window_command(window, command)),
            overrides: SystemOverrides::from_env(),
        }
    }
}

struct BoundWindow {
    handle: AnyWindowHandle,
    /// The background last sent to this window.
    applied: Backdrop,
    _subscriptions: [Subscription; 2],
}

/// The app's one appearance entity; reach it with [`AppearanceModel::global`].
pub struct AppearanceModel {
    stored: StoredAppearance,
    /// Fields the user changed before the stored values arrived; the load
    /// must not overwrite them.
    touched_theme: bool,
    touched_backdrop: bool,
    loaded: bool,
    last_error: Option<String>,
    overrides: SystemOverrides,
    system: SystemSettings,
    system_mode: Mode,
    resolved: ResolvedAppearance,
    deps: AppearanceDeps,
    windows: Vec<BoundWindow>,
    settings_changed: async_channel::Sender<()>,
    ready: async_channel::Sender<()>,
    ready_rx: async_channel::Receiver<()>,
    load_task: Option<Task<()>>,
    save_tasks: HashMap<&'static str, Task<()>>,
    sync_task: Option<Task<()>>,
    _settings_pump: Task<()>,
}

struct GlobalAppearance(Entity<AppearanceModel>);

impl Global for GlobalAppearance {}

impl AppearanceModel {
    /// Create the model, install the theme for its first resolution
    /// (`theme::init`), make it the global, and start loading the stored
    /// preferences. Call once, right after `gpui_kit::init`.
    pub fn install(deps: AppearanceDeps, cx: &mut App) -> Entity<Self> {
        let system_mode = theme::mode_for(cx.window_appearance());
        let system = deps.overrides.apply((deps.probe)());
        let resolved = resolve(StoredAppearance::default(), system, system_mode);
        theme::init(resolved.material.backdrop, resolved.mode, cx);
        cx.set_reduce_motion(resolved.reduce_motion);
        let model = cx.new(|cx| Self::new(deps, system, system_mode, resolved, cx));
        cx.set_global(GlobalAppearance(model.clone()));
        model
    }

    /// The installed model. Panics if [`install`](Self::install) did not run.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalAppearance>().0.clone()
    }

    fn new(
        deps: AppearanceDeps,
        system: SystemSettings,
        system_mode: Mode,
        resolved: ResolvedAppearance,
        cx: &mut Context<Self>,
    ) -> Self {
        let (settings_changed, changes) = async_channel::bounded(1);
        let settings_pump = cx.spawn(async move |this, cx| {
            while changes.recv().await.is_ok() {
                if this
                    .update(cx, |model, cx| {
                        model.refresh_system(SyncMoment::SystemSettingChange, cx)
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let (ready, ready_rx) = async_channel::bounded(1);
        let mut model = Self {
            stored: StoredAppearance::default(),
            touched_theme: false,
            touched_backdrop: false,
            loaded: false,
            last_error: None,
            overrides: deps.overrides,
            system,
            system_mode,
            resolved,
            deps,
            windows: Vec::new(),
            settings_changed,
            ready,
            ready_rx,
            load_task: None,
            save_tasks: HashMap::new(),
            sync_task: None,
            _settings_pump: settings_pump,
        };
        model.load(cx);
        model
    }

    pub fn stored(&self) -> StoredAppearance {
        self.stored
    }

    pub fn resolved(&self) -> ResolvedAppearance {
        self.resolved
    }

    pub fn system(&self) -> SystemSettings {
        self.system
    }

    /// Whether the stored preferences have been read (or failed to read).
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// The last load / save failure, for the Settings page.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Show the Mica / Mica Alt options only when this holds (DESIGN.md).
    pub fn mica_supported(&self) -> bool {
        self.system.os.supports_mica()
    }

    /// Resolves once the stored preferences are applied (or failed to load).
    pub fn ready(&self) -> impl std::future::Future<Output = ()> + 'static {
        let ready = self.ready_rx.clone();
        async move {
            let _ = ready.recv().await;
        }
    }

    /// Choose light / dark / system; persists `theme_v2`.
    pub fn set_theme(&mut self, theme: ThemePreference, cx: &mut Context<Self>) {
        self.touched_theme = true;
        if self.stored.theme == theme {
            return;
        }
        self.stored.theme = theme;
        self.save(ThemePreference::SETTING_KEY, theme.as_setting(), cx);
        self.apply(SyncMoment::SettingsChange, cx);
    }

    /// Choose Mica / Mica Alt / solid; persists `backdrop`.
    pub fn set_backdrop(&mut self, backdrop: BackdropPreference, cx: &mut Context<Self>) {
        self.touched_backdrop = true;
        if self.stored.backdrop == backdrop {
            return;
        }
        self.stored.backdrop = backdrop;
        self.save(BackdropPreference::SETTING_KEY, backdrop.as_setting(), cx);
        self.apply(SyncMoment::SettingsChange, cx);
    }

    /// Replace the simulated system values (debug actions, tests) and re-read.
    pub fn set_overrides(&mut self, overrides: SystemOverrides, cx: &mut Context<Self>) {
        self.overrides = overrides;
        self.refresh_system(SyncMoment::SystemSettingChange, cx);
    }

    pub fn overrides(&self) -> SystemOverrides {
        self.overrides
    }

    /// Bind a window while it is built: write its state before the first
    /// frame, then follow its activation and system appearance, and hook its
    /// `WM_SETTINGCHANGE`. The window must have been opened with
    /// `resolved().material.backdrop.window_background()`.
    pub fn attach_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let backdrop = self.resolved.material.backdrop;
        let command = WindowCommand {
            dark: self.resolved.mode == Mode::Dark,
            background: Some(backdrop),
        };
        send(&self.deps.sink, window, command, SyncMoment::FirstFrame);
        let subscriptions = [
            cx.observe_window_activation(window, |model, window, cx| {
                if window.is_window_active() {
                    model.window_activated(window, cx);
                }
            }),
            cx.observe_window_appearance(window, |model, window, cx| {
                model.system_mode_changed(theme::mode_for(window.appearance()), cx);
            }),
        ];
        let sender = self.settings_changed.clone();
        platform::watch_setting_changes(
            window,
            Box::new(move || {
                // Full means a re-read is already queued.
                let _ = sender.try_send(());
            }),
        );
        self.windows.push(BoundWindow {
            handle: window.window_handle(),
            applied: backdrop,
            _subscriptions: subscriptions,
        });
    }

    /// The system light/dark mode changed. GPUI writes the OS mode to DWM
    /// right after this callback, so the app's own value is written later,
    /// from a task.
    pub fn system_mode_changed(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.system_mode = mode;
        self.apply(SyncMoment::SystemAppearance, cx);
    }

    /// Activation: re-read the system settings, then write this window's
    /// state directly (it is the one being updated, so it cannot be reached
    /// through its handle) and schedule the others.
    fn window_activated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.system = self.overrides.apply((self.deps.probe)());
        self.reresolve(cx);
        let handle = window.window_handle();
        let backdrop = self.resolved.material.backdrop;
        let dark = self.resolved.mode == Mode::Dark;
        if let Some(bound) = self.windows.iter_mut().find(|bound| bound.handle == handle) {
            let command = WindowCommand {
                dark,
                background: (bound.applied != backdrop).then_some(backdrop),
            };
            bound.applied = backdrop;
            send(&self.deps.sink, window, command, SyncMoment::Activation);
        }
        if self.windows.iter().any(|bound| bound.applied != backdrop) {
            self.schedule_sync(SyncMoment::Activation, cx);
        }
    }

    fn refresh_system(&mut self, moment: SyncMoment, cx: &mut Context<Self>) {
        self.system = self.overrides.apply((self.deps.probe)());
        self.apply(moment, cx);
    }

    /// Re-resolve, switch the app theme if needed, and sync every window
    /// (always: the DWM value must be re-written at each moment even when
    /// nothing changed).
    fn apply(&mut self, moment: SyncMoment, cx: &mut Context<Self>) {
        self.reresolve(cx);
        self.schedule_sync(moment, cx);
    }

    fn reresolve(&mut self, cx: &mut Context<Self>) {
        let next = resolve(self.stored, self.system, self.system_mode);
        theme::set_appearance(next.appearance(), cx);
        cx.set_reduce_motion(next.reduce_motion);
        if next != self.resolved {
            self.resolved = next;
            cx.notify();
        }
    }

    fn schedule_sync(&mut self, moment: SyncMoment, cx: &mut Context<Self>) {
        self.sync_task = Some(cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |model, cx| model.sync_windows(moment, cx));
        }));
    }

    fn sync_windows(&mut self, moment: SyncMoment, cx: &mut Context<Self>) {
        let backdrop = self.resolved.material.backdrop;
        let dark = self.resolved.mode == Mode::Dark;
        let sink = self.deps.sink.clone();
        self.windows.retain_mut(|bound| {
            let command = WindowCommand {
                dark,
                background: (bound.applied != backdrop).then_some(backdrop),
            };
            let alive = bound
                .handle
                .update(cx, |_, window, _| send(&sink, window, command, moment))
                .is_ok();
            bound.applied = backdrop;
            alive
        });
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let load = spawn_core(cx, self.deps.store.load());
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = match load.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |model, cx| model.finish_load(result, cx));
        }));
    }

    fn finish_load(&mut self, result: Result<StoredAppearance, String>, cx: &mut Context<Self>) {
        match result {
            Ok(stored) => {
                if !self.touched_theme {
                    self.stored.theme = stored.theme;
                }
                if !self.touched_backdrop {
                    self.stored.backdrop = stored.backdrop;
                }
            }
            Err(error) => {
                tracing::warn!(
                    code = "appearance_load_failed",
                    "Could not read the appearance settings; using defaults"
                );
                self.last_error = Some(error);
            }
        }
        self.loaded = true;
        self.ready.close();
        self.apply(SyncMoment::SettingsChange, cx);
        cx.notify();
    }

    /// Writes for one key run in order: each waits for the previous one, so a
    /// fast toggle can never end with the older value stored.
    fn save(&mut self, key: &'static str, value: &'static str, cx: &mut Context<Self>) {
        let previous = self.save_tasks.remove(key);
        let future = self.deps.store.save(key, value);
        let task = cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let save = cx.update(|cx| spawn_core(cx, future));
            let result = match save.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            if let Err(error) = result {
                tracing::warn!(
                    code = "appearance_save_failed",
                    "Could not save an appearance setting"
                );
                let _ = this.update(cx, |model, cx| {
                    model.last_error = Some(error);
                    cx.notify();
                });
            }
        });
        self.save_tasks.insert(key, task);
    }
}

fn send(sink: &WindowSink, window: &mut Window, command: WindowCommand, moment: SyncMoment) {
    sink(window, command, moment);
    #[cfg(debug_assertions)]
    debug::log_read_back(window, moment, command);
}

#[cfg(debug_assertions)]
pub mod debug;

#[cfg(test)]
mod tests;
