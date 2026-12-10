//! `SettingsModel`: interface and font preferences (spec D12, D18, §6.2).
//!
//! It reads the 2.0 interface keys the 1.1.4 bridge writes
//! (`ui_language_v2`, `central_sidebar_pinned_v2`, `logs_density_v2`,
//! `settings_sections_collapsed_v2`) and the 1.x font keys (`ui_font_v3`
//! family, `font_scale_v1`), falling back to the §6.2 default per key. Every
//! change persists through `operations::settings` and takes effect at once:
//! the language through `i18n::switch_language`, fonts through
//! `theme::set_font_preference`.
//!
//! `theme_v2` / `backdrop` belong to `AppearanceModel`;
//! [`SettingsModel::theme`] / [`SettingsModel::set_theme`] only delegate.

mod presentation;
mod sidebar;
mod store;

pub use presentation::{ListPage, ListPresentations, SKILL_LIST_PRESENTATION_KEY};
pub use sidebar::{
    clamp_sidebar_width, SidebarPrefs, SidebarSection, DEFAULT_SIDEBAR_WIDTH,
    SIDEBAR_COLLAPSED_KEY, SIDEBAR_HIDE_EMPTY_KEY, SIDEBAR_PLATFORMS_OPEN_KEY,
    SIDEBAR_PROJECTS_OPEN_KEY, SIDEBAR_PROJECT_SORT_KEY, SIDEBAR_WIDTH_KEY,
};
pub use store::{
    custom_family, CoreSettingsStore, LogsDensity, SectionsCollapsed, SettingWrites, SettingsStore,
    StoredSettings, CENTRAL_SIDEBAR_PINNED_KEY, LOGS_DENSITY_KEY, ONBOARDING_COMPLETED_KEY,
    SECTIONS_COLLAPSED_KEY, UI_FONT_CUSTOM_KEY, UI_FONT_FALLBACK_CUSTOM_KEY, UI_FONT_FALLBACK_KEY,
    UI_FONT_KEY, UI_LANGUAGE_KEY,
};

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Global, SharedString, Task};

use crate::bridge::spawn_core;
use crate::core_state::CoreState;
use crate::i18n::{self, Language};
use crate::models::appearance::{AppearanceModel, ThemePreference};
use crate::theme;
use crate::theme::typography::{FontPreference, FontScale};
use crate::ui::skill_card::Presentation;
use crate::views::project_order::ProjectSort;

/// Applies a language to the running app. Tests record instead.
pub type LanguageSink = Rc<dyn Fn(Language, &mut App)>;
/// Applies a font preference to the running app. Tests record instead.
pub type FontSink = Rc<dyn Fn(FontPreference, &mut App)>;

/// The model's seams.
pub struct SettingsDeps {
    pub store: Arc<dyn SettingsStore>,
    /// Used while `ui_language_v2` is absent or invalid.
    pub system_language: Language,
    pub apply_language: LanguageSink,
    pub apply_fonts: FontSink,
}

impl SettingsDeps {
    pub fn production(core: CoreState) -> Self {
        Self {
            store: Arc::new(CoreSettingsStore::new(core)),
            system_language: i18n::system_language(),
            apply_language: Rc::new(i18n::switch_language),
            apply_fonts: Rc::new(theme::set_font_preference),
        }
    }
}

/// Fields the user changed before the stored values arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Field {
    Language,
    SidebarPinned,
    LogsDensity,
    Sections,
    FontFamily,
    FontFallback,
    FontScale,
    SidebarWidth,
    SidebarCollapsed,
    SidebarSection(SidebarSection),
    HideEmptyPlatforms,
    ProjectSort,
    Presentation(ListPage),
    OnboardingCompleted,
}

/// The app's one settings entity; reach it with [`SettingsModel::global`].
pub struct SettingsModel {
    stored: StoredSettings,
    touched: Vec<Field>,
    loaded: bool,
    last_error: Option<String>,
    deps: SettingsDeps,
    applied_language: Language,
    applied_font: FontPreference,
    ready: async_channel::Sender<()>,
    ready_rx: async_channel::Receiver<()>,
    load_task: Option<Task<()>>,
    save_task: Option<Task<()>>,
}

struct GlobalSettings(Entity<SettingsModel>);

impl Global for GlobalSettings {}

impl SettingsModel {
    /// Create the model, apply the system language, make it the global and
    /// start loading. Call once at start-up, before the first window.
    pub fn install(deps: SettingsDeps, cx: &mut App) -> Entity<Self> {
        let language = deps.system_language;
        (deps.apply_language)(language, cx);
        let model = cx.new(|cx| {
            let (ready, ready_rx) = async_channel::bounded(1);
            let mut model = Self {
                stored: StoredSettings::default(),
                touched: Vec::new(),
                loaded: false,
                last_error: None,
                deps,
                applied_language: language,
                applied_font: FontPreference::default(),
                ready,
                ready_rx,
                load_task: None,
                save_task: None,
            };
            model.load(cx);
            model
        });
        cx.set_global(GlobalSettings(model.clone()));
        model
    }

    /// The installed model. Panics if [`install`](Self::install) did not run.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalSettings>().0.clone()
    }

    pub fn stored(&self) -> &StoredSettings {
        &self.stored
    }

    /// The language in use: the stored choice, else the system language.
    pub fn language(&self) -> Language {
        self.stored.language.unwrap_or(self.deps.system_language)
    }

    pub fn central_sidebar_pinned(&self) -> bool {
        self.stored.central_sidebar_pinned
    }

    pub fn logs_density(&self) -> LogsDensity {
        self.stored.logs_density
    }

    pub fn is_section_collapsed(&self, id: &str) -> bool {
        self.stored.sections_collapsed.is_collapsed(id)
    }

    pub fn font(&self) -> &FontPreference {
        &self.stored.font
    }

    /// Whether the stored preferences have been read (or failed to read).
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// The last load / save failure, for the Settings page.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Resolves once the stored preferences are applied (or failed to load).
    pub fn ready(&self) -> impl std::future::Future<Output = ()> + 'static {
        let ready = self.ready_rx.clone();
        async move {
            let _ = ready.recv().await;
        }
    }

    /// `theme_v2`, owned by `AppearanceModel`.
    pub fn theme(cx: &App) -> ThemePreference {
        AppearanceModel::global(cx).read(cx).stored().theme
    }

    /// Delegates to `AppearanceModel::set_theme` (which persists `theme_v2`).
    pub fn set_theme(theme: ThemePreference, cx: &mut App) {
        AppearanceModel::global(cx).update(cx, |model, cx| model.set_theme(theme, cx));
    }

    /// Persists `ui_language_v2` and switches the UI language now.
    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        self.touch(Field::Language);
        self.stored.language = Some(language);
        self.save(vec![(UI_LANGUAGE_KEY, language.code().to_string())], cx);
        self.apply_effects(cx);
        cx.notify();
    }

    /// `onboarding_completed_v2`: the first-run onboarding was finished or
    /// skipped.
    pub fn onboarding_completed(&self) -> bool {
        self.stored.onboarding_completed
    }

    /// Store that the onboarding was finished or skipped (once).
    pub fn set_onboarding_completed(&mut self, cx: &mut Context<Self>) {
        if self.stored.onboarding_completed {
            return;
        }
        self.touch(Field::OnboardingCompleted);
        self.stored.onboarding_completed = true;
        self.save(vec![(ONBOARDING_COMPLETED_KEY, "true".to_string())], cx);
        cx.notify();
    }

    pub fn set_central_sidebar_pinned(&mut self, pinned: bool, cx: &mut Context<Self>) {
        self.touch(Field::SidebarPinned);
        self.stored.central_sidebar_pinned = pinned;
        self.save(vec![(CENTRAL_SIDEBAR_PINNED_KEY, pinned.to_string())], cx);
        cx.notify();
    }

    pub fn set_logs_density(&mut self, density: LogsDensity, cx: &mut Context<Self>) {
        self.touch(Field::LogsDensity);
        self.stored.logs_density = density;
        self.save(
            vec![(LOGS_DENSITY_KEY, density.as_setting().to_string())],
            cx,
        );
        cx.notify();
    }

    /// Returns `false` (and changes nothing) for an id outside
    /// `[A-Za-z0-9_.-]{1,64}` or when more than 64 sections would be collapsed.
    pub fn set_section_collapsed(
        &mut self,
        id: &str,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(next) = self.stored.sections_collapsed.with(id, collapsed) else {
            return false;
        };
        self.touch(Field::Sections);
        let value = next.to_setting();
        self.stored.sections_collapsed = next;
        self.save(vec![(SECTIONS_COLLAPSED_KEY, value)], cx);
        cx.notify();
        true
    }

    /// `None` = system font. A custom name is trimmed; returns `false` (and
    /// changes nothing) when it is empty, over 256 bytes or has control
    /// characters. Writes `ui_font_v3` (+ `ui_font_custom_v3`) like 1.x.
    pub fn set_font_family(&mut self, family: Option<&str>, cx: &mut Context<Self>) -> bool {
        let Some((family, writes)) = family_writes(family, UI_FONT_KEY, UI_FONT_CUSTOM_KEY) else {
            return false;
        };
        self.touch(Field::FontFamily);
        self.stored.font.family = family;
        self.save(writes, cx);
        self.apply_effects(cx);
        cx.notify();
        true
    }

    /// `None` = no extra fallback. Same rules as [`Self::set_font_family`],
    /// on `ui_font_fallback_v3` (+ `ui_font_fallback_custom_v3`).
    pub fn set_fallback_family(&mut self, family: Option<&str>, cx: &mut Context<Self>) -> bool {
        let Some((family, writes)) =
            family_writes(family, UI_FONT_FALLBACK_KEY, UI_FONT_FALLBACK_CUSTOM_KEY)
        else {
            return false;
        };
        self.touch(Field::FontFallback);
        self.stored.font.fallback = family;
        self.save(writes, cx);
        self.apply_effects(cx);
        cx.notify();
        true
    }

    /// Persists `font_scale_v1` and rescales the type ramp now.
    pub fn set_font_scale(&mut self, scale: FontScale, cx: &mut Context<Self>) {
        self.touch(Field::FontScale);
        self.stored.font.scale = scale;
        self.save(vec![(FontScale::SETTING_KEY, scale.as_setting())], cx);
        self.apply_effects(cx);
        cx.notify();
    }

    /// The persisted sidebar layout (W1-04 shell).
    pub fn sidebar(&self) -> &SidebarPrefs {
        &self.stored.sidebar
    }

    /// Persists `sidebar_width_v2`, clamped to `200..=320`. The shell calls it
    /// when a resize ends, not on every drag step.
    pub fn set_sidebar_width(&mut self, width: u16, cx: &mut Context<Self>) {
        let width = clamp_sidebar_width(f32::from(width));
        if self.loaded_and_equal(Field::SidebarWidth, self.stored.sidebar.width == width) {
            return;
        }
        self.touch(Field::SidebarWidth);
        self.stored.sidebar.width = width;
        self.save(vec![(SIDEBAR_WIDTH_KEY, width.to_string())], cx);
        cx.notify();
    }

    pub fn set_sidebar_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        self.touch(Field::SidebarCollapsed);
        self.stored.sidebar.collapsed = collapsed;
        self.save(vec![(SIDEBAR_COLLAPSED_KEY, collapsed.to_string())], cx);
        cx.notify();
    }

    pub fn set_sidebar_section_open(
        &mut self,
        section: SidebarSection,
        open: bool,
        cx: &mut Context<Self>,
    ) {
        self.touch(Field::SidebarSection(section));
        match section {
            SidebarSection::Platforms => self.stored.sidebar.platforms_open = open,
            SidebarSection::Projects => self.stored.sidebar.projects_open = open,
        }
        self.save(vec![(sidebar::section_key(section), open.to_string())], cx);
        cx.notify();
    }

    pub fn set_hide_empty_platforms(&mut self, hide: bool, cx: &mut Context<Self>) {
        self.touch(Field::HideEmptyPlatforms);
        self.stored.sidebar.hide_empty_platforms = hide;
        self.save(vec![(SIDEBAR_HIDE_EMPTY_KEY, hide.to_string())], cx);
        cx.notify();
    }

    pub fn set_project_sort(&mut self, sort: ProjectSort, cx: &mut Context<Self>) {
        self.touch(Field::ProjectSort);
        self.stored.sidebar.project_sort = sort;
        self.save(
            vec![(SIDEBAR_PROJECT_SORT_KEY, sort.as_setting().to_string())],
            cx,
        );
        cx.notify();
    }

    /// The list / grid choice of `page` (W2-01); the page default until set.
    pub fn presentation(&self, page: ListPage) -> Presentation {
        self.stored.presentations.get(page)
    }

    /// Persists `skill_list_presentation_v2` with `page`'s new choice.
    pub fn set_presentation(
        &mut self,
        page: ListPage,
        presentation: Presentation,
        cx: &mut Context<Self>,
    ) {
        let field = Field::Presentation(page);
        if self.loaded_and_equal(field, self.presentation(page) == presentation) {
            return;
        }
        self.touch(field);
        self.stored.presentations.set(page, presentation);
        let value = self.stored.presentations.to_setting();
        self.save(vec![(SKILL_LIST_PRESENTATION_KEY, value)], cx);
        cx.notify();
    }

    /// A write that would store the value already stored is skipped once the
    /// stored values are known (a click on the resize handle without a drag).
    fn loaded_and_equal(&self, field: Field, equal: bool) -> bool {
        equal && (self.loaded || self.touched.contains(&field))
    }

    fn touch(&mut self, field: Field) {
        if !self.touched.contains(&field) {
            self.touched.push(field);
        }
    }

    /// Push the language and fonts to the app when they differ from what was
    /// last applied.
    fn apply_effects(&mut self, cx: &mut Context<Self>) {
        let language = self.language();
        if language != self.applied_language {
            self.applied_language = language;
            (self.deps.apply_language)(language, cx);
        }
        if self.stored.font != self.applied_font {
            self.applied_font = self.stored.font.clone();
            (self.deps.apply_fonts)(self.applied_font.clone(), cx);
        }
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

    fn finish_load(
        &mut self,
        result: Result<HashMap<String, String>, String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(values) => {
                let stored =
                    StoredSettings::from_settings(|key| values.get(key).map(String::as_str));
                self.merge_loaded(stored);
            }
            Err(error) => {
                tracing::warn!(
                    code = "settings_load_failed",
                    "Could not read the interface settings; using defaults"
                );
                self.last_error = Some(error);
            }
        }
        self.loaded = true;
        self.ready.close();
        self.apply_effects(cx);
        cx.notify();
    }

    /// Take each loaded field the user has not already changed.
    fn merge_loaded(&mut self, loaded: StoredSettings) {
        let current = &mut self.stored;
        let untouched = |field| !self.touched.contains(&field);
        if untouched(Field::Language) {
            current.language = loaded.language;
        }
        if untouched(Field::SidebarPinned) {
            current.central_sidebar_pinned = loaded.central_sidebar_pinned;
        }
        if untouched(Field::LogsDensity) {
            current.logs_density = loaded.logs_density;
        }
        if untouched(Field::Sections) {
            current.sections_collapsed = loaded.sections_collapsed;
        }
        if untouched(Field::FontFamily) {
            current.font.family = loaded.font.family;
        }
        if untouched(Field::FontFallback) {
            current.font.fallback = loaded.font.fallback;
        }
        if untouched(Field::FontScale) {
            current.font.scale = loaded.font.scale;
        }
        let (sidebar, from) = (&mut current.sidebar, loaded.sidebar);
        if untouched(Field::SidebarWidth) {
            sidebar.width = from.width;
        }
        if untouched(Field::SidebarCollapsed) {
            sidebar.collapsed = from.collapsed;
        }
        if untouched(Field::SidebarSection(SidebarSection::Platforms)) {
            sidebar.platforms_open = from.platforms_open;
        }
        if untouched(Field::SidebarSection(SidebarSection::Projects)) {
            sidebar.projects_open = from.projects_open;
        }
        if untouched(Field::HideEmptyPlatforms) {
            sidebar.hide_empty_platforms = from.hide_empty_platforms;
        }
        if untouched(Field::ProjectSort) {
            sidebar.project_sort = from.project_sort;
        }
        for page in ListPage::ALL {
            if untouched(Field::Presentation(page)) {
                current.presentations.take(page, &loaded.presentations);
            }
        }
        if untouched(Field::OnboardingCompleted) {
            current.onboarding_completed = loaded.onboarding_completed;
        }
    }

    /// Writes run in order: each waits for the previous one, so a fast toggle
    /// can never end with the older value stored.
    fn save(&mut self, writes: SettingWrites, cx: &mut Context<Self>) {
        let previous = self.save_task.take();
        let future = self.deps.store.save(writes);
        self.save_task = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let save = cx.update(|cx| spawn_core(cx, future));
            let result = match save.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            if let Err(error) = result {
                tracing::warn!(code = "settings_save_failed", "Could not save a setting");
                let _ = this.update(cx, |model, cx| {
                    model.last_error = Some(error);
                    cx.notify();
                });
            }
        }));
    }
}

/// The new family and the writes for a family choice, or `None` for an
/// unusable custom name.
fn family_writes(
    family: Option<&str>,
    preset_key: &'static str,
    custom_key: &'static str,
) -> Option<(Option<SharedString>, SettingWrites)> {
    match family {
        None => Some((None, vec![(preset_key, "system".to_string())])),
        Some(name) => {
            let family = custom_family(name)?;
            let writes = vec![
                (custom_key, family.to_string()),
                (preset_key, "custom".to_string()),
            ];
            Some((Some(family), writes))
        }
    }
}

#[cfg(test)]
mod tests;
