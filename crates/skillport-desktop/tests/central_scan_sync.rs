//! Separate process for the data directory override. Verifies real disk-backed
//! scanning, Central refresh, PlatformModel::Scanned synchronization, and
//! persistence/isolation across restart without touching user directories.
mod support;

use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, operations::skills, paths, runtime, test_support};
use skillport_desktop::{
    core_state::CoreState,
    models::{central::library::Library, platforms::CorePlatformSource},
};
use support::shell::{mount_shell_with, settle, ShellOptions};
use support::ui::{click, modal_ids, redraw};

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
fn central_refresh_and_platform_scan_sync_disk_skills_and_persist_installs(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let db_path = paths::app_database_path();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn({
            let db_path = db_path.clone();
            async move {
                let pool = db::open_database(&db_path).await.unwrap();
                let state = test_support::app_state(pool);
                let db = &state.db;
                for agent in db::get_all_agents(db).await.unwrap() {
                    let root = if agent.id == "central" {
                        paths::central_skills_dir()
                    } else {
                        paths::app_data_dir().join("test-platforms").join(&agent.id)
                    };
                    test_support::set_agent_dir(db, &agent.id, &root).await;
                }
                test_support::write_skill_md(
                    &paths::central_skills_dir().join("alpha-initial"),
                    "alpha-initial",
                    Some("Initial local skill"),
                );
                test_support::write_skill_md(
                    &paths::app_data_dir().join("test-platforms/claude-code/unrelated-native"),
                    "unrelated-native",
                    Some("Pre-existing unrelated skill"),
                );
                assert!(db::get_all_agents(db)
                    .await
                    .unwrap()
                    .iter()
                    .all(|a| std::path::Path::new(&a.global_skills_dir)
                        .starts_with(paths::app_data_dir())));
                state
            }
        }))
        .unwrap();
    assert!(core.install(state));

    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            platform_source: Some(Arc::new(CorePlatformSource::new(core.clone()))),
            ..Default::default()
        },
    );

    // 1. Initial startup scan populates both Central and sidebar count.
    settle(cx, |cx| {
        h.platforms.read(cx).central_count() == Some(1)
            && h.central
                .read(cx)
                .library()
                .is_some_and(|lib| lib.rows.len() == 1 && lib.rows[0].skill.id == "alpha-initial")
    });

    // 2. Dropping a new skill on disk and clicking Central's Refresh scans disk
    //    and updates both Central list and sidebar count.
    test_support::write_skill_md(
        &paths::central_skills_dir().join("epsilon-live"),
        "epsilon-live",
        Some("Added while app is open"),
    );
    tap(cx, "central-refresh");
    settle(cx, |cx| {
        h.platforms.read(cx).central_count() == Some(2)
            && !h.platforms.read(cx).is_refreshing()
            && h.central.read(cx).library().is_some_and(|lib| {
                lib.rows.len() == 2 && lib.rows.iter().any(|r| r.skill.id == "epsilon-live")
            })
    });

    // 3. A platform rescan (e.g. from a Platform page) emits Scanned and
    //    automatically reloads Central so sidebar and Central never diverge.
    test_support::write_skill_md(
        &paths::central_skills_dir().join("zeta-scanned"),
        "zeta-scanned",
        Some("Discovered by platform rescan"),
    );
    h.platforms.update(cx, |m, cx| m.rescan(cx));
    settle(cx, |cx| {
        h.platforms.read(cx).central_count() == Some(3)
            && !h.platforms.read(cx).is_refreshing()
            && h.central.read(cx).library().is_some_and(|lib| {
                lib.rows.len() == 3 && lib.rows.iter().any(|r| r.skill.id == "zeta-scanned")
            })
    });

    // 4. Install epsilon-live (copy) to claude-code and kiro, then reopen the
    //    on-disk SQLite database to verify persistence and isolated uninstall.
    tap(cx, "skill-card-action-epsilon-live-0");
    tap(cx, "install-copy");
    for tag in ["install-target-codex", "install-target-grok"] {
        if let Some(bounds) = cx.debug_bounds(tag) {
            let p = bounds.center();
            click(cx, p.x, p.y);
        }
    }
    tap(cx, "central-confirm");
    settle(cx, |cx| {
        !h.central.read(cx).mutating()
            && !h.platforms.read(cx).is_refreshing()
            && h.central.read(cx).library().is_some_and(|lib| {
                lib.rows.iter().any(|r| {
                    r.skill.id == "epsilon-live"
                        && r.skill.linked_agents.contains(&"claude-code".to_owned())
                        && r.skill.linked_agents.contains(&"kiro".to_owned())
                })
            })
    });
    assert!(paths::app_data_dir()
        .join("test-platforms/claude-code/epsilon-live/SKILL.md")
        .is_file());
    assert!(paths::app_data_dir()
        .join("test-platforms/kiro/epsilon-live/SKILL.md")
        .is_file());

    // Reopen the SQLite file from disk to verify persisted state survives restart.
    // Re-apply isolated agent roots (open_database re-seeds built-in roots from HOME)
    // and keep test_support's mock secret store so real user paths/credentials are never touched.
    cx.foreground_executor()
        .block_test(runtime::spawn({
            let db_path = db_path.clone();
            async move {
                let pool = db::open_database(&db_path).await.unwrap();
                let state = test_support::app_state(pool);
                for agent in db::get_all_agents(&state.db).await.unwrap() {
                    let root = if agent.id == "central" {
                        paths::central_skills_dir()
                    } else {
                        paths::app_data_dir().join("test-platforms").join(&agent.id)
                    };
                    test_support::set_agent_dir(&state.db, &agent.id, &root).await;
                }
                assert!(db::get_all_agents(&state.db)
                    .await
                    .unwrap()
                    .iter()
                    .all(|a| std::path::Path::new(&a.global_skills_dir)
                        .starts_with(paths::app_data_dir())));
                let lib = Library::load(&state).await.unwrap();
                let eps = lib
                    .rows
                    .iter()
                    .find(|r| r.skill.id == "epsilon-live")
                    .expect("epsilon-live persisted in Central");
                assert!(eps.skill.linked_agents.contains(&"claude-code".to_owned()));
                assert!(eps.skill.linked_agents.contains(&"kiro".to_owned()));
                let claude_rows = skills::get_skills_by_agent(&state, "claude-code".into())
                    .await
                    .unwrap();
                assert!(claude_rows.iter().any(|r| r.id == "epsilon-live"));
                assert!(claude_rows.iter().any(|r| r.id == "unrelated-native"));

                // Uninstall only from claude-code; verify Central, kiro and unrelated-native remain intact.
                skillport_core::operations::linker::uninstall_skill_from_agent(
                    &state,
                    "epsilon-live".into(),
                    "claude-code".into(),
                    None,
                )
                .await
                .unwrap();
                let lib_after = Library::load(&state).await.unwrap();
                let eps_after = lib_after
                    .rows
                    .iter()
                    .find(|r| r.skill.id == "epsilon-live")
                    .unwrap();
                assert!(!eps_after
                    .skill
                    .linked_agents
                    .contains(&"claude-code".to_owned()));
                assert!(eps_after.skill.linked_agents.contains(&"kiro".to_owned()));
            }
        }))
        .unwrap();

    assert!(!paths::app_data_dir()
        .join("test-platforms/claude-code/epsilon-live")
        .exists());
    assert!(paths::app_data_dir()
        .join("test-platforms/claude-code/unrelated-native/SKILL.md")
        .is_file());
    assert!(paths::app_data_dir()
        .join("test-platforms/kiro/epsilon-live/SKILL.md")
        .is_file());
    assert!(paths::central_skills_dir()
        .join("epsilon-live/SKILL.md")
        .is_file());
}
