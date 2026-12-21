//! One process owns the app-data override. No live network provider calls.
mod support;
use gpui::{
    point, px, size, Bounds, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::i18n::{set_language, Language};
use skillport_desktop::theme;
use skillport_desktop::theme::tokens::size as token_size;
use skillport_desktop::theme::typography::{FontPreference, FontScale};
use skillport_desktop::ui::clamp_dialog_size;
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

fn wait(cx: &mut VisualTestContext, id: &'static str) {
    for _ in 0..240 {
        redraw(cx);
        if cx.debug_bounds(id).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {id}, modals {:?}", modal_ids(cx))
}
fn tap(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let p = cx.debug_bounds(id).unwrap().center();
    click(cx, p.x, p.y)
}

fn assert_centered_dialog(
    cx: &mut VisualTestContext,
    viewport_w: f32,
    viewport_h: f32,
    label: &str,
) {
    wait(cx, "modal-surface");
    wait(cx, "dialog-close");
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let left_margin = surface.origin.x;
    let right_margin = px(viewport_w) - surface.right();
    assert!(
        (left_margin - right_margin).abs() <= px(2.),
        "{label}: expected centered dialog, got left={left_margin:?}, right={right_margin:?}, bounds={surface:?}"
    );
    assert!(
        left_margin > px(4.) && right_margin > px(4.),
        "{label}: centered dialog must not hug right edge like a sheet: {surface:?}"
    );
    assert!(
        surface.origin.y >= token_size::TITLE_BAR,
        "{label}: dialog must stay below title bar: {surface:?}"
    );
    assert!(
        surface.bottom() <= px(viewport_h) + px(1.),
        "{label}: dialog must not overflow viewport bottom {viewport_h}: {surface:?}"
    );
}

fn assert_workbench_dialog_size(
    cx: &mut VisualTestContext,
    viewport_w: f32,
    viewport_h: f32,
    expected_w: f32,
    expected_h: f32,
    label: &str,
) {
    assert_centered_dialog(cx, viewport_w, viewport_h, label);
    let expected = clamp_dialog_size(
        size(px(viewport_w), px(viewport_h)),
        token_size::UPDATE_DIALOG_W,
        Some(token_size::UPDATE_DIALOG_MAX_H),
    );
    assert_eq!(
        expected.width,
        px(expected_w),
        "{label}: shared clamp width"
    );
    assert_eq!(
        expected.height,
        px(expected_h),
        "{label}: shared clamp height"
    );
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    assert!(
        (surface.size.width - expected.width).abs() <= px(1.),
        "{label}: expected width {:?}, got {:?}",
        expected.width,
        surface.size.width
    );
    assert!(
        (surface.size.height - expected.height).abs() <= px(1.),
        "{label}: expected height {:?}, got {:?}",
        expected.height,
        surface.size.height
    );
}

fn assert_inside(outer: Bounds<Pixels>, inner: Bounds<Pixels>, label: &str) {
    assert!(
        inner.origin.x >= outer.origin.x - px(1.)
            && inner.right() <= outer.right() + px(1.)
            && inner.origin.y >= outer.origin.y - px(1.)
            && inner.bottom() <= outer.bottom() + px(1.),
        "{label}: expected {inner:?} inside {outer:?}"
    );
}

fn rects_overlap(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.origin.x < b.right() - px(0.5)
        && a.right() > b.origin.x + px(0.5)
        && a.origin.y < b.bottom() - px(0.5)
        && a.bottom() > b.origin.y + px(0.5)
}

fn multi_digit_regular_review() -> skillport_desktop::views::central::updates::Review {
    use skillport_desktop::views::central::updates::Review;
    let mut review = Review::empty();
    review.data.generated_at = "2026-12-21T10:49:12.618168200+00:00".into();
    for i in 0..128 {
        review.data.updatable.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": format!("upd-{i:03}"),
                    "source_type": "manual",
                    "status": "update_available",
                    "source_path": format!("skills/upd-{i:03}")
                }
            }))
            .unwrap(),
        );
    }
    for i in 0..14 {
        review.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme/repo",
                "sourcePath": format!("skills/add-{i}"),
                "skillId": format!("add-{i}"),
                "skillName": format!("Added {i}"),
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
    }
    for i in 0..11 {
        review.data.remote_missing.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": format!("miss-{i}"),
                    "source_type": "manual",
                    "status": "remote_missing"
                }
            }))
            .unwrap(),
        );
    }
    for i in 0..10 {
        review.data.failed_repositories.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": format!("bad-repo-{i}"),
                "error": "timeout",
                "retry": "retryable"
            }))
            .unwrap(),
        );
    }
    for i in 0..12 {
        review.data.platform_duplicates.push(
            serde_json::from_value(serde_json::json!({
                "agentId": "fixture",
                "skillId": format!("dup-{i}"),
                "skillName": format!("Dup {i}"),
                "writablePaths": [format!("dup-{i}-a")],
                "pluginPaths": []
            }))
            .unwrap(),
        );
    }
    for i in 0..58 {
        review.data.deleted_platform_copies.push(
            serde_json::from_value(serde_json::json!({
                "agentId": "fixture",
                "skillId": format!("left-{i}"),
                "skillName": format!("Left {i}"),
                "writablePaths": [format!("left-{i}-a")]
            }))
            .unwrap(),
        );
    }
    for i in 0..10 {
        review.data.orphans.push(
            serde_json::from_value(serde_json::json!({
                "skillId": format!("orphan-{i}"),
                "brokenPath": format!("/broken/{i}")
            }))
            .unwrap(),
        );
    }
    for i in 0..12 {
        review.data.unsupported.push(
            serde_json::from_value(serde_json::json!({
                "skillId": format!("unsup-{i}"),
                "reasonCode": "unknown_source"
            }))
            .unwrap(),
        );
    }
    review
}

const REGULAR_TAB_SELECTORS: [(&str, &str, &str); 8] = [
    (
        "update-tab-updates",
        "update-tab-updates-label",
        "update-tab-updates-count",
    ),
    (
        "update-tab-added",
        "update-tab-added-label",
        "update-tab-added-count",
    ),
    (
        "update-tab-missing",
        "update-tab-missing-label",
        "update-tab-missing-count",
    ),
    (
        "update-tab-failed",
        "update-tab-failed-label",
        "update-tab-failed-count",
    ),
    (
        "update-tab-duplicates",
        "update-tab-duplicates-label",
        "update-tab-duplicates-count",
    ),
    (
        "update-tab-leftovers",
        "update-tab-leftovers-label",
        "update-tab-leftovers-count",
    ),
    (
        "update-tab-orphans",
        "update-tab-orphans-label",
        "update-tab-orphans-count",
    ),
    (
        "update-tab-unsupported",
        "update-tab-unsupported-label",
        "update-tab-unsupported-count",
    ),
];

fn assert_all_regular_tabs_single_row(cx: &mut VisualTestContext, label: &str) {
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let first = cx
        .debug_bounds(REGULAR_TAB_SELECTORS[0].0)
        .expect(REGULAR_TAB_SELECTORS[0].0);
    let mut prev_right = first.origin.x - px(1.);
    for (tab, _, pill_key) in REGULAR_TAB_SELECTORS {
        let rect = cx
            .debug_bounds(tab)
            .unwrap_or_else(|| panic!("{label}: missing {tab}"));
        let pill = cx
            .debug_bounds(pill_key)
            .unwrap_or_else(|| panic!("{label}: missing {pill_key}"));
        assert_inside(surface, rect, &format!("{label}: {tab} inside surface"));
        assert_inside(rect, pill, &format!("{label}: {pill_key} inside {tab}"));
        assert!(
            (rect.origin.y - first.origin.y).abs() <= px(1.),
            "{label}: {tab} wrapped to another row: first={first:?}, tab={rect:?}"
        );
        assert!(
            (rect.bottom() - first.bottom()).abs() <= px(1.),
            "{label}: {tab} bottom misaligned: first={first:?}, tab={rect:?}"
        );
        assert!(
            rect.origin.x >= prev_right - px(0.5),
            "{label}: {tab} overlaps previous tab: prev_right={prev_right:?}, tab={rect:?}"
        );
        prev_right = rect.right();
    }
}

fn assert_wrapped_tabs_do_not_overlap(cx: &mut VisualTestContext, label: &str) {
    let mut rects = Vec::new();
    for (tab, label_key, pill_key) in REGULAR_TAB_SELECTORS {
        let rect = cx
            .debug_bounds(tab)
            .unwrap_or_else(|| panic!("{label}: missing {tab}"));
        let label_rect = cx
            .debug_bounds(label_key)
            .unwrap_or_else(|| panic!("{label}: missing {label_key}"));
        let pill_rect = cx
            .debug_bounds(pill_key)
            .unwrap_or_else(|| panic!("{label}: missing {pill_key}"));
        assert!(
            !rects_overlap(label_rect, pill_rect),
            "{label}: {tab} label {label_rect:?} overlaps count pill {pill_rect:?}"
        );
        for (other_name, other_rect) in &rects {
            assert!(
                !rects_overlap(rect, *other_rect),
                "{label}: {tab} ({rect:?}) overlaps {other_name} ({other_rect:?})"
            );
        }
        rects.push((tab, rect));
    }
}

fn click_scrim_outside(cx: &mut VisualTestContext) {
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let x = (surface.origin.x * 0.5).max(px(4.));
    let y = token_size::TITLE_BAR + px(12.);
    click(cx, x, y);
}

#[gpui::test]
fn checks_scoped_skills_and_reviews_local_results_without_contacting_a_provider(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::pending();
    let state=cx.foreground_executor().block_test(runtime::spawn(async{
        let state=test_support::app_state(test_support::mem_pool_single_conn().await);
        for agent in db::get_all_agents(&state.db).await.unwrap(){
            let root=if agent.id=="central"{paths::central_skills_dir()}else{paths::app_data_dir().join("platforms").join(&agent.id)};
            test_support::set_agent_dir(&state.db,&agent.id,&root).await;
        }
        for id in ["alpha","beta"]{
            test_support::seed_central_skill(&state.db,&paths::central_skills_dir().join(id),id,"fixture").await;
        }
        let update:db::SkillUpdateState=serde_json::from_value(serde_json::json!({"skill_id":"beta","source_type":"manual","status":"update_available"})).unwrap();
        db::upsert_skill_update_state(&state.db,&update).await.unwrap();
        db::upsert_pending_addition(&state.db,&db::SkillRepositoryPendingAddition{
             repository_id:db::get_local_unknown_repository(&state.db).await.unwrap().id,
             source_path:"skills/beta".into(),skill_id:"beta".into(),skill_name:"Beta".into(),
             conflict_existing_skill_id:Some("beta".into()),resolved_commit_sha:None,snapshot_digest:None,discovered_at:"2026-01-02".into()
        }).await.unwrap();
        let run=db::SkillUpdateInventoryRun{inventory_id:"skills:regular:alpha,beta".into(),scope_kind:"skills".into(),mode:"regular".into(),skill_ids_json:Some(r#"["alpha","beta"]"#.into()),repository_ids_json:None,agent_ids_json:None,cache_policy:"bypass".into(),generated_at:"2026-01-02".into()};
        let entry=|bucket:&str,key:&str,payload:serde_json::Value|->db::SkillUpdateInventoryEntry{
            serde_json::from_value(serde_json::json!({"inventory_id":run.inventory_id,"bucket":bucket,"entity_key":key,"cache_policy":"bypass","cache_hit":false,"generated_at":"2026-01-02","payload_json":payload.to_string()})).unwrap()
        };
        db::replace_skill_update_inventory(&state.db,&run,&[
            entry("updatable","beta",serde_json::json!({"state":{"skill_id":"beta","source_type":"manual","status":"update_available"}})),
            entry("remote_missing","alpha",serde_json::json!({"state":{"skill_id":"alpha","source_type":"manual","status":"remote_missing"}})),
            entry("failed_repository","bad",serde_json::json!({"repositoryId":"bad","error":"","retry":"retryable","errorCode":"github_import.transport_failed","diagnosticCategory":"github_import.archive_timeout"}))
        ]).await.unwrap();
        state
    })).unwrap();
    let pool = state.db.clone();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        use skillport_desktop::models::detail::{DetailServices, SkillKey};
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        );
        skillport_desktop::views::detail::open_drawer(SkillKey::central("beta"), w, cx);
    });
    tap(cx, "detail-update");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "detail Open::Confirm");
    // Open::Confirm must NOT dismiss on backdrop click (explicit confirmation only).
    click_scrim_outside(cx);
    assert_eq!(
        modal_ids(cx).len(),
        2,
        "Open::Confirm must ignore scrim clicks"
    );
    press(cx, "escape");
    assert_eq!(modal_ids(cx).len(), 1);
    wait(cx, "detail-update");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Open::Check before any GitHub repo: Sync card is disabled, Regular card selected,
    // centered dialog closes on scrim click and restores focus back to the Check updates opener.
    tap(cx, "skill-card-select-alpha");
    tap(cx, "central-check-updates");
    wait(cx, "update-mode-regular-selected");
    wait(cx, "update-mode-sync-disabled");
    wait(cx, "update-default");
    assert_centered_dialog(cx, 1200., 800., "Open::Check");
    let modal_focus = cx
        .update(|w, cx| w.focused(cx))
        .expect("open dialog must hold focus");
    let pref_rect = cx.debug_bounds("check-default-preference").unwrap();
    let footer_rect = cx.debug_bounds("check-form-footer").unwrap();
    assert!(
        pref_rect.bottom() <= footer_rect.origin.y + px(1.),
        "default-mode preference row must sit cleanly separated above Start check footer"
    );
    // Clicking disabled Sync card keeps Regular selected.
    tap(cx, "update-mode-sync");
    wait(cx, "update-mode-regular-selected");
    assert!(cx.debug_bounds("preview-repository").is_none());
    // Unlocked Open::Check dismisses on backdrop click and restores focus to the opener button.
    click_scrim_outside(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "unlocked Open::Check must dismiss on backdrop click"
    );
    let restored_opener = cx
        .update(|w, cx| w.focused(cx))
        .expect("scrim dismiss must restore focus to opener");
    assert_ne!(
        restored_opener, modal_focus,
        "restored focus must leave the closed modal"
    );

    // Pressing Enter without clicking proves focus returned to `central-check-updates` itself.
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["central-updates"]);
    wait(cx, "update-mode-regular-selected");
    tap(cx, "update-check");
    wait(cx, "update-unsupported-alpha");
    assert!(cx.debug_bounds("update-unsupported-beta").is_none());
    tap(cx, "preview-reset");
    wait(cx, "reset-beta");
    tap(cx, "cancel-reset");
    assert!(paths::central_skills_dir().join("beta").exists());
    // Close via header close button and verify focus returns to the same opener handle.
    tap(cx, "dialog-close");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(
        cx.update(|w, cx| w.focused(cx)),
        Some(restored_opener),
        "header close button must restore focus back to opener"
    );

    // Open::Load (Update Center): verify centered dialog, all 8 regular bucket tabs
    // (no Skipped), ARIA roving arrow keys + focus tracking, and unlocked backdrop dismiss.
    tap(cx, "skill-card-select-beta");
    tap(cx, "central-update-center");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "Open::Load");
    for regular_tab in [
        "update-tab-updates",
        "update-tab-added",
        "update-tab-missing",
        "update-tab-failed",
        "update-tab-duplicates",
        "update-tab-leftovers",
        "update-tab-orphans",
        "update-tab-unsupported",
    ] {
        assert!(
            cx.debug_bounds(regular_tab).is_some(),
            "regular inventory must expose tab {regular_tab}"
        );
    }
    assert!(
        cx.debug_bounds("update-tab-skipped").is_none(),
        "regular inventory must hide repository-sync-only Skipped tab"
    );
    // Roving keyboard arrow navigation across bucket tabs with live focus tracking.
    tap(cx, "update-tab-updates");
    wait(cx, "update-tab-updates-active");
    wait(cx, "update-tab-updates-focused");
    press(cx, "right");
    wait(cx, "update-tab-added-active");
    wait(cx, "update-tab-added-focused");
    press(cx, "end");
    wait(cx, "update-tab-unsupported-active");
    wait(cx, "update-tab-unsupported-focused");
    press(cx, "home");
    wait(cx, "update-tab-updates-active");
    wait(cx, "update-tab-updates-focused");

    // Verify 760x480, 1024x640, and 1920x1080 workbench clamping, then restore 1200x800.
    for (vw, vh, ew, eh, label) in [
        (760., 480., 728., 408., "Open::Load @ 760x480"),
        (1024., 640., 992., 568., "Open::Load @ 1024x640"),
        (1920., 1080., 1024., 760., "Open::Load @ 1920x1080"),
    ] {
        cx.simulate_resize(size(px(vw), px(vh)));
        redraw(cx);
        assert_workbench_dialog_size(cx, vw, vh, ew, eh, label);
    }
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);

    // UC-01: Fixed surface across bucket switches + list bottom meets action bar top +
    // post-list actions live inside the 64 px action bar.
    let surface_on_updates = cx.debug_bounds("modal-surface").expect("modal-surface");
    let list_on_updates = cx
        .debug_bounds("update-inventory-list")
        .expect("update-inventory-list");
    let action_bar = cx
        .debug_bounds("update-action-bar")
        .expect("update-action-bar");
    assert!(
        (action_bar.size.height - token_size::UPDATE_ACTION_BAR_H).abs() <= px(1.),
        "action bar must use UPDATE_ACTION_BAR_H: {action_bar:?}"
    );
    assert!(
        (list_on_updates.bottom() - action_bar.origin.y).abs() <= px(1.),
        "inventory list bottom ({:?}) must meet action bar top ({:?})",
        list_on_updates.bottom(),
        action_bar.origin.y
    );
    for id in ["toggle-selection", "force-update", "apply-decisions"] {
        let btn = cx
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("missing action bar control {id}"));
        assert_inside(action_bar, btn, id);
    }
    tap(cx, "update-tab-orphans");
    wait(cx, "update-tab-orphans-active");
    let surface_on_orphans = cx.debug_bounds("modal-surface").expect("modal-surface");
    assert_eq!(
        surface_on_orphans, surface_on_updates,
        "switching between populated and empty buckets must keep modal-surface bounds fixed"
    );
    tap(cx, "update-tab-updates");
    wait(cx, "update-tab-updates-active");

    tap(cx, "update-source-0");
    wait(cx, "source-details");
    tap(cx, "done-edit");
    assert!(cx.debug_bounds("force-mirror").is_none());
    tap(cx, "force-update");
    wait(cx, "approve-decisions");
    tap(cx, "cancel-decisions");
    tap(cx, "toggle-selection");
    tap(cx, "update-tab-added");
    wait(cx, "addition-beta");
    tap(cx, "edit-addition-0");
    tap(cx, "choose-rename");
    wait(cx, "rename-field");
    tap(cx, "choose-skip");
    tap(cx, "done-edit");
    tap(cx, "update-tab-missing");
    wait(cx, "update-missing-alpha");
    tap(cx, "update-tab-failed");
    wait(cx, "retry-repository-0");
    tap(cx, "update-tab-missing");
    tap(cx, "update-delete-all");
    tap(cx, "apply-decisions");
    wait(cx, "approve-decisions");
    wait(cx, "delete-review-alpha");
    tap(cx, "cancel-decisions");
    tap(cx, "update-keep-all");
    tap(cx, "apply-decisions");
    wait(cx, "approve-decisions");

    // Deterministic lock_while test: hold the single SQLite pool connection while Apply
    // starts so Center stays locked across scrim click, header close button, and Esc,
    // then release the connection and confirm unlocked scrim click dismisses cleanly.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let hold_pool = pool.clone();
    let _hold_task = runtime::spawn(async move {
        let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
        let _ = held_tx.send(());
        let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
    });
    held_rx.recv().expect("sqlite connection held");

    tap(cx, "approve-decisions");
    tap(cx, "dialog-close");
    assert_eq!(
        modal_ids(cx),
        ["central-updates"],
        "header close button must stay blocked while lock_while is active"
    );
    click_scrim_outside(cx);
    assert_eq!(
        modal_ids(cx),
        ["central-updates"],
        "scrim click must stay blocked while lock_while is active"
    );
    press(cx, "escape");
    assert_eq!(
        modal_ids(cx),
        ["central-updates"],
        "Esc must stay blocked while lock_while is active"
    );

    let _ = release_tx.send(());
    wait(cx, "update-result");
    click_scrim_outside(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "unlocked Open::Load must dismiss on scrim click after commit completes"
    );
    // Confirm header close button and Esc also work cleanly after unlock.
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    tap(cx, "dialog-close");
    assert!(
        modal_ids(cx).is_empty(),
        "header close button must dismiss cleanly after lock_while unlocks"
    );
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    press(cx, "escape");
    assert!(
        modal_ids(cx).is_empty(),
        "Esc must dismiss cleanly after lock_while unlocks"
    );
    assert!(paths::central_skills_dir().join("alpha").exists());

    // Bulk Open::Confirm: centered, blocks scrim click, closes on Esc.
    tap(cx, "central-bulk-update");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "bulk Open::Confirm");
    assert!(cx.debug_bounds("update-select-alpha").is_none());
    click_scrim_outside(cx);
    assert_eq!(modal_ids(cx), ["central-updates"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Single-card Open::Confirm: centered, confirm applies, then Esc closes.
    tap(cx, "skill-card-action-beta-1");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "card Open::Confirm");
    tap(cx, "confirm-update");
    wait(cx, "update-result");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-update-center");
    tap(cx, "preview-reset");
    wait(cx, "reset-alpha");
    tap(cx, "confirm-reset");
    wait(cx, "update-result");
    assert!(!paths::central_skills_dir().join("alpha").exists());
    press(cx, "escape");

    // Open::Scan (Platform cleanup scan): centered dialog, unlocked backdrop dismiss works.
    use skillport_desktop::models::central::updates::Scanned;
    use skillport_desktop::views::central::updates::Review;
    let mut review = Review::empty();
    review.data.deleted_platform_copies.push(
        serde_json::from_value(serde_json::json!({
            "agentId":"fixture","skillId":"a","skillName":"A","writablePaths":["a1","a2"]
        }))
        .unwrap(),
    );
    let target = cx.update(|_, cx| h.central.read(cx).library().unwrap().target.clone());
    h.central.update(cx, |_, cx| {
        cx.emit(Scanned {
            target: target.clone(),
            agent: "fixture".into(),
            review: std::sync::Arc::new(review),
        })
    });
    wait(cx, "edit-cleanup-0");
    assert_centered_dialog(cx, 1200., 800., "Open::Scan");
    tap(cx, "edit-cleanup-0");
    tap(cx, "cleanup-path-0");
    tap(cx, "done-edit");
    tap(cx, "cleanup-all");
    wait(cx, "approve-decisions");
    wait(cx, "cleanup-review-1");
    tap(cx, "cancel-decisions");
    tap(cx, "cleanup-none");
    tap(cx, "apply-decisions");
    assert!(cx.debug_bounds("approve-decisions").is_none());
    tap(cx, "cleanup-select");
    tap(cx, "apply-decisions");
    wait(cx, "approve-decisions");
    click_scrim_outside(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "unlocked Open::Scan must dismiss on scrim click"
    );

    // Repository-sync 4-bucket review: Added / Skipped / Missing / Failed only,
    // scroll position resets on tab change, and Skipped edit flow works end-to-end.
    let mut sync_review = Review::empty();
    sync_review.repository = true;
    for idx in 0..10 {
        sync_review.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme-org/skills-pack",
                "sourcePath": format!("skills/add-{idx}"),
                "skillId": format!("add-{idx}"),
                "skillName": format!("Added Skill {idx}"),
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
    }
    sync_review.skipped.push(
        serde_json::from_value(serde_json::json!({
            "repositoryId": "acme-org/skills-pack",
            "sourcePath": "skills/skipped-one",
            "skillId": "skipped-one",
            "skillName": "Skipped Skill",
            "conflictExistingSkillId": null
        }))
        .unwrap(),
    );
    h.central.update(cx, |_, cx| {
        cx.emit(Scanned {
            target: target.clone(),
            agent: "fixture".into(),
            review: std::sync::Arc::new(sync_review),
        })
    });
    wait(cx, "update-tab-added-active");
    for sync_tab in [
        "update-tab-added",
        "update-tab-skipped",
        "update-tab-missing",
        "update-tab-failed",
    ] {
        assert!(
            cx.debug_bounds(sync_tab).is_some(),
            "repository-sync review must expose {sync_tab}"
        );
    }
    for hidden_tab in [
        "update-tab-updates",
        "update-tab-duplicates",
        "update-tab-leftovers",
        "update-tab-orphans",
        "update-tab-unsupported",
    ] {
        assert!(
            cx.debug_bounds(hidden_tab).is_none(),
            "repository-sync review must hide {hidden_tab}"
        );
    }
    // Verify scroll position resets on tab change.
    wait(cx, "addition-add-0");
    let first_y_before = cx.debug_bounds("addition-add-0").unwrap().origin.y;
    let list_bounds = cx.debug_bounds("update-inventory-list").unwrap();
    cx.simulate_event(ScrollEvent {
        position: list_bounds.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-220.))),
        ..Default::default()
    });
    redraw(cx);
    let scrolled = cx
        .debug_bounds("addition-add-0")
        .is_none_or(|b| b.origin.y < first_y_before);
    assert!(
        scrolled,
        "virtual inventory list must scroll before tab switch"
    );
    tap(cx, "update-tab-added");
    press(cx, "right");
    wait(cx, "update-tab-skipped-active");
    wait(cx, "update-tab-skipped-focused");
    wait(cx, "addition-skipped-one");
    // Exercise Skipped bucket edit regression (choose Reshow -> done).
    tap(cx, "edit-addition-0");
    tap(cx, "choose-reshow");
    tap(cx, "done-edit");
    wait(cx, "addition-skipped-one");
    // Navigate back to Added and confirm scroll reset to item 0 at top.
    tap(cx, "update-tab-skipped");
    press(cx, "left");
    wait(cx, "update-tab-added-active");
    wait(cx, "addition-add-0");
    let first_y_after = cx.debug_bounds("addition-add-0").unwrap().origin.y;
    assert_eq!(
        first_y_after, first_y_before,
        "switching tabs must reset virtual list scroll back to top"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Seed a fresh Central skill bound to a syncable GitHub repository and verify:
    // 1. Both Regular and Sync Radio Cards work with keyboard/mouse;
    // 2. Saving persistent default preference does NOT overwrite the active one-off selection;
    // 3. Reopening the dialog initializes from the new persisted default;
    // 4. Header CTA reacts live and empty-result disable guard holds.
    let pool_for_uc01 = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            test_support::seed_central_skill(
                &pool,
                &paths::central_skills_dir().join("gamma"),
                "gamma",
                "Gamma fixture",
            )
            .await;
            db::assign_github_repository_to_skill(
                &pool,
                "acme-org",
                "skills-pack",
                "main",
                "https://github.com/acme-org/skills-pack",
                "gamma",
                "skills/gamma",
            )
            .await
            .unwrap();
        }))
        .unwrap();
    h.central.update(cx, |m, cx| m.reload(cx));
    support::shell::settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| r.skill.id == "gamma")
                && lib
                    .repositories
                    .iter()
                    .any(|r| r.repository.source_type == "github" && !r.repository.is_unknown)
        })
    });
    wait(cx, "skill-card-gamma");
    redraw(cx);
    redraw(cx);
    let regular_width = cx.debug_bounds("central-check-updates").unwrap().size.width;

    tap(cx, "central-check-updates");
    wait(cx, "update-mode-regular-selected");
    assert!(
        cx.debug_bounds("preview-repository").is_none(),
        "Regular default mode must not start in Sync mode"
    );
    // Explicitly choose Regular Radio Card, then save persistent default = Sync:
    // the active one-off selection must remain Regular (isolated from default preference).
    tap(cx, "update-mode-regular");
    wait(cx, "update-mode-regular-selected");
    tap(cx, "update-default");
    press(cx, "down");
    press(cx, "enter");
    redraw(cx);
    assert!(
        cx.debug_bounds("update-mode-regular-selected").is_some(),
        "changing default-mode preference must not overwrite current manual selection"
    );
    assert!(
        cx.debug_bounds("preview-repository").is_none(),
        "one-off Regular selection must stay Regular after saving Sync default"
    );
    // Switching Radio Card to Sync exposes Sync preview immediately.
    tap(cx, "update-mode-sync");
    wait(cx, "update-mode-sync-selected");
    wait(cx, "preview-repository");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Header button must update live to Sync repo-count label ("Check all repositories (1)"
    // is visibly wider than "Check all (1)") and re-open directly in Sync mode.
    redraw(cx);
    redraw(cx);
    let sync_width = cx.debug_bounds("central-check-updates").unwrap().size.width;
    assert!(
        sync_width > regular_width,
        "Sync mode repo-count CTA must update live: regular={regular_width:?}, sync={sync_width:?}"
    );
    tap(cx, "central-check-updates");
    wait(cx, "update-mode-sync-selected");
    wait(cx, "preview-repository");
    // Manual switch back to Regular stays Regular even if default dropdown is saved again.
    tap(cx, "update-mode-regular");
    wait(cx, "update-mode-regular-selected");
    assert!(cx.debug_bounds("preview-repository").is_none());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Empty filtered results disable Check updates while keeping Update Center openable,
    // and switching Active Target auto-closes an open Update Center dialog.
    tap(cx, "central-search");
    cx.simulate_input("no-such-skill-xyz");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(30));
    wait(cx, "central-no-match");
    tap(cx, "central-check-updates");
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "Check updates must stay disabled on empty filtered results"
    );

    // Clear search and test UC-01 multi-digit 8-tab single-line & 150% wrap, scrolling
    // invariance, and 4+ failure details replacing the inventory list at 760x480.
    tap(cx, "central-search");
    press(cx, "secondary-a backspace");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(30));
    wait(cx, "skill-card-gamma");

    // 1) Multi-digit regular inventory (Updates 128, Leftovers 58, Unsupported 12,
    //    other buckets two digits) injected via Open::Load while holding the DB lock.
    {
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        let review = std::sync::Arc::new(multi_digit_regular_review());
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::{Outcome, Updated};
            cx.emit(Updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(review),
            })));
        });
        let _ = release_tx.send(());
        wait(cx, "update-select-upd-000");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());

        // 1024x640 @ 100% EN & ZH: all 8 bucket tabs and count pills share one row.
        cx.simulate_resize(size(px(1024.), px(640.)));
        redraw(cx);
        assert_workbench_dialog_size(cx, 1024., 640., 992., 568., "multi-digit @ 1024x640 EN");
        assert_all_regular_tabs_single_row(cx, "1024x640 EN 100%");

        // Scrolling inventory list keeps toolbar, bucket tabs, and action bar fixed.
        let toolbar_before = cx.debug_bounds("update-toolbar").expect("update-toolbar");
        let tabs_before = cx
            .debug_bounds("update-bucket-tabs")
            .expect("update-bucket-tabs");
        let action_bar_before = cx
            .debug_bounds("update-action-bar")
            .expect("update-action-bar");
        let list_rect = cx
            .debug_bounds("update-inventory-list")
            .expect("update-inventory-list");
        let first_y_before = cx.debug_bounds("update-select-upd-000").unwrap().origin.y;
        assert!(
            (list_rect.bottom() - action_bar_before.origin.y).abs() <= px(1.),
            "list bottom must meet action bar top on multi-digit fixture"
        );
        cx.simulate_event(ScrollEvent {
            position: list_rect.center(),
            delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-360.))),
            ..Default::default()
        });
        redraw(cx);
        redraw(cx);
        let moved = cx
            .debug_bounds("update-select-upd-000")
            .is_none_or(|b| b.origin.y < first_y_before);
        assert!(moved, "inventory list must scroll internally");
        assert_eq!(
            cx.debug_bounds("update-toolbar").unwrap(),
            toolbar_before,
            "toolbar must stay fixed while list scrolls"
        );
        assert_eq!(
            cx.debug_bounds("update-bucket-tabs").unwrap(),
            tabs_before,
            "bucket tabs must stay fixed while list scrolls"
        );
        assert_eq!(
            cx.debug_bounds("update-action-bar").unwrap(),
            action_bar_before,
            "action bar must stay fixed while list scrolls"
        );

        // Switching buckets with different row counts leaves modal-surface bounds unchanged.
        let surface_before = cx.debug_bounds("modal-surface").unwrap();
        tap(cx, "update-tab-leftovers");
        wait(cx, "update-tab-leftovers-active");
        assert_eq!(cx.debug_bounds("modal-surface").unwrap(), surface_before);
        tap(cx, "update-tab-updates");
        wait(cx, "update-tab-updates-active");
        assert_eq!(cx.debug_bounds("modal-surface").unwrap(), surface_before);

        // ZH @ 100% font scale: still single row.
        set_language(Language::Zh);
        redraw(cx);
        redraw(cx);
        assert_all_regular_tabs_single_row(cx, "1024x640 ZH 100%");

        // 150% font scale (ZH and EN): wrapped tabs never overlap counts or labels.
        cx.update(|_, cx| {
            theme::set_font_preference(
                FontPreference {
                    scale: FontScale::from_percent(150).unwrap(),
                    ..Default::default()
                },
                cx,
            );
        });
        redraw(cx);
        redraw(cx);
        assert_wrapped_tabs_do_not_overlap(cx, "1024x640 ZH 150%");
        set_language(Language::En);
        redraw(cx);
        redraw(cx);
        assert_wrapped_tabs_do_not_overlap(cx, "1024x640 EN 150%");

        // Restore 100% EN and 1200x800.
        cx.update(|_, cx| theme::set_font_preference(FontPreference::default(), cx));
        redraw(cx);
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
    }

    // 2) At least 4 failure records + successfully reloaded inventory: expanding replaces
    //    the inventory list with scrollable failure details reaching the last item,
    //    collapsing restores the list, and 760x480 keeps the action bar reachable.
    {
        let pool_fail = pool_for_uc01.clone();
        cx.foreground_executor()
            .block_test(runtime::spawn(async move {
                for i in 0..5 {
                    let id = format!("fail-skill-{i}");
                    test_support::seed_central_skill(
                        &pool_fail,
                        &paths::central_skills_dir().join(&id),
                        &id,
                        "manual fail fixture",
                    )
                    .await;
                    let state: db::SkillUpdateState = serde_json::from_value(serde_json::json!({
                        "skill_id": id,
                        "source_type": "manual",
                        "status": "update_available"
                    }))
                    .unwrap();
                    db::upsert_skill_update_state(&pool_fail, &state)
                        .await
                        .unwrap();
                }
            }))
            .unwrap();

        h.central.update(cx, |m, cx| m.reload(cx));
        support::shell::settle(cx, |cx| {
            h.central
                .read(cx)
                .library()
                .is_some_and(|lib| lib.rows.iter().any(|r| r.skill.id == "fail-skill-4"))
        });
        let mut skill_ids: Vec<String> = cx.update(|_, cx| {
            h.central
                .read(cx)
                .library()
                .unwrap()
                .rows
                .iter()
                .map(|r| r.skill.id.clone())
                .collect()
        });
        skill_ids.sort();
        skill_ids.dedup();
        let inventory_id = format!("skills:regular:{}", skill_ids.join(","));
        let skill_ids_json = serde_json::to_string(&skill_ids).unwrap();
        let pool_seed = pool_for_uc01.clone();
        cx.foreground_executor()
            .block_test(runtime::spawn(async move {
                let run = db::SkillUpdateInventoryRun {
                    inventory_id: inventory_id.clone(),
                    scope_kind: "skills".into(),
                    mode: "regular".into(),
                    skill_ids_json: Some(skill_ids_json),
                    repository_ids_json: None,
                    agent_ids_json: None,
                    cache_policy: "bypass".into(),
                    generated_at: "2026-12-21T10:49:12Z".into(),
                };
                let mut entries = Vec::new();
                for i in 0..5 {
                    let id = format!("fail-skill-{i}");
                    let payload = serde_json::json!({
                        "state": {
                            "skill_id": id,
                            "source_type": "manual",
                            "status": "update_available"
                        }
                    });
                    let entry: db::SkillUpdateInventoryEntry =
                        serde_json::from_value(serde_json::json!({
                            "inventory_id": run.inventory_id,
                            "bucket": "updatable",
                            "entity_key": id,
                            "cache_policy": "bypass",
                            "cache_hit": false,
                            "generated_at": run.generated_at,
                            "payload_json": payload.to_string()
                        }))
                        .unwrap();
                    entries.push(entry);
                }
                let unknown_repo = db::get_local_unknown_repository(&pool_seed)
                    .await
                    .unwrap()
                    .id;
                for i in 0..5 {
                    db::upsert_pending_addition(
                        &pool_seed,
                        &db::SkillRepositoryPendingAddition {
                            repository_id: unknown_repo.clone(),
                            source_path: format!("../invalid-path-{i}"),
                            skill_id: format!("fail-skill-{i}"),
                            skill_name: format!("Fail Add {i}"),
                            conflict_existing_skill_id: Some(format!("fail-skill-{i}")),
                            resolved_commit_sha: None,
                            snapshot_digest: None,
                            discovered_at: "2026-12-21".into(),
                        },
                    )
                    .await
                    .unwrap();
                }
                db::replace_skill_update_inventory(&pool_seed, &run, &entries)
                    .await
                    .unwrap();
            }))
            .unwrap();

        tap(cx, "central-update-center");
        wait(cx, "update-select-fail-skill-0");
        cx.simulate_resize(size(px(760.), px(480.)));
        redraw(cx);
        tap(cx, "apply-decisions");
        wait(cx, "approve-decisions");
        tap(cx, "approve-decisions");
        wait(cx, "update-result");
        wait(cx, "view-update-errors");
        wait(cx, "update-inventory-list");

        let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
        assert_workbench_dialog_size(cx, 760., 480., 728., 408., "result+inventory @ 760x480");
        let bar_before = cx.debug_bounds("update-action-bar").expect("action bar");
        assert_inside(surface, bar_before, "action bar before expanding errors");

        // Expand failure details: replaces inventory list and scrolls to last item (index 4).
        tap(cx, "view-update-errors");
        wait(cx, "update-errors-list");
        assert!(
            cx.debug_bounds("update-inventory-list").is_none(),
            "expanding failure details must replace the inventory list"
        );
        let bar_expanded = cx.debug_bounds("update-action-bar").expect("action bar");
        assert_inside(surface, bar_expanded, "action bar while errors expanded");
        assert_inside(
            bar_expanded,
            cx.debug_bounds("apply-decisions").expect("apply-decisions"),
            "apply-decisions reachable at 760x480 while errors expanded",
        );
        let err_list = cx.debug_bounds("update-errors-list").expect("errors list");
        for _ in 0..8 {
            if cx.debug_bounds("update-error-4").is_some() {
                break;
            }
            cx.simulate_event(ScrollEvent {
                position: err_list.center(),
                delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-120.))),
                ..Default::default()
            });
            redraw(cx);
            redraw(cx);
        }
        assert!(
            cx.debug_bounds("update-error-4").is_some(),
            "failure details list must scroll to the last failure row"
        );

        // Collapse failure details: restores inventory list cleanly.
        tap(cx, "view-update-errors");
        wait(cx, "update-inventory-list");
        assert!(
            cx.debug_bounds("update-errors-list").is_none(),
            "collapsing failure details must hide the error list"
        );
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
    }

    tap(cx, "central-update-center");
    redraw(cx);
    assert_eq!(modal_ids(cx), ["central-updates"]);
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "switching Active Target must auto-close the open Update Center dialog"
    );
}
