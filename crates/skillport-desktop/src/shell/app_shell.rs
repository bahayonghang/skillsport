//! The main window's root view: title bar, sidebar, content canvas.
//!
//! Owns the navigation history (`Alt+Left` / `Alt+Right`) and the sidebar's
//! transient layout (resize drag, narrow-window override); the persisted
//! sidebar preferences live in [`SettingsModel`]. A target switch reloads the
//! models that read per-target data and drops platform / project routes.

use gpui::{
    actions, AnyElement, App, AppContext as _, Context, DragMoveEvent, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, ParentElement as _, Render,
    Role, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};

use super::layout::{stepped_width, SidebarLayout, SidebarMode, ToggleOutcome};
use super::onboarding::{self, ShowOnboarding};
use super::pages::Pages;
use super::palette::{self, SkillIndex};
use super::route::{NavHistory, Route};
use super::settings::{SettingsPage, SettingsPageDeps};
use super::shortcuts;
use super::startup_view;
use super::title_bar::TitleBar;
use crate::i18n::{format_backend_error, keys, t, t_with};
use crate::models::app_update::{AppUpdateModel, State as UpdateState};
use crate::models::central::CentralModel;
use crate::models::data_watch::{DataChanged, DataWatchModel};
use crate::models::import_intent::ImportIntentModel;
use crate::models::platforms::PlatformModel;
use crate::models::projects::ProjectsModel;
use crate::models::settings::SettingsModel;
use crate::models::startup::{StartupEvent, StartupModel};
use crate::models::target::{SwitchError, TargetModel, TargetSwitched};
use crate::perf;
use crate::theme;
use crate::theme::tokens::size;
use crate::ui::Toast;

// `ToggleShortcutsOutsideText` is `?`: the shortcuts sheet, unless a text
// field has focus (then the key types).
actions!(
    shell,
    [
        ToggleSidebar,
        NavigateBack,
        NavigateForward,
        ToggleCommandPalette,
        ToggleShortcuts,
        ToggleShortcutsOutsideText,
    ]
);

mod commands;
pub(crate) use commands::typing;
mod perf_run;

const CONTEXT: &str = shortcuts::context::SHELL;

/// Bind the shell keys (the bindings `shell::shortcuts` lists). Call once per
/// application after `gpui_kit::init` / `ui::init`: the palette field's keys
/// must be added after the library's `Input` keys to win over them.
pub fn bind_keys(cx: &mut App) {
    use shortcuts::context::{PALETTE, PALETTE_INPUT, SHEET};
    super::usage::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new("ctrl-b", ToggleSidebar, Some(CONTEXT)),
        KeyBinding::new("alt-left", NavigateBack, Some(CONTEXT)),
        KeyBinding::new("alt-right", NavigateForward, Some(CONTEXT)),
        KeyBinding::new("ctrl-k", ToggleCommandPalette, Some(CONTEXT)),
        // Override gpui-base's macOS Emacs `ctrl-k` (`DeleteToEndOfLine`) inside `Input`.
        KeyBinding::new("ctrl-k", ToggleCommandPalette, Some("AppShell > Input")),
        KeyBinding::new("ctrl-k", ToggleCommandPalette, Some(PALETTE)),
        KeyBinding::new("ctrl-k", ToggleCommandPalette, Some(PALETTE_INPUT)),
        KeyBinding::new("?", ToggleShortcutsOutsideText, Some(CONTEXT)),
        KeyBinding::new("?", ToggleShortcuts, Some(SHEET)),
        KeyBinding::new("ctrl-/", ToggleShortcuts, Some(CONTEXT)),
        KeyBinding::new("ctrl-/", ToggleShortcuts, Some(SHEET)),
        KeyBinding::new("up", palette::SelectPrev, Some(PALETTE_INPUT)),
        KeyBinding::new("down", palette::SelectNext, Some(PALETTE_INPUT)),
        KeyBinding::new("enter", palette::Run, Some(PALETTE_INPUT)),
    ]);
}

/// The models the shell reads. `SettingsModel` (and `AppearanceModel`, for
/// the theme toggle) are the installed globals.
pub struct ShellDeps {
    pub usage: Entity<crate::models::usage::UsageModel>,
    pub skill_audit: Entity<crate::models::skill_audit::SkillAuditModel>,
    pub obsidian: Entity<crate::models::obsidian::ObsidianModel>,
    pub rules: Entity<crate::models::rules::RulesModel>,
    pub marketplace: Entity<crate::models::marketplace::MarketplaceModel>,
    pub skills_cli: Entity<crate::models::skills_cli::SkillsCliModel>,
    pub dashboard: Entity<crate::models::dashboard::DashboardModel>,
    pub central: Entity<CentralModel>,
    pub import_intents: Entity<ImportIntentModel>,
    pub target: Entity<TargetModel>,
    pub platforms: Entity<PlatformModel>,
    pub projects: Entity<ProjectsModel>,
    /// Start-up status (recovery view, migration notice, onboarding gate).
    pub startup: Entity<StartupModel>,
    /// Reloads Central and the projects after an external change.
    pub data_watch: Entity<DataWatchModel>,
    /// The first route (Dashboard at ordinary startup).
    pub start: Route,
    /// What the Settings page reads besides the global models.
    pub settings: SettingsPageDeps,
}

/// The payload of a sidebar resize drag.
pub struct SidebarDrag;

/// The (empty) drag preview of a resize.
struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

pub struct AppShell {
    pub(super) updates: Entity<AppUpdateModel>,
    auto_check: bool,
    pub(super) history: NavHistory,
    workspace_revision: u64,
    pub(super) layout: SidebarLayout,
    pub(super) settings: Entity<SettingsModel>,
    pub(super) target: Entity<TargetModel>,
    pub(super) platforms: Entity<PlatformModel>,
    pub(super) projects: Entity<ProjectsModel>,
    central: Entity<CentralModel>,
    import_intents: Entity<ImportIntentModel>,
    startup: Entity<StartupModel>,
    data_watch: Entity<DataWatchModel>,
    /// The automatic first-run onboarding was opened in this window.
    onboarding_offered: bool,
    pages: Pages,
    focus: FocusHandle,
    resize_focus: FocusHandle,
    /// Search documents of the loaded Central skills (built off the UI thread).
    skill_index: SkillIndex,
    skill_index_task: Option<gpui::Task<()>>,
    /// The open (or last) command palette.
    palette: Option<gpui::WeakEntity<palette::CommandPalette>>,
    /// The scripted page or search run of `--perf-report` has started.
    perf_started: bool,
    _subscriptions: Vec<Subscription>,
}

fn sync_projects(
    target: &Entity<TargetModel>,
    projects: &Entity<ProjectsModel>,
    cx: &mut gpui::App,
) {
    let state = target.read(cx).state();
    let local = state.is_resolved()
        && state.switching().is_none()
        && state.active().id == "local"
        && state.active().kind == skillport_core::targets::TargetKind::Local;
    projects.update(cx, |m, cx| m.set_local(local, cx));
}

impl AppShell {
    pub fn new(deps: ShellDeps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let updates = deps.settings.updates.clone();
        let auto_check = deps.settings.auto_check;
        sync_projects(&deps.target, &deps.projects, cx);
        let pages = Pages::new(
            super::marketplace::Slot::new(
                deps.marketplace.clone(),
                deps.central.clone(),
                deps.import_intents.clone(),
                deps.target.clone(),
                cx.weak_entity(),
            ),
            deps.import_intents.clone(),
            super::projects::Slot::new(
                cx.weak_entity(),
                deps.projects.clone(),
                deps.platforms.clone(),
                deps.central.clone(),
            ),
            deps.usage,
            deps.skill_audit,
            super::obsidian::Slot::new(
                cx.weak_entity(),
                deps.obsidian,
                deps.target.clone(),
                deps.central.clone(),
                deps.platforms.clone(),
            ),
            deps.rules,
            deps.skills_cli,
            deps.dashboard,
            deps.central.clone(),
            deps.target.clone(),
            deps.platforms.clone(),
            deps.settings,
            window,
            cx,
        );
        cx.defer_in(window, |this, _, cx| this.index_skills(cx));
        let subscriptions = vec![
            cx.observe(&updates, |_, _, cx| cx.notify()),
            cx.subscribe_in(&pages.usage, window, |this, _, key, window, cx| {
                window.focus(&this.focus, cx);
                this.navigate(Route::Skill(key.clone()), cx);
            }),
            cx.subscribe_in(&pages.dashboard, window, |this, _, action, window, cx| {
                use super::dashboard::Action;
                // The initiating button leaves the focus tree on navigation.
                // Keep shell commands (including Alt+Left) available.
                window.focus(&this.focus, cx);
                match action {
                    Action::Navigate(route) => this.navigate(route.clone(), cx),
                    Action::Queue(queue) => {
                        this.pages
                            .central
                            .update(cx, |page, cx| page.open_queue(*queue, window, cx));
                        this.navigate(Route::Central, cx);
                    }
                    Action::Platforms => {
                        this.open_settings("platform-filter", window, cx);
                    }
                    Action::Migrate => {
                        this.navigate(Route::Settings, cx);
                        let state = this.target.read(cx).state();
                        let target = super::dashboard::migration_target(state).cloned();
                        this.pages.settings.update(cx, |page, cx| {
                            page.quick_migrate(target.as_ref(), window, cx)
                        });
                    }
                }
            }),
            cx.subscribe_in(
                &pages.central,
                window,
                |this, _, link: &super::central::updates::SettingsLink, w, cx| {
                    this.open_settings(link.0, w, cx);
                },
            ),
            cx.subscribe(&pages.central, |this, _, route: &Route, cx| {
                this.navigate(route.clone(), cx)
            }),
            cx.observe_in(&settings, window, |this, _, window, cx| {
                this.offer_onboarding(window, cx);
                cx.notify();
            }),
            cx.observe_in(&deps.startup, window, |this, _, window, cx| {
                this.schedule_update_check(window, cx);
                this.offer_onboarding(window, cx);
                cx.notify();
            }),
            cx.subscribe_in(
                &deps.startup,
                window,
                |_, startup, _: &StartupEvent, window, cx| migration_toast(startup, window, cx),
            ),
            cx.subscribe(&deps.data_watch, |this, _, _: &DataChanged, cx| {
                this.central.update(cx, |model, cx| model.reload(cx));
                this.projects.update(cx, |model, cx| model.reload(cx));
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.data_watch.update(cx, |model, cx| model.schedule(cx));
                }
            }),
            cx.observe(&deps.platforms, |_, _, cx| cx.notify()),
            cx.subscribe(
                &deps.platforms,
                |this, _, _: &crate::models::platforms::Scanned, cx| {
                    this.central.update(cx, |model, cx| model.reload(cx));
                },
            ),
            cx.observe(&deps.projects, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &deps.projects,
                window,
                |shell, _, event: &crate::models::projects::Finished, w, cx| {
                    use crate::models::projects::Changed;
                    match &event.0 {
                        Ok(Changed::Added(p)) if matches!(shell.route(), Route::Projects) => {
                            shell.navigate(Route::Project(p.id.clone().into()), cx)
                        }
                        Ok(Changed::Removed(id)) => {
                            shell.history.retain(
                                |r| !matches!(r,Route::Project(key) if key.as_ref()==id),
                                Route::Projects,
                            );
                            cx.notify();
                        }
                        Err(e) => Toast::error(format_backend_error(e)).push(w, cx),
                        _ => {}
                    }
                    if event.0.is_ok() {
                        shell.central.update(cx, |m, cx| m.reload(cx));
                    }
                },
            ),
            cx.observe_in(&deps.import_intents, window, |this, _, w, cx| {
                this.offer_market(w, cx);
                cx.notify();
            }),
            cx.subscribe(&deps.central, {
                let market = deps.marketplace.clone();
                move |_, _, loaded: &crate::models::central::LibraryLoaded, cx| {
                    market.update(cx, |m, cx| m.reconcile_installs(&loaded.0, cx));
                }
            }),
            cx.subscribe_in(
                &deps.marketplace,
                window,
                |this, _, event: &crate::models::marketplace::Notice, w, cx| {
                    use crate::models::marketplace::Notice;
                    match event {
                        Notice::Imported => {
                            this.central.update(cx, |m, cx| m.reload(cx));
                            this.platforms.update(cx, |m, cx| m.reload(cx));
                        }
                        Notice::PasswordSaved => {
                            this.target.update(cx, |m, cx| m.reload(cx));
                            Toast::success(t(keys::common::save)).push(w, cx);
                        }
                        Notice::Failed(e) => Toast::error(format_backend_error(e)).push(w, cx),
                    }
                },
            ),
            cx.observe_in(&deps.target, window, |this, target, window, cx| {
                sync_projects(&target, &this.projects, cx);
                this.offer_market(window, cx);
                this.report_switch_error(&target, window, cx);
                cx.notify();
            }),
            cx.subscribe_in(
                &deps.target,
                window,
                |this, _, _: &TargetSwitched, window, cx| {
                    crate::ui::OverlayLayer::target_changed(window, cx);
                    this.on_target_switched(cx)
                },
            ),
            cx.subscribe(
                &deps.central,
                |this, _, event: &crate::models::central::management::Finished, cx| {
                    if event.refresh {
                        this.platforms.update(cx, |m, cx| m.reload(cx));
                        if event.projects {
                            this.projects.update(cx, |m, cx| m.reload(cx));
                        }
                    }
                },
            ),
            cx.observe(&deps.central, |this, _, cx| this.index_skills(cx)),
        ];
        let focus = cx.focus_handle();
        // Shell keys dispatch along the focus path, so the root holds focus
        // until a control takes it.
        window.focus(&focus, cx);
        // The window's overlay layer exists only once this view is mounted.
        cx.defer_in(window, |this, window, cx| {
            crate::ui::OverlayLayer::bind_workspace(this.focus.clone(), window, cx);
            this.schedule_update_check(window, cx);
            migration_toast(&this.startup, window, cx);
            this.offer_onboarding(window, cx);
        });
        Self {
            updates,
            auto_check,
            history: NavHistory::new(deps.start),
            workspace_revision: 0,
            layout: SidebarLayout::default(),
            settings,
            target: deps.target,
            platforms: deps.platforms,
            projects: deps.projects,
            pages,
            import_intents: deps.import_intents,
            central: deps.central,
            startup: deps.startup,
            data_watch: deps.data_watch,
            onboarding_offered: false,
            focus,
            resize_focus: cx.focus_handle().tab_stop(true),
            skill_index: SkillIndex::default(),
            skill_index_task: None,
            palette: None,
            perf_started: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn startup(&self) -> &Entity<StartupModel> {
        &self.startup
    }

    fn schedule_update_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.auto_check && self.startup.read(cx).state().is_ready() {
            self.auto_check = false;
            let updates = self.updates.clone();
            window.on_next_frame(move |_, cx| {
                updates.update(cx, |model, cx| {
                    if matches!(model.state(), UpdateState::Idle) {
                        model.check(cx);
                    }
                })
            });
        }
    }

    /// Open the onboarding (Settings, [`ShowOnboarding`]).
    pub fn show_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.onboarding_offered = true;
        onboarding::open(window, cx);
    }

    /// First run: open the onboarding once start-up is ready and the stored
    /// settings say it never finished. Once per window.
    fn offer_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.settings.read(cx);
        // A dialog would cover the page a `--perf-page` run measures.
        let due =
            settings.is_loaded() && !settings.onboarding_completed() && perf::page().is_none();
        if !self.onboarding_offered && due && self.startup.read(cx).state().is_ready() {
            self.show_onboarding(window, cx);
        }
        self.offer_market(window, cx);
    }

    fn offer_market(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.startup.read(cx).state().is_ready() && self.settings.read(cx).onboarding_completed()
        {
            self.pages.marketplace.sync(window, cx);
        }
    }

    pub fn route(&self) -> &Route {
        self.history.current()
    }

    pub fn layout(&self) -> SidebarLayout {
        self.layout
    }

    /// The Dashboard page view (kept across navigation).
    pub fn dashboard_page(&self) -> &Entity<super::dashboard::DashboardPage> {
        &self.pages.dashboard
    }

    /// The Settings page view (kept across navigation).
    pub fn settings_page(&self) -> &Entity<SettingsPage> {
        &self.pages.settings
    }

    /// Open Settings at entry `id` (a `views::settings` entry id): its
    /// category, its expander opened, centred and highlighted. Commands such
    /// as the palette's "keyboard shortcuts" or "theme" link here. Returns
    /// `false` (and stays put) for an unknown id.
    pub fn open_settings(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if crate::views::settings::entry(id).is_none() {
            return false;
        }
        self.navigate(Route::Settings, cx);
        self.pages
            .settings
            .update(cx, |page, cx| page.reveal(id, window, cx))
    }

    pub(super) fn setup_import(&self, ids: Vec<String>, w: &mut Window, cx: &mut Context<Self>) {
        self.pages
            .central
            .update(cx, |page, cx| page.setup_import(ids, w, cx));
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.history.navigate(route) {
            self.workspace_revision += 1;
            cx.notify();
        }
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.history.go_back() {
            self.workspace_revision += 1;
            cx.notify();
        }
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.history.go_forward() {
            self.workspace_revision += 1;
            cx.notify();
        }
    }

    /// `Ctrl+B` / the title-bar toggle.
    pub fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prefs = *self.settings.read(cx).sidebar();
        match self.layout.toggle(&prefs, window.viewport_size().width) {
            ToggleOutcome::Persist(collapsed) => self.settings.update(cx, |settings, cx| {
                settings.set_sidebar_collapsed(collapsed, cx)
            }),
            ToggleOutcome::Transient => {}
        }
        cx.notify();
    }

    /// One arrow-key step on the resize handle; stored at once.
    pub fn step_sidebar_width(&mut self, direction: i8, cx: &mut Context<Self>) {
        let width = stepped_width(self.settings.read(cx).sidebar().width, direction);
        self.settings
            .update(cx, |settings, cx| settings.set_sidebar_width(width, cx));
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(width) = self.layout.end_drag() {
            self.settings
                .update(cx, |settings, cx| settings.set_sidebar_width(width, cx));
        }
        cx.notify();
    }

    fn on_target_switched(&mut self, cx: &mut Context<Self>) {
        self.workspace_revision += 1;
        self.platforms.update(cx, |model, cx| model.reload(cx));
        sync_projects(&self.target, &self.projects, cx);
        self.skill_index_task = None;
        self.skill_index.clear();
        self.central
            .update(cx, |model, cx| model.reload_for_target(cx));
        // Platform ids and projects belong to the previous target.
        self.history.retain(
            |route| {
                !matches!(
                    route,
                    Route::Platform(_) | Route::Project(_) | Route::Skill(_) | Route::Vault(_)
                )
            },
            Route::Central,
        );
        cx.notify();
    }

    fn report_switch_error(
        &mut self,
        target: &Entity<TargetModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = target.read(cx).state();
        let Some(error) = state.error().cloned() else {
            return;
        };
        let message = match error {
            SwitchError::Unreachable { label } => t_with(
                keys::shell::switchTargetFailed,
                &[("target", label.as_str())],
            ),
            SwitchError::Backend(error) => format_backend_error(&error),
        };
        Toast::error(message).push(window, cx);
        target.update(cx, |model, cx| model.clear_error(cx));
    }

    fn render_resize_handle(&self, width: gpui::Pixels, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme::tokens(cx);
        let dragging = self.layout.dragging.is_some();
        let stored = self.settings.read(cx).sidebar().width;
        let line = gpui::div()
            .id("sidebar-resize-line")
            .h_full()
            .w(size::SIDEBAR_RESIZE_LINE)
            .when_bg(dragging, tokens.accent);
        let accent = tokens.accent;
        gpui::div()
            .id("sidebar-resize")
            .debug_selector(|| "sidebar-resize".into())
            .accessibility_id("sidebar-resize")
            .role(Role::Splitter)
            .aria_label(t(keys::sidebar::resizeSidebar))
            .aria_orientation(gpui::accesskit::Orientation::Vertical)
            .aria_numeric_value(f64::from(stored))
            .aria_min_numeric_value(f64::from(
                skillport_core::services::settings::policy::SIDEBAR_WIDTH_MIN,
            ))
            .aria_max_numeric_value(f64::from(
                skillport_core::services::settings::policy::SIDEBAR_WIDTH_MAX,
            ))
            .track_focus(&self.resize_focus)
            .absolute()
            .top_0()
            .bottom_0()
            .left(width - size::SIDEBAR_RESIZE_HIT / 2.)
            .w(size::SIDEBAR_RESIZE_HIT)
            .flex()
            .justify_center()
            .cursor_col_resize()
            .group("sidebar-resize")
            .group_hover("sidebar-resize", move |style| style.bg(accent))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "left" => this.step_sidebar_width(-1, cx),
                    "right" => this.step_sidebar_width(1, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_drag(SidebarDrag, |_, _, _, cx| cx.new(|_| NoPreview))
            .child(line)
            .into_any_element()
    }
}

/// The 1.x migration toasts (`components/layout/AppShell.tsx`).
fn migration_toast(startup: &Entity<StartupModel>, window: &mut Window, cx: &mut App) {
    let Some(event) = startup.update(cx, |model, _| model.take_migration_notice()) else {
        return;
    };
    let toast = match event {
        StartupEvent::MigrationCompleted {
            copied,
            skipped,
            failed,
        } => Toast::success(t_with(
            keys::central::migrationCompleted,
            &[
                ("copied", &copied.to_string()),
                ("skipped", &skipped.to_string()),
                ("failed", &failed.to_string()),
            ],
        )),
        StartupEvent::MigrationFailed => Toast::error(t(keys::shell::migrationFailed)),
    };
    toast.push(window, cx);
}

/// `bg` only when `on`.
trait WhenBg: gpui::Styled + Sized {
    fn when_bg(self, on: bool, color: theme::tokens::Tint) -> Self {
        if on {
            self.bg(color)
        } else {
            self
        }
    }
}

impl<T: gpui::Styled> WhenBg for T {}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // `--perf-report` frame timing (W0-07): begins with the root render,
        // ends when the probe (last child) paints. No-ops otherwise.
        perf::frame_begin();
        perf::mark("shell-render");
        self.drive_perf(window, cx);
        let tokens = theme::tokens(cx);
        let viewport = window.viewport_size();
        let window_width = viewport.width;
        self.layout.sync_window(window_width);
        let prefs = *self.settings.read(cx).sidebar();
        let mode = self.layout.mode(&prefs, window_width);
        let width = self.layout.width(&prefs, window_width);
        let route = self.history.current().clone();
        let shell = cx.entity();
        let search_shell = shell.clone();
        let update_shell = shell.clone();
        let offer = match self.updates.read(cx).state() {
            UpdateState::Available(release) => Some(t_with(
                keys::settingsPage::about::updateReady,
                &[("version", &release.version)],
            )),
            _ => None,
        };

        // Start-up needs recovery: the recovery view replaces sidebar and
        // content; the title bar stays.
        let body = match startup_view::recovery(&self.startup, cx) {
            Some(recovery) => recovery,
            None => {
                let mut body = gpui::div()
                    .id("shell-body")
                    .relative()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_sidebar(mode, width, viewport.height, cx))
                    .child(
                        gpui::div()
                            .id("content")
                            .debug_selector(|| "content".into())
                            .accessibility_id("content")
                            .role(Role::Main)
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .bg(tokens.content_bg)
                            .border_l_1()
                            .border_t_1()
                            .border_color(tokens.divider)
                            .children(startup_view::migration_notice(&self.startup, cx))
                            .children(super::import_notice::render(&self.import_intents, cx))
                            .child(self.pages.render(&route, window, window_width - width, cx)),
                    );
                if mode == SidebarMode::Expanded {
                    body = body.child(self.render_resize_handle(width, cx));
                }
                body.into_any_element()
            }
        };

        gpui::div()
            .id("app-shell")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle_settings_search_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_action(
                cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)),
            )
            .on_action(cx.listener(|this, _: &NavigateBack, _, cx| this.go_back(cx)))
            .on_action(cx.listener(|this, _: &NavigateForward, _, cx| this.go_forward(cx)))
            .on_action(
                cx.listener(|this, _: &ShowOnboarding, window, cx| {
                    this.show_onboarding(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
                this.open_palette(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleShortcuts, window, cx| {
                this.open_shortcuts(window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &ToggleShortcutsOutsideText, window, cx| {
                    if commands::typing(window) {
                        cx.propagate();
                    } else {
                        this.open_shortcuts(window, cx);
                    }
                }),
            )
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<SidebarDrag>, _, cx| {
                    this.layout.drag_to(event.event.position.x);
                    cx.notify();
                }),
            )
            .on_drop(cx.listener(|this, _: &SidebarDrag, _, cx| this.finish_drag(cx)))
            .flex()
            .flex_col()
            .size_full()
            // Title bar is deliberately not `.cached(..)`; see title_bar.rs.
            .child(
                TitleBar::new(
                    mode == SidebarMode::Expanded,
                    self.target.clone(),
                    move |_, window, cx| {
                        shell.update(cx, |shell, cx| shell.toggle_sidebar(window, cx))
                    },
                )
                .on_update(offer, move |_, window, cx| {
                    update_shell.update(cx, |shell, cx| {
                        shell.open_settings("about-updates", window, cx);
                    })
                })
                .on_search(move |_, window, cx| {
                    search_shell.update(cx, |shell, cx| {
                        shell.open_palette(window, cx);
                    })
                }),
            )
            .child(crate::ui::workspace(
                body,
                self.workspace_revision,
                window,
                cx,
            ))
            .children(perf::frame_probe())
    }
}
