use std::collections::HashSet;

use skillport_core::services::settings::policy::is_settings_section_id;

use super::catalog::{expander, section};
use super::{
    canonical_id, card_columns, centered_offset, control_wraps, detail_width, entries, entry,
    is_wide_detail, platform_switch_columns, search, Category,
};

// ---- categories (6 -> 3 consolidation with 1.x/2.0 lossless mapping) -------

#[test]
fn category_ids_round_trip_in_tab_order() {
    let ids: Vec<_> = Category::ALL.iter().map(|c| c.id()).collect();
    assert_eq!(
        ids,
        ["general", "skills-platforms", "connections-integrations"]
    );
    for category in Category::ALL {
        assert_eq!(Category::from_id(category.id()), Some(category));
    }
    assert_eq!(Category::from_id("General"), None);
    assert_eq!(Category::from_id("appearance"), None);
}

#[test]
fn settings_links_resolve_all_canonical_and_legacy_routes() {
    use Category::{ConnectionsIntegrations, GeneralAppearance, SkillsPlatforms};
    // (sub-path, ?section=, #hash) -> category
    let cases: [(&str, Option<&str>, Option<&str>, Category); 24] = [
        // Default and canonical 2.8 paths
        ("/settings", None, None, GeneralAppearance),
        ("/settings/general", None, None, GeneralAppearance),
        ("/settings/skills-platforms", None, None, SkillsPlatforms),
        (
            "/settings/connections-integrations",
            None,
            None,
            ConnectionsIntegrations,
        ),
        // Unknown subpath canonicalizes to default
        ("/settings/nope", None, None, GeneralAppearance),
        (
            "/settings",
            Some("unknown"),
            Some("#nope"),
            GeneralAppearance,
        ),
        // 1.x/2.0 legacy category subpaths
        ("/settings/appearance", None, None, GeneralAppearance),
        ("/settings/about", None, None, GeneralAppearance),
        ("/settings/skill-sources/extra", None, None, SkillsPlatforms),
        ("/settings/platforms", None, None, SkillsPlatforms),
        ("/settings/connections", None, None, ConnectionsIntegrations),
        (
            "/settings/integrations",
            None,
            None,
            ConnectionsIntegrations,
        ),
        // Legacy ?section= values
        ("/settings", Some("appearance"), None, GeneralAppearance),
        ("/settings", Some("about"), None, GeneralAppearance),
        ("/settings", Some("skill-sources"), None, SkillsPlatforms),
        ("/settings", Some("scan-directories"), None, SkillsPlatforms),
        (
            "/settings",
            Some("central-update-check-mode"),
            None,
            SkillsPlatforms,
        ),
        ("/settings", Some("platforms"), None, SkillsPlatforms),
        ("/settings", Some("custom-platforms"), None, SkillsPlatforms),
        (
            "/settings",
            Some("platform-visibility"),
            None,
            SkillsPlatforms,
        ),
        (
            "/settings",
            Some("remote-targets"),
            None,
            ConnectionsIntegrations,
        ),
        ("/settings", Some("ai"), None, ConnectionsIntegrations),
        // Legacy #... anchors (with -section suffix)
        (
            "/settings",
            None,
            Some("#github-pat-section"),
            ConnectionsIntegrations,
        ),
        // Explicit subpath (canonical or legacy) wins over legacy ?section=
        (
            "/settings/about",
            Some("platforms"),
            None,
            GeneralAppearance,
        ),
    ];
    for (path, section, hash, expected) in cases {
        assert_eq!(
            Category::resolve(path, section, hash),
            expected,
            "{path} {section:?} {hash:?}"
        );
    }

    // Additional legacy anchor checks
    assert_eq!(
        Category::resolve(
            "/settings",
            None,
            Some("#central-update-check-mode-section")
        ),
        SkillsPlatforms
    );
    assert_eq!(
        Category::resolve("/settings", None, Some("#ai-provider-section")),
        ConnectionsIntegrations
    );
    assert_eq!(
        Category::resolve("/settings", Some("connections"), None),
        ConnectionsIntegrations
    );
    assert_eq!(
        Category::resolve("/settings", Some("integrations"), None),
        ConnectionsIntegrations
    );
}

// ---- catalog & section/expander decoupling ---------------------------------

#[test]
fn entry_ids_are_unique_and_rows_sit_under_a_section_of_their_category() {
    let mut seen = HashSet::new();
    for item in entries() {
        assert!(seen.insert(item.id), "duplicate id {}", item.id);
        if let Some(owner) = item.section {
            let header = entry(owner).unwrap_or_else(|| panic!("{} has no section", item.id));
            assert_eq!(header.category, item.category, "{}", item.id);
            assert_eq!(item.owning_section(), Some(header));
        }
    }
}

#[test]
fn expander_ids_derive_from_entries_and_decouple_section_ownership_from_collapsibility() {
    let active_expanders: Vec<_> = expander::all().collect();
    for id in &active_expanders {
        assert!(is_settings_section_id(id), "{id}");
        assert!(entry(id).is_some_and(|e| e.is_expander()), "{id}");
        assert!(expander::is_collapsible(id), "{id}");
    }
    for legacy in [
        section::REMOTE_TARGETS,
        section::CUSTOM_PLATFORMS,
        section::PLATFORM_VISIBILITY,
        section::GITHUB_PAT,
        section::AI_PROVIDER,
        section::SCAN_DIRECTORIES,
        section::ABOUT,
    ] {
        assert!(is_settings_section_id(legacy), "{legacy}");
        assert!(entry(legacy).is_some(), "{legacy}");
    }
    let general: Vec<_> = Category::GeneralAppearance.expanders().collect();
    assert_eq!(general, [section::TYPOGRAPHY]);
    assert!(
        !expander::is_collapsible(section::MATERIAL)
            && !active_expanders.contains(&section::MATERIAL),
        "window material is flattened into a static SettingCard (#203)"
    );
    let material_entry = entry(section::MATERIAL).expect("appearance-material entry");
    assert!(!material_entry.is_expander());
    assert_eq!(material_entry.collapsible_owner(), None);
    assert!(
        !expander::is_collapsible(section::ABOUT) && !active_expanders.contains(&section::ABOUT),
        "about section must be non-collapsible after unwrapping (#193)"
    );
    let about_section = entry(section::ABOUT).expect("about section entry");
    assert!(!about_section.is_expander());
    assert_eq!(about_section.category, Category::GeneralAppearance);
    for child_id in [
        "about-version",
        "about-data-dir",
        "about-repository",
        "about-updates",
        "about-onboarding",
    ] {
        let child = entry(child_id).expect("about child entry");
        assert_eq!(child.section, Some(section::ABOUT));
        assert_eq!(child.owning_section(), Some(about_section));
        assert_eq!(child.collapsible_owner(), None);
    }
    let skills: Vec<_> = Category::SkillsPlatforms.expanders().collect();
    assert_eq!(
        skills,
        [
            section::SCAN_DIRECTORIES,
            section::CUSTOM_PLATFORMS,
            section::PLATFORM_VISIBILITY
        ]
    );
    let connections: Vec<_> = Category::ConnectionsIntegrations.expanders().collect();
    assert_eq!(connections, [section::GITHUB_PAT, section::AI_PROVIDER]);
    assert!(
        !expander::is_collapsible(section::REMOTE_TARGETS),
        "remote-targets is a static section header, not a collapsible expander"
    );
    let remote_targets = entry(section::REMOTE_TARGETS).expect("remote-targets section entry");
    assert!(!remote_targets.is_expander());
    for child_id in ["target-ssh", "target-wsl", "target-sync"] {
        let child = entry(child_id).unwrap_or_else(|| panic!("missing {child_id}"));
        assert_eq!(child.section, Some(section::REMOTE_TARGETS), "{child_id}");
        assert_eq!(child.owning_section(), Some(remote_targets), "{child_id}");
        assert_eq!(child.collapsible_owner(), None, "{child_id}");
    }

    // Non-collapsible standalone card is not an expander and has no collapsible owner.
    let theme = entry("theme").expect("theme entry");
    assert!(!theme.is_expander());
    assert_eq!(theme.collapsible_owner(), None);
    assert!(!expander::is_collapsible("theme"));

    // Legacy material row IDs alias directly to the flattened single card.
    assert_eq!(canonical_id("backdrop"), section::MATERIAL);
    assert_eq!(canonical_id("backdrop-status"), section::MATERIAL);
    assert_eq!(canonical_id("theme"), "theme");
    assert!(
        !entries()
            .iter()
            .any(|e| e.id == "backdrop" || e.id == "backdrop-status"),
        "orphan backdrop/backdrop-status rows must be removed from ENTRIES"
    );
    let backdrop = entry("backdrop").expect("backdrop alias");
    let backdrop_status = entry("backdrop-status").expect("backdrop-status alias");
    assert_eq!(backdrop.id, section::MATERIAL);
    assert_eq!(backdrop_status.id, section::MATERIAL);
    assert_eq!(backdrop.section, None);
    assert_eq!(backdrop.collapsible_owner(), None);

    // Child row inside a collapsible section reports both section & collapsible owner.
    let font_family = entry("font-family").expect("font-family entry");
    assert_eq!(font_family.section, Some(section::TYPOGRAPHY));
    assert_eq!(font_family.collapsible_owner(), Some(section::TYPOGRAPHY));

    // Decoupled contract: a row pointing to a non-collapsible section still resolves
    // `owning_section()` for breadcrumbs, while `collapsible_owner()` returns `None`.
    let synthetic = super::Entry {
        id: "synthetic-child",
        category: Category::GeneralAppearance,
        section: Some("theme"),
        collapsible: false,
        title: theme.title,
        description: None,
        keywords: &[],
    };
    assert_eq!(synthetic.owning_section(), Some(theme));
    assert_eq!(synthetic.collapsible_owner(), None);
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
fn canonical_setting_keys_reach_rows_and_flattened_material_card() {
    for query in [
        "mica_alt",
        "mica alt",
        "backdrop",
        "backdrop-status",
        "high contrast",
        "transparency",
        "window_material_v1",
        "solid",
    ] {
        let found = ids(query);
        assert!(
            found.contains(&section::MATERIAL),
            "query {query:?} must hit appearance-material, got {found:?}"
        );
    }
    let hits = search("font_family");
    assert_eq!(ids("ui_language_v2"), ["language"]);
    assert_eq!(ids("font_scale_v1"), ["font-scale"]);
    assert!(
        hits.iter().any(|h| h.entry.id == "font-family")
            || ids("ui_font_v3").contains(&"font-family")
    );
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
fn detail_width_and_breakpoints_match_1120_cap_and_mutually_exclusive_grid_bounds() {
    // Explicit boundaries: 759, 760, 761, 1079, 1080, 1119, 1120, 1440, 2560 px.
    let cases = [
        // (page_width, expected_detail_w, expected_wide, expected_card_cols, expected_switch_cols)
        (759., 759., false, 1, 1),
        (760., 760., false, 1, 1),
        (761., 761., false, 1, 2),
        (1079., 1079., false, 1, 2),
        (1080., 1080., true, 2, 3),
        (1119., 1119., true, 2, 3),
        (1120., 1120., true, 2, 3),
        (1440., 1120., true, 2, 3),
        (2560., 1120., true, 2, 3),
    ];
    for (page_w, expected_detail, expected_wide, expected_cards, expected_switches) in cases {
        let actual_detail = detail_width(page_w);
        assert_eq!(
            actual_detail, expected_detail,
            "detail_width({page_w}) should use outer frame width capped at 1120"
        );
        assert_eq!(
            is_wide_detail(actual_detail),
            expected_wide,
            "is_wide_detail({actual_detail})"
        );
        assert_eq!(
            card_columns(actual_detail),
            expected_cards,
            "card_columns({actual_detail})"
        );
        assert_eq!(
            platform_switch_columns(actual_detail),
            expected_switches,
            "platform_switch_columns({actual_detail})"
        );
    }
    assert_eq!(detail_width(-10.), 0.);
    assert_eq!(platform_switch_columns(2560.), 3);
}

#[test]
fn skills_platforms_bilingual_naming_and_section_hierarchy() {
    use crate::i18n::{catalog, keys, Language};

    let text = catalog();

    // Tab 2 title: Skills & Platforms / 技能与平台
    assert_eq!(
        text.t(Language::En, Category::SkillsPlatforms.title())
            .as_ref(),
        "Skills & Platforms"
    );
    assert_eq!(
        text.t(Language::Zh, Category::SkillsPlatforms.title())
            .as_ref(),
        "技能与平台"
    );

    // Platforms section (DA15: no redundant "Management" / "管理")
    let platforms = entry(section::PLATFORMS).expect("platforms section entry");
    assert_eq!(platforms.category, Category::SkillsPlatforms);
    assert!(!platforms.is_expander());
    assert!(!expander::is_collapsible(section::PLATFORMS));
    assert_eq!(text.t(Language::En, platforms.title).as_ref(), "Platforms");
    assert_eq!(text.t(Language::Zh, platforms.title).as_ref(), "平台");

    // Sub-sections keep exact names and nest under Platforms for breadcrumbs
    let custom = entry(section::CUSTOM_PLATFORMS).expect("custom-platforms entry");
    assert!(custom.is_expander());
    assert_eq!(custom.owning_section(), Some(platforms));
    assert_eq!(custom.collapsible_owner(), None);
    assert_eq!(
        text.t(Language::En, custom.title).as_ref(),
        "Custom Platforms"
    );
    assert_eq!(text.t(Language::Zh, custom.title).as_ref(), "自定义平台");

    let visibility = entry(section::PLATFORM_VISIBILITY).expect("platform-visibility entry");
    assert!(visibility.is_expander());
    assert_eq!(visibility.owning_section(), Some(platforms));
    assert_eq!(visibility.collapsible_owner(), None);
    assert_eq!(
        text.t(Language::En, visibility.title).as_ref(),
        "Platform Visibility"
    );
    assert_eq!(
        text.t(Language::Zh, visibility.title).as_ref(),
        "平台可见性"
    );

    // Child rows retain their collapsible expander owners for search jumps
    assert_eq!(
        entry("platform-add").and_then(super::Entry::collapsible_owner),
        Some(section::CUSTOM_PLATFORMS)
    );
    assert_eq!(
        entry("platform-filter").and_then(super::Entry::collapsible_owner),
        Some(section::PLATFORM_VISIBILITY)
    );

    // Central platform management modal keeps its verb title unchanged
    assert_eq!(
        text.t(Language::En, keys::central::platformManageTitle)
            .as_ref(),
        "Manage install targets"
    );
    assert_eq!(
        text.t(Language::Zh, keys::central::platformManageTitle)
            .as_ref(),
        "管理安装目标"
    );
}
