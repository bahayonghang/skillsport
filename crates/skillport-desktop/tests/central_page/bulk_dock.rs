//! Mounted integration tests for the Central bottom floating capsule bulk dock (SD-04).

use gpui::{
    point, px, Bounds, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use skillport_core::{runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::i18n::Language;
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::theme::tokens::Mode;
use skillport_desktop::theme::typography::FontScale;
use skillport_desktop::theme::{self, Appearance};
use skillport_desktop::ui::skill_card::Presentation;

use super::support::shell::{
    mount_shell, mount_shell_with, settle, Harness, Platforms, ShellOptions,
};
use super::support::ui::{bounds, click, modal_ids, press, redraw};
use super::{tap, wait_for};

fn seeded_central(
    cx: &mut TestAppContext,
    count: usize,
) -> (tempfile::TempDir, Harness, &mut VisualTestContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::new(dir.path().join("central.db"));
    let skills_root = dir.path().join("skills");
    cx.foreground_executor()
        .block_test(runtime::spawn({
            let core = core.clone();
            async move {
                let state = core.get().await.unwrap();
                for i in 0..count {
                    let id = format!("s-{i:02}");
                    let name = format!("Skill {i:02}");
                    test_support::seed_central_skill(&state.db, &skills_root.join(&id), &id, &name)
                        .await;
                }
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
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.rows.len() == count)
    });
    wait_for(cx, "skill-card-s-00");
    (dir, h, cx)
}

fn rects_overlap(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let eps = px(0.5);
    a.left() + eps < b.right()
        && b.left() + eps < a.right()
        && a.top() + eps < b.bottom()
        && b.top() + eps < a.bottom()
}

fn assert_inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>, label: &str) {
    let eps = px(0.5);
    assert!(
        inner.left() >= outer.left() - eps
            && inner.right() <= outer.right() + eps
            && inner.top() >= outer.top() - eps
            && inner.bottom() <= outer.bottom() + eps,
        "{label}: {inner:?} escaped {outer:?}"
    );
}

#[gpui::test]
fn floating_dock_mounts_at_bottom_removes_top_row_and_hides_on_clear(cx: &mut TestAppContext) {
    let (_h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");

    assert!(cx.debug_bounds("central-bulk-dock").is_none());
    assert!(cx.debug_bounds("central-bulk-install").is_none());
    let first_card_before = bounds(cx, "skill-card-alpha-skill");

    // Selecting a card mounts the bottom floating dock without pushing down the card list.
    tap(cx, "skill-card-select-alpha-skill");
    wait_for(cx, "central-bulk-dock");
    let first_card_after = bounds(cx, "skill-card-alpha-skill");
    assert_eq!(
        first_card_before.top(),
        first_card_after.top(),
        "old top flat bulk row must be removed so selecting does not shift cards downward"
    );

    let results = bounds(cx, "central-results");
    let dock = bounds(cx, "central-bulk-dock");
    assert_inside(dock, results, "dock inside central-results");
    assert!(
        dock.top() > first_card_after.bottom(),
        "dock must float near the bottom of results, not above cards: dock={dock:?}, card={first_card_after:?}"
    );
    let results_center_x = results.center().x;
    let dock_center_x = dock.center().x;
    assert!(
        (f32::from(results_center_x) - f32::from(dock_center_x)).abs() <= 2.0,
        "dock must be horizontally centered inside results: results={results:?}, dock={dock:?}"
    );

    // Exact left-to-right control order (Update hidden when no selected skill has an update).
    let controls = [
        "central-bulk-count",
        "central-bulk-install",
        "central-bulk-uninstall",
        "central-bulk-tags",
        "central-bulk-ai-suggest",
        "central-bulk-delete",
        "central-bulk-clear",
    ];
    for id in controls {
        wait_for(cx, id);
    }
    assert!(
        cx.debug_bounds("central-bulk-update").is_none(),
        "conditional Update button must stay hidden when no selected skill has updates"
    );
    for pair in controls.windows(2) {
        let left = bounds(cx, pair[0]);
        let right = bounds(cx, pair[1]);
        assert!(
            left.right() <= right.left() + px(0.5),
            "dock control order broken: {} ({left:?}) must precede {} ({right:?})",
            pair[0],
            pair[1]
        );
    }

    // Verify Layer 4 opaque flyout, raw accent-wash count pill, and top specular highlight
    // across all four theme chains.
    for appearance in [
        Appearance {
            backdrop: Backdrop::Mica,
            mode: Mode::Light,
        },
        Appearance {
            backdrop: Backdrop::Mica,
            mode: Mode::Dark,
        },
        Appearance {
            backdrop: Backdrop::Opaque,
            mode: Mode::Light,
        },
        Appearance {
            backdrop: Backdrop::Opaque,
            mode: Mode::Dark,
        },
    ] {
        cx.update(|_, cx| theme::set_appearance(appearance, cx));
        redraw(cx);
        let tokens = appearance.tokens();
        let fills: Vec<gpui::Hsla> = cx.update(|window, _| {
            window
                .painted_quads()
                .iter()
                .filter_map(|q| q.background.as_solid())
                .collect()
        });
        assert!(
            fills.contains(&gpui::Hsla::from(tokens.flyout())),
            "{appearance:?}: missing opaque flyout fill"
        );
        assert!(
            fills.contains(&gpui::Hsla::from(tokens.flyout_accent_pill())),
            "{appearance:?}: missing flyout_accent_pill fill"
        );
        assert!(
            fills.contains(&gpui::Hsla::from(tokens.dialog_top_highlight())),
            "{appearance:?}: missing dialog_top_highlight rim"
        );
    }

    // Baseline toast bottom without any modal or dock offset.
    let window_bottom = bounds(cx, "central-results").bottom();
    // Pushing a toast while the floating bulk dock is visible lifts the toast above the dock
    // so bottom-right dock actions (Delete / Clear) remain clickable without occlusion.
    cx.update(|_, cx| {
        theme::set_appearance(
            Appearance {
                backdrop: Backdrop::Mica,
                mode: Mode::Dark,
            },
            cx,
        )
    });
    redraw(cx);
    cx.update(|window, cx| skillport_desktop::ui::Toast::success("Installed").push(window, cx));
    wait_for(cx, "toast");
    let toast_above_dock = bounds(cx, "toast");
    let dock_now = bounds(cx, "central-bulk-dock");
    assert!(
        toast_above_dock.bottom() <= dock_now.top() + px(0.5),
        "toast {toast_above_dock:?} must lift cleanly above central-bulk-dock {dock_now:?}"
    );

    // Opening a Mica step-back modal (Skill Detail) hides the workspace + dock, so the toast
    // must return to the standard bottom-right corner rather than floating over empty Mica space.
    cx.update(|window, cx| {
        skillport_desktop::views::detail::open_drawer(
            skillport_desktop::models::detail::SkillKey::central("alpha-skill"),
            window,
            cx,
        )
    });
    wait_for(cx, "modal-surface");
    redraw(cx);
    let toast_during_modal = bounds(cx, "toast");
    assert!(
        toast_during_modal.bottom() > dock_now.top()
            && toast_during_modal.bottom() >= window_bottom - px(32.),
        "toast {toast_during_modal:?} must reset to standard bottom-right corner while modal is open (dock top={:?}, window bottom={window_bottom:?})",
        dock_now.top()
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    redraw(cx);
    let toast_after_modal = bounds(cx, "toast");
    assert!(
        toast_after_modal.bottom() <= bounds(cx, "central-bulk-dock").top() + px(0.5),
        "toast {toast_after_modal:?} must lift back above dock once modal closes"
    );

    // Clicking Clear immediately hides the floating dock (even while the toast is still visible).
    tap(cx, "central-bulk-clear");
    redraw(cx);
    assert!(
        cx.debug_bounds("central-bulk-dock").is_none(),
        "clearing selection must immediately hide central-bulk-dock"
    );
}

#[gpui::test]
fn floating_dock_stays_in_results_and_wraps_cleanly_across_viewports_locales_and_scales(
    cx: &mut TestAppContext,
) {
    // Seed a skill with an available update so the worst-case 8-control dock
    // (including conditional `central-bulk-update`) is verified across narrow viewports & 150%.
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::new(dir.path().join("wrap-central.db"));
    let skills_root = dir.path().join("skills");
    cx.foreground_executor()
        .block_test(runtime::spawn({
            let core = core.clone();
            async move {
                let state = core.get().await.unwrap();
                test_support::seed_central_skill(
                    &state.db,
                    &skills_root.join("alpha-skill"),
                    "alpha-skill",
                    "Alpha Skill",
                )
                .await;
                let update: skillport_core::db::SkillUpdateState =
                    serde_json::from_value(serde_json::json!({
                        "skill_id": "alpha-skill",
                        "source_type": "manual",
                        "status": "update_available"
                    }))
                    .unwrap();
                skillport_core::db::upsert_skill_update_state(&state.db, &update)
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
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.rows.len() == 1)
    });
    wait_for(cx, "skill-card-alpha-skill");
    tap(cx, "skill-card-select-alpha-skill");
    wait_for(cx, "central-bulk-dock");
    wait_for(cx, "central-bulk-update");

    let controls = [
        "central-bulk-count",
        "central-bulk-install",
        "central-bulk-uninstall",
        "central-bulk-tags",
        "central-bulk-ai-suggest",
        "central-bulk-update",
        "central-bulk-delete",
        "central-bulk-clear",
    ];

    for lang in [Language::En, Language::Zh] {
        h.settings.update(cx, |s, cx| s.set_language(lang, cx));
        for scale in [FontScale::default(), FontScale::MAX] {
            h.settings.update(cx, |s, cx| s.set_font_scale(scale, cx));

            // 1) 1024 x 640 with Facets expanded.
            cx.simulate_resize(gpui::size(px(1024.), px(640.)));
            redraw(cx);
            if cx.debug_bounds("central-facets").is_none() {
                tap(cx, "central-facets-toggle");
                wait_for(cx, "central-facets");
            }
            redraw(cx);
            redraw(cx);
            let facets = bounds(cx, "central-facets");
            let results = bounds(cx, "central-results");
            let dock = bounds(cx, "central-bulk-dock");
            assert!(
                dock.left() >= facets.right() - px(0.5),
                "1024+facets {lang:?} {scale:?}: dock {dock:?} overlapped facets {facets:?}"
            );
            assert_inside(dock, results, "1024+facets dock in results");
            let rects: Vec<_> = controls.iter().map(|id| (*id, bounds(cx, id))).collect();
            for (id, r) in &rects {
                assert!(
                    f32::from(r.size.width) > 10.0 && f32::from(r.size.height) > 10.0,
                    "{id}"
                );
                assert_inside(*r, dock, &format!("1024+facets {lang:?} {scale:?} {id}"));
            }
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    assert!(
                        !rects_overlap(rects[i].1, rects[j].1),
                        "1024+facets {lang:?} {scale:?}: {} overlapped {}",
                        rects[i].0,
                        rects[j].0
                    );
                }
            }

            // Close Facets before testing 760 x 480 with expanded main sidebar.
            tap(cx, "central-facets-toggle");
            redraw(cx);

            // 2) 760 x 480 (sidebar stays expanded at 760 px).
            cx.simulate_resize(gpui::size(px(760.), px(480.)));
            redraw(cx);
            redraw(cx);
            let results = bounds(cx, "central-results");
            let dock = bounds(cx, "central-bulk-dock");
            assert_inside(dock, results, "760x480 dock in results");
            let rects: Vec<_> = controls.iter().map(|id| (*id, bounds(cx, id))).collect();
            for (id, r) in &rects {
                assert!(
                    f32::from(r.size.width) > 10.0 && f32::from(r.size.height) > 10.0,
                    "{id}"
                );
                assert_inside(*r, dock, &format!("760x480 {lang:?} {scale:?} {id}"));
            }
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    assert!(
                        !rects_overlap(rects[i].1, rects[j].1),
                        "760x480 {lang:?} {scale:?}: {} overlapped {}",
                        rects[i].0,
                        rects[j].0
                    );
                }
            }
        }
    }

    h.settings
        .update(cx, |s, cx| s.set_language(Language::En, cx));
    h.settings
        .update(cx, |s, cx| s.set_font_scale(FontScale::default(), cx));
}

#[gpui::test]
fn floating_dock_scroll_clearance_keeps_last_card_above_dock_in_grid_and_list(
    cx: &mut TestAppContext,
) {
    let (_dir, h, cx) = seeded_central(cx, 24);
    cx.simulate_resize(gpui::size(px(1024.), px(640.)));
    redraw(cx);

    let scroll_to_bottom = |cx: &mut VisualTestContext| {
        let center = bounds(cx, "central-results").center();
        for _ in 0..10 {
            cx.simulate_event(ScrollEvent {
                position: center,
                delta: ScrollDelta::Lines(point(0., -100.)),
                ..Default::default()
            });
            redraw(cx);
        }
        redraw(cx);
    };
    let scroll_to_top = |cx: &mut VisualTestContext| {
        let center = bounds(cx, "central-results").center();
        for _ in 0..10 {
            cx.simulate_event(ScrollEvent {
                position: center,
                delta: ScrollDelta::Lines(point(0., 100.)),
                ..Default::default()
            });
            redraw(cx);
        }
        redraw(cx);
    };

    for presentation in [Presentation::List, Presentation::Grid] {
        h.settings.update(cx, |s, cx| {
            s.set_presentation(
                skillport_desktop::models::settings::ListPage::Central,
                presentation,
                cx,
            )
        });
        redraw(cx);
        redraw(cx);
        scroll_to_top(cx);
        wait_for(cx, "skill-card-select-s-00");
        tap(cx, "skill-card-select-s-00");
        wait_for(cx, "central-bulk-dock");
        redraw(cx);
        redraw(cx);

        scroll_to_bottom(cx);
        wait_for(cx, "skill-card-s-23");
        let dock = bounds(cx, "central-bulk-dock");
        let last_card = bounds(cx, "skill-card-s-23");
        assert!(
            last_card.bottom() <= dock.top() + px(0.5),
            "{presentation:?}: final card bottom {:?} must sit completely above dock top {:?}",
            last_card.bottom(),
            dock.top()
        );

        // Controls on the last card remain reachable and clickable above the dock.
        let last_select = bounds(cx, "skill-card-select-s-23");
        assert!(last_select.bottom() <= dock.top() + px(0.5));
        click(cx, last_select.center().x, last_select.center().y);
        wait_for(cx, "central-bulk-dock");

        // Clearing selection removes dock and reclaims bottom scroll clearance.
        let former_dock_top = dock.top();
        tap(cx, "central-bulk-clear");
        redraw(cx);
        assert!(cx.debug_bounds("central-bulk-dock").is_none());
        scroll_to_bottom(cx);
        let unpadded_last = bounds(cx, "skill-card-s-23");
        assert!(
            unpadded_last.bottom() > former_dock_top,
            "{presentation:?}: clearing selection must remove bottom clearance (unpadded={unpadded_last:?}, former_dock_top={former_dock_top:?})"
        );
    }
}

#[gpui::test]
fn floating_dock_padding_blocks_click_through_with_same_coordinate_positive_control(
    cx: &mut TestAppContext,
) {
    let (_dir, _h, cx) = seeded_central(cx, 24);
    cx.simulate_resize(gpui::size(px(1024.), px(560.)));
    redraw(cx);
    wait_for(cx, "skill-card-select-s-00");

    // Select s-00 so the floating dock mounts over lower visible list rows while scroll offset stays at top.
    tap(cx, "skill-card-select-s-00");
    wait_for(cx, "central-bulk-dock");
    redraw(cx);

    let dock = bounds(cx, "central-bulk-dock");
    let controls = [
        "central-bulk-count",
        "central-bulk-install",
        "central-bulk-uninstall",
        "central-bulk-tags",
        "central-bulk-ai-suggest",
        "central-bulk-delete",
        "central-bulk-clear",
    ];
    let control_rects: Vec<_> = controls.iter().map(|id| bounds(cx, id)).collect();

    // Pick a point inside the dock's left padding (strictly inside dock, outside every dock button).
    let pad_point = point(dock.left() + px(4.), dock.center().y);
    assert!(dock.contains(&pad_point), "pad_point must sit inside dock");
    assert!(
        control_rects.iter().all(|r| !r.contains(&pad_point)),
        "pad_point must hit empty dock padding, not a button"
    );

    // Find which underlying non-zero card sits directly behind `pad_point`.
    let mut behind_id: Option<&'static str> = None;
    for i in 1..24 {
        let sel: &'static str = Box::leak(format!("skill-card-s-{i:02}").into_boxed_str());
        if let Some(card) = cx.debug_bounds(sel) {
            if card.contains(&pad_point) {
                behind_id = Some(sel);
                break;
            }
        }
    }
    let behind_card_sel = behind_id.expect("an underlying card row must sit behind dock padding");
    let behind_suffix = behind_card_sel.strip_prefix("skill-card-").unwrap();
    let behind_action_sel: &'static str =
        Box::leak(format!("skill-card-action-{behind_suffix}-1").into_boxed_str());
    let behind_bar_sel: &'static str =
        Box::leak(format!("skill-card-bar-{behind_suffix}").into_boxed_str());

    assert!(
        cx.debug_bounds(behind_action_sel).is_none() && cx.debug_bounds(behind_bar_sel).is_none(),
        "precondition: {behind_card_sel} starts unfocused and unselected"
    );

    // 1) Plain click on dock padding must NOT open skill-detail or activate/focus the underlying
    //    card, and Shift+click on dock padding must NOT extend selection to the underlying card.
    click(cx, pad_point.x, pad_point.y);
    assert!(
        modal_ids(cx).is_empty(),
        "clicking dock padding must not trigger Detail modal or any overlay"
    );
    assert!(
        cx.debug_bounds(behind_action_sel).is_none(),
        "clicking dock padding must not activate/focus underlying card {behind_card_sel}"
    );
    assert!(cx.debug_bounds(behind_bar_sel).is_none());
    cx.simulate_click(
        pad_point,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "Shift+clicking dock padding must not open Detail modal"
    );
    assert!(
        cx.debug_bounds(behind_action_sel).is_none() && cx.debug_bounds(behind_bar_sel).is_none(),
        "Shift+clicking dock padding must not select or focus underlying card {behind_card_sel}"
    );
    assert!(cx.debug_bounds("skill-card-bar-s-00").is_some());

    // 2) Same-coordinate positive control: dismiss the dock and click the exact same `pad_point`.
    tap(cx, "central-bulk-clear");
    redraw(cx);
    assert!(cx.debug_bounds("central-bulk-dock").is_none());
    let behind_after_clear = bounds(cx, behind_card_sel);
    assert!(
        behind_after_clear.contains(&pad_point),
        "positive control requires {behind_card_sel} ({behind_after_clear:?}) to still cover {pad_point:?}"
    );

    // Clicking the exact same coordinate now hits the uncovered card body, opening skill-detail
    // (SD-01 whole-card click) and activating `behind_card`; closing detail restores focus to
    // `behind_card`, revealing its secondary inline actions and letting Space select it.
    click(cx, pad_point.x, pad_point.y);
    redraw(cx);
    assert!(
        modal_ids(cx).iter().any(|id| id == "skill-detail"),
        "positive control: clicking exact same coordinate after dismissing dock must open skill-detail via whole-card click"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    wait_for(cx, behind_action_sel);
    press(cx, "space");
    wait_for(cx, "central-bulk-dock");
    wait_for(cx, behind_bar_sel);
    assert!(
        cx.debug_bounds("skill-card-bar-s-00").is_none(),
        "only the newly activated underlying card should be selected after positive control"
    );

    // 3) Inline control under the dock's vertical padding strip: clicking dock padding directly over
    //    an underlying card's title link must NOT open detail; after dismissing the dock,
    //    clicking the exact same coordinate opens `skill-detail`.
    let find_inline_target = |cx: &mut VisualTestContext| {
        let dock = bounds(cx, "central-bulk-dock");
        let control_rects: Vec<_> = controls.iter().map(|id| bounds(cx, id)).collect();
        let pad_ys = [
            dock.top() + px(2.),
            dock.top() + px(4.),
            dock.bottom() - px(4.),
            dock.bottom() - px(2.),
        ];
        for i in 0..24 {
            let name_sel: &'static str =
                Box::leak(format!("skill-card-name-s-{i:02}").into_boxed_str());
            if let Some(name_rect) = cx.debug_bounds(name_sel) {
                let x_lo = name_rect.left().max(dock.left() + px(2.));
                let x_hi = name_rect.right().min(dock.right() - px(2.));
                if x_lo >= x_hi {
                    continue;
                }
                for y in pad_ys {
                    if y >= name_rect.top() && y <= name_rect.bottom() {
                        let candidate = point((x_lo + x_hi) * 0.5, y);
                        if dock.contains(&candidate)
                            && control_rects.iter().all(|r| !r.contains(&candidate))
                        {
                            return Some((candidate, name_sel));
                        }
                    }
                }
            }
        }
        None
    };
    let mut inline_target = find_inline_target(cx);
    if inline_target.is_none() {
        let results_center = bounds(cx, "central-results").center();
        for _ in 0..8 {
            cx.simulate_event(ScrollEvent {
                position: results_center,
                delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-6.))),
                ..Default::default()
            });
            redraw(cx);
            inline_target = find_inline_target(cx);
            if inline_target.is_some() {
                break;
            }
        }
    }
    let (inline_pt, name_sel) =
        inline_target.expect("an underlying card title link must sit behind dock vertical padding");
    click(cx, inline_pt.x, inline_pt.y);
    assert!(
        modal_ids(cx).is_empty(),
        "clicking dock padding over {name_sel} must not trigger inline link"
    );
    tap(cx, "central-bulk-clear");
    redraw(cx);
    assert!(cx.debug_bounds("central-bulk-dock").is_none());
    assert!(bounds(cx, name_sel).contains(&inline_pt));
    click(cx, inline_pt.x, inline_pt.y);
    redraw(cx);
    assert!(
        modal_ids(cx).iter().any(|id| id == "skill-detail"),
        "positive control: clicking exact same coordinate after dismissing dock must activate {name_sel}"
    );
    press(cx, "escape");
}

#[gpui::test]
fn bulk_dock_ai_suggest_opens_ai_tab_directly_and_categorize_opens_manual_tab(
    cx: &mut TestAppContext,
) {
    let (_dir, _h, cx) = seeded_central(cx, 2);
    tap(cx, "skill-card-select-s-00");
    wait_for(cx, "central-bulk-ai-suggest");

    // Clicking AI suggest opens Categorize drawer directly on the AI tab and loads profile.
    tap(cx, "central-bulk-ai-suggest");
    assert_eq!(modal_ids(cx), ["central-tags"]);
    wait_for(cx, "suggest-tags");
    assert!(
        cx.debug_bounds("tags-apply").is_none(),
        "AI suggest must open directly on AI tab, not Manual tab"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Clicking Categorize still opens directly on the Manual tab.
    tap(cx, "central-bulk-tags");
    assert_eq!(modal_ids(cx), ["central-tags"]);
    wait_for(cx, "tags-apply");
    assert!(
        cx.debug_bounds("suggest-tags").is_none(),
        "Categorize must open on Manual tab"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn active_ai_job_and_non_ai_mutation_enforce_dock_lock_and_progress_before_profile(
    cx: &mut TestAppContext,
) {
    use skillport_core::events::{CoreEvent, EventSink};
    use skillport_core::{db, operations::settings as settings_op};
    use skillport_desktop::models::central::management::Change;
    use skillport_desktop::models::central::progress::{Family, Status};
    use std::sync::{Arc, Mutex};

    struct Collector(Mutex<Vec<CoreEvent>>);
    impl EventSink for Collector {
        fn emit(&self, event: CoreEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let skills_root = dir.path().join("skills");
    let core = CoreState::pending();
    let collector = Arc::new(Collector(Mutex::new(Vec::new())));

    // Bind an isolated loopback TCP listener that holds the AI HTTP call open until released.
    let (accepted_tx, accepted_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let (base_url, _server_task) = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = runtime::spawn(async move {
                if let Ok((_stream, _)) = listener.accept().await {
                    let _ = accepted_tx.send(());
                    let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
                }
            });
            (format!("http://{addr}"), server)
        }))
        .unwrap();

    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn({
            let skills_root = skills_root.clone();
            let base_url = base_url.clone();
            async move {
                let state = test_support::app_state(test_support::mem_pool_single_conn().await);
                for id in ["alpha", "beta"] {
                    test_support::seed_central_skill(
                        &state.db,
                        &skills_root.join(id),
                        id,
                        &format!("Skill {id}"),
                    )
                    .await;
                }
                db::set_setting(&state.db, "ai_provider", "custom")
                    .await
                    .unwrap();
                db::set_setting(&state.db, "ai_model__custom", "test-model")
                    .await
                    .unwrap();
                db::set_setting(
                    &state.db,
                    "ai_custom_base_url__custom",
                    &format!("{base_url}/v1"),
                )
                .await
                .unwrap();
                db::set_setting(&state.db, "ai_protocol__custom", "openai")
                    .await
                    .unwrap();
                settings_op::set_ai_api_key(&state, "sk-test-key".into(), Some("custom".into()))
                    .await
                    .unwrap();
                state
            }
        }))
        .unwrap();
    let pool = state.db.clone();
    assert!(core.install(state));

    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            central_events: Some(collector.clone()),
            ..Default::default()
        },
    );
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.rows.len() == 2)
    });
    wait_for(cx, "skill-card-select-alpha");

    let drain_events = |cx: &mut VisualTestContext| {
        let events: Vec<_> = collector.0.lock().unwrap().drain(..).collect();
        for event in events {
            h.central.update(cx, |m, cx| m.on_progress(&event, cx));
        }
        redraw(cx);
    };

    // Start a real AI tagging job from the direct AI suggest entry.
    tap(cx, "skill-card-select-alpha");
    tap(cx, "skill-card-select-beta");
    tap(cx, "central-bulk-ai-suggest");
    assert_eq!(modal_ids(cx), ["central-tags"]);
    wait_for(cx, "suggest-tags");
    tap(cx, "suggest-tags");

    // Wait until the loopback server receives the in-flight request and Started progress arrives.
    accepted_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("loopback AI server should accept request");
    for _ in 0..100 {
        drain_events(cx);
        if cx.update(|_, cx| {
            let m = h.central.read(cx);
            let j = m.tasks().job(Family::Ai);
            m.mutating() && j.status == Status::Running && j.total == 2
        }) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(cx.update(|_, cx| {
        let m = h.central.read(cx);
        let j = m.tasks().job(Family::Ai);
        m.mutating() && j.status == Status::Running && j.total == 2
    }));

    // Dismiss the Categorize drawer while the AI tagging job keeps running in background.
    press(cx, "escape");
    assert!(
        modal_ids(cx).is_empty(),
        "Categorize drawer must close cleanly while AI tagging runs in background"
    );

    // While Family::Ai holds mutating(): Install / Uninstall / Categorize / Delete stay disabled,
    // while AI suggest stays ENABLED in view/cancel mode (profile deferred while mutating).
    for disabled_id in [
        "central-bulk-install",
        "central-bulk-uninstall",
        "central-bulk-tags",
        "central-bulk-delete",
    ] {
        tap(cx, disabled_id);
        assert!(
            modal_ids(cx).is_empty(),
            "{disabled_id} must stay disabled during active AI job"
        );
    }

    tap(cx, "central-bulk-ai-suggest");
    assert_eq!(
        modal_ids(cx),
        ["central-tags"],
        "AI suggest must stay enabled during active Family::Ai job"
    );
    wait_for(cx, "ai-progress");
    wait_for(cx, "cancel-ai");
    wait_for(cx, "ai-summary");
    wait_for(cx, "ai-items");

    // Manual/Review write tabs stay blocked while mutating() is true.
    tap(cx, "tags-manual");
    assert!(
        cx.debug_bounds("ai-progress").is_some() && cx.debug_bounds("tags-apply").is_none(),
        "manual tab writes must stay blocked while Family::Ai holds mutating()"
    );

    // Clicking Cancel cancels the live AI job.
    tap(cx, "cancel-ai");
    let _ = release_tx.send(());
    for _ in 0..200 {
        drain_events(cx);
        if cx.update(|_, cx| !h.central.read(cx).mutating()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    drain_events(cx);
    assert!(cx.update(|_, cx| !h.central.read(cx).mutating()));
    assert_eq!(
        cx.update(|_, cx| h.central.read(cx).tasks().job(Family::Ai).status),
        Status::Cancelled
    );

    // Once mutating() clears, deferred profile loads and suggest-tags appears alongside summary/items.
    wait_for(cx, "suggest-tags");
    wait_for(cx, "ai-summary");
    wait_for(cx, "ai-items");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Non-AI mutation lock: hold the single SQLite pool connection and trigger a non-AI mutation.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (free_tx, free_rx) = std::sync::mpsc::channel::<()>();
    let _hold_task = runtime::spawn({
        let pool = pool.clone();
        async move {
            let _conn = pool.acquire().await.expect("hold sqlite connection");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || free_rx.recv()).await;
        }
    });
    held_rx.recv().expect("sqlite connection held");

    assert!(h.central.update(cx, |m, cx| {
        m.change(
            Change::Delete(vec![
                skillport_core::services::central_skills::BatchDeleteCentralSkillRequest {
                    skill_id: "nonexistent".into(),
                    remove_agent_ids: vec![],
                    force: false,
                },
            ]),
            "local",
            cx,
        )
    }));
    redraw(cx);
    assert!(cx.update(|_, cx| h.central.read(cx).mutating()));

    // During a non-AI mutation, ALL mutating buttons INCLUDING AI suggest stay disabled.
    for disabled_id in [
        "central-bulk-install",
        "central-bulk-uninstall",
        "central-bulk-tags",
        "central-bulk-ai-suggest",
        "central-bulk-delete",
    ] {
        tap(cx, disabled_id);
        assert!(
            modal_ids(cx).is_empty(),
            "{disabled_id} must stay disabled during non-AI mutation"
        );
    }

    // Clear selection remains enabled even while mutating() is true.
    tap(cx, "central-bulk-clear");
    redraw(cx);
    assert!(cx.debug_bounds("central-bulk-dock").is_none());

    let _ = free_tx.send(());
    settle(cx, |cx| !h.central.read(cx).mutating());

    // Profile load failure case: closing the pool forces profile() to fail, yet Tags::ai()
    // still renders the AI job summary & item list instead of truncating on profile == None.
    cx.foreground_executor()
        .block_test(runtime::spawn({
            let pool = pool.clone();
            async move {
                pool.close().await;
            }
        }))
        .unwrap();
    tap(cx, "skill-card-select-alpha");
    tap(cx, "central-bulk-ai-suggest");
    assert_eq!(modal_ids(cx), ["central-tags"]);
    wait_for(cx, "ai-summary");
    wait_for(cx, "ai-items");
    assert!(
        cx.debug_bounds("suggest-tags").is_none(),
        "failed profile must not render suggest-tags, while keeping AI summary/items visible"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn ai_suggest_failure_after_closing_categorize_drawer_still_pushes_error_toast(
    cx: &mut TestAppContext,
) {
    use skillport_core::{db, operations::settings as settings_op};

    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let skills_root = dir.path().join("skills");
    let core = CoreState::pending();

    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn({
            let skills_root = skills_root.clone();
            async move {
                let state = test_support::app_state(test_support::mem_pool_single_conn().await);
                test_support::seed_central_skill(
                    &state.db,
                    &skills_root.join("alpha"),
                    "alpha",
                    "Skill Alpha",
                )
                .await;
                db::set_setting(&state.db, "ai_provider", "custom")
                    .await
                    .unwrap();
                db::set_setting(&state.db, "ai_model__custom", "test-model")
                    .await
                    .unwrap();
                db::set_setting(
                    &state.db,
                    "ai_custom_base_url__custom",
                    "http://127.0.0.1:1/v1",
                )
                .await
                .unwrap();
                db::set_setting(&state.db, "ai_protocol__custom", "openai")
                    .await
                    .unwrap();
                settings_op::set_ai_api_key(&state, "sk-test-key".into(), Some("custom".into()))
                    .await
                    .unwrap();
                state
            }
        }))
        .unwrap();
    let pool = state.db.clone();
    assert!(core.install(state));

    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            ..Default::default()
        },
    );
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.rows.len() == 1)
    });
    wait_for(cx, "skill-card-select-alpha");
    tap(cx, "skill-card-select-alpha");
    tap(cx, "central-bulk-ai-suggest");
    assert_eq!(modal_ids(cx), ["central-tags"]);
    wait_for(cx, "suggest-tags");

    // Hold the single SQLite connection so `bulk_suggest_in_job` suspends before executing,
    // allowing us to dismiss the Categorize drawer and close the pool to produce a real `Err(IpcError)`.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (free_tx, free_rx) = std::sync::mpsc::channel::<()>();
    let _hold_task = runtime::spawn({
        let pool = pool.clone();
        async move {
            let conn = pool.acquire().await.expect("hold sqlite connection");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || free_rx.recv()).await;
            drop(conn);
        }
    });
    held_rx.recv().expect("sqlite connection held");

    tap(cx, "suggest-tags");
    redraw(cx);
    assert!(cx.update(|_, cx| h.central.read(cx).mutating()));

    // Dismiss the Categorize drawer while the AI tagging task is in flight.
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("toast").is_none());

    // Close the SQLite pool while the connection is still held so `bulk_suggest_in_job`
    // wakes from `acquire()` with `PoolClosed` instead of acquiring after release.
    let close = runtime::spawn({
        let pool = pool.clone();
        async move {
            pool.close().await;
        }
    });
    while !pool.is_closed() {
        std::thread::yield_now();
    }
    let _ = free_tx.send(());
    cx.foreground_executor().block_test(close).unwrap();
    settle(cx, |cx| !h.central.read(cx).mutating());
    wait_for(cx, "toast");
}

/// Leaving the page and coming back drops and restores the toast lift; clearing
/// the selection drops it at once.
#[gpui::test]
fn toast_lift_follows_the_dock_across_navigation_and_clear(cx: &mut TestAppContext) {
    use skillport_desktop::shell::route::Route;
    let (h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");
    cx.update(|window, cx| skillport_desktop::ui::Toast::success("Installed").push(window, cx));
    wait_for(cx, "toast");
    let resting = bounds(cx, "toast");
    let go = |cx: &mut VisualTestContext, route: Route| {
        h.view.update(cx, |shell, cx| shell.navigate(route, cx));
        redraw(cx);
        redraw(cx);
    };

    tap(cx, "skill-card-select-alpha-skill");
    wait_for(cx, "central-bulk-dock");
    redraw(cx);
    let lifted = bounds(cx, "toast");
    assert!(lifted.bottom() <= bounds(cx, "central-bulk-dock").top() + px(0.5));

    go(cx, Route::Dashboard);
    assert_eq!(bounds(cx, "toast"), resting, "leaving resets the lift");
    go(cx, Route::Central);
    wait_for(cx, "central-bulk-dock");
    assert_eq!(bounds(cx, "toast"), lifted, "the dock lifts it again");

    tap(cx, "central-bulk-clear");
    assert!(cx.debug_bounds("central-bulk-dock").is_none());
    assert_eq!(bounds(cx, "toast"), resting, "clearing resets the lift");
}
