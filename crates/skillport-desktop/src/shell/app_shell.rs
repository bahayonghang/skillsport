//! The main window's root view: title bar, sidebar, content canvas.
//!
//! Owns the navigation history (`Alt+Left` / `Alt+Right`) and the sidebar's
//! transient layout (resize drag, narrow-window override); the persisted
//! sidebar preferences live in [`SettingsModel`]. A target switch reloads the
//! models that read per-target data and drops platform / project routes.

use gpui::{
    actions, AnyElement, App, AppContext as _, Context, DragMoveEvent, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, ParentElement as _, Render,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};

use super::layout::{stepped_width, SidebarLayout, SidebarMode, ToggleOutcome};
use super::pages::Pages;
use super::route::{NavHistory, Route};
use super::target_switcher::target_label;
use super::title_bar::TitleBar;
use crate::i18n::{format_backend_error, keys, t, t_with};
use crate::models::central::CentralModel;
use crate::models::import_intent::ImportIntentModel;
use crate::models::platforms::PlatformModel;
use crate::models::projects::ProjectsModel;
use crate::models::settings::SettingsModel;
use crate::models::target::{SwitchError, TargetModel, TargetSwitched};
use crate::perf;
use crate::theme;
use crate::theme::tokens::size;
use crate::ui::Toast;
use crate::views::platform_targets::UNIVERSAL_TARGET_ID;

actions!(shell, [ToggleSidebar, NavigateBack, NavigateForward]);

const CONTEXT: &str = "AppShell";

/// Bind the shell keys. Call once per application, before the window opens.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-b", ToggleSidebar, Some(CONTEXT)),
        KeyBinding::new("alt-left", NavigateBack, Some(CONTEXT)),
        KeyBinding::new("alt-right", NavigateForward, Some(CONTEXT)),
    ]);
}

/// The models the shell reads. `SettingsModel` (and `AppearanceModel`, for
/// the theme toggle) are the installed globals.
pub struct ShellDeps {
    pub central: Entity<CentralModel>,
    pub import_intents: Entity<ImportIntentModel>,
    pub target: Entity<TargetModel>,
    pub platforms: Entity<PlatformModel>,
    pub projects: Entity<ProjectsModel>,
    /// The first route. The app starts on Central so the W0 first-frame and
    /// Central-list measurements keep measuring the same path.
    pub start: Route,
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
    pub(super) history: NavHistory,
    pub(super) layout: SidebarLayout,
    pub(super) settings: Entity<SettingsModel>,
    pub(super) target: Entity<TargetModel>,
    pub(super) platforms: Entity<PlatformModel>,
    pub(super) projects: Entity<ProjectsModel>,
    central: Entity<CentralModel>,
    pages: Pages,
    focus: FocusHandle,
    resize_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl AppShell {
    pub fn new(deps: ShellDeps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let subscriptions = vec![
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&deps.platforms, |_, _, cx| cx.notify()),
            cx.observe(&deps.projects, |_, _, cx| cx.notify()),
            cx.observe_in(&deps.target, window, |this, target, window, cx| {
                this.report_switch_error(&target, window, cx);
                cx.notify();
            }),
            cx.subscribe(&deps.target, |this, _, _: &TargetSwitched, cx| {
                this.on_target_switched(cx)
            }),
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::set_mode(theme::mode_for(window.appearance()), cx);
            }),
        ];
        let focus = cx.focus_handle();
        // Shell keys dispatch along the focus path, so the root holds focus
        // until a control takes it.
        window.focus(&focus, cx);
        Self {
            history: NavHistory::new(deps.start),
            layout: SidebarLayout::default(),
            settings,
            target: deps.target,
            platforms: deps.platforms,
            projects: deps.projects,
            pages: Pages::new(deps.central.clone(), deps.import_intents, cx),
            central: deps.central,
            focus,
            resize_focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        }
    }

    pub fn route(&self) -> &Route {
        self.history.current()
    }

    pub fn layout(&self) -> SidebarLayout {
        self.layout
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.history.navigate(route) {
            cx.notify();
        }
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.history.go_back() {
            cx.notify();
        }
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.history.go_forward() {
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
        self.platforms.update(cx, |model, cx| model.reload(cx));
        self.projects.update(cx, |model, cx| model.reload(cx));
        self.central.update(cx, |model, cx| model.reload(cx));
        // Platform ids and projects belong to the previous target.
        self.history.retain(
            |route| !matches!(route, Route::Platform(_) | Route::Project(_)),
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
            SwitchError::Unreachable => {
                let name = state
                    .switching()
                    .and_then(|id| state.targets().iter().find(|t| t.id == id))
                    .map(target_label)
                    .unwrap_or_default();
                t_with(
                    keys::shell::switchTargetFailed,
                    &[("target", name.as_ref())],
                )
            }
            SwitchError::Backend(error) => format_backend_error(&error),
        };
        Toast::error(message).push(window, cx);
        target.update(cx, |model, cx| model.clear_error(cx));
    }

    /// The page title for platform and project routes (their names).
    fn route_name(&self, route: &Route, cx: &App) -> Option<SharedString> {
        match route {
            Route::Platform(id) if id.as_ref() == UNIVERSAL_TARGET_ID => {
                Some(t(keys::platformTargets::universalShortLabel))
            }
            Route::Platform(id) => self
                .platforms
                .read(cx)
                .agents()
                .iter()
                .find(|agent| agent.id == id.as_ref())
                .map(|agent| SharedString::from(agent.display_name.clone())),
            Route::Project(id) => self
                .projects
                .read(cx)
                .projects()
                .iter()
                .find(|project| project.id == id.as_ref())
                .map(|project| SharedString::from(project.name.clone())),
            _ => None,
        }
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
        let tokens = theme::tokens(cx);
        let window_width = window.viewport_size().width;
        self.layout.sync_window(window_width);
        let prefs = *self.settings.read(cx).sidebar();
        let mode = self.layout.mode(&prefs, window_width);
        let width = self.layout.width(&prefs, window_width);
        let route = self.history.current().clone();
        let title = self.route_name(&route, cx);
        let shell = cx.entity();

        let mut body = gpui::div()
            .id("shell-body")
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .child(self.render_sidebar(mode, width, cx))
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
                    .child(self.pages.render(&route, title)),
            );
        if mode == SidebarMode::Expanded {
            body = body.child(self.render_resize_handle(width, cx));
        }

        gpui::div()
            .id("app-shell")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)),
            )
            .on_action(cx.listener(|this, _: &NavigateBack, _, cx| this.go_back(cx)))
            .on_action(cx.listener(|this, _: &NavigateForward, _, cx| this.go_forward(cx)))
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
            .child(TitleBar::new(
                mode == SidebarMode::Expanded,
                self.target.clone(),
                move |_, window, cx| shell.update(cx, |shell, cx| shell.toggle_sidebar(window, cx)),
            ))
            .child(body)
            .children(perf::frame_probe())
    }
}
