//! User-visible text from the shared locale files (spec D20).
//!
//! W0 reads `src/i18n/locales/{en,zh}.json` directly; the typed-key `build.rs`
//! generator and the `{{var}}` / plural semantics land with the W1 i18n ticket.

use std::sync::OnceLock;

use gpui::SharedString;
use serde_json::Value;

const EN: &str = include_str!("../../../src/i18n/locales/en.json");
const ZH: &str = include_str!("../../../src/i18n/locales/zh.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Zh,
}

struct Catalog {
    language: Language,
    primary: Value,
    fallback: Value,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn parse(source: &str) -> Value {
    serde_json::from_str(source).expect("bundled locale file is valid JSON")
}

fn lookup<'a>(root: &'a Value, key: &str) -> Option<&'a str> {
    key.split('.')
        .try_fold(root, |node, part| node.get(part))?
        .as_str()
}

/// Pick the language once. Later calls keep the first choice.
pub fn init(language: Language) {
    CATALOG.get_or_init(|| Catalog {
        language,
        primary: parse(match language {
            Language::En => EN,
            Language::Zh => ZH,
        }),
        fallback: parse(EN),
    });
}

pub fn language() -> Language {
    CATALOG
        .get()
        .map_or(Language::En, |catalog| catalog.language)
}

/// Translate `key`; falls back to English, then to the key itself.
pub fn t(key: &str) -> SharedString {
    init(Language::En);
    let catalog = CATALOG.get().expect("catalog initialised above");
    lookup(&catalog.primary, key)
        .or_else(|| lookup(&catalog.fallback, key))
        .map_or_else(
            || SharedString::from(key.to_string()),
            |text| text.to_string().into(),
        )
}

/// Translate `key` and replace each `{{name}}` placeholder.
pub fn t_with(key: &str, args: &[(&str, &str)]) -> SharedString {
    let mut text = t(key).to_string();
    for (name, value) in args {
        text = text.replace(&format!("{{{{{name}}}}}"), value);
    }
    text.into()
}

/// The system UI language: Chinese when the user's default UI language is
/// Chinese, English otherwise (spec §6.2 default when `ui_language_v2` is
/// absent; reading that setting is W1 work).
pub fn system_language() -> Language {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
        const LANG_CHINESE: u16 = 0x04;
        // SAFETY: no arguments, returns a LANGID.
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        if lang_id & 0x3ff == LANG_CHINESE {
            Language::Zh
        } else {
            Language::En
        }
    }
    #[cfg(not(windows))]
    {
        match std::env::var("LANG") {
            Ok(lang) if lang.starts_with("zh") => Language::Zh,
            _ => Language::En,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{lookup, parse, EN, ZH};

    #[test]
    fn every_key_the_skeleton_uses_exists_in_both_locales() {
        let keys = [
            "app.name",
            "central.title",
            "common.loading",
            "common.retry",
            "common.close",
            "central.toolbarMore",
            "central.refreshError",
            "empty.welcomeTitle",
        ];
        for source in [EN, ZH] {
            let root = parse(source);
            for key in keys {
                assert!(lookup(&root, key).is_some(), "missing {key}");
            }
        }
    }

    #[test]
    fn lookup_walks_dotted_keys_and_rejects_objects() {
        let root = parse(EN);
        assert_eq!(lookup(&root, "app.name"), Some("SkillPort"));
        assert_eq!(lookup(&root, "app"), None);
        assert_eq!(lookup(&root, "app.missing"), None);
    }
}
