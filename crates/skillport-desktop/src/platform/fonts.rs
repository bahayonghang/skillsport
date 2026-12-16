//! Authoritative GPUI `TextSystem` font list and Windows DirectWrite bilingual
//! family alias lookup (UI-02).

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use gpui::App;

/// Maximum UTF-16 code units a legacy GDI `LOGFONTW.lfFaceName` can hold
/// (`LF_FACESIZE - 1`).
const GDI_MAX_UTF16_LEN: usize = 31;

/// Suffixes that legacy GDI font enumeration splits off from a DirectWrite
/// typographic family.
const LEGACY_STYLE_SUFFIXES: &[&str] = &[
    " extralight",
    " extra light",
    " ultralight",
    " ultra light",
    " semilight",
    " semi light",
    " semibold",
    " semi bold",
    " demibold",
    " demi bold",
    " extrabold",
    " extra bold",
    " ultrabold",
    " ultra bold",
    " condensed",
    " expanded",
    " extended",
    " regular",
    " oblique",
    " medium",
    " normal",
    " italic",
    " narrow",
    " light",
    " heavy",
    " black",
    " bold",
    " thin",
    " book",
    " 常规",
    " 粗体",
    " 细体",
    " 极细",
    " 中等",
    " 中粗",
    " 特粗",
];

/// One selectable font family from GPUI's `TextSystem`, enriched with optional
/// localized display alias and all searchable names (English + localized).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontEntry {
    /// Canonical family name registered in GPUI's `TextSystem`.
    pub family: String,
    /// Localized display alias when distinct from [`Self::family`].
    pub localized: Option<String>,
    /// All distinct searchable names for this family (canonical + localized).
    pub aliases: Vec<String>,
}

/// Result of reconciling a stored font preference against installed GPUI fonts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredFontMatch {
    /// Stored value matches an installed canonical GPUI family (case-insensitive).
    Exact(String),
    /// Stored value matches a localized/secondary DirectWrite alias of an
    /// installed canonical family.
    AliasMatch { canonical: String, matched: String },
    /// Stored value is missing or a legacy GDI family name (31-char truncated
    /// or weight-split); `suggested` holds a likely installed canonical family.
    LegacyGdiOrMissing { suggested: Option<String> },
}

/// Read the authoritative font family list registered in GPUI's `TextSystem`.
pub fn collect_text_system_fonts(cx: &App) -> Vec<String> {
    cx.text_system().all_font_names()
}

/// Build deduplicated, sorted [`FontEntry`] items from GPUI font names and a
/// locale-name alias map.
pub fn build_font_entries(
    gpui_names: Vec<String>,
    alias_map: &HashMap<String, Vec<(String, String)>>,
    prefer_zh: bool,
) -> Vec<FontEntry> {
    // Normalize caller-provided alias keys to lowercase and also index by every
    // localized name so lookup succeeds regardless of casing.
    let mut normalized: HashMap<String, &[(String, String)]> =
        HashMap::with_capacity(alias_map.len());
    for (key, pairs) in alias_map {
        let k = key.trim().to_lowercase();
        if !k.is_empty() {
            normalized.entry(k).or_insert(pairs.as_slice());
        }
        for (_, name) in pairs {
            let n = name.trim().to_lowercase();
            if !n.is_empty() {
                normalized.entry(n).or_insert(pairs.as_slice());
            }
        }
    }

    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for raw in gpui_names {
        let family = raw.trim();
        if family.is_empty() || family.starts_with('@') {
            continue;
        }
        let family_lower = family.to_lowercase();
        if !seen.insert(family_lower.clone()) {
            continue;
        }

        let pairs = normalized.get(&family_lower).copied().unwrap_or(&[]);
        let localized = pick_localized_alias(family, &family_lower, pairs, prefer_zh);
        let aliases = collect_aliases(family, &family_lower, pairs);

        entries.push(FontEntry {
            family: family.to_string(),
            localized,
            aliases,
        });
    }

    entries.sort_by(|a, b| natural_cmp_ci(&a.family, &b.family));
    entries
}

/// Filter `entries` by case-insensitive bilingual substring matching across
/// canonical family names and aliases, ranking exact and prefix matches first.
pub fn filter_font_entries(entries: &[FontEntry], query: &str) -> Vec<usize> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return (0..entries.len()).collect();
    }
    let needle = trimmed.to_lowercase();
    let mut scored: Vec<(u8, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| match_rank(entry, &needle).map(|rank| (rank, index)))
        .collect();
    scored.sort_by_key(|&(rank, index)| (rank, index));
    scored.into_iter().map(|(_, index)| index).collect()
}

/// Reconcile a persisted font name against the installed GPUI font entries.
pub fn reconcile_stored_font(stored: &str, entries: &[FontEntry]) -> StoredFontMatch {
    let trimmed = stored.trim();
    if trimmed.is_empty() || entries.is_empty() {
        return StoredFontMatch::LegacyGdiOrMissing { suggested: None };
    }
    let needle = trimmed.to_lowercase();

    if let Some(entry) = entries.iter().find(|e| e.family.to_lowercase() == needle) {
        return StoredFontMatch::Exact(entry.family.clone());
    }

    for entry in entries {
        if let Some(matched) = entry.aliases.iter().find(|a| a.to_lowercase() == needle) {
            return StoredFontMatch::AliasMatch {
                canonical: entry.family.clone(),
                matched: matched.clone(),
            };
        }
    }

    if let Some(suggested) = suggest_from_weight_suffix(&needle, entries)
        .or_else(|| suggest_from_gdi_truncation(trimmed, &needle, entries))
    {
        return StoredFontMatch::LegacyGdiOrMissing {
            suggested: Some(suggested),
        };
    }

    StoredFontMatch::LegacyGdiOrMissing { suggested: None }
}

/// Query Windows DirectWrite for per-family `(locale, localized_name)` pairs.
/// Returns an empty map on COM failure or non-Windows platforms.
#[cfg(windows)]
pub fn directwrite_family_aliases() -> HashMap<String, Vec<(String, String)>> {
    use windows::Win32::Graphics::DirectWrite::{
        DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, DWRITE_FACTORY_TYPE_SHARED,
    };

    let mut map: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let factory: IDWriteFactory = match unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) } {
        Ok(factory) => factory,
        Err(_) => return map,
    };
    let mut collection: Option<IDWriteFontCollection> = None;
    if unsafe { factory.GetSystemFontCollection(&mut collection, false) }.is_err() {
        return map;
    }
    let Some(collection) = collection else {
        return map;
    };

    let family_count = unsafe { collection.GetFontFamilyCount() };
    for family_idx in 0..family_count {
        let Ok(family) = (unsafe { collection.GetFontFamily(family_idx) }) else {
            continue;
        };
        let Ok(names) = (unsafe { family.GetFamilyNames() }) else {
            continue;
        };
        let count = unsafe { names.GetCount() };
        let mut pairs = Vec::with_capacity(count as usize);
        for name_idx in 0..count {
            let Ok(locale_len) = (unsafe { names.GetLocaleNameLength(name_idx) }) else {
                continue;
            };
            let Ok(string_len) = (unsafe { names.GetStringLength(name_idx) }) else {
                continue;
            };
            let mut locale_buf = vec![0u16; locale_len as usize + 1];
            let mut string_buf = vec![0u16; string_len as usize + 1];
            if unsafe { names.GetLocaleName(name_idx, &mut locale_buf) }.is_err()
                || unsafe { names.GetString(name_idx, &mut string_buf) }.is_err()
            {
                continue;
            }
            let locale = String::from_utf16_lossy(&locale_buf[..locale_len as usize])
                .trim()
                .to_string();
            let name = String::from_utf16_lossy(&string_buf[..string_len as usize])
                .trim()
                .to_string();
            if !name.is_empty() && !name.starts_with('@') {
                pairs.push((locale, name));
            }
        }
        if pairs.is_empty() {
            continue;
        }
        for (_, name) in &pairs {
            map.entry(name.to_lowercase())
                .or_insert_with(|| pairs.clone());
        }
    }
    map
}

#[cfg(not(windows))]
pub fn directwrite_family_aliases() -> HashMap<String, Vec<(String, String)>> {
    HashMap::new()
}

fn pick_localized_alias(
    _family: &str,
    family_lower: &str,
    pairs: &[(String, String)],
    prefer_zh: bool,
) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for (locale, raw_name) in pairs {
        let name = raw_name.trim();
        if name.is_empty() || name.starts_with('@') || name.to_lowercase() == family_lower {
            continue;
        }
        let loc = locale.trim().to_ascii_lowercase().replace('_', "-");
        let rank = locale_rank(&loc, prefer_zh);
        if best.as_ref().is_none_or(|(best_rank, _)| rank < *best_rank) {
            best = Some((rank, name.to_string()));
        }
    }
    best.map(|(_, name)| name)
}

fn locale_rank(locale: &str, prefer_zh: bool) -> u8 {
    let is_zh_hans = locale == "zh-cn"
        || locale == "zh-hans"
        || locale.starts_with("zh-hans-")
        || locale == "zh-sg";
    let is_zh = is_zh_hans || locale == "zh" || locale.starts_with("zh-");
    let is_en = locale == "en" || locale.starts_with("en-");

    if prefer_zh {
        if is_zh_hans {
            0
        } else if is_zh {
            1
        } else if !is_en {
            2
        } else {
            3
        }
    } else if is_en {
        0
    } else if is_zh_hans {
        1
    } else if is_zh {
        2
    } else {
        3
    }
}

fn collect_aliases(family: &str, family_lower: &str, pairs: &[(String, String)]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut aliases = Vec::new();
    for (_, raw_name) in pairs {
        let name = raw_name.trim();
        if name.is_empty() || name.starts_with('@') {
            continue;
        }
        if seen.insert(name.to_lowercase()) {
            aliases.push(name.to_string());
        }
    }
    if seen.insert(family_lower.to_string()) {
        aliases.push(family.to_string());
    }
    aliases
}

fn match_rank(entry: &FontEntry, needle: &str) -> Option<u8> {
    let family_lower = entry.family.to_lowercase();
    if family_lower == needle {
        return Some(0);
    }
    let mut best: Option<u8> = None;
    let mut consider = |rank: u8| {
        if best.is_none_or(|current| rank < current) {
            best = Some(rank);
        }
    };

    if family_lower.starts_with(needle) {
        consider(1);
    } else if family_lower.contains(needle) {
        consider(3);
    }

    for alias in &entry.aliases {
        let alias_lower = alias.to_lowercase();
        if alias_lower == needle {
            consider(0);
        } else if alias_lower.starts_with(needle) {
            consider(2);
        } else if alias_lower.contains(needle) {
            consider(4);
        }
    }
    best
}

fn suggest_from_weight_suffix(needle: &str, entries: &[FontEntry]) -> Option<String> {
    let mut current = needle.trim();
    let mut stripped_any = false;
    loop {
        let mut matched_suffix = None;
        for suffix in LEGACY_STYLE_SUFFIXES {
            if let Some(base) = current.strip_suffix(suffix) {
                let base = base.trim();
                if !base.is_empty() {
                    matched_suffix = Some(base);
                    break;
                }
            }
        }
        let Some(next) = matched_suffix else {
            break;
        };
        current = next;
        stripped_any = true;
        if let Some(canonical) = find_exact_or_alias(current, entries) {
            return Some(canonical);
        }
    }
    if stripped_any {
        find_exact_or_alias(current, entries)
    } else {
        None
    }
}

fn suggest_from_gdi_truncation(
    trimmed: &str,
    needle: &str,
    entries: &[FontEntry],
) -> Option<String> {
    if trimmed.encode_utf16().count() != GDI_MAX_UTF16_LEN {
        return None;
    }
    for entry in entries {
        if entry.family.encode_utf16().count() > GDI_MAX_UTF16_LEN
            && entry.family.to_lowercase().starts_with(needle)
        {
            return Some(entry.family.clone());
        }
        for alias in &entry.aliases {
            if alias.encode_utf16().count() > GDI_MAX_UTF16_LEN
                && alias.to_lowercase().starts_with(needle)
            {
                return Some(entry.family.clone());
            }
        }
    }
    None
}

fn find_exact_or_alias(lower: &str, entries: &[FontEntry]) -> Option<String> {
    entries
        .iter()
        .find(|e| {
            e.family.to_lowercase() == lower || e.aliases.iter().any(|a| a.to_lowercase() == lower)
        })
        .map(|e| e.family.clone())
}

/// Case-insensitive natural ordering (numeric runs compare numerically).
fn natural_cmp_ci(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    while let (Some(&ac), Some(&bc)) = (ai.peek(), bi.peek()) {
        if ac.is_ascii_digit() && bc.is_ascii_digit() {
            let mut a_num = String::new();
            while ai.peek().is_some_and(|c| c.is_ascii_digit()) {
                a_num.push(ai.next().unwrap());
            }
            let mut b_num = String::new();
            while bi.peek().is_some_and(|c| c.is_ascii_digit()) {
                b_num.push(bi.next().unwrap());
            }
            let a_trimmed = a_num.trim_start_matches('0');
            let b_trimmed = b_num.trim_start_matches('0');
            let ord = a_trimmed
                .len()
                .cmp(&b_trimmed.len())
                .then_with(|| a_trimmed.cmp(b_trimmed))
                .then_with(|| a_num.len().cmp(&b_num.len()));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let a_low = ai.next().unwrap().to_lowercase();
            let b_low = bi.next().unwrap().to_lowercase();
            let ord = a_low.cmp(b_low);
            if ord != Ordering::Equal {
                return ord;
            }
        }
    }
    ai.next()
        .is_some()
        .cmp(&bi.next().is_some())
        .then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_aliases() -> HashMap<String, Vec<(String, String)>> {
        HashMap::from([
            (
                "microsoft yahei".into(),
                vec![
                    ("en-US".into(), "Microsoft YaHei".into()),
                    ("zh-CN".into(), "微软雅黑".into()),
                ],
            ),
            (
                "simsun".into(),
                vec![
                    ("en-US".into(), "SimSun".into()),
                    ("zh-CN".into(), "宋体".into()),
                ],
            ),
            (
                "noto sans cjk sc".into(),
                vec![
                    ("en-US".into(), "Noto Sans CJK SC".into()),
                    ("zh-Hans".into(), "思源黑体 CN".into()),
                ],
            ),
            (
                "source han serif".into(),
                vec![
                    ("en-US".into(), "Source Han Serif".into()),
                    ("zh-Hant".into(), "思源宋體".into()),
                ],
            ),
        ])
    }

    #[test]
    fn build_entries_deduplicates_drops_vertical_sorts_and_attaches_bilingual_aliases() {
        let gpui_names = vec![
            "".into(),
            "   ".into(),
            "@Microsoft YaHei".into(),
            "@SimSun".into(),
            "SimSun".into(),
            "microsoft yahei".into(),
            "Microsoft YaHei".into(),
            "  Cascadia Code  ".into(),
            "Noto Sans CJK SC".into(),
            "Source Han Serif".into(),
        ];
        let aliases = sample_aliases();
        let entries = build_font_entries(gpui_names, &aliases, true);

        let families: Vec<&str> = entries.iter().map(|e| e.family.as_str()).collect();
        assert_eq!(
            families,
            vec![
                "Cascadia Code",
                "microsoft yahei",
                "Noto Sans CJK SC",
                "SimSun",
                "Source Han Serif",
            ]
        );
        let yahei = &entries[1];
        assert_eq!(yahei.localized.as_deref(), Some("微软雅黑"));
        assert!(yahei.aliases.iter().any(|a| a == "微软雅黑"));
        assert!(yahei.aliases.iter().any(|a| a == "Microsoft YaHei"));

        let noto = &entries[2];
        assert_eq!(noto.localized.as_deref(), Some("思源黑体 CN"));

        let serif = &entries[4];
        assert_eq!(serif.localized.as_deref(), Some("思源宋體"));

        let cascadia = &entries[0];
        assert_eq!(cascadia.localized, None);
    }

    #[test]
    fn filter_entries_matches_english_and_chinese_to_same_canonical_family_with_ranking() {
        let entries = build_font_entries(
            vec![
                "Microsoft YaHei UI".into(),
                "Microsoft YaHei".into(),
                "Cascadia Code".into(),
                "SimSun".into(),
            ],
            &sample_aliases(),
            true,
        );

        // Empty query preserves sorted order.
        assert_eq!(filter_font_entries(&entries, "   "), vec![0, 1, 2, 3]);

        // English exact match ranks ahead of prefix match.
        let en_hits = filter_font_entries(&entries, "microsoft yahei");
        assert_eq!(en_hits.len(), 2);
        assert_eq!(entries[en_hits[0]].family, "Microsoft YaHei");
        assert_eq!(entries[en_hits[1]].family, "Microsoft YaHei UI");

        // Chinese localized query hits the exact same canonical GPUI family.
        let zh_hits = filter_font_entries(&entries, "微软雅黑");
        assert_eq!(zh_hits.len(), 1);
        assert_eq!(entries[zh_hits[0]].family, "Microsoft YaHei");

        let zh_sub = filter_font_entries(&entries, "雅黑");
        assert_eq!(zh_sub.len(), 1);
        assert_eq!(entries[zh_sub[0]].family, "Microsoft YaHei");

        let song_hits = filter_font_entries(&entries, "宋体");
        assert_eq!(song_hits.len(), 1);
        assert_eq!(entries[song_hits[0]].family, "SimSun");
    }

    #[test]
    fn reconcile_handles_exact_alias_weight_split_and_gdi_31_char_truncation() {
        let long_family = "Very Long Custom Display Typeface Family";
        let truncated_31: String = long_family.chars().take(31).collect();
        assert_eq!(truncated_31.encode_utf16().count(), 31);

        let entries = build_font_entries(
            vec![
                "Microsoft YaHei".into(),
                "Segoe UI Variable".into(),
                long_family.into(),
            ],
            &sample_aliases(),
            true,
        );

        assert_eq!(
            reconcile_stored_font("microsoft yahei", &entries),
            StoredFontMatch::Exact("Microsoft YaHei".into())
        );

        assert_eq!(
            reconcile_stored_font("微软雅黑", &entries),
            StoredFontMatch::AliasMatch {
                canonical: "Microsoft YaHei".into(),
                matched: "微软雅黑".into(),
            }
        );

        // Legacy GDI weight-split family name.
        assert_eq!(
            reconcile_stored_font("Microsoft YaHei Light", &entries),
            StoredFontMatch::LegacyGdiOrMissing {
                suggested: Some("Microsoft YaHei".into()),
            }
        );

        // Legacy GDI 31-character truncation.
        assert_eq!(
            reconcile_stored_font(&truncated_31, &entries),
            StoredFontMatch::LegacyGdiOrMissing {
                suggested: Some(long_family.into()),
            }
        );

        // Truly missing font.
        assert_eq!(
            reconcile_stored_font("Nonexistent Typeface", &entries),
            StoredFontMatch::LegacyGdiOrMissing { suggested: None }
        );
    }

    #[cfg(windows)]
    #[test]
    fn directwrite_returns_system_family_aliases_on_windows() {
        let aliases = directwrite_family_aliases();
        assert!(
            !aliases.is_empty(),
            "DirectWrite should enumerate system font families on Windows"
        );
        // Every standard Windows host has at least one entry with non-empty pairs.
        assert!(aliases.values().any(|pairs| !pairs.is_empty()));
    }
}
