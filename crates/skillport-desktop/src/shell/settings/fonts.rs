//! Interface / fallback font selection state (Appearance › Fonts, UI-02).
//!
//! Production reads GPUI's `TextSystem` (`all_font_names`) on the UI thread as
//! the authoritative selectable family list and enriches it asynchronously with
//! Windows DirectWrite localized aliases. Late async catalog arrival updates
//! only the available options and non-blocking warning notes; it never
//! overwrites a font the user has already picked.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, SharedString, Task};

use super::SettingsPage;
use crate::i18n::{keys, t, t_with, Language};
use crate::models::settings::SettingsModel;
use crate::platform::fonts::{
    build_font_entries, collect_text_system_fonts, directwrite_family_aliases,
    reconcile_stored_font, FontEntry, StoredFontMatch,
};

/// Async future returned by an injected [`FontCatalog::Custom`] loader.
pub type FontCatalogFuture = Pin<Box<dyn Future<Output = Option<Vec<FontEntry>>> + Send>>;

/// Source of installed font entries for Settings › Appearance › Fonts.
#[derive(Clone)]
pub enum FontCatalog {
    /// Production: GPUI `TextSystem` names enriched asynchronously with Windows
    /// DirectWrite bilingual family aliases.
    System,
    /// Injected async loader (tests: deterministic bilingual catalogs or
    /// channel-gated late async arrival).
    Custom(Arc<dyn Fn() -> FontCatalogFuture + Send + Sync>),
}

impl FontCatalog {
    pub fn from_entries(entries: Vec<FontEntry>) -> Self {
        Self::Custom(Arc::new(move || {
            let entries = entries.clone();
            Box::pin(async move { Some(entries) })
        }))
    }
}

/// The production catalog: GPUI `TextSystem` + DirectWrite bilingual aliases.
pub fn system_catalog() -> FontCatalog {
    FontCatalog::System
}

/// Availability state of the installed font list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum InstalledFonts {
    #[default]
    Unknown,
    Loading,
    Known(Arc<[FontEntry]>),
}

impl InstalledFonts {
    /// Current selectable font entries (empty while loading or unavailable).
    pub fn entries(&self) -> Arc<[FontEntry]> {
        match self {
            InstalledFonts::Known(entries) => entries.clone(),
            _ => Arc::from([]),
        }
    }

    /// Reconcile `family` against the loaded catalog; `None` while loading or
    /// when the platform returned no entries.
    pub fn reconcile(&self, family: &str) -> Option<StoredFontMatch> {
        match self {
            InstalledFonts::Known(entries) if !entries.is_empty() => {
                Some(reconcile_stored_font(family, entries))
            }
            _ => None,
        }
    }
}

/// Which font field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontField {
    Family,
    Fallback,
}

#[derive(Debug, Clone, Default)]
pub struct FieldFeedback {
    pub note: Option<SharedString>,
    pub suggested: Option<String>,
    pub invalid: bool,
}

#[derive(Default)]
pub struct FontState {
    pub installed: InstalledFonts,
    pub family_feedback: FieldFeedback,
    pub fallback_feedback: FieldFeedback,
    loaded_language: Option<Language>,
    task: Option<Task<()>>,
}

impl FontState {
    pub fn feedback(&self, field: FontField) -> &FieldFeedback {
        match field {
            FontField::Family => &self.family_feedback,
            FontField::Fallback => &self.fallback_feedback,
        }
    }

    fn feedback_mut(&mut self, field: FontField) -> &mut FieldFeedback {
        match field {
            FontField::Family => &mut self.family_feedback,
            FontField::Fallback => &mut self.fallback_feedback,
        }
    }
}

fn stored_family(field: FontField, cx: &App) -> Option<SharedString> {
    let font = SettingsModel::global(cx).read(cx).font();
    match field {
        FontField::Family => font.family.clone(),
        FontField::Fallback => font.fallback.clone(),
    }
}

fn warning_for_stored(installed: &InstalledFonts, stored: Option<&SharedString>) -> FieldFeedback {
    let Some(name) = stored.filter(|s| !s.trim().is_empty()) else {
        return FieldFeedback::default();
    };
    match installed.reconcile(name) {
        None | Some(StoredFontMatch::Exact(_)) => FieldFeedback::default(),
        Some(StoredFontMatch::AliasMatch { canonical, .. })
        | Some(StoredFontMatch::LegacyGdiOrMissing {
            suggested: Some(canonical),
        }) => FieldFeedback {
            note: Some(t_with(
                keys::settingsPage::appearance::fontLegacySuggested,
                &[("name", name.as_ref()), ("suggested", canonical.as_str())],
            )),
            suggested: Some(canonical),
            invalid: false,
        },
        Some(StoredFontMatch::LegacyGdiOrMissing { suggested: None }) => FieldFeedback {
            note: Some(t_with(
                keys::settingsPage::appearance::fontMissing,
                &[("name", name.as_ref())],
            )),
            suggested: None,
            invalid: false,
        },
    }
}

impl SettingsPage {
    /// Current state of the installed GPUI font catalog.
    pub fn installed_fonts(&self) -> &InstalledFonts {
        &self.fonts.installed
    }

    /// Ensure the font catalog has been loaded (and refresh localized display
    /// order if the UI language changed).
    pub(crate) fn ensure_font_catalog(&mut self, cx: &mut Context<Self>) {
        let language = self.settings.read(cx).language();
        let needs_load = self.fonts.installed == InstalledFonts::Unknown
            || (matches!(self.deps.fonts, FontCatalog::System)
                && self.fonts.loaded_language != Some(language));
        if !needs_load {
            return;
        }
        self.fonts.loaded_language = Some(language);
        let prefer_zh = language == Language::Zh;

        match self.deps.fonts.clone() {
            FontCatalog::System => {
                let gpui_names = collect_text_system_fonts(cx);
                let initial = Arc::from(build_font_entries(
                    gpui_names.clone(),
                    &HashMap::new(),
                    prefer_zh,
                ));
                self.fonts.installed = InstalledFonts::Known(initial);
                self.refresh_font_warnings(cx);

                let aliases_task = cx.background_spawn(async move { directwrite_family_aliases() });
                self.fonts.task = Some(cx.spawn(async move |this, cx| {
                    let aliases = aliases_task.await;
                    let entries = Arc::from(build_font_entries(gpui_names, &aliases, prefer_zh));
                    let _ = this.update(cx, |page, cx| {
                        page.fonts.installed = InstalledFonts::Known(entries);
                        page.refresh_font_warnings(cx);
                        cx.notify();
                    });
                }));
            }
            FontCatalog::Custom(loader) => {
                self.fonts.installed = InstalledFonts::Loading;
                let fut = loader();
                self.fonts.task = Some(cx.spawn(async move |this, cx| {
                    let entries = fut.await.unwrap_or_default();
                    let _ = this.update(cx, |page, cx| {
                        page.fonts.installed = InstalledFonts::Known(Arc::from(entries));
                        page.refresh_font_warnings(cx);
                        cx.notify();
                    });
                }));
            }
        }
    }

    /// Recompute non-blocking missing/legacy warnings from the current stored
    /// values without ever overwriting user selections or active validation
    /// errors.
    pub(crate) fn refresh_font_warnings(&mut self, cx: &App) {
        for field in [FontField::Family, FontField::Fallback] {
            if self.fonts.feedback(field).invalid {
                continue;
            }
            let stored = stored_family(field, cx);
            let feedback = warning_for_stored(&self.fonts.installed, stored.as_ref());
            *self.fonts.feedback_mut(field) = feedback;
        }
    }

    /// Apply `family` (`None` = system default / no fallback) immediately via
    /// `SettingsModel`.
    pub fn select_font(
        &mut self,
        field: FontField,
        family: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let trimmed = family.map(|s| s.trim().to_string());
        let candidate = trimmed.as_deref();
        let settings = self.settings.clone();
        let accepted = settings.update(cx, |settings, cx| match field {
            FontField::Family => settings.set_font_family(candidate, cx),
            FontField::Fallback => settings.set_fallback_family(candidate, cx),
        });
        if !accepted {
            *self.fonts.feedback_mut(field) = FieldFeedback {
                note: Some(t(keys::settingsPage::appearance::fontInvalid)),
                suggested: None,
                invalid: true,
            };
        } else {
            let stored = stored_family(field, cx);
            *self.fonts.feedback_mut(field) =
                warning_for_stored(&self.fonts.installed, stored.as_ref());
        }
        cx.notify();
    }

    /// Clear `field` back to the system default / no fallback.
    pub fn reset_font(&mut self, field: FontField, cx: &mut Context<Self>) {
        self.select_font(field, None, cx);
    }
}
