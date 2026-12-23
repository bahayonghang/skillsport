//! Drive observation changes through the mounted Platform route, not a detail model.
use super::*;
use support::shell::Harness;

fn tap(cx: &mut VisualTestContext, id: &'static str) {
    shown(cx, id);
    let p = bounds(cx, id).center();
    click(cx, p.x, p.y);
}

fn rescan(h: &Harness, cx: &mut VisualTestContext) {
    h.platforms.update(cx, |model, cx| model.rescan(cx));
    settle(cx, |cx| !h.platforms.read(cx).is_refreshing());
}

fn wait_stack(cx: &mut VisualTestContext, expected: &[&str]) {
    for _ in 0..400 {
        redraw(cx);
        if modal_ids(cx) == expected {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(modal_ids(cx), expected);
}

#[gpui::test]
fn rescan_reloads_the_same_observation_but_not_a_same_name_replacement(cx: &mut TestAppContext) {
    let _lang = read_english_language();
    let (h, pool, cx) = mount_platform_observation(cx, "follow", "original");
    tap(cx, "skill-card-original");
    shown(cx, "detail-modal-install");
    assert!(cx.debug_bounds("detail-installed-platform-kiro").is_none());

    // A new installation makes the reread distinguishable from keeping stale detail.
    let db = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let path = paths::app_data_dir().join("follow-platforms/kiro/follow");
            test_support::write_skill_md(&path, "follow", Some("installed"));
            db::upsert_skill_installation(
                &db,
                &db::SkillInstallation {
                    skill_id: "follow".into(),
                    agent_id: "kiro".into(),
                    installed_path: path.to_string_lossy().into_owned(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    created_at: "2026-12-22T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();
        }))
        .unwrap();
    rescan(&h, cx);
    shown(cx, "detail-installed-platform-kiro");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    tap(cx, "remove-installed-platform");
    assert_eq!(modal_ids(cx), ["skill-detail", "remove-install"]);

    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let mut row = db::get_agent_skill_observation_by_row_id(&pool, "original")
                .await
                .unwrap()
                .unwrap();
            db::delete_agent_skill_observation(&pool, &row.row_id)
                .await
                .unwrap();
            row.row_id = "replacement".into();
            db::upsert_agent_skill_observation(&pool, &row)
                .await
                .unwrap();
        }))
        .unwrap();
    rescan(&h, cx);
    wait_stack(cx, &[]);
    shown(cx, "skill-card-replacement");
}

#[gpui::test]
fn rescan_rejects_a_reused_row_and_closes_the_note_confirmation(cx: &mut TestAppContext) {
    use skillport_core::cli_api::{CliContext, NoteInput};

    let _lang = read_english_language();
    let (h, pool, cx) = mount_platform_observation(cx, "annotated", "annotated");
    let state = test_support::app_state(pool.clone());
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            CliContext::new(state.db.clone(), state.secrets.clone())
                .set_note(
                    "annotated",
                    NoteInput::Text("Keep this note".into()),
                    "en",
                    None,
                    false,
                    false,
                )
                .await
                .unwrap();
        }))
        .unwrap();
    tap(cx, "skill-card-annotated");
    open_note_confirmation(cx);
    failed_switch_preserves_stack(&h, cx);

    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let mut row = db::get_agent_skill_observation_by_row_id(&pool, "annotated")
                .await
                .unwrap()
                .unwrap();
            row.skill_id = "different-skill".into();
            db::upsert_agent_skill_observation(&pool, &row)
                .await
                .unwrap();
        }))
        .unwrap();
    rescan(&h, cx);
    wait_stack(cx, &[]);
    shown(cx, "skill-card-annotated");
}

#[gpui::test]
fn failed_catalog_rescan_does_not_discard_the_reader(cx: &mut TestAppContext) {
    let _lang = read_english_language();
    let (h, pool, cx) = mount_platform_observation(cx, "offline", "offline-row");
    cx.update(|_, cx| {
        theme::set_appearance(
            Appearance {
                backdrop: Backdrop::Opaque,
                mode: Mode::Light,
            },
            cx,
        )
    });
    cx.simulate_accessibility_activation();
    tap(cx, "skill-card-offline-row");
    shown(cx, "skill-markdown");
    assert!(cx.debug_bounds("skill-card-offline-row").is_some());

    // Force the live catalog query to fail instead of returning an empty result.
    cx.foreground_executor()
        .block_test(runtime::spawn(async move { pool.close().await }))
        .unwrap();
    rescan(&h, cx);
    for _ in 0..400 {
        redraw(cx);
        if cx.debug_bounds("skill-card-offline-row").is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    assert!(tree.contains("platform-error"));
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    assert!(cx.debug_bounds("skill-markdown").is_some());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn collection_choice_can_still_be_submitted_after_the_observation_is_removed(
    cx: &mut TestAppContext,
) {
    let _lang = read_english_language();
    let (h, pool, cx) = mount_platform_observation(cx, "collect", "collect-row");
    let state = test_support::app_state(pool.clone());
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            skillport_core::operations::collections::create_collection(&state, "Keep".into(), None)
                .await
                .unwrap();
        }))
        .unwrap();
    tap(cx, "skill-card-collect-row");
    shown(cx, "detail-inspector");
    let inspector = bounds(cx, "detail-inspector");
    cx.simulate_event(ScrollEvent {
        position: inspector.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-320.))),
        ..Default::default()
    });
    tap(cx, "detail-add-collection");
    tap(cx, "choice-0");
    assert_eq!(modal_ids(cx), ["skill-detail", "collection-picker"]);

    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            db::delete_agent_skill_observation(&pool, "collect-row")
                .await
                .unwrap();
        }))
        .unwrap();
    rescan(&h, cx);
    wait_stack(cx, &["collection-picker"]);
    tap(cx, "picker-submit");
    wait_stack(cx, &[]);
}
