//! Live search over every entry, open or inside a closed expander
//! (`desktop-shell-settings.md` "Live Search Indexing Inside Closed
//! Expanders").
//!
//! A query matches an entry when every whitespace-separated term occurs in
//! its English or Chinese title or description, or in its canonical keys
//! (`backdrop`, `ui_language_v2`, ...). Matching ignores case and treats `_`
//! as a space, so `mica alt` finds `mica_alt`. Both languages are searched
//! whatever the UI language is, so `theme` works in the Chinese UI too.

use crate::i18n::{catalog, Language};

use super::catalog::{entries, Entry};

/// At most this many results are listed.
pub const MAX_HITS: usize = 20;

/// One match, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub entry: &'static Entry,
    /// 0 title prefix, 1 title, 2 keyword, 3 anywhere.
    pub rank: u8,
}

fn normalize(text: &str) -> String {
    text.to_lowercase().replace('_', " ")
}

fn has_all(haystack: &str, terms: &[&str]) -> bool {
    terms.iter().all(|term| haystack.contains(term))
}

fn rank(entry: &Entry, query: &str, terms: &[&str]) -> Option<u8> {
    let text = catalog();
    let titles = [Language::En, Language::Zh].map(|lang| normalize(&text.t(lang, entry.title)));
    if titles.iter().any(|title| title.starts_with(query)) {
        return Some(0);
    }
    if titles.iter().any(|title| has_all(title, terms)) {
        return Some(1);
    }
    let keywords = normalize(&entry.keywords.join(" "));
    if has_all(&keywords, terms) {
        return Some(2);
    }
    let mut all = titles.join(" ");
    all.push(' ');
    all.push_str(&keywords);
    if let Some(description) = entry.description {
        for lang in [Language::En, Language::Zh] {
            all.push(' ');
            all.push_str(&normalize(&text.t(lang, description)));
        }
    }
    has_all(&all, terms).then_some(3)
}

/// The entries matching `query`, best rank first, then page order.
pub fn search(query: &str) -> Vec<Hit> {
    let query = normalize(query.trim());
    let terms: Vec<&str> = query.split_whitespace().collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let query = terms.join(" ");
    let mut hits: Vec<Hit> = entries()
        .iter()
        .filter_map(|entry| rank(entry, &query, &terms).map(|rank| Hit { entry, rank }))
        .collect();
    // Stable: equal ranks keep page order.
    hits.sort_by_key(|hit| hit.rank);
    hits.truncate(MAX_HITS);
    hits
}
