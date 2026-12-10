//! The shell's side of the command palette and the shortcuts sheet: opening
//! them, the shell commands, the skills index and the `--perf-search` run.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Window};

use super::AppShell;
use crate::i18n::{keys, t};
use crate::models::appearance::ThemePreference;
use crate::models::settings::SettingsModel;
use crate::perf;
use crate::shell::layout::SidebarMode;
use crate::shell::palette::{
    self, perf_drive, platform_docs, project_docs, skill_docs, CommandPalette, PaletteAction,
    PaletteInput,
};
use crate::shell::shortcuts_sheet::{self, SHEET_KEY};
use crate::theme;
use crate::theme::tokens::Mode;
use crate::ui::{IconName, OverlayLayer};

/// A text field has keyboard focus (the `Input` key context is on the
/// focus path), so a plain-character shortcut must type instead.
pub fn typing(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| context.contains("Input"))
}

fn modal_open(key: &str, window: &Window, cx: &App) -> bool {
    OverlayLayer::of(window, cx)
        .is_some_and(|layer| layer.read(cx).modal_ids().iter().any(|id| id == key))
}

impl AppShell {
    /// `Ctrl+K` / the title-bar trigger.
    pub fn open_palette(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<CommandPalette>> {
        if modal_open(palette::DIALOG_KEY, window, cx) {
            return None;
        }
        let platforms = self.platforms.read(cx);
        let platform_docs = platform_docs(
            platforms.agents(),
            platforms.visibility(),
            platforms.counts(),
        );
        let project_docs = project_docs(self.projects.read(cx).projects());
        let mut actions = self.shell_actions(window, cx);
        actions.extend(self.pages.palette_actions(self.history.current(), cx));
        let shell = cx.entity().downgrade();
        let input = PaletteInput {
            central: self.central.clone(),
            skill_index: self.skill_index.clone(),
            actions,
            platforms: platform_docs,
            projects: project_docs,
            navigate: Rc::new(move |route, _, cx| {
                shell.update(cx, |shell, cx| shell.navigate(route, cx)).ok();
            }),
        };
        let palette = palette::open(input, window, cx);
        self.palette = Some(palette.downgrade());
        Some(palette)
    }

    /// The command palette while it is open.
    pub fn palette(&self, window: &Window, cx: &App) -> Option<Entity<CommandPalette>> {
        if !modal_open(palette::DIALOG_KEY, window, cx) {
            return None;
        }
        self.palette.as_ref().and_then(|palette| palette.upgrade())
    }

    /// `?` / `Ctrl+/`.
    pub fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !modal_open(SHEET_KEY, window, cx) {
            shortcuts_sheet::open(window, cx);
        }
    }

    /// The shell's own commands (1.x global search actions plus the title
    /// bar and navigation keys).
    fn shell_actions(&self, window: &Window, cx: &mut Context<Self>) -> Vec<PaletteAction> {
        let shell = cx.entity();
        let prefs = *self.settings.read(cx).sidebar();
        let expanded =
            self.layout.mode(&prefs, window.viewport_size().width) == SidebarMode::Expanded;
        let dark = cx.global::<theme::Appearance>().mode == Mode::Dark;
        let (theme_label, next_theme, theme_icon) = if dark {
            (
                t(keys::sidebar::themeToggleLight),
                ThemePreference::Light,
                IconName::Sun,
            )
        } else {
            (
                t(keys::sidebar::themeToggleDark),
                ThemePreference::Dark,
                IconName::Moon,
            )
        };
        let (sidebar_label, sidebar_icon) = if expanded {
            (t(keys::sidebar::collapseSidebar), IconName::PanelLeftClose)
        } else {
            (t(keys::sidebar::expandSidebar), IconName::PanelLeftOpen)
        };
        let platforms = self.platforms.clone();
        let mut actions = vec![
            PaletteAction::new(
                "rescan",
                t(keys::globalSearch::actionRescan),
                IconName::RefreshCw,
                move |_, cx| platforms.update(cx, |model, cx| model.rescan(cx)),
            ),
            {
                let shell = shell.clone();
                PaletteAction::new(
                    "toggle-sidebar",
                    sidebar_label,
                    sidebar_icon,
                    move |w, cx| shell.update(cx, |shell, cx| shell.toggle_sidebar(w, cx)),
                )
                .shortcut("ctrl-b")
            },
            PaletteAction::new("toggle-theme", theme_label, theme_icon, move |_, cx| {
                SettingsModel::set_theme(next_theme, cx)
            }),
            {
                let shell = shell.clone();
                PaletteAction::new(
                    "show-shortcuts",
                    t(keys::shortcuts::openButton),
                    IconName::Info,
                    move |window, cx| {
                        shell.update(cx, |shell, cx| shell.open_shortcuts(window, cx))
                    },
                )
                .shortcut("ctrl-/")
            },
        ];
        if self.history.can_go_back() {
            let shell = shell.clone();
            actions.push(
                PaletteAction::new(
                    "go-back",
                    t(keys::shortcuts::entries::navigateBack),
                    IconName::ArrowLeft,
                    move |_, cx| shell.update(cx, |shell, cx| shell.go_back(cx)),
                )
                .shortcut("alt-left"),
            );
        }
        if self.history.can_go_forward() {
            actions.push(
                PaletteAction::new(
                    "go-forward",
                    t(keys::shortcuts::entries::navigateForward),
                    IconName::ArrowRight,
                    move |_, cx| shell.update(cx, |shell, cx| shell.go_forward(cx)),
                )
                .shortcut("alt-right"),
            );
        }
        actions
    }

    /// Build the skills search segment off the UI thread whenever Central
    /// loads a new list, so the palette opens without indexing.
    pub(super) fn index_skills(&mut self, cx: &mut Context<Self>) {
        let Some(skills) = self.central.read(cx).skills().cloned() else {
            return;
        };
        if self.skill_index.cached(&skills).is_some() {
            return;
        }
        let source = skills.clone();
        let build = cx.background_spawn(async move { skill_docs(&source) });
        self.skill_index_task = Some(cx.spawn(async move |this, cx| {
            let docs = build.await;
            this.update(cx, |shell, cx| {
                shell.skill_index.store(skills, docs);
                shell.skill_index_task = None;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn maybe_start_perf_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.perf_search_started || !perf::search_script() {
            return;
        }
        let Some(skills) = self.central.read(cx).skills().cloned() else {
            return;
        };
        if self.skill_index.cached(&skills).is_none() {
            return;
        }
        self.perf_search_started = true;
        perf_drive::start(skills.len(), window, cx);
    }
}
