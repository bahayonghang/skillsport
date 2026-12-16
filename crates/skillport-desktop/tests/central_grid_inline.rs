//! Isolated real-Core test for Central Grid inline platform toggles
//! (install / uninstall + shared-root lock guard + Core read-back reconciliation)
//! and quick `+` add-tag with left Facet count refresh.
mod support;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::models::settings::ListPage;
use skillport_desktop::ui::skill_card::Presentation;
use support::shell::{mount_shell_with, settle, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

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
fn inline_platform_toggles_and_quick_tags_reconcile_with_core(cx: &mut TestAppContext) {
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
                let root = if agent.id == "central" || agent.id == "kiro" {
                    // `kiro` shares the Central directory -> reported in `shared_root_agents` (Locked).
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir().join("test-platforms").join(&agent.id)
                };
                test_support::set_agent_dir(db, &agent.id, &root).await;
            }
            test_support::seed_central_skill(
                db,
                &paths::central_skills_dir().join("alpha"),
                "alpha",
                "Fixture skill for inline toggle tests",
            )
            .await;
            state
        }))
        .unwrap();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            ..Default::default()
        },
    );
    h.settings.update(cx, |s, cx| {
        s.set_presentation(ListPage::Central, Presentation::Grid, cx)
    });
    redraw(cx);

    // Verify locked platform (`kiro`) is rendered and clicking it does NOT trigger uninstall.
    tap(cx, "skill-card-platform-alpha-kiro");
    redraw(cx);
    assert!(paths::central_skills_dir().join("alpha/SKILL.md").is_file());
    assert!(
        cx.update(|_, cx| h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| {
                r.skill.id == "alpha" && r.skill.shared_root_agents.iter().any(|id| id == "kiro")
            })
        }))
    );

    // Inline install to `claude-code` -> Core read-back confirms link & disk presence.
    tap(cx, "skill-card-platform-alpha-claude-code");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| {
                r.skill.id == "alpha" && r.skill.linked_agents.iter().any(|id| id == "claude-code")
            })
        })
    });
    assert!(dir
        .path()
        .join("test-platforms/claude-code/alpha/SKILL.md")
        .is_file());

    // Inline uninstall from `claude-code` -> Core read-back removes link, Central copy intact.
    tap(cx, "skill-card-platform-alpha-claude-code");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| {
                r.skill.id == "alpha" && !r.skill.linked_agents.iter().any(|id| id == "claude-code")
            })
        })
    });
    assert!(!dir.path().join("test-platforms/claude-code/alpha").exists());
    assert!(paths::central_skills_dir().join("alpha/SKILL.md").is_file());

    // Quick `+` add-tag button opens tag sheet and refreshes card tags + left Facet counts.
    tap(cx, "central-facets-toggle");
    tap(cx, "skill-card-add-tag-alpha");
    assert_eq!(modal_ids(cx), ["central-tags"]);
    tap(cx, "tag-search");
    cx.simulate_input("workflow");
    tap(cx, "tag-create");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows
                .iter()
                .any(|r| r.skill.id == "alpha" && r.skill.tags.iter().any(|t| t.name == "workflow"))
        })
    });
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    let workflow_id = cx.update(|_, cx| {
        h.central
            .read(cx)
            .library()
            .unwrap()
            .tags
            .iter()
            .find(|t| t.name == "workflow")
            .unwrap()
            .id
            .clone()
    });
    let facet_selector: &'static str =
        Box::leak(format!("central-facet-{workflow_id}").into_boxed_str());
    tap(cx, facet_selector);
    redraw(cx);
    assert!(cx.debug_bounds("skill-card-alpha").is_some());
}
