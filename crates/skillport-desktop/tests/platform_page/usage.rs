//! What a platform card says about calls and sources, read from the database.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use skillport_core::{db, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::models::settings::ListPage;
use skillport_desktop::shell::route::Route;
use skillport_desktop::ui::skill_card::Presentation;

use super::fixture::{block, eventually, eventually_eq, DEADLINE};
use super::support::shell::{mount_shell_with, ShellOptions};
use super::support::ui::redraw;
use super::wait;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn call(skill: &str, age: Duration, session: usize) -> db::NewSkillCall {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap() - age;
    db::NewSkillCall {
        skill: skill.into(),
        timestamp_ms: at.as_millis() as i64,
        project: "demo".into(),
        session_id: format!("s{session}"),
        source: "claude".into(),
    }
}

/// `veteran` leads all recorded history, `rookie` the last 30 days, `idle`
/// has no call. `veteran` also has a repository.
async fn seed(root: std::path::PathBuf) -> skillport_core::AppState {
    let state = test_support::app_state(test_support::mem_pool().await);
    let pool = &state.db;
    for agent in db::get_all_agents(pool).await.unwrap() {
        test_support::set_agent_dir(pool, &agent.id, &root.join(&agent.id)).await;
    }
    test_support::seed_central_skill(pool, &root.join("central/veteran"), "veteran", "Veteran")
        .await;
    let repository = db::create_or_update_skill_repository(
        pool,
        None,
        "acme-org/skills-pack",
        "github",
        Some("acme-org"),
        Some("skills-pack"),
        Some("main"),
        None,
        false,
    )
    .await
    .unwrap();
    db::assign_skills_to_repository(pool, &repository.id, &["veteran".into()], None)
        .await
        .unwrap();
    for name in ["idle", "rookie", "veteran"] {
        let folder = root.join("claude-code").join(name);
        db::upsert_agent_skill_observation(
            pool,
            &db::AgentSkillObservation {
                row_id: name.into(),
                agent_id: "claude-code".into(),
                skill_id: name.into(),
                name: name.into(),
                description: Some(name.into()),
                file_path: folder.join("SKILL.md").to_string_lossy().into(),
                dir_path: folder.to_string_lossy().into(),
                source_kind: "user".into(),
                source_root: root.join("claude-code").to_string_lossy().into(),
                link_type: "copy".into(),
                symlink_target: None,
                is_read_only: false,
                scanned_at: "2026-10-01".into(),
                fs_created_at: None,
                fs_updated_at: None,
            },
        )
        .await
        .unwrap();
    }
    let calls: Vec<_> = [
        ("veteran", 1),
        ("veteran", 90),
        ("veteran", 91),
        ("veteran", 92),
        ("rookie", 1),
        ("rookie", 2),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (skill, days))| call(skill, DAY * days, i))
    .collect();
    db::replace_calls_for_target(pool, "local", &calls, &[], &[], 1)
        .await
        .unwrap();
    state
}

/// The accessible name of every usage figure and source on the page.
fn names(cx: &mut VisualTestContext) -> Vec<String> {
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|node| node["aria"]["label"].as_str())
        .map(ToOwned::to_owned)
        .collect()
}

#[gpui::test]
fn list_and_grid_explain_the_order_with_the_same_recorded_calls(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    super::fixture::app_dir();
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::pending();
    let state = block(seed(dir.path().to_path_buf()));
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            patience: DEADLINE,
            ..Default::default()
        },
    );
    h.view.update(cx, |view, cx| {
        view.navigate(Route::Platform("claude-code".into()), cx)
    });
    wait(cx, "skill-card-veteran");
    cx.simulate_accessibility_activation();
    for presentation in Presentation::ALL {
        h.settings.update(cx, |settings, cx| {
            settings.set_presentation(ListPage::Platform, presentation, cx)
        });
        redraw(cx);
        redraw(cx);
        let at = |cx: &mut VisualTestContext, tag: &'static str| {
            wait(cx, tag);
            let origin = cx.debug_bounds(tag).unwrap().origin;
            (origin.y, origin.x)
        };
        eventually!(
            cx,
            [
                at(cx, "skill-card-veteran"),
                at(cx, "skill-card-rookie"),
                at(cx, "skill-card-idle"),
            ]
            .is_sorted(),
            "{presentation:?}: all recorded calls order the page"
        );
        for expected in [
            "Rank 1 in the current list · 4 calls in all recorded history",
            "1 calls in the last 30 days",
            "Rank 2 in the current list · 2 calls in all recorded history",
            "2 calls in the last 30 days",
            "No recorded usage in all recorded history",
            "No calls in the last 30 days",
        ] {
            eventually_eq!(
                cx,
                names(cx).iter().filter(|name| *name == expected).count(),
                1,
                "{presentation:?}: {expected:?}"
            );
        }
        // The repository names the source; without one its category does.
        for (tag, tip) in [
            (
                "skill-card-source-veteran",
                "flat-tooltip:acme-org/skills-pack · Standalone · copy",
            ),
            ("skill-card-source-rookie", "flat-tooltip:Standalone · copy"),
        ] {
            wait(cx, tag);
            let center = cx.debug_bounds(tag).unwrap().center();
            cx.simulate_mouse_move(center, None, Modifiers::default());
            cx.executor().advance_clock(Duration::from_secs(1));
            wait(cx, tip);
            cx.simulate_mouse_move(
                gpui::point(gpui::px(1.), gpui::px(1.)),
                None,
                Modifiers::default(),
            );
            redraw(cx);
        }
    }
}
