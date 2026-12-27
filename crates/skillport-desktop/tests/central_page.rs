//! Central in the retained application shell, with live inputs and the real
//! command palette. Core-backed persistence is exercised in library.rs.
#[path = "central_page/bulk_dock.rs"]
mod bulk_dock;
mod support;

use gpui::{TestAppContext, VisualTestContext};
use support::shell::{mount_shell, Platforms};
use support::ui::{click, modal_ids, press, redraw};

fn wait_for(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..100 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(30));
    }
    panic!("{tag} was not drawn");
}

fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait_for(cx, tag);
    let center = cx.debug_bounds(tag).unwrap().center();
    click(cx, center.x, center.y);
}

#[gpui::test]
fn narrow_central_rows_keep_the_name_checkbox_and_actions_reachable(cx: &mut TestAppContext) {
    use support::ui::bounds;
    let (_h, cx) = mount_shell(cx, Platforms::default());
    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
    wait_for(cx, "skill-card-name-alpha-skill");
    let row = bounds(cx, "skill-card-alpha-skill");
    let name = bounds(cx, "skill-card-name-alpha-skill");
    let checkbox = bounds(cx, "skill-card-select-alpha-skill");
    assert!(
        name.size.width >= gpui::px(60.),
        "alpha-skill needs a visible name, got {name:?}"
    );
    assert!(name.left() >= checkbox.right());
    cx.simulate_mouse_move(name.center(), None, gpui::Modifiers::default());
    wait_for(cx, "skill-card-action-alpha-skill-2");
    for id in [
        "skill-card-action-alpha-skill-0",
        "skill-card-action-alpha-skill-1",
        "skill-card-action-alpha-skill-2",
    ] {
        let action = bounds(cx, id);
        assert!(
            action.left() >= name.right() && action.right() <= row.right(),
            "{id}"
        );
    }
    assert_eq!(name, bounds(cx, "skill-card-name-alpha-skill"));
    tap(cx, "skill-card-select-alpha-skill");
    wait_for(cx, "skill-card-action-alpha-skill-2");
    let title = bounds(cx, "page-header-title");
    let summary = bounds(cx, "page-header-summary");
    assert!(summary.top() >= title.bottom(), "{title:?} {summary:?}");
    assert!(summary.right() < bounds(cx, "central-facets-toggle").left());
    for id in [
        "central-more",
        "central-bulk-install",
        "central-bulk-uninstall",
        "central-bulk-delete",
    ] {
        assert!(bounds(cx, id).right() <= row.right(), "{id}");
    }
}

#[gpui::test]
fn clearing_filters_keeps_one_recovery_action_and_returns_typing_to_search(
    cx: &mut TestAppContext,
) {
    let (_h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");
    tap(cx, "central-search");
    cx.simulate_input("no-matching-skill");
    wait_for(cx, "central-clear");
    assert!(cx.debug_bounds("central-clear-filters").is_none());
    tap(cx, "central-clear");
    wait_for(cx, "skill-card-alpha-skill");
    cx.simulate_input("alpha");
    wait_for(cx, "central-clear-filters");
    assert!(cx.debug_bounds("central-clear").is_none());
    tap(cx, "central-clear-filters");
    cx.simulate_input("no-matching-skill");
    wait_for(cx, "central-no-match");
}

#[gpui::test]
fn search_and_palette_control_the_retained_central_page(cx: &mut TestAppContext) {
    let (h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");
    tap(cx, "central-search");
    cx.simulate_input("?");
    wait_for(cx, "central-no-match");
    assert!(modal_ids(cx).is_empty(), "typing ? must not open shortcuts");
    press(cx, "secondary-a");
    cx.simulate_input("has:no-tag reviews");
    wait_for(cx, "skill-card-alpha-skill");
    press(cx, "ctrl-k");
    cx.simulate_input("group by: status");
    redraw(cx);
    press(cx, "enter");
    wait_for(cx, "skill-group-unknown");
    tap(cx, "central-facets-toggle");
    wait_for(cx, "central-facets");
    tap(cx, "central-new-group");
    redraw(cx);
    assert!(modal_ids(cx).iter().any(|key| key == "central-edit"));
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-facet-updates");
    wait_for(cx, "central-no-match");
    tap(cx, "central-facet-uncategorized");
    wait_for(cx, "skill-card-alpha-skill");
    tap(cx, "central-pin-facets");
    support::shell::settle(cx, |cx| h.settings.read(cx).facets_pinned());
}

#[gpui::test]
fn tag_groups_and_views_reach_the_active_store_from_real_modal_submits(cx: &mut TestAppContext) {
    use support::shell::{mount_shell_with, settle, ShellOptions};
    let dir = tempfile::tempdir().unwrap();
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_db: Some(dir.path().join("central.db")),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    tap(cx, "central-facets-toggle");
    tap(cx, "central-new-group");
    wait_for(cx, "central-name");
    cx.simulate_input("Development");
    press(cx, "enter");
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.groups.iter().any(|g| g.name == "Development"))
    });
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-search");
    cx.simulate_input("has:source");
    tap(cx, "central-save-view");
    wait_for(cx, "central-name");
    cx.simulate_input("With source");
    press(cx, "enter");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.views
                .iter()
                .any(|v| v.name == "With source" && v.query.contains("has%3Asource"))
        })
    });
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn facet_container_collapse_all_and_header_hierarchy(cx: &mut TestAppContext) {
    use support::ui::bounds;
    let (_h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");

    // Header exposes exact 2.2 left-to-right action order and removes duplicate
    // Update Center from the second-row search CommandBar.
    let ordered = [
        "central-facets-toggle",
        "central-presentation",
        "central-add",
        "central-update-center",
        "central-check-updates",
        "central-refresh",
        "central-more",
    ];
    for id in ordered {
        wait_for(cx, id);
    }
    assert!(
        cx.debug_bounds("central-commands-updates").is_none(),
        "redundant search-row Update Center button must be removed"
    );
    for pair in ordered.windows(2) {
        let left = bounds(cx, pair[0]);
        let right = bounds(cx, pair[1]);
        assert!(
            left.right() <= right.left(),
            "header action order broken: {} ({left:?}) must precede {} ({right:?})",
            pair[0],
            pair[1]
        );
    }
    tap(cx, "central-update-center");
    redraw(cx);
    assert_eq!(modal_ids(cx), ["central-updates"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    tap(cx, "central-check-updates");
    redraw(cx);
    assert_eq!(modal_ids(cx), ["central-updates"]);
    wait_for(cx, "update-mode-regular");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Facet sidebar renders inside a rounded container with pin + collapse-all controls.
    tap(cx, "central-facets-toggle");
    wait_for(cx, "central-facets");
    wait_for(cx, "central-pin-facets");
    wait_for(cx, "facet-collapse-all");
    wait_for(cx, "central-facet-all");

    let facets = bounds(cx, "central-facets");
    let pin = bounds(cx, "central-pin-facets");
    let collapse = bounds(cx, "facet-collapse-all");
    assert!(
        pin.left() >= facets.left() && pin.right() <= facets.right(),
        "pin inside facets container: facets={facets:?}, pin={pin:?}"
    );
    assert!(
        collapse.left() >= facets.left() && collapse.right() <= facets.right(),
        "collapse-all inside facets container: facets={facets:?}, collapse={collapse:?}"
    );

    // Collapse all groups hides Smart views rows; clicking again expands them back.
    tap(cx, "facet-collapse-all");
    redraw(cx);
    assert!(
        cx.debug_bounds("central-facet-all").is_none(),
        "collapse-all must hide smart view rows"
    );
    tap(cx, "facet-collapse-all");
    wait_for(cx, "central-facet-all");
}

#[gpui::test]
fn narrow_1024px_central_toolbar_keeps_search_usable_without_overlap(cx: &mut TestAppContext) {
    use support::ui::bounds;
    let (_h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");
    // 1280x800 physical at 125% DPI = 1024x640 logical px with facets open.
    cx.simulate_resize(gpui::size(gpui::px(1024.), gpui::px(640.)));
    tap(cx, "central-facets-toggle");
    wait_for(cx, "central-facets");
    redraw(cx);

    let search = bounds(cx, "central-search");
    let installed = bounds(cx, "central-installed-menu");
    assert!(
        f32::from(search.size.width) >= 140.0,
        "central search input must stay usable at 1024 logical px with facets open: search={search:?}"
    );
    let horizontally_disjoint =
        search.right() <= installed.left() || installed.right() <= search.left();
    let vertically_disjoint =
        search.bottom() <= installed.top() || installed.bottom() <= search.top();
    assert!(
        horizontally_disjoint || vertically_disjoint,
        "search input must not overlap Installed menu: search={search:?}, installed={installed:?}"
    );
}

#[gpui::test]
fn source_filter_tabs_switch_by_pointer_and_arrow_keys(cx: &mut TestAppContext) {
    let (_h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");
    for tab in [
        "central-source-0",
        "central-source-1",
        "central-source-2",
        "central-source-3",
    ] {
        wait_for(cx, tab);
    }
    // Click Git tab -> fixture skill has no github source, so list filters empty.
    tap(cx, "central-source-2");
    wait_for(cx, "central-no-match");
    // Click All tab -> restores skill.
    tap(cx, "central-source-0");
    wait_for(cx, "skill-card-alpha-skill");
    // Keyboard navigation from active All tab: Right -> Local, Right -> Git, Home -> All.
    tap(cx, "central-source-1");
    press(cx, "right");
    wait_for(cx, "central-no-match");
    press(cx, "home");
    wait_for(cx, "skill-card-alpha-skill");
}

#[gpui::test]
fn header_degrades_cleanly_at_760_and_1024_across_locales_scales_and_long_repos(
    cx: &mut TestAppContext,
) {
    use skillport_core::{db, runtime, test_support};
    use skillport_desktop::core_state::CoreState;
    use skillport_desktop::i18n::Language;
    use skillport_desktop::theme::typography::FontScale;
    use support::shell::{mount_shell_with, settle, ShellOptions};
    use support::ui::bounds;

    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::new(dir.path().join("central.db"));
    let skill_dir = dir.path().join("skills/long-repo-skill");
    cx.foreground_executor()
        .block_test(runtime::spawn({
            let core = core.clone();
            async move {
                let state = core.get().await.unwrap();
                test_support::seed_central_skill(
                    &state.db,
                    &skill_dir,
                    "long-repo-skill",
                    "Long Repo Skill",
                )
                .await;
                db::assign_github_repository_to_skill(
                    &state.db,
                    "super-long-enterprise-organization",
                    "extremely-long-central-skills-repository-name-2026",
                    "main",
                    "https://github.com/super-long-enterprise-organization/extremely-long-central-skills-repository-name-2026",
                    "long-repo-skill",
                    "skills/long-repo-skill",
                )
                .await
                .unwrap();
            }
        }))
        .unwrap();

    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    wait_for(cx, "skill-card-long-repo-skill");

    // Select the seeded long GitHub repository in the Facet tree so the Check updates CTA
    // genuinely resolves to `RepositorySkills` with the super-long repo name across all
    // locale/font-scale/viewport checks below.
    let long_repo_id = cx.update(|_, cx| {
        h.central
            .read(cx)
            .library()
            .unwrap()
            .repositories
            .iter()
            .find(|r| {
                r.repository.name
                    == "super-long-enterprise-organization/extremely-long-central-skills-repository-name-2026"
            })
            .expect("seeded long GitHub repo")
            .repository
            .id
            .clone()
    });
    let long_repo_selector: &'static str =
        Box::leak(format!("central-facet-repo-{long_repo_id}").into_boxed_str());
    let long_repo_active_selector: &'static str =
        Box::leak(format!("central-facet-repo-{long_repo_id}-active").into_boxed_str());
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(960.)));
    wait_for(cx, "central-facets");
    tap(cx, long_repo_selector);
    wait_for(cx, long_repo_active_selector);

    // Verify long-repo header & narrow degradation across EN/ZH and 80%/150% font scales.
    for lang in [Language::En, Language::Zh] {
        h.settings.update(cx, |s, cx| s.set_language(lang, cx));
        for scale in [FontScale::MIN, FontScale::MAX] {
            h.settings.update(cx, |s, cx| s.set_font_scale(scale, cx));

            // 1) 1024x640 (1280 @ 125% DPI) with Facets open and long GitHub repo active:
            //    search >= 140px, zero header overlap.
            cx.simulate_resize(gpui::size(gpui::px(1024.), gpui::px(640.)));
            redraw(cx);
            redraw(cx);
            if cx.debug_bounds("central-facets").is_none() {
                tap(cx, "central-facets-toggle");
                wait_for(cx, "central-facets");
            }
            redraw(cx);
            redraw(cx);

            let title = bounds(cx, "page-header-title");
            let toggle = bounds(cx, "central-facets-toggle");
            let check = bounds(cx, "central-check-updates");
            let more = bounds(cx, "central-more");
            assert!(
                title.right() <= toggle.left(),
                "1024 {lang:?} {scale:?}: title overlapped facets toggle: title={title:?}, toggle={toggle:?}"
            );
            assert!(
                toggle.right() <= check.left() && check.right() <= more.left(),
                "1024 {lang:?} {scale:?}: header actions overlapped: toggle={toggle:?}, check={check:?}, more={more:?}"
            );
            assert!(
                more.right() <= gpui::px(1024.),
                "1024 {lang:?} {scale:?}: header overflowed viewport: more={more:?}"
            );
            let search = bounds(cx, "central-search");
            let installed = bounds(cx, "central-installed-menu");
            assert!(
                f32::from(search.size.width) >= 140.0,
                "1024 {lang:?} {scale:?}: search width < 140px: {search:?}"
            );
            let disjoint = search.right() <= installed.left()
                || installed.right() <= search.left()
                || search.bottom() <= installed.top()
                || installed.bottom() <= search.top();
            assert!(
                disjoint,
                "1024 {lang:?} {scale:?}: search overlapped installed menu: {search:?} {installed:?}"
            );

            // Close facets before testing 760px narrow window with expanded sidebar.
            tap(cx, "central-facets-toggle");
            redraw(cx);

            // 2) 760x480 (sidebar stays expanded at 760px): verify unselected long-repo header first,
            //    then selected stacked summary, and clear selection before the next iteration.
            cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
            redraw(cx);
            redraw(cx);
            let title_unsel = bounds(cx, "page-header-title");
            let toggle_unsel = bounds(cx, "central-facets-toggle");
            let check_unsel = bounds(cx, "central-check-updates");
            let more_unsel = bounds(cx, "central-more");
            assert!(
                title_unsel.right() <= toggle_unsel.left()
                    && toggle_unsel.right() <= check_unsel.left()
                    && check_unsel.right() <= more_unsel.left()
                    && more_unsel.right() <= gpui::px(760.),
                "760 unselected long-repo {lang:?} {scale:?}: header overlap/overflow"
            );

            tap(cx, "skill-card-select-long-repo-skill");
            wait_for(cx, "central-bulk-delete");
            redraw(cx);
            redraw(cx);

            let title = bounds(cx, "page-header-title");
            let summary = bounds(cx, "page-header-summary");
            let toggle = bounds(cx, "central-facets-toggle");
            let check = bounds(cx, "central-check-updates");
            let more = bounds(cx, "central-more");
            assert!(
                summary.top() >= title.bottom(),
                "760 {lang:?} {scale:?}: stacked summary must sit below title: title={title:?}, summary={summary:?}"
            );
            assert!(
                title.right() <= toggle.left() && summary.right() <= toggle.left(),
                "760 {lang:?} {scale:?}: heading overlapped actions: title={title:?}, summary={summary:?}, toggle={toggle:?}"
            );
            assert!(
                toggle.right() <= check.left() && check.right() <= more.left(),
                "760 {lang:?} {scale:?}: narrow actions overlapped: toggle={toggle:?}, check={check:?}, more={more:?}"
            );
            assert!(
                more.right() <= gpui::px(760.),
                "760 {lang:?} {scale:?}: header overflowed 760px viewport: more={more:?}"
            );

            // Deselect so the next (lang, scale) iteration keeps the long-repo scope active.
            tap(cx, "skill-card-select-long-repo-skill");
            redraw(cx);
            assert!(
                cx.debug_bounds("central-bulk-delete").is_none(),
                "760 {lang:?} {scale:?}: deselecting skill must clear bulk selection"
            );
        }
    }

    // Reset global language & font scale for sibling tests.
    h.settings
        .update(cx, |s, cx| s.set_language(Language::En, cx));
    h.settings
        .update(cx, |s, cx| s.set_font_scale(FontScale::default(), cx));
}
