//! Separate process for the data directory override. Every installation
//! destination is redirected before the first user action.
mod support;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;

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
fn central_transfers_require_confirmation_before_writing(cx: &mut TestAppContext) {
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

    let pool = state.db.clone();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),

            ..Default::default()
        },
    );

    use std::io::Write;
    let path = dir.path().join("demo.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("SKILL.md", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"---\nname: demo\ndescription: Example\n---\nBody")
        .unwrap();
    zip.finish().unwrap();
    tap(cx, "central-add");
    press(cx, "down");
    press(cx, "enter");
    tap(cx, "zip-choose");
    cx.simulate_path_prompt_response(|_| None);
    tap(cx, "zip-choose");
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.multiple);
        Some(vec![path.clone()])
    });
    let snapshots_before_zip = h
        .platform_source
        .snapshots
        .load(std::sync::atomic::Ordering::SeqCst);
    tap(cx, "zip-confirm");
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|l| l.rows.iter().any(|r| r.skill.id == "demo"))
            && h.platform_source
                .snapshots
                .load(std::sync::atomic::Ordering::SeqCst)
                > snapshots_before_zip
    });
    assert!(paths::central_skills_dir().join("demo/SKILL.md").exists());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    let next = dir.path().join("moved");
    std::fs::create_dir(&next).unwrap();
    tap(cx, "central-more");
    for _ in 0..3 {
        press(cx, "down");
    }
    press(cx, "enter");
    tap(cx, "location-pick");
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files);
        Some(vec![next.clone()])
    });
    tap(cx, "location-preview");
    tap(cx, "location-apply");
    assert!(!next.join("demo").exists());
    tap(cx, "location-confirm");
    tap(cx, "location-apply");
    settle(cx, |cx| {
        !h.central.read(cx).mutating() && next.join("demo/SKILL.md").is_file()
    });
    assert!(paths::central_skills_dir().join("demo/SKILL.md").is_file());
    press(cx, "escape");
    tap(cx, "central-more");
    for _ in 0..4 {
        press(cx, "down");
    }
    press(cx, "enter");
    tap(cx, "bundle-save");
    cx.simulate_new_path_selection(|_| None);
    let bundle = dir.path().join("backup.skillport");
    tap(cx, "bundle-save");
    cx.simulate_new_path_selection(|_| Some(bundle.clone()));
    tap(cx, "bundle-saved");
    assert!(bundle.exists());
    std::fs::write(next.join("demo/SKILL.md"), b"retain").unwrap();
    tap(cx, "bundle-import");
    tap(cx, "bundle-pick");
    cx.simulate_path_prompt_response(|_| Some(vec![bundle.clone()]));
    tap(cx, "bundle-apply");
    assert_eq!(
        std::fs::read(next.join("demo/SKILL.md")).unwrap(),
        b"retain"
    );
    tap(cx, "bundle-overwrite");
    let snapshots_before_bundle = h
        .platform_source
        .snapshots
        .load(std::sync::atomic::Ordering::SeqCst);
    tap(cx, "bundle-apply");
    tap(cx, "bundle-receipt");
    settle(cx, |_| {
        h.platform_source
            .snapshots
            .load(std::sync::atomic::Ordering::SeqCst)
            > snapshots_before_bundle
    });
    assert!(std::fs::read_to_string(next.join("demo/SKILL.md"))
        .unwrap()
        .contains("Example"));
    press(cx, "escape");
    redraw(cx);
    let bounds = cx.debug_bounds("skill-card-alpha").unwrap();
    cx.simulate_mouse_move(bounds.center(), None, gpui::Modifiers::default());
    tap(cx, "skill-card-action-alpha-2");
    assert_eq!(modal_ids(cx), ["central-tags"]);
    tap(cx, "tag-search");
    cx.simulate_input("Fixture Category");
    tap(cx, "tag-create");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|l| {
            l.rows.iter().any(|r| {
                r.skill.id == "alpha" && r.skill.tags.iter().any(|t| t.name == "Fixture Category")
            })
        })
    });
    tap(cx, "tag-remove-0");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|l| {
            l.rows
                .iter()
                .any(|r| r.skill.id == "alpha" && r.skill.tags.is_empty())
        })
    });
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let reviews = (0..28)
                .map(|i| db::PendingAiTagReviewInput {
                    tag_id: db::derive_skill_tag_id(&format!("Writing {i}")),
                    confidence: 0.85,
                    reason: "Fixture".to_owned(),
                    proposed_name: Some(format!("Writing {i}")),
                    proposed_description: None,
                })
                .collect::<Vec<_>>();
            db::replace_pending_ai_tag_reviews(&pool, "beta", &reviews)
                .await
                .unwrap();
        }))
        .unwrap();
    tap(cx, "skill-card-select-beta");
    tap(cx, "central-bulk-tags");
    tap(cx, "tags-ai");
    tap(cx, "suggest-tags");
    cx.update(|_, cx| assert!(!h.central.read(cx).mutating()));
    tap(cx, "tags-review");
    for _ in 0..200 {
        redraw(cx);
        if cx.debug_bounds("review-0-0").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(cx.debug_bounds("review-27-0").is_none());
    tap(cx, "review-0-0");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| {
                r.skill.id == "beta" && r.skill.tags.iter().any(|t| t.name.starts_with("Writing "))
            })
        })
    });
    tap(cx, "review-empty");
    tap(cx, "tags-manual");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-add");
    press(cx, "down");
    press(cx, "enter");
    tap(cx, "zip-choose");
    for target in ["wsl-ubuntu", "local"] {
        h.target.update(cx, |m, cx| m.switch(target, cx));
        settle(cx, |cx| h.target.read(cx).state().active().id == target);
    }
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    redraw(cx);
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("zip-confirm").is_none());
}
