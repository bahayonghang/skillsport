//! Platform actions use an in-memory database, fake secrets and redirected roots.
#[path = "platform_page/classes.rs"]
mod classes;
#[path = "platform_page/fixture.rs"]
mod fixture;
#[path = "platform_page/menus.rs"]
mod menus;
#[path = "platform_page/presentation.rs"]
mod presentation;
mod support;
#[path = "platform_page/usage.rs"]
mod usage;
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::{
    core_state::CoreState, models::detail::DetailServices, shell::route::Route,
};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

fn wait(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..200 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {tag}, open modals {:?}", modal_ids(cx));
}
fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait(cx, tag);
    let p = cx.debug_bounds(tag).unwrap().center();
    click(cx, p.x, p.y);
}

/// The skills that this page can change, and those from plugins.
const MANAGEABLE: &str = "platform-tabs-0";
const PLUGINS: &str = "platform-tabs-1";

/// Choose an item of a menu on the page.
fn choose(cx: &mut VisualTestContext, menu: &'static str, item: &'static str) {
    tap(cx, menu);
    tap(cx, item);
}

#[gpui::test]
fn platform_cards_use_live_observations_and_source_specific_details(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = fixture::app_dir();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            let db = &state.db;
            for agent in db::get_all_agents(db).await.unwrap() {
                let root = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir().join(&agent.id)
                };
                test_support::set_agent_dir(db, &agent.id, &root).await;
            }
            // One deliberately invalid user key exercises partial failure
            // without making the sibling with the same skill id ambiguous.
            for (kind, folder_name) in
                [("user", "shared"), ("plugin", "shared"), ("user", "second")]
            {
                let root = paths::app_data_dir().join(if kind == "user" {
                    "claude-code"
                } else {
                    "plugins/cache/org/demo"
                });
                let folder = root.join(folder_name);
                let file =
                    test_support::write_skill_md(&folder, "shared", Some(kind)).join("SKILL.md");
                db::upsert_agent_skill_observation(
                    db,
                    &db::AgentSkillObservation {
                        row_id: if folder_name == "second" {
                            format!("claude-code::{}", folder.display())
                        } else {
                            kind.into()
                        },
                        agent_id: "claude-code".into(),
                        skill_id: "shared".into(),
                        name: "shared".into(),
                        description: Some(kind.into()),
                        file_path: file.to_string_lossy().into(),
                        dir_path: folder.to_string_lossy().into(),
                        source_kind: kind.into(),
                        source_root: root.to_string_lossy().into(),
                        link_type: "copy".into(),
                        symlink_target: None,
                        is_read_only: kind == "plugin",
                        scanned_at: "2026-10-01".into(),
                        fs_created_at: None,
                        fs_updated_at: None,
                    },
                )
                .await
                .unwrap();
            }
            test_support::seed_central_skill(
                db,
                &paths::central_skills_dir().join("shared"),
                "shared",
                "Central fixture",
            )
            .await;
            state
        }))
        .unwrap();
    let db = state.db.clone();
    assert!(core.install(state));
    let lookup = core.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            use skillport_desktop::models::detail::{load_detail, SkillKey};
            let key = SkillKey::platform("shared", "claude-code", "plugin");
            let detail = load_detail(&lookup, &key).await.unwrap();
            assert!(detail.skill.is_read_only);
            assert_eq!(detail.key, key);
        }))
        .unwrap();
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    cx.update(|_, cx| {
        DetailServices::install(
            core.clone(),
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });
    h.view.update(cx, |v, cx| {
        v.navigate(Route::Platform("claude-code".into()), cx)
    });
    wait(cx, "skill-card-user");
    assert!(cx.debug_bounds("skill-card-plugin").is_none());
    tap(cx, PLUGINS);
    wait(cx, "skill-card-plugin");
    assert!(cx.debug_bounds("skill-card-select-plugin").is_none());
    assert!(cx.debug_bounds("skill-card-action-plugin-0").is_none());
    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
    redraw(cx);
    for tag in ["skill-card-name-plugin", "skill-card-source-plugin"] {
        let bounds = cx
            .debug_bounds(tag)
            .unwrap_or_else(|| panic!("missing {tag}"));
        assert!(bounds.size.width > gpui::px(40.), "{tag}: {bounds:?}");
    }
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    redraw(cx);
    tap(cx, "skill-card-plugin");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    wait(cx, "skill-tabs");
    assert!(
        cx.debug_bounds("detail-modal-install").is_none(),
        "read-only plugin skill opened from Platform page must hide header install button"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, MANAGEABLE);
    // Non-read-only Central-backed skill opened from Platform page shows enabled header install button.
    tap(cx, "skill-card-user");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    wait(cx, "skill-tabs");
    wait(cx, "detail-modal-install");
    tap(cx, "detail-modal-install");
    wait(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    press(cx, "enter");
    wait(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    press(cx, "escape");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, PLUGINS);
    tap(cx, "skill-card-plugin");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    wait(cx, "skill-tabs");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    wait(cx, "skill-tabs");
    let detail_surface = cx.debug_bounds("modal-surface").unwrap();
    let detail_header = cx.debug_bounds("detail-modal-header").unwrap();
    assert!(
        (detail_header.origin.y - detail_surface.origin.y).abs() <= gpui::px(2.),
        "platform detail modal must have a single merged header"
    );
    assert!(
        (detail_surface.origin.x - (gpui::px(1200.) - detail_surface.right())).abs()
            <= gpui::px(2.),
        "platform detail modal must be centered: {detail_surface:?}"
    );
    press(cx, "escape");
    tap(cx, MANAGEABLE);
    wait(cx, "skill-card-select-user");
    tap(cx, "skill-card-select-user");
    wait(cx, "skill-card-bar-user");
    // No result in the open tab: the search leads to the plugin skill.
    tap(cx, "platform-search");
    cx.simulate_keystrokes("p l u g i n");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    wait(cx, "platform-clear");
    assert!(cx.debug_bounds("skill-card-plugin").is_none());
    tap(cx, "platform-clear");
    wait(cx, "skill-card-user");
    assert!(cx.debug_bounds("skill-card-bar-user").is_none());
    tap(cx, "platform-search");
    cx.simulate_keystrokes("p l u g i n");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    tap(cx, "platform-empty-other-tab");
    wait(cx, "skill-card-plugin");
    for _ in 0..50 {
        redraw(cx);
        if cx.debug_bounds("skill-card-user").is_none() {
            break;
        }
    }
    assert!(cx.debug_bounds("skill-card-user").is_none());
    tap(cx, "platform-refresh");
    wait(cx, "skill-card-plugin");
    assert!(cx.debug_bounds("skill-card-user").is_none());
    tap(cx, "platform-search");
    press(cx, "secondary-a backspace");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    tap(cx, MANAGEABLE);
    wait(cx, "skill-card-user");
    tap(cx, "platform-group");
    press(cx, "down enter");
    wait(cx, "skill-group-local");
    choose(cx, "platform-select", "menu-item-select-results");
    wait(cx, "skill-card-bar-user");
    assert!(cx.debug_bounds("skill-card-bar-plugin").is_none());
    tap(cx, "platform-bulk-install");
    tap(cx, "install-copy");
    tap(cx, "install-target-codex");
    tap(cx, "central-confirm");
    support::shell::settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| {
                r.skill.id == "shared" && r.skill.linked_agents.contains(&"kiro".to_owned())
            })
        })
    });
    assert!(modal_ids(cx).is_empty());
    assert!(dir.path().join("kiro/shared/SKILL.md").is_file());
    assert!(!dir.path().join("codex/shared").exists());
    assert!(
        std::fs::read_to_string(dir.path().join("claude-code/shared/SKILL.md"))
            .unwrap()
            .contains("user")
    );
    wait(cx, "skill-card-user");
    choose(cx, "platform-select", "menu-item-select-universal");
    wait(cx, "skill-card-bar-user");
    assert!(cx.debug_bounds("skill-card-bar-plugin").is_none());
    tap(cx, "skill-card-action-user-0");
    wait(cx, "central-confirm");
    press(cx, "escape");
    tap(cx, "platform-bulk-uninstall");
    wait(cx, "central-confirm");
    wait(cx, "platform-removal-0");
    wait(cx, "platform-removal-1");
    assert!(cx.debug_bounds("platform-removal-2").is_none());
    press(cx, "escape");
    let second = dir.path().join("claude-code/second");
    assert!(second.is_dir());
    tap(cx, "platform-bulk-uninstall");
    tap(cx, "central-confirm");
    support::shell::settle(cx, |cx| !second.exists() && !h.central.read(cx).mutating());
    press(cx, "escape");
    wait(cx, "skill-card-bar-user");
    let removed =
        Box::leak(format!("skill-card-claude-code::{}", second.display()).into_boxed_str());
    for _ in 0..200 {
        redraw(cx);
        if cx.debug_bounds(removed).is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(cx.debug_bounds(removed).is_none());
    assert!(dir.path().join("claude-code/shared/SKILL.md").is_file());
    assert!(dir
        .path()
        .join("plugins/cache/org/demo/shared/SKILL.md")
        .is_file());
    assert!(paths::central_skills_dir()
        .join("shared/SKILL.md")
        .is_file());
    choose(cx, "platform-cleanup", "menu-item-removed");
    wait(cx, "platform-no-removed");
    assert!(modal_ids(cx).is_empty());
    // Let earlier transfer/delete success toasts expire so the bottom-right toast stack
    // does not occlude the pinned bottom-right action bar of the fixed-height dialog.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(5));
    redraw(cx);
    choose(cx, "platform-cleanup", "menu-item-duplicates");
    wait(cx, "update-tab-duplicates");
    tap(cx, "edit-cleanup-0");
    wait(cx, "cleanup-path-0");
    tap(cx, "done-edit");
    tap(cx, "apply-decisions");
    wait(cx, "cleanup-review-0");
    tap(cx, "cancel-decisions");
    assert!(dir.path().join("claude-code/shared/SKILL.md").is_file());
    assert!(dir
        .path()
        .join("plugins/cache/org/demo/shared/SKILL.md")
        .is_file());
    press(cx, "escape");
    assert!(
        modal_ids(cx).is_empty(),
        "cleanup review must not trap focus"
    );
    tap(cx, PLUGINS);
    tap(cx, "skill-card-plugin");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    wait(cx, "skill-tabs");
    let (db, plugin) = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let plugin = db::get_agent_skill_observation_by_row_id(&db, "plugin")
                .await
                .unwrap()
                .unwrap();
            db::delete_agent_skill_observation(&db, "plugin")
                .await
                .unwrap();
            (db, plugin)
        }))
        .unwrap();
    h.platforms.update(cx, |model, cx| model.rescan(cx));
    support::shell::settle(cx, |cx| !h.platforms.read(cx).is_refreshing());
    // The catalog and card projection finish after the platform snapshot.
    // Under Mica even a live card is hidden while detail is open.
    for _ in 0..400 {
        redraw(cx);
        if modal_ids(cx).is_empty()
            && cx.debug_bounds("skill-card-user").is_some()
            && cx.debug_bounds("skill-card-plugin").is_none()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(cx.debug_bounds("skill-card-plugin").is_none());
    assert!(
        modal_ids(cx).is_empty(),
        "removed observation left the drawer open"
    );
    wait(cx, "skill-card-user");
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            db::upsert_agent_skill_observation(&db, &plugin)
                .await
                .unwrap();
        }))
        .unwrap();
    choose(cx, "platform-cleanup", "menu-item-duplicates");
    wait(cx, "edit-cleanup-0");
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("skill-card-user").is_none());
}
