//! User-visible text from the shared locale files (spec D20).
//!
//! `build.rs` turns `crates/skillport-desktop/assets/locales/{en,zh}.json` into string tables and one
//! typed constant per English key under [`keys`], so a misspelt key does not
//! compile:
//!
//! ```ignore
//! use crate::i18n::{keys, t, t_count, t_with};
//! t(keys::central::title);                                          // "Central Skills"
//! t_with(keys::central::refreshError, &[("error", "db locked")]);  // {{error}}
//! t_count(keys::central::batchDeleteTitle, 3, &[]);                 // {{count}} + plural
//! ```
//!
//! Semantics follow i18next as the 1.x renderer uses it: `{{var}}` placeholders
//! (a missing argument leaves the placeholder as written), `_zero` / `_one` /
//! `_other` plural suffixes, and a missing Chinese string falls back to
//! English.

mod backend_error;
mod interpolate;

use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{App, Global, SharedString};

pub use backend_error::format_backend_error;
pub use interpolate::interpolate;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/i18n_catalog.rs"));
}

pub use generated::keys;
use generated::CATALOG;

/// A UI language with a catalog. Settings store it as [`Language::code`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Zh,
}

impl Language {
    /// The `ui_language_v2` setting value (spec §6.2).
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Zh => "zh",
        }
    }

    /// Parse a `ui_language_v2` value. Only the exact codes are accepted.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "zh" => Some(Self::Zh),
            _ => None,
        }
    }

    /// Map a host locale tag (`zh-CN`, `zh_TW.UTF-8`, `zh-Hans`, `fr-FR`) to a
    /// catalog: Chinese for any `zh` tag, English for everything else.
    pub fn from_locale_tag(tag: &str) -> Self {
        let primary = tag.split(['-', '_', '.', '@']).next().unwrap_or_default();
        if primary.eq_ignore_ascii_case("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }
}

/// The start-up language: a valid stored `ui_language_v2` wins; an absent or
/// invalid value follows the system (spec §6.2).
pub fn resolve_language(stored: Option<&str>, system: Language) -> Language {
    stored.and_then(Language::from_code).unwrap_or(system)
}

/// The host UI language mapped to a catalog (non-zh / non-en -> English).
pub fn system_language() -> Language {
    crate::platform::ui_locale_tag().map_or(Language::En, |tag| Language::from_locale_tag(&tag))
}

/// A typed key for one plain string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key(u16);

/// A typed key for a `_zero` / `_one` / `_other` group; only [`t_count`]
/// accepts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluralKey(u16);

/// Either key kind, for [`t_count`]. A plain key ignores the count except as
/// the `{{count}}` argument, as i18next does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountKey {
    Plain(Key),
    Plural(PluralKey),
}

impl From<Key> for CountKey {
    fn from(key: Key) -> Self {
        Self::Plain(key)
    }
}

impl From<PluralKey> for CountKey {
    fn from(key: PluralKey) -> Self {
        Self::Plural(key)
    }
}

/// Table indices of one plural group. `build.rs` requires English `_one` and
/// `_other`; `_zero` is optional.
#[derive(Debug)]
pub struct PluralForms {
    zero: Option<u16>,
    one: u16,
    other: u16,
}

/// Generated string tables. `en` and `zh` are indexed by [`Key`]; `zh` is
/// `None` where `zh.json` lacks the key.
#[derive(Debug)]
pub struct Catalog {
    en: &'static [&'static str],
    zh: &'static [Option<&'static str>],
    plurals: &'static [PluralForms],
    en_paths: &'static [&'static str],
    zh_paths: &'static [&'static str],
}

impl Catalog {
    fn lookup(&self, language: Language, index: u16) -> Option<&'static str> {
        let index = usize::from(index);
        match language {
            Language::En => Some(self.en[index]),
            Language::Zh => self.zh[index],
        }
    }

    fn text(&self, language: Language, key: Key) -> &'static str {
        self.lookup(language, key.0)
            .unwrap_or(self.en[usize::from(key.0)])
    }

    /// i18next order within one language: `_zero` for a zero count, then the
    /// CLDR category (en: one for 1, other otherwise; zh: always other).
    fn plural_in(
        &self,
        language: Language,
        forms: &PluralForms,
        count: usize,
    ) -> Option<&'static str> {
        let zero = forms
            .zero
            .filter(|_| count == 0)
            .and_then(|index| self.lookup(language, index));
        let category = match (language, count) {
            (Language::En, 1) => forms.one,
            _ => forms.other,
        };
        zero.or_else(|| self.lookup(language, category))
    }

    fn count_text(&self, language: Language, key: CountKey, count: usize) -> &'static str {
        match key {
            CountKey::Plain(key) => self.text(language, key),
            CountKey::Plural(key) => {
                let forms = &self.plurals[usize::from(key.0)];
                self.plural_in(language, forms, count)
                    .or_else(|| self.plural_in(Language::En, forms, count))
                    .expect("build.rs requires English plural forms")
            }
        }
    }

    /// `key` in `language`.
    pub fn t(&self, language: Language, key: Key) -> SharedString {
        SharedString::new_static(self.text(language, key))
    }

    /// `key` in `language` with `{{name}}` placeholders replaced from `args`.
    pub fn t_with(&self, language: Language, key: Key, args: &[(&str, &str)]) -> SharedString {
        interpolate(self.text(language, key), args).into()
    }

    /// The plural form of `key` for `count` in `language`, with `{{count}}`
    /// and the other placeholders replaced. An explicit `count` argument wins.
    pub fn t_count(
        &self,
        language: Language,
        key: impl Into<CountKey>,
        count: usize,
        args: &[(&str, &str)],
    ) -> SharedString {
        let template = self.count_text(language, key.into(), count);
        let count = count.to_string();
        let mut all = Vec::with_capacity(args.len() + 1);
        all.extend_from_slice(args);
        all.push(("count", count.as_str()));
        interpolate(template, &all).into()
    }

    /// The key at a dotted path computed at run time (backend error codes);
    /// prefer the typed `keys::` constants everywhere else.
    pub fn find(&self, path: &str) -> Option<Key> {
        let index = self.en_paths.binary_search(&path).ok()?;
        u16::try_from(index).ok().map(Key)
    }

    /// Every dotted key in `en.json` (plural forms included), sorted.
    pub fn en_paths(&self) -> &'static [&'static str] {
        self.en_paths
    }

    /// Every dotted key in `zh.json`, sorted.
    pub fn zh_paths(&self) -> &'static [&'static str] {
        self.zh_paths
    }

    /// Every (key, English text, Chinese text if present), in key order.
    pub fn entries(
        &self,
    ) -> impl Iterator<Item = (&'static str, &'static str, Option<&'static str>)> + '_ {
        self.en_paths
            .iter()
            .zip(self.en)
            .zip(self.zh)
            .map(|((path, en), zh)| (*path, *en, *zh))
    }
}

/// The generated catalog for the shared locale files.
pub fn catalog() -> &'static Catalog {
    &CATALOG
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The language [`t`] and friends render in. English until set.
pub fn language() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Language::Zh,
        _ => Language::En,
    }
}

/// Set the process-wide language without notifying views. Use it before the
/// GPUI app starts; afterwards use [`switch_language`].
pub fn set_language(language: Language) {
    let value = match language {
        Language::En => 0,
        Language::Zh => 1,
    };
    CURRENT.store(value, Ordering::Relaxed);
}

/// The current language as a GPUI global, so views can `observe_global` it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentLanguage(pub Language);

impl Global for CurrentLanguage {}

/// Switch the UI language at runtime: updates [`language`], the
/// [`CurrentLanguage`] global (notifying its observers) and redraws every
/// window. Views that cache text must re-read it from an observer.
pub fn switch_language(language: Language, cx: &mut App) {
    set_language(language);
    cx.set_global(CurrentLanguage(language));
    cx.refresh_windows();
}

/// `key` in the current language.
pub fn t(key: Key) -> SharedString {
    CATALOG.t(language(), key)
}

/// `key` in the current language with `{{name}}` placeholders replaced.
pub fn t_with(key: Key, args: &[(&str, &str)]) -> SharedString {
    CATALOG.t_with(language(), key, args)
}

/// The plural form of `key` for `count` in the current language.
pub fn t_count(key: impl Into<CountKey>, count: usize, args: &[(&str, &str)]) -> SharedString {
    CATALOG.t_count(language(), key, count, args)
}

#[cfg(test)]
mod tests;
