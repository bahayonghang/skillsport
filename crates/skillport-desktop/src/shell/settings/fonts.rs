//! Interface / fallback font fields (Appearance › Fonts).
//!
//! A family is typed and applied with `Enter` or Apply; empty means the
//! system font. `SettingsModel` validates and persists it (`ui_font_v3`
//! family) and the type ramp switches at once. The installed families are
//! read once in the background (`operations::fonts`, names only) so a name
//! that is not installed gets a note instead of silently doing nothing.

use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, SharedString, Task, Window};

use super::SettingsPage;
use crate::i18n::{keys, t, t_with};
use crate::models::settings::SettingsModel;
use crate::ui::{input_state, InputEvent, InputState};

/// Reads the installed font families; `None` when the platform cannot say.
pub type FontCatalog = Arc<dyn Fn() -> Option<Vec<String>> + Send + Sync>;

/// The production catalog: GDI family names on Windows.
pub fn system_catalog() -> FontCatalog {
    Arc::new(|| {
        let list = skillport_core::operations::fonts::installed_font_list();
        list.available.then_some(list.families)
    })
}

/// The installed families, lower-cased.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum InstalledFonts {
    #[default]
    Unknown,
    Loading,
    Known(Vec<String>),
}

impl InstalledFonts {
    /// `Some(false)` only when the list is known and lacks `family`.
    pub fn has(&self, family: &str) -> Option<bool> {
        match self {
            InstalledFonts::Known(families) => {
                let wanted = family.trim().to_lowercase();
                Some(families.contains(&wanted))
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

#[derive(Default)]
pub struct FontState {
    pub installed: InstalledFonts,
    pub family: Option<Entity<InputState>>,
    pub fallback: Option<Entity<InputState>>,
    pub family_note: Option<SharedString>,
    pub fallback_note: Option<SharedString>,
    pub family_invalid: bool,
    pub fallback_invalid: bool,
    task: Option<Task<()>>,
}

impl FontState {
    pub fn input(&self, field: FontField) -> Option<&Entity<InputState>> {
        match field {
            FontField::Family => self.family.as_ref(),
            FontField::Fallback => self.fallback.as_ref(),
        }
    }

    pub fn note(&self, field: FontField) -> (Option<SharedString>, bool) {
        match field {
            FontField::Family => (self.family_note.clone(), self.family_invalid),
            FontField::Fallback => (self.fallback_note.clone(), self.fallback_invalid),
        }
    }

    fn set_note(&mut self, field: FontField, note: Option<SharedString>, invalid: bool) {
        match field {
            FontField::Family => {
                self.family_note = note;
                self.family_invalid = invalid;
            }
            FontField::Fallback => {
                self.fallback_note = note;
                self.fallback_invalid = invalid;
            }
        }
    }
}

fn stored(field: FontField, cx: &App) -> String {
    let settings = SettingsModel::global(cx);
    let font = settings.read(cx).font();
    match field {
        FontField::Family => font.family.as_ref(),
        FontField::Fallback => font.fallback.as_ref(),
    }
    .map(ToString::to_string)
    .unwrap_or_default()
}

impl SettingsPage {
    /// Create the two fields (once a window exists) and start reading the
    /// installed families.
    pub(crate) fn ensure_font_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fonts.installed == InstalledFonts::Unknown {
            self.fonts.installed = InstalledFonts::Loading;
            let catalog = self.deps.fonts.clone();
            let read = cx.background_spawn(async move { catalog() });
            self.fonts.task = Some(cx.spawn(async move |this, cx| {
                let families = read.await;
                let _ = this.update(cx, |page, cx| {
                    page.fonts.installed = match families {
                        Some(names) => InstalledFonts::Known(
                            names
                                .iter()
                                .map(|name| name.trim().to_lowercase())
                                .collect(),
                        ),
                        None => InstalledFonts::Known(Vec::new()),
                    };
                    cx.notify();
                });
            }));
        }
        for field in [FontField::Family, FontField::Fallback] {
            if self.fonts.input(field).is_some() {
                continue;
            }
            let state = input_state(
                t(keys::settingsPage::appearance::fontPlaceholder),
                window,
                cx,
            );
            let value = stored(field, cx);
            state.update(cx, |state, cx| state.set_value(value, window, cx));
            let subscription =
                cx.subscribe_in(&state, window, move |page, _, event, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        page.apply_font(field, window, cx);
                    }
                });
            self._subscriptions.push(subscription);
            match field {
                FontField::Family => self.fonts.family = Some(state),
                FontField::Fallback => self.fonts.fallback = Some(state),
            }
        }
    }

    /// Apply the field's text (empty = system / no fallback).
    pub fn apply_font(&mut self, field: FontField, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.fonts.input(field).cloned() else {
            return;
        };
        let value = input.read(cx).value().trim().to_string();
        let family = (!value.is_empty()).then_some(value.as_str());
        let settings = self.settings.clone();
        let accepted = settings.update(cx, |settings, cx| match field {
            FontField::Family => settings.set_font_family(family, cx),
            FontField::Fallback => settings.set_fallback_family(family, cx),
        });
        if !accepted {
            let note = t(keys::settingsPage::appearance::fontInvalid);
            self.fonts.set_note(field, Some(note), true);
        } else {
            let missing = family.filter(|name| self.fonts.installed.has(name) == Some(false));
            let note = missing.map(|name| {
                t_with(
                    keys::settingsPage::appearance::fontMissing,
                    &[("name", name)],
                )
            });
            self.fonts.set_note(field, note, false);
            if family.is_none() {
                input.update(cx, |state, cx| state.set_value(String::new(), window, cx));
            }
        }
        cx.notify();
    }

    /// Clear the field and go back to the system font / no fallback.
    pub fn reset_font(&mut self, field: FontField, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.fonts.input(field).cloned() {
            input.update(cx, |state, cx| state.set_value(String::new(), window, cx));
        }
        self.apply_font(field, window, cx);
    }
}
