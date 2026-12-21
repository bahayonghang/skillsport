//! One process owns the app-data override. No GitHub-backed sources.
mod support;
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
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

#[gpui::test]
fn checks_scoped_skills_and_reviews_local_results_without_contacting_a_provider(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::pending();
    let state=cx.foreground_executor().block_test(runtime::spawn(async{
        let state=test_support::app_state(test_support::mem_pool().await);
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
    press(cx, "escape");
    assert_eq!(modal_ids(cx).len(), 1);
    wait(cx, "detail-update");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "skill-card-select-alpha");
    tap(cx, "central-check-updates");
    wait(cx, "update-mode-regular");
    wait(cx, "update-default");
    tap(cx, "update-check");
    wait(cx, "update-unsupported-alpha");
    assert!(cx.debug_bounds("update-unsupported-beta").is_none());
    tap(cx, "preview-reset");
    wait(cx, "reset-beta");
    tap(cx, "cancel-reset");
    assert!(paths::central_skills_dir().join("beta").exists());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "skill-card-select-beta");
    tap(cx, "central-update-center");
    wait(cx, "update-select-beta");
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
    tap(cx, "approve-decisions");
    wait(cx, "update-result");
    press(cx, "escape");
    assert!(paths::central_skills_dir().join("alpha").exists());
    tap(cx, "central-bulk-update");
    wait(cx, "update-select-beta");
    assert!(cx.debug_bounds("update-select-alpha").is_none());
    press(cx, "escape");
    tap(cx, "skill-card-action-beta-1");
    wait(cx, "update-select-beta");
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
            target,
            agent: "fixture".into(),
            review: std::sync::Arc::new(review),
        })
    });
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
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Seed a fresh Central skill bound to a syncable GitHub repository and verify
    // the top-right Check updates CTA reacts live when default update mode toggles
    // between Regular (skills count) and Sync (repositories count), matching
    // Update Center's check flow and empty-result disable guard.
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
    wait(cx, "update-mode-regular");
    assert!(
        cx.debug_bounds("preview-repository").is_none(),
        "Regular default mode must not start in Sync mode"
    );
    tap(cx, "update-default");
    press(cx, "down");
    press(cx, "enter");
    wait(cx, "preview-repository");
    tap(cx, "update-mode-sync");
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
    wait(cx, "preview-repository");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Empty filtered results disable Check updates while keeping Update Center openable.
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
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}
