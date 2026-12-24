use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{Entity, SharedString, TestAppContext};
use skillport_core::services::settings::policy::validate_setting;

use super::{
    clamp_sidebar_width, ListPage, LogsDensity, SectionsCollapsed, SettingWrites, SettingsDeps,
    SettingsModel, SettingsStore, SidebarPrefs, SidebarSection, StoredSettings,
};
use crate::i18n::Language;
use crate::models::appearance::{
    AppearanceDeps, AppearanceModel, AppearanceStore, StoreFuture, StoredAppearance,
    ThemePreference,
};
use crate::platform::{SystemOverrides, SystemSettings};
use crate::theme::typography::{FontPreference, FontScale, SOURCE_HAN_SERIF};
use crate::ui::skill_card::Presentation;
use crate::views::project_order::ProjectSort;

// ---- pure: present / missing / illegal for every key ----------------------

fn parse(pairs: &[(&str, &str)]) -> StoredSettings {
    let map: HashMap<&str, &str> = pairs.iter().copied().collect();
    StoredSettings::from_settings(|key| map.get(key).copied())
}

fn family(name: &str) -> Option<SharedString> {
    Some(SharedString::from(name.to_string()))
}

#[test]
fn no_stored_keys_give_the_section_6_2_defaults() {
    let stored = parse(&[]);
    assert_eq!(stored.language, None, "follow the system");
    assert!(!stored.central_sidebar_pinned);
    assert_eq!(stored.logs_density, LogsDensity::Comfortable);
    assert!(stored.sections_collapsed.is_empty(), "all expanded");
    assert_eq!(stored.font, FontPreference::default());
    assert_eq!(stored, StoredSettings::default());
}

#[test]
fn ui_language_v2_present_missing_illegal() {
    let language = |pairs: &[(&str, &str)]| parse(pairs).language;
    assert_eq!(language(&[("ui_language_v2", "zh")]), Some(Language::Zh));
    assert_eq!(language(&[("ui_language_v2", "en")]), Some(Language::En));
    assert_eq!(language(&[]), None);
    for illegal in ["", "fr", "zh-CN", "EN", " zh"] {
        assert_eq!(
            language(&[("ui_language_v2", illegal)]),
            None,
            "{illegal:?}"
        );
    }
}

#[test]
fn central_sidebar_pinned_v2_present_missing_illegal() {
    let pinned = |pairs: &[(&str, &str)]| parse(pairs).central_sidebar_pinned;
    assert!(pinned(&[("central_sidebar_pinned_v2", "true")]));
    assert!(!pinned(&[("central_sidebar_pinned_v2", "false")]));
    assert!(!pinned(&[]));
    for illegal in ["1", "TRUE", "yes", ""] {
        assert!(
            !pinned(&[("central_sidebar_pinned_v2", illegal)]),
            "{illegal:?}"
        );
    }
}

#[test]
fn logs_density_v2_present_missing_illegal() {
    let density = |pairs: &[(&str, &str)]| parse(pairs).logs_density;
    assert_eq!(
        density(&[("logs_density_v2", "compact")]),
        LogsDensity::Compact
    );
    assert_eq!(
        density(&[("logs_density_v2", "comfortable")]),
        LogsDensity::Comfortable
    );
    assert_eq!(density(&[]), LogsDensity::Comfortable);
    for illegal in ["dense", "Compact", ""] {
        assert_eq!(
            density(&[("logs_density_v2", illegal)]),
            LogsDensity::Comfortable,
            "{illegal:?}"
        );
    }
}

#[test]
fn settings_sections_collapsed_v2_present_missing_illegal() {
    let key = "settings_sections_collapsed_v2";
    let present = parse(&[(key, r#"{"ai-provider":true,"github-pat":false}"#)]);
    assert!(present.sections_collapsed.is_collapsed("ai-provider"));
    assert!(!present.sections_collapsed.is_collapsed("github-pat"));
    assert!(!present.sections_collapsed.is_collapsed("unknown"));

    assert!(parse(&[]).sections_collapsed.is_empty());

    let too_many = serde_json::to_string(
        &(0..65)
            .map(|index| (format!("s{index}"), true))
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .unwrap();
    for illegal in ["", "not json", "[true]", "null", "true", too_many.as_str()] {
        assert!(
            parse(&[(key, illegal)]).sections_collapsed.is_empty(),
            "{illegal:?}"
        );
    }
    // Bad entries are dropped, good ones kept.
    let mixed = parse(&[(key, r#"{"ok":true,"bad id":true,"x":"yes","y":1}"#)]);
    assert!(mixed.sections_collapsed.is_collapsed("ok"));
    assert_eq!(mixed.sections_collapsed.to_setting(), r#"{"ok":true}"#);
}

#[test]
fn ui_font_v3_presets_map_to_system_and_custom_needs_a_usable_name() {
    let font = |pairs: &[(&str, &str)]| parse(pairs).font.family;
    for preset in ["system", "geist", "inter", "jetbrains", "serif"] {
        assert_eq!(
            font(&[("ui_font_v3", preset), ("ui_font_custom_v3", "Fira Sans")]),
            None,
            "{preset}"
        );
    }
    assert_eq!(
        font(&[
            ("ui_font_v3", "custom"),
            ("ui_font_custom_v3", " Fira Sans ")
        ]),
        family("Fira Sans")
    );
    assert_eq!(font(&[]), None);
    assert_eq!(font(&[("ui_font_custom_v3", "Fira Sans")]), None);
    for illegal in [
        &[("ui_font_v3", "Comic Sans")][..],
        &[("ui_font_v3", "custom")],
        &[("ui_font_v3", "custom"), ("ui_font_custom_v3", "  ")],
        &[("ui_font_v3", "custom"), ("ui_font_custom_v3", "Bad\nFont")],
    ] {
        assert_eq!(font(illegal), None, "{illegal:?}");
    }
    let long = "a".repeat(257);
    assert_eq!(
        font(&[("ui_font_v3", "custom"), ("ui_font_custom_v3", &long)]),
        None
    );
}

#[test]
fn ui_font_fallback_v3_present_missing_illegal() {
    let fallback = |pairs: &[(&str, &str)]| parse(pairs).font.fallback;
    assert_eq!(fallback(&[("ui_font_fallback_v3", "system")]), None);
    assert_eq!(
        fallback(&[("ui_font_fallback_v3", "sourceHanSerif")]),
        family(SOURCE_HAN_SERIF)
    );
    assert_eq!(
        fallback(&[
            ("ui_font_fallback_v3", "custom"),
            ("ui_font_fallback_custom_v3", "LXGW WenKai")
        ]),
        family("LXGW WenKai")
    );
    assert_eq!(fallback(&[]), None);
    for illegal in [
        &[("ui_font_fallback_v3", "unknownFallback")][..],
        &[("ui_font_fallback_v3", "custom")],
        &[
            ("ui_font_fallback_v3", "custom"),
            ("ui_font_fallback_custom_v3", "Bad\tFallback"),
        ],
    ] {
        assert_eq!(fallback(illegal), None, "{illegal:?}");
    }
}

#[test]
fn font_scale_v1_is_read_directly() {
    let scale = |pairs: &[(&str, &str)]| parse(pairs).font.scale.permille();
    assert_eq!(scale(&[("font_scale_v1", "1.125")]), 1125, "1.x value");
    assert_eq!(scale(&[("font_scale_v1", "0.875")]), 875, "1.x value");
    assert_eq!(scale(&[("font_scale_v1", "1.5")]), 1500);
    assert_eq!(scale(&[]), 1000);
    for illegal in ["9", "0.75", "large", "", "1e0"] {
        assert_eq!(scale(&[("font_scale_v1", illegal)]), 1000, "{illegal:?}");
    }
}

#[test]
fn section_updates_keep_only_collapsed_ids_and_respect_the_bounds() {
    let sections = SectionsCollapsed::from_setting(r#"{"a":true,"b":false}"#);
    let next = sections.with("c", true).unwrap();
    assert_eq!(next.to_setting(), r#"{"a":true,"c":true}"#);
    assert_eq!(next.with("a", false).unwrap().to_setting(), r#"{"c":true}"#);
    assert_eq!(sections.with("bad id", true), None);
    let full = (0..64).fold(SectionsCollapsed::default(), |acc, index| {
        acc.with(&format!("s{index}"), true).unwrap()
    });
    assert_eq!(full.with("one-more", true), None, "65 collapsed ids");
    assert!(full.with("s0", false).is_some());
}

// ---- model ---------------------------------------------------------------

#[derive(Default)]
struct MemoryStore {
    completed: Option<Arc<Mutex<Vec<String>>>>,
    values: Mutex<HashMap<String, String>>,
    writes: Mutex<Vec<SettingWrites>>,
    fail_load: bool,
}

impl MemoryStore {
    fn with(pairs: &[(&str, &str)]) -> Self {
        let store = Self::default();
        store.values.lock().unwrap().extend(
            pairs
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string())),
        );
        store
    }

    fn take_writes(&self) -> Vec<SettingWrites> {
        std::mem::take(&mut *self.writes.lock().unwrap())
    }
}

impl SettingsStore for MemoryStore {
    fn load(&self) -> StoreFuture<HashMap<String, String>> {
        let values = self.values.lock().unwrap().clone();
        let fail = self.fail_load;
        Box::pin(async move {
            // Needs the tokio reactor: proves the load runs on the core runtime.
            tokio::time::sleep(Duration::from_millis(1)).await;
            if fail {
                return Err("settings unavailable".into());
            }
            Ok(values)
        })
    }

    fn save(&self, writes: SettingWrites) -> StoreFuture<()> {
        if let Some(completed) = self.completed.clone() {
            let value = writes[0].1.clone();
            return Box::pin(async move {
                if value == "zh" {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    completed.lock().unwrap().push(value);
                    return Err("save failed".into());
                }
                completed.lock().unwrap().push(value);
                Ok(())
            });
        }
        for (key, value) in &writes {
            // Every 2.0 write must pass the shared core policy.
            assert!(validate_setting(key, value).is_ok(), "{key}={value}");
        }
        self.writes.lock().unwrap().push(writes);
        Box::pin(async { Ok(()) })
    }
}

#[derive(Default)]
struct Applied {
    languages: Vec<Language>,
    fonts: Vec<FontPreference>,
}

struct Harness {
    model: Entity<SettingsModel>,
    store: Arc<MemoryStore>,
    applied: Rc<RefCell<Applied>>,
}

fn install(cx: &mut TestAppContext, store: MemoryStore, system: Language) -> Harness {
    cx.executor().allow_parking();
    let store = Arc::new(store);
    let applied: Rc<RefCell<Applied>> = Rc::default();
    let deps = SettingsDeps {
        store: store.clone(),
        system_language: system,
        apply_language: {
            let applied = applied.clone();
            Rc::new(move |language, _| applied.borrow_mut().languages.push(language))
        },
        apply_fonts: {
            let applied = applied.clone();
            Rc::new(move |font, _| applied.borrow_mut().fonts.push(font))
        },
    };
    let model = cx.update(|cx| SettingsModel::install(deps, cx));
    Harness {
        model,
        store,
        applied,
    }
}

fn wait_loaded(harness: &Harness, cx: &mut TestAppContext) {
    for _ in 0..500 {
        cx.run_until_parked();
        if harness.model.read_with(cx, |model, _| model.is_loaded()) {
            cx.run_until_parked();
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("settings never loaded");
}

fn scale(percent: u16) -> FontScale {
    FontScale::from_percent(percent).unwrap()
}

#[gpui::test]
fn stored_preferences_apply_after_load(cx: &mut TestAppContext) {
    let store = MemoryStore::with(&[
        ("ui_language_v2", "zh"),
        ("central_sidebar_pinned_v2", "true"),
        ("logs_density_v2", "compact"),
        ("settings_sections_collapsed_v2", r#"{"ai-provider":true}"#),
        ("ui_font_v3", "custom"),
        ("ui_font_custom_v3", "Fira Sans"),
        ("font_scale_v1", "1.125"),
    ]);
    let harness = install(cx, store, Language::En);
    wait_loaded(&harness, cx);

    let expected_font = FontPreference {
        family: family("Fira Sans"),
        fallback: None,
        scale: FontScale::from_permille(1125).unwrap(),
    };
    harness.model.read_with(cx, |model, _| {
        assert_eq!(model.language(), Language::Zh);
        assert!(model.central_sidebar_pinned());
        assert_eq!(model.logs_density(), LogsDensity::Compact);
        assert!(model.is_section_collapsed("ai-provider"));
        assert_eq!(model.font(), &expected_font);
        assert_eq!(model.last_error(), None);
    });
    let applied = harness.applied.borrow();
    assert_eq!(
        applied.languages,
        [Language::En, Language::Zh],
        "system, then stored"
    );
    assert_eq!(applied.fonts, [expected_font]);
    assert!(
        harness.store.take_writes().is_empty(),
        "reading writes nothing"
    );
}

#[gpui::test]
fn without_stored_values_the_system_language_and_default_fonts_stay(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Language::Zh);
    wait_loaded(&harness, cx);
    harness.model.read_with(cx, |model, _| {
        assert_eq!(model.language(), Language::Zh);
        assert_eq!(model.stored(), &StoredSettings::default());
    });
    let applied = harness.applied.borrow();
    assert_eq!(applied.languages, [Language::Zh]);
    assert!(
        applied.fonts.is_empty(),
        "default fonts are already in place"
    );
}

#[gpui::test]
fn rapid_changes_finish_in_order_even_after_a_write_fails(cx: &mut TestAppContext) {
    let completed = Arc::new(Mutex::new(Vec::new()));
    let harness = install(
        cx,
        MemoryStore {
            completed: Some(completed.clone()),
            ..MemoryStore::default()
        },
        Language::En,
    );
    wait_loaded(&harness, cx);
    harness.model.update(cx, |model, cx| {
        model.set_language(Language::Zh, cx);
        model.set_language(Language::En, cx);
    });
    for _ in 0..500 {
        cx.run_until_parked();
        if completed.lock().unwrap().len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(completed.lock().unwrap().as_slice(), ["zh", "en"]);
    harness.model.read_with(cx, |model, _| {
        assert_eq!(model.last_error(), Some("save failed"))
    });
}

#[gpui::test]
fn changes_persist_and_take_effect_at_once(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Language::En);
    wait_loaded(&harness, cx);
    let model = harness.model.clone();

    model.update(cx, |model, cx| model.set_language(Language::Zh, cx));
    assert_eq!(
        harness.applied.borrow().languages.last(),
        Some(&Language::Zh)
    );

    model.update(cx, |model, cx| model.set_font_scale(scale(150), cx));
    assert_eq!(
        harness.applied.borrow().fonts.last().map(|font| font.scale),
        Some(scale(150))
    );
    model.update(cx, |model, cx| {
        assert!(model.set_font_family(Some(" Fira Sans "), cx));
        assert!(model.set_fallback_family(Some("LXGW WenKai"), cx));
        assert!(model.set_font_family(None, cx));
        model.set_central_sidebar_pinned(true, cx);
        model.set_logs_density(LogsDensity::Compact, cx);
        assert!(model.set_section_collapsed("ai-provider", true, cx));
        assert!(model.set_section_collapsed("ai-provider", false, cx));
    });
    assert_eq!(
        harness.applied.borrow().fonts.last(),
        Some(&FontPreference {
            family: None,
            fallback: family("LXGW WenKai"),
            scale: scale(150),
        })
    );
    cx.run_until_parked();

    let owned = |pairs: &[(&'static str, &str)]| -> SettingWrites {
        pairs
            .iter()
            .map(|(key, value)| (*key, value.to_string()))
            .collect()
    };
    assert_eq!(
        harness.store.take_writes(),
        [
            owned(&[("ui_language_v2", "zh")]),
            owned(&[("font_scale_v1", "1.5")]),
            owned(&[("ui_font_custom_v3", "Fira Sans"), ("ui_font_v3", "custom")]),
            owned(&[
                ("ui_font_fallback_custom_v3", "LXGW WenKai"),
                ("ui_font_fallback_v3", "custom")
            ]),
            owned(&[("ui_font_v3", "system")]),
            owned(&[("central_sidebar_pinned_v2", "true")]),
            owned(&[("logs_density_v2", "compact")]),
            owned(&[("settings_sections_collapsed_v2", r#"{"ai-provider":true}"#)]),
            owned(&[("settings_sections_collapsed_v2", "{}")]),
        ]
    );
}

#[gpui::test]
fn unusable_values_are_refused_without_a_write(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Language::En);
    wait_loaded(&harness, cx);
    harness.model.update(cx, |model, cx| {
        assert!(!model.set_font_family(Some("  "), cx));
        assert!(!model.set_font_family(Some("Bad\nFont"), cx));
        assert!(!model.set_fallback_family(Some(&"a".repeat(257)), cx));
        assert!(!model.set_section_collapsed("bad id", true, cx));
        assert_eq!(model.font(), &FontPreference::default());
    });
    cx.run_until_parked();
    assert!(harness.store.take_writes().is_empty());
    assert!(harness.applied.borrow().fonts.is_empty());
}

#[gpui::test]
fn a_choice_made_before_the_load_wins(cx: &mut TestAppContext) {
    let store = MemoryStore::with(&[("logs_density_v2", "compact"), ("font_scale_v1", "0.875")]);
    let harness = install(cx, store, Language::En);
    harness.model.update(cx, |model, cx| {
        assert!(!model.is_loaded());
        model.set_logs_density(LogsDensity::Comfortable, cx);
    });
    wait_loaded(&harness, cx);
    harness.model.read_with(cx, |model, _| {
        assert_eq!(model.logs_density(), LogsDensity::Comfortable, "user wins");
        assert_eq!(model.font().scale.permille(), 875, "untouched field loads");
    });
}

#[gpui::test]
fn a_failed_load_keeps_the_defaults_and_reports_it(cx: &mut TestAppContext) {
    let store = MemoryStore {
        fail_load: true,
        ..Default::default()
    };
    let harness = install(cx, store, Language::Zh);
    wait_loaded(&harness, cx);
    harness.model.read_with(cx, |model, _| {
        assert_eq!(model.stored(), &StoredSettings::default());
        assert_eq!(model.language(), Language::Zh);
        assert_eq!(model.last_error(), Some("settings unavailable"));
    });
}

struct ThemeStore;

impl AppearanceStore for ThemeStore {
    fn load(&self) -> StoreFuture<StoredAppearance> {
        Box::pin(async { Ok(StoredAppearance::default()) })
    }

    fn save(&self, _: &'static str, _: &'static str) -> StoreFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

#[gpui::test]
fn theme_is_delegated_to_the_appearance_model(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        AppearanceModel::install(
            AppearanceDeps {
                store: Arc::new(ThemeStore),
                probe: Rc::new(|| SystemSettings::WINDOWS_11_DEFAULTS),
                sink: Rc::new(|_, _, _| {}),
                overrides: SystemOverrides::default(),
            },
            cx,
        );
        assert_eq!(SettingsModel::theme(cx), ThemePreference::System);
        SettingsModel::set_theme(ThemePreference::Dark, cx);
        assert_eq!(SettingsModel::theme(cx), ThemePreference::Dark);
        assert_eq!(
            AppearanceModel::global(cx).read(cx).stored().theme,
            ThemePreference::Dark,
            "one owner"
        );
    });
}

// ---- sidebar layout (W1-04) ------------------------------------------------

#[test]
fn sidebar_keys_present_missing_illegal() {
    let sidebar = |pairs: &[(&str, &str)]| parse(pairs).sidebar;
    assert_eq!(sidebar(&[]), SidebarPrefs::default());
    assert_eq!(SidebarPrefs::default().width, 232);
    assert!(SidebarPrefs::default().platforms_open && SidebarPrefs::default().projects_open);

    let stored = sidebar(&[
        ("sidebar_width_v2", "300"),
        ("sidebar_collapsed_v2", "true"),
        ("sidebar_platforms_open_v2", "false"),
        ("sidebar_projects_open_v2", "false"),
        ("sidebar_hide_empty_platforms_v2", "true"),
        ("sidebar_project_sort_v2", "recent"),
    ]);
    assert_eq!(
        stored,
        SidebarPrefs {
            width: 300,
            collapsed: true,
            platforms_open: false,
            projects_open: false,
            hide_empty_platforms: true,
            project_sort: ProjectSort::Recent,
        }
    );
    assert!(!stored.is_open(SidebarSection::Projects));

    for illegal in ["", "199", "321", "250.5", "wide", " 240"] {
        assert_eq!(
            sidebar(&[("sidebar_width_v2", illegal)]).width,
            232,
            "{illegal:?}"
        );
    }
    for illegal in ["", "TRUE", "1", "yes"] {
        assert_eq!(
            sidebar(&[
                ("sidebar_collapsed_v2", illegal),
                ("sidebar_platforms_open_v2", illegal)
            ]),
            SidebarPrefs::default(),
            "{illegal:?}"
        );
    }
    for illegal in ["", "Name", "skill_count", "date"] {
        assert_eq!(
            sidebar(&[("sidebar_project_sort_v2", illegal)]).project_sort,
            ProjectSort::Name,
            "{illegal:?}"
        );
    }
    assert!(StoredSettings::READ_KEYS.contains(&"sidebar_project_sort_v2"));
}

#[test]
fn sidebar_width_clamps_into_the_policy_range() {
    assert_eq!(clamp_sidebar_width(120.0), 200);
    assert_eq!(clamp_sidebar_width(250.4), 250);
    assert_eq!(clamp_sidebar_width(999.0), 320);
    assert_eq!(clamp_sidebar_width(f32::NAN), 232);
}

#[gpui::test]
fn sidebar_changes_persist_through_the_policy(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Language::En);
    wait_loaded(&harness, cx);
    harness.model.update(cx, |model, cx| {
        model.set_sidebar_width(400, cx);
        model.set_sidebar_width(320, cx);
        model.set_sidebar_collapsed(true, cx);
        model.set_sidebar_section_open(SidebarSection::Platforms, false, cx);
        model.set_sidebar_section_open(SidebarSection::Projects, false, cx);
        model.set_hide_empty_platforms(true, cx);
        model.set_project_sort(ProjectSort::SkillCount, cx);
    });
    cx.run_until_parked();
    let writes: Vec<(&str, String)> = harness.store.take_writes().into_iter().flatten().collect();
    let expected = [
        ("sidebar_width_v2", "320"),
        ("sidebar_collapsed_v2", "true"),
        ("sidebar_platforms_open_v2", "false"),
        ("sidebar_projects_open_v2", "false"),
        ("sidebar_hide_empty_platforms_v2", "true"),
        ("sidebar_project_sort_v2", "skillCount"),
    ];
    assert_eq!(
        writes,
        expected.map(|(key, value)| (key, value.to_string())),
        "the clamped width is written once; the repeat is skipped"
    );
    harness.model.read_with(cx, |model, _| {
        assert_eq!(model.sidebar().width, 320);
        assert!(model.sidebar().collapsed);
        assert_eq!(model.sidebar().project_sort, ProjectSort::SkillCount);
    });
}

#[gpui::test]
fn a_sidebar_choice_made_before_the_load_wins(cx: &mut TestAppContext) {
    let store = MemoryStore::with(&[
        ("sidebar_width_v2", "300"),
        ("sidebar_collapsed_v2", "true"),
    ]);
    let harness = install(cx, store, Language::En);
    harness
        .model
        .update(cx, |model, cx| model.set_sidebar_collapsed(false, cx));
    wait_loaded(&harness, cx);
    harness.model.read_with(cx, |model, _| {
        assert!(!model.sidebar().collapsed, "user wins");
        assert_eq!(model.sidebar().width, 300, "untouched field loads");
    });
}

// ---- list / grid per page (W2-01) ------------------------------------------

#[gpui::test]
fn each_page_remembers_its_presentation(cx: &mut TestAppContext) {
    let store = MemoryStore::with(&[(
        "skill_list_presentation_v2",
        r#"{"central":"grid","platform":"grid"}"#,
    )]);
    let harness = install(cx, store, Language::En);
    harness.model.update(cx, |model, cx| {
        model.set_presentation(ListPage::Platform, Presentation::List, cx);
    });
    wait_loaded(&harness, cx);
    harness.model.read_with(cx, |model, _| {
        assert_eq!(
            model.presentation(ListPage::Central),
            Presentation::Grid,
            "loaded"
        );
        assert_eq!(
            model.presentation(ListPage::Platform),
            Presentation::List,
            "user wins"
        );
        assert_eq!(
            model.presentation(ListPage::Marketplace),
            Presentation::Grid,
            "follows Central"
        );
        assert_eq!(
            model.presentation(ListPage::SkillsCli),
            Presentation::Grid,
            "follows Central"
        );
    });
    harness.store.take_writes();
    harness.model.update(cx, |model, cx| {
        model.set_presentation(ListPage::SkillsCli, Presentation::List, cx);
        model.set_presentation(ListPage::SkillsCli, Presentation::List, cx);
    });
    cx.run_until_parked();
    let writes: Vec<(&str, String)> = harness.store.take_writes().into_iter().flatten().collect();
    assert_eq!(
        writes,
        [(
            "skill_list_presentation_v2",
            r#"{"central":"grid","platform":"list","skills_cli":"list"}"#.to_string()
        )],
        "one write, the whole map, the repeat skipped"
    );
}

#[test]
fn onboarding_completed_v2_present_missing_illegal() {
    let completed = |pairs: &[(&str, &str)]| parse(pairs).onboarding_completed;
    assert!(completed(&[("onboarding_completed_v2", "true")]));
    assert!(!completed(&[("onboarding_completed_v2", "false")]));
    assert!(!completed(&[]));
    assert!(!completed(&[("onboarding_completed_v2", "TRUE")]));
    assert!(StoredSettings::READ_KEYS.contains(&"onboarding_completed_v2"));
}

#[gpui::test]
fn finishing_onboarding_is_stored_once(cx: &mut TestAppContext) {
    let harness = install(cx, MemoryStore::default(), Language::En);
    wait_loaded(&harness, cx);
    assert!(!harness
        .model
        .read_with(cx, |model, _| model.onboarding_completed()));
    harness.model.update(cx, |model, cx| {
        model.set_onboarding_completed(cx);
        model.set_onboarding_completed(cx);
    });
    cx.run_until_parked();
    let writes: Vec<(&str, String)> = harness.store.take_writes().into_iter().flatten().collect();
    assert_eq!(writes, [("onboarding_completed_v2", "true".to_string())]);
    assert!(harness
        .model
        .read_with(cx, |model, _| model.onboarding_completed()));
}
