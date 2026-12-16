use std::collections::HashSet;

use skillport_core::services::settings::policy::is_settings_section_id;

use super::catalog::expander;
use super::{
    card_columns, centered_offset, control_wraps, detail_width, entries, entry, is_narrow_page,
    is_wide_detail, platform_switch_columns, rail_width, search, Category,
};

// ---- categories (1.x settingsPages.ts / SettingsView.test.tsx) -----------

#[test]
fn category_ids_round_trip_in_rail_order() {
    let ids: Vec<_> = Category::ALL.iter().map(|c| c.id()).collect();
    assert_eq!(
        ids,
        [
            "appearance",
            "connections",
            "platforms",
            "integrations",
            "skill-sources",
            "about"
        ]
    );
    for category in Category::ALL {
        assert_eq!(Category::from_id(category.id()), Some(category));
    }
    assert_eq!(Category::from_id("Appearance"), None);
}

#[test]
fn settings_links_resolve_like_1x() {
    use Category::*;
    // (sub-path, ?section=, #hash) -> page
    let cases: [(&str, Option<&str>, Option<&str>, Category); 10] = [
        ("/settings", None, None, Appearance),
        ("/settings/connections", None, None, Connections),
        ("/settings/skill-sources/extra", None, None, SkillSources),
        // "canonicalizes unknown settings subpaths to Appearance"
        ("/settings/nope", None, None, Appearance),
        // "maps legacy settings links to the matching settings page"
        ("/settings", Some("remote-targets"), None, Connections),
        ("/settings", Some("ai"), None, Integrations),
        ("/settings", None, Some("#github-pat-section"), Integrations),
        // "maps Central update mode hashes to Skill Sources"
        (
            "/settings",
            None,
            Some("#central-update-check-mode-section"),
            SkillSources,
        ),
        // A real sub-path wins over a legacy section.
        ("/settings/about", Some("platforms"), None, About),
        ("/settings", Some("unknown"), Some("#nope"), Appearance),
    ];
    for (path, section, hash, expected) in cases {
        assert_eq!(
            Category::resolve(path, section, hash),
            expected,
            "{path} {section:?} {hash:?}"
        );
    }
}

// ---- catalog ---------------------------------------------------------------

#[test]
fn entry_ids_are_unique_and_rows_sit_under_a_header_of_their_category() {
    let mut seen = HashSet::new();
    for item in entries() {
        assert!(seen.insert(item.id), "duplicate id {}", item.id);
        if let Some(owner) = item.expander {
            let header = entry(owner).unwrap_or_else(|| panic!("{} has no header", item.id));
            assert!(header.is_expander(), "{owner} is not an expander");
            assert_eq!(header.category, item.category, "{}", item.id);
        }
    }
}

#[test]
fn expander_ids_are_storable_collapsed_keys_and_keep_the_1x_spelling() {
    for id in expander::ALL {
        assert!(is_settings_section_id(id), "{id}");
        assert!(entry(id).is_some_and(|e| e.is_expander()), "{id}");
    }
    for legacy in [
        "remote-targets",
        "custom-platforms",
        "platform-visibility",
        "github-pat",
        "ai-provider",
        "scan-directories",
        "about",
    ] {
        assert!(expander::ALL.contains(&legacy), "{legacy}");
    }
    let platforms: Vec<_> = Category::Platforms.expanders().collect();
    assert_eq!(platforms, ["custom-platforms", "platform-visibility"]);
}

#[test]
fn every_category_has_at_least_one_entry() {
    for category in Category::ALL {
        assert!(
            entries().iter().any(|e| e.category == category),
            "{category:?}"
        );
    }
}

// ---- search ------------------------------------------------------------------

fn ids(query: &str) -> Vec<&'static str> {
    search(query).into_iter().map(|hit| hit.entry.id).collect()
}

#[test]
fn an_empty_or_unmatched_query_finds_nothing() {
    assert!(ids("").is_empty());
    assert!(ids("   ").is_empty());
    assert!(ids("zzqx").is_empty());
}

#[test]
fn a_title_prefix_ranks_first_in_either_language() {
    assert_eq!(ids("theme").first(), Some(&"theme"));
    assert_eq!(ids("主题").first(), Some(&"theme"));
    assert_eq!(ids("Text size").first(), Some(&"font-scale"));
    assert_eq!(ids("文字大小").first(), Some(&"font-scale"));
}

#[test]
fn canonical_setting_keys_reach_rows_inside_expanders() {
    let hits = search("mica_alt");
    let backdrop = hits
        .iter()
        .find(|hit| hit.entry.id == "backdrop")
        .expect("backdrop row");
    assert_eq!(backdrop.entry.expander, Some(expander::MATERIAL));
    assert_eq!(ids("ui_language_v2"), ["language"]);
    assert_eq!(ids("font_scale_v1"), ["font-scale"]);
    // Underscores and spaces are interchangeable.
    assert!(ids("mica alt").contains(&"backdrop"));
}

#[test]
fn every_term_must_match_and_case_is_ignored() {
    assert_eq!(ids("FALLBACK font").first(), Some(&"font-fallback"));
    assert!(!ids("fallback github").contains(&"font-fallback"));
}

#[test]
fn ranking_is_title_then_keyword_then_description_in_page_order() {
    // "github": the PAT expander title, then the repository row's keyword.
    let found = ids("github");
    let pat = found.iter().position(|id| *id == "github-pat").unwrap();
    let repo = found
        .iter()
        .position(|id| *id == "about-repository")
        .unwrap();
    assert!(pat < repo, "{found:?}");
}

// ---- layout ------------------------------------------------------------------

#[test]
fn the_control_wraps_when_the_label_would_get_under_120_px() {
    // inner width, leading (icon + gap), control width
    assert!(!control_wraps(600., 34., 200.));
    // 400 - 34 - 200 - 16 = 150: still fits
    assert!(!control_wraps(400., 34., 200.));
    // 360 - 34 - 200 - 16 = 110: wraps
    assert!(control_wraps(360., 34., 200.));
    // exactly 120 stays on the row
    assert!(!control_wraps(370., 34., 200.));
}

#[test]
fn a_matched_row_is_centred_and_the_offset_clamped() {
    // viewport at y=100, 400 high; the row's content top is 800 (offset 0).
    assert_eq!(centered_offset(100., 400., 900., 48., 0., 1000.), -624.);
    // Same row after the page already scrolled by -300.
    assert_eq!(centered_offset(100., 400., 600., 48., -300., 1000.), -624.);
    // Near the top: no scroll.
    assert_eq!(centered_offset(100., 400., 150., 48., 0., 1000.), 0.);
    // Near the end: clamped to the maximum.
    assert_eq!(centered_offset(100., 400., 900., 48., 0., 300.), -300.);
}

#[test]
fn narrow_rail_collapses_at_or_below_760_px() {
    assert!(is_narrow_page(600.));
    assert!(is_narrow_page(760.));
    assert!(!is_narrow_page(761.));
    assert_eq!(rail_width(760.), 52.);
    assert_eq!(rail_width(761.), 232.);
}

#[test]
fn detail_width_subtracts_rail_and_caps_at_1280_px() {
    // 760 px page collapses rail to 52 px -> 708 px detail (narrow).
    assert_eq!(detail_width(760.), 708.);
    assert!(!is_wide_detail(detail_width(760.)));
    assert_eq!(card_columns(detail_width(760.)), 1);

    // 1280 px window with 232 px app sidebar -> 1048 px settings page -> 816 px detail.
    assert_eq!(detail_width(1048.), 816.);
    assert!(!is_wide_detail(detail_width(1048.)));
    assert_eq!(card_columns(detail_width(1048.)), 1);

    // Exact wide threshold: 1080 + 232 = 1312 px settings page -> 1080 px detail.
    assert_eq!(detail_width(1311.), 1079.);
    assert!(!is_wide_detail(detail_width(1311.)));
    assert_eq!(detail_width(1312.), 1080.);
    assert!(is_wide_detail(detail_width(1312.)));
    assert_eq!(card_columns(detail_width(1312.)), 2);

    // 1920 px window (1688 px page) and 2560 px window (2328 px page) cap at 1280 px.
    assert_eq!(detail_width(1688.), 1280.);
    assert_eq!(detail_width(2328.), 1280.);
    assert!(is_wide_detail(detail_width(1688.)));
    assert_eq!(card_columns(detail_width(2328.)), 2);
}

#[test]
fn platform_switch_columns_scale_from_narrow_to_wide() {
    assert_eq!(platform_switch_columns(480.), 1);
    assert_eq!(platform_switch_columns(708.), 1);
    assert_eq!(platform_switch_columns(816.), 2);
    assert_eq!(platform_switch_columns(1079.), 2);
    assert_eq!(platform_switch_columns(1080.), 3);
    assert_eq!(platform_switch_columns(1280.), 3);
}
