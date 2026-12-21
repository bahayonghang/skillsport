//! One process owns the app-data override. No live network provider calls.
mod support;
use gpui::{point, px, size, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::theme::tokens::size as token_size;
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

    // Verify 760x480 minimum viewport clamping with zero overflow, then restore 1200x800.
    cx.simulate_resize(size(px(760.), px(480.)));
    redraw(cx);
    assert_centered_dialog(cx, 760., 480., "Open::Load @ 760x480");
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);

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
