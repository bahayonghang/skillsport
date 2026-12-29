//! Separate process for the data directory override. Every installation
//! destination is redirected before the first user action.
mod support;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::events::{CoreEvent, EventSink};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use support::shell::{mount_shell_with, settle, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

// Cancel the first real job synchronously before it can modify files.
// A second preview gets a new job ID and must not inherit the cancellation.
struct CancelFirst {
    registry: skillport_core::services::exclusive_job::ExclusiveJobRegistry,
    started: AtomicBool,
    cancelled: AtomicBool,
}
impl EventSink for CancelFirst {
    fn emit(&self, event: CoreEvent) {
        use skillport_core::services::central_skills::ClearCentralProgressStatus as Status;
        if let CoreEvent::CentralClearProgress(p) = event {
            if p.status == Status::Started && !self.started.swap(true, Ordering::SeqCst) {
                assert!(self.registry.cancel(&p.job_id).unwrap());
            }
            if p.status == Status::Cancelled {
                self.cancelled.store(true, Ordering::SeqCst);
            }
        }
    }
}

fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..200 {
        redraw(cx);
        if let Some(bounds) = cx.debug_bounds(tag) {
            let p = bounds.center();
            click(cx, p.x, p.y);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {tag}, open modals {:?}", modal_ids(cx));
}

#[gpui::test]
fn manage_central_installs_in_an_isolated_library(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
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
                    paths::app_data_dir().join("test-platforms").join(&agent.id)
                };
                test_support::set_agent_dir(db, &agent.id, &root).await;
            }
            for id in ["alpha", "beta"] {
                test_support::seed_central_skill(
                    db,
                    &paths::central_skills_dir().join(id),
                    id,
                    "Fixture",
                )
                .await;
            }
            assert!(db::get_all_agents(db)
                .await
                .unwrap()
                .iter()
                .all(|a| std::path::Path::new(&a.global_skills_dir)
                    .starts_with(paths::app_data_dir())));
            state
        }))
        .unwrap();
    let sink = Arc::new(CancelFirst {
        registry: state.central_clear_jobs.clone(),
        started: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
    });
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            central_events: Some(sink.clone()),
            ..Default::default()
        },
    );
    tap(cx, "skill-card-action-alpha-0");
    tap(cx, "central-manage-platforms");
    assert_eq!(modal_ids(cx), ["central-manage", "central-platforms"]);
    // Central's shared platform drawer keeps its verb title in EN and ZH and
    // does not duplicate Settings' 'Platforms' section heading.
    assert!(cx.debug_bounds("setting-platforms").is_none());
    cx.simulate_accessibility_activation();
    redraw(cx);
    let en_modal_json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree");
    assert!(
        en_modal_json.contains("Manage install targets"),
        "Central modal EN title must remain 'Manage install targets': {en_modal_json}"
    );
    press(cx, "escape");
    cx.update(|_, cx| {
        skillport_desktop::i18n::switch_language(skillport_desktop::i18n::Language::Zh, cx)
    });
    redraw(cx);
    tap(cx, "central-manage-platforms");
    assert!(cx.debug_bounds("setting-platforms").is_none());
    redraw(cx);
    let zh_modal_json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree");
    assert!(
        zh_modal_json.contains("管理安装目标"),
        "Central modal ZH title must remain '管理安装目标': {zh_modal_json}"
    );
    press(cx, "escape");
    cx.update(|_, cx| {
        skillport_desktop::i18n::switch_language(skillport_desktop::i18n::Language::En, cx)
    });
    redraw(cx);
    tap(cx, "central-manage-platforms");
    assert_eq!(modal_ids(cx), ["central-manage", "central-platforms"]);
    // Short viewport: both expanders retain the natural height of their
    // rows. The scroll container must not shrink or overlap the controls.
    cx.simulate_resize(gpui::size(gpui::px(960.), gpui::px(500.)));
    redraw(cx);
    let section = cx.debug_bounds("setting-custom-platforms").unwrap();
    let add = cx.debug_bounds("custom-platform-add").unwrap();
    assert!(
        section.bottom() >= add.bottom(),
        "{section:?} clipped {add:?}"
    );
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    tap(cx, "custom-platform-add");
    assert_eq!(
        modal_ids(cx),
        ["central-manage", "central-platforms", "edit-platform"]
    );
    press(cx, "escape");
    tap(cx, "settings-platform-search");
    cx.simulate_input("codex");
    redraw(cx);
    assert!(cx.debug_bounds("visibility-codex").is_some());
    assert!(cx.debug_bounds("visibility-kiro").is_none());
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["central-manage"]);
    redraw(cx);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "skill-card-action-alpha-0");
    tap(cx, "install-copy");
    tap(cx, "install-target-codex");
    tap(cx, "install-target-kiro");
    tap(cx, "central-confirm");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| {
                r.skill.id == "alpha"
                    && r.skill.uid == "alpha-uid"
                    && r.skill.linked_agents == ["claude-code"]
            })
        })
    });
    assert!(modal_ids(cx).is_empty());

    // Select an entire result set. Re-installing alpha is a skipped success.
    tap(cx, "skill-card-select-alpha");
    tap(cx, "skill-card-select-beta");
    tap(cx, "central-bulk-install");
    tap(cx, "install-copy");
    tap(cx, "install-target-codex");
    tap(cx, "install-target-kiro");
    tap(cx, "central-confirm");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.len() == 2
                && lib
                    .rows
                    .iter()
                    .all(|r| r.skill.linked_agents == ["claude-code"])
        })
    });
    assert!(modal_ids(cx).is_empty());
    tap(cx, "skill-card-select-alpha");
    tap(cx, "skill-card-select-beta");
    tap(cx, "central-bulk-uninstall");
    press(cx, "escape");
    assert!(dir
        .path()
        .join("test-platforms/claude-code/alpha/SKILL.md")
        .is_file());
    tap(cx, "central-bulk-uninstall");
    tap(cx, "central-confirm");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.len() == 2 && lib.rows.iter().all(|r| r.skill.linked_agents.is_empty())
        })
    });
    assert!(!dir.path().join("test-platforms/claude-code/alpha").exists());
    assert!(paths::central_skills_dir().join("alpha/SKILL.md").is_file());

    // A cancelled preview leaves both copies alone. Normal single delete
    // leaves an independent platform copy unless the user opts in.
    tap(cx, "skill-card-action-alpha-0");
    tap(cx, "install-copy");
    tap(cx, "install-target-codex");
    tap(cx, "install-target-kiro");
    tap(cx, "central-confirm");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows
                .iter()
                .any(|r| r.skill.id == "alpha" && !r.skill.linked_agents.is_empty())
        })
    });
    tap(cx, "skill-card-select-alpha");
    tap(cx, "skill-card-action-alpha-3");
    tap(cx, "remove-copy-claude-code");
    press(cx, "escape");
    assert!(paths::central_skills_dir().join("alpha/SKILL.md").is_file());
    tap(cx, "central-bulk-delete");
    tap(cx, "remove-copy-claude-code");
    tap(cx, "remove-copy-claude-code");
    tap(cx, "central-confirm");
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.rows.len() == 1 && lib.rows[0].skill.id == "beta")
    });
    assert!(dir
        .path()
        .join("test-platforms/claude-code/alpha/SKILL.md")
        .is_file());

    // The palette only previews. Confirmation begins on Cancel, and an
    // incomplete phrase can never start the operation.
    for i in 0..28 {
        std::fs::create_dir(paths::central_skills_dir().join(format!("untracked-{i:02}"))).unwrap();
    }
    tap(cx, "central-search");
    press(cx, "ctrl-k");
    redraw(cx);
    cx.simulate_input("clear central");
    redraw(cx);
    assert!(cx.update(|w, cx| h
        .view
        .read(cx)
        .palette(w, cx)
        .unwrap()
        .read(cx)
        .highlighted()
        .unwrap()
        .key
        .contains("clear-central")));
    press(cx, "enter");
    tap(cx, "clear-backup");
    tap(cx, "bundle-save");
    cx.simulate_new_path_selection(|_| None);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-search");
    press(cx, "ctrl-k");
    redraw(cx);
    cx.simulate_input("clear central");
    redraw(cx);
    press(cx, "enter");
    tap(cx, "clear-details");
    let first = cx
        .debug_bounds("clear-path-0")
        .expect("first untracked path");
    assert!(cx.debug_bounds("clear-path-27").is_none());
    cx.simulate_event(gpui::ScrollEvent {
        position: first.center(),
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -100.)),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    assert!(
        cx.debug_bounds("clear-path-27").is_some(),
        "cannot review final untracked path after scrolling"
    );
    tap(cx, "clear-phrase");
    cx.simulate_input("clear");
    tap(cx, "clear-confirm");
    assert!(!modal_ids(cx).is_empty());
    assert!(paths::central_skills_dir().join("beta/SKILL.md").is_file());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-search");
    press(cx, "ctrl-k");
    redraw(cx);
    cx.simulate_input("clear central");
    redraw(cx);
    assert!(cx.update(|w, cx| h
        .view
        .read(cx)
        .palette(w, cx)
        .unwrap()
        .read(cx)
        .highlighted()
        .unwrap()
        .key
        .contains("clear-central")));
    press(cx, "enter");
    tap(cx, "clear-phrase");
    cx.simulate_input(" CLEAR CENTRAL ");
    tap(cx, "clear-confirm");
    tap(cx, "clear-repreview");
    assert!(sink.cancelled.load(Ordering::SeqCst));
    assert!(paths::central_skills_dir().join("beta/SKILL.md").is_file());
    tap(cx, "clear-phrase");
    tap(cx, "clear-confirm");
    assert!(paths::central_skills_dir().join("beta/SKILL.md").is_file());
    tap(cx, "clear-phrase");
    cx.simulate_input("clear central");
    tap(cx, "clear-confirm");
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.rows.is_empty())
    });
    assert!(modal_ids(cx).is_empty());
    assert!(!paths::central_skills_dir().join("beta").exists());
    assert!(dir
        .path()
        .join("test-platforms/claude-code/alpha/SKILL.md")
        .is_file());
    tap(cx, "central-check-residue");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    tap(cx, "central-more");
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["central-tasks"]);
    use skillport_core::services::central_updates::CentralSkillUpdateProgressPayload;
    let update = |status: &str| {
        CoreEvent::SkillUpdateProgress(CentralSkillUpdateProgressPayload {
            job_id: "fixture-job".into(),
            phase: "checking".into(),
            status: status.into(),
            total: 2,
            completed: 1,
            succeeded: 1,
            failed: 0,
            skipped: 0,
            skill_id: None,
            skill_name: None,
            error: None,
        })
    };
    h.central
        .update(cx, |m, cx| m.on_progress(&update("started"), cx));
    tap(cx, "task-cancel-update");
    h.central
        .update(cx, |m, cx| m.on_progress(&update("cancelled"), cx));
    redraw(cx);
    assert!(cx.debug_bounds("task-cancel-update").is_none());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    tap(cx, "central-check-residue");
    assert_eq!(modal_ids(cx), ["clear-central"]);
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(modal_ids(cx).is_empty());
}
