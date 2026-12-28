use super::*;
use skillport_core::services::github_import::GitHubRepoRef;
use std::os::windows::fs::OpenOptionsExt;

const NEW: &[u8] = b"---\nname: gamma\ndescription: Verified\n---\nupdated";

const OTHER: &[u8] = b"---\nname: zeta\ndescription: Other\n---\ntracked";

fn hold(id: &str) -> std::fs::File {
    let child = paths::central_skills_dir().join(id).join("scripts");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(0x02000000)
        .share_mode(7)
        .open(child)
        .unwrap()
}

pub(crate) fn check(cx: &mut VisualTestContext, h: &Harness, core: CoreState) {
    cx.simulate_accessibility_activation();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move { core.get().await.unwrap() }))
        .unwrap();
    let repo = GitHubRepoRef {
        owner: "acme-org".into(),
        repo: "skills-pack".into(),
        branch: "main".into(),
        normalized_url: "https://github.com/acme-org/skills-pack".into(),
    };
    state.central_update_snapshots.set_fixture_upstream(
        repo.clone(),
        "a".repeat(40),
        [
            ("skills/gamma/SKILL.md".into(), NEW.to_vec()),
            ("skills/zeta/SKILL.md".into(), OTHER.to_vec()),
        ]
        .into(),
    );
    let db = state.db.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            test_support::seed_central_skill(
                &db,
                &paths::central_skills_dir().join("zeta"),
                "zeta",
                "Zeta fixture",
            )
            .await;
            db::assign_github_repository_to_skill(
                &db,
                "acme-org",
                "skills-pack",
                "main",
                "https://github.com/acme-org/skills-pack",
                "zeta",
                "skills/zeta",
            )
            .await
            .unwrap();
        }))
        .unwrap();
    h.central.update(cx, |m, cx| m.reload(cx));
    wait(cx, "skill-card-select-zeta");
    let dir = paths::central_skills_dir().join("gamma");
    let other = paths::central_skills_dir().join("zeta/SKILL.md");
    let other_handle = hold("zeta");
    let handle = hold("gamma");
    cx.simulate_resize(size(px(1568.), px(936.)));
    redraw(cx);
    tap(cx, "skill-card-select-gamma");
    tap(cx, "skill-card-select-zeta");
    tap(cx, "central-check-updates");
    tap(cx, "update-mode-regular");
    tap(cx, "update-check");
    wait(cx, "update-select-gamma");
    tap(cx, "apply-decisions");
    tap(cx, "approve-decisions");
    wait(cx, "write-failure-0");
    assert_ne!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEW);
    let request = cx.update(|_, cx| h.central.read(cx).update_request());
    tap(cx, "retry-write-0");
    settle(cx, |cx| !h.central.read(cx).mutating());
    wait(cx, "write-failure-0");
    assert_eq!(
        cx.update(|_, cx| h.central.read(cx).update_request()),
        request + 1
    );
    assert!(accessible_nodes(cx, "write-failure-0")[0]
        .0
        .contains("to backup"));
    assert_eq!(
        accessible_nodes(cx, "update-write-summary")[0].0,
        "Update failed · Succeeded 0 · Failed 1 · Skipped 0 · Earlier unresolved: 1"
    );
    assert_ne!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEW);
    assert!(cx.debug_bounds("view-holders-0").is_some());
    drop(handle);
    tap(cx, "view-write-result-0");
    tap(cx, "retry-select-0");
    tap(cx, "retry-selected");
    settle(cx, |cx| !h.central.read(cx).mutating());
    redraw(cx);
    assert_eq!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEW);
    assert_eq!(
        accessible_nodes(cx, "update-write-summary")[0].0,
        "Update complete · Succeeded 1 · Failed 0 · Skipped 0 · Earlier unresolved: 1"
    );
    assert_ne!(std::fs::read(&other).unwrap(), OTHER);
    tap(cx, "view-update-errors");
    assert!(accessible_nodes(cx, "update-error-0")[0].0.contains("zeta"));
    drop(other_handle);
    tap(cx, "retry-write-0");
    settle(cx, |cx| !h.central.read(cx).mutating());
    redraw(cx);
    assert_eq!(std::fs::read(&other).unwrap(), OTHER);
    assert!(cx.debug_bounds("retry-write-0").is_none());
    close(cx);
    tap(cx, "skill-card-select-zeta");
    const NEXT: &[u8] = b"---\nname: gamma\ndescription: Checked again\n---\nchanged";
    state.central_update_snapshots.set_fixture_upstream(
        repo.clone(),
        "b".repeat(40),
        [("skills/gamma/SKILL.md".into(), NEXT.to_vec())].into(),
    );
    let scripts = dir.join("scripts");
    std::fs::create_dir_all(&scripts).unwrap();
    let holder = holders::open_folder(&scripts);
    tap(cx, "central-check-updates");
    tap(cx, "update-mode-regular");
    tap(cx, "update-check");
    wait(cx, "update-select-gamma");
    tap(cx, "force-update");
    tap(cx, "approve-decisions");
    wait(cx, "write-failure-0");
    let request = cx.update(|_, cx| h.central.read(cx).update_request());
    cx.simulate_resize(size(px(760.), px(480.)));
    set_font_percent(cx, 150);
    for language in [Language::Zh, Language::En] {
        switch_text_language(cx, language);
        let body = cx.debug_bounds("center-body").unwrap();
        wheel(cx, body, -10000.);
        let action = cx.debug_bounds("retry-write-0").unwrap();
        let view = cx.debug_bounds("view-write-result-0").unwrap();
        let reason = cx.debug_bounds("write-failure-0").unwrap();
        assert_inside(body, action, "small retry button");
        assert_inside(body, view, "small results button");
        assert!(!rects_overlap(action, reason) && !rects_overlap(action, view));
        tap(cx, "retry-write-0");
        assert_centered_dialog(cx, 760., 480., "small retry");
        assert_eq!(modal_ids(cx), ["central-updates", "retry-overwrite"]);
        press(cx, "escape");
        assert_eq!(
            cx.update(|_, cx| h.central.read(cx).update_request()),
            request
        );
        assert_eq!(cx.debug_bounds("retry-write-0"), Some(action));
    }
    set_font_percent(cx, 100);
    cx.simulate_resize(size(px(1568.), px(936.)));
    redraw(cx);
    tap(cx, "view-holders-0");
    wait(cx, "holder-entry-0");
    let observed = accessible_nodes(cx, "holder-entry-0");
    assert!(observed
        .iter()
        .any(|(label, _)| label.contains(&holder.id().to_string())));
    tap(cx, "retry-write-0");
    redraw(cx);
    assert_eq!(modal_ids(cx), ["central-updates", "retry-overwrite"]);
    assert_centered_dialog(cx, 1568., 936., "retry overwrite");
    let target = cx.update(|_, cx| h.central.read(cx).library().unwrap().target.clone());
    h.central.update(cx, |_, cx| {
        cx.emit(skillport_desktop::models::central::updates::Scanned {
            target,
            agent: "fixture".into(),
            review: std::sync::Arc::new(skillport_desktop::views::central::updates::Review::empty()),
        });
    });
    redraw(cx);
    assert_eq!(modal_ids(cx), ["central-updates", "retry-overwrite"]);
    assert!(cx.debug_bounds("holder-entry-0").is_none());
    cx.simulate_resize(size(px(1024.), px(640.)));
    redraw(cx);
    assert!(accessible_nodes(cx, "holder-entry-0").is_empty());
    assert_eq!(
        accessible_nodes(cx, "confirm-retry-overwrite")[0].0,
        "Confirm retry"
    );
    press(cx, "escape");
    wait(cx, "write-failure-0");
    assert_eq!(modal_ids(cx), ["central-updates"]);
    assert_eq!(
        cx.update(|_, cx| h.central.read(cx).update_request()),
        request
    );
    assert_eq!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEW);
    cx.simulate_resize(size(px(1568.), px(936.)));
    redraw(cx);
    wait(cx, "holder-entry-0");
    holders::release(holder);
    tap(cx, "recheck-holders");
    wait(cx, "holders-empty");
    tap(cx, "retry-write-0");
    press(cx, "shift-tab enter");
    settle(cx, |cx| !h.central.read(cx).mutating());
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| h.central.read(cx).update_request()),
        request + 1
    );
    assert_eq!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEXT);
    assert!(cx.debug_bounds("recheck-holders").is_none());
    close(cx);
    tap(cx, "skill-card-select-gamma");
    let facet = cx.update(|_, cx| {
        h.central
            .read(cx)
            .library()
            .unwrap()
            .repositories
            .iter()
            .find(|r| r.repository.owner.as_deref() == Some("acme-org"))
            .unwrap()
            .repository
            .id
            .clone()
    });
    static REPO_SELECTOR: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    tap(
        cx,
        REPO_SELECTOR.get_or_init(|| format!("central-facet-repo-{facet}")),
    );
    redraw(cx);
    state.central_update_snapshots.set_fixture_upstream(
        repo.clone(),
        "c".repeat(40),
        [
            ("skills/gamma/SKILL.md".into(), NEW.to_vec()),
            ("skills/zeta/SKILL.md".into(), OTHER.to_vec()),
        ]
        .into(),
    );
    let held = hold("gamma");
    tap(cx, "central-update-center");
    tap(cx, "refresh-inventory");
    wait(cx, "update-select-gamma");
    assert!(
        cx.debug_bounds("force-mirror").is_some(),
        "{:?}",
        accessible_nodes(cx, "select-trigger")
    );
    tap(cx, "force-mirror");
    wait(cx, "mirror-review-0");
    tap(cx, "approve-decisions");
    wait(cx, "retry-mirror");
    assert!(cx.debug_bounds("retry-write-0").is_none());
    drop(held);
    // 已失败的 gamma 仍留在覆盖计划。删除另一个已成功的 zeta 必须重新确认。
    state.central_update_snapshots.set_fixture_upstream(
        repo.clone(),
        "d".repeat(40),
        [
            ("skills/gamma/SKILL.md".into(), NEW.to_vec()),
            (
                "skills/delta/SKILL.md".into(),
                b"---\nname: delta\ndescription: Addition\n---\nadded".to_vec(),
            ),
        ]
        .into(),
    );
    tap(cx, "retry-mirror");
    settle(cx, |cx| !h.central.read(cx).mutating());
    redraw(cx);
    assert!(
        cx.debug_bounds("mirror-review-2").is_some(),
        "{:?}",
        accessible_names(cx)
    );
    assert!(cx.debug_bounds("approve-decisions").is_some());
    tap(cx, "cancel-decisions");
    assert_eq!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEXT);
    assert!(!paths::central_skills_dir().join("delta").exists());
    assert_eq!(std::fs::read(&other).unwrap(), OTHER);
    state.central_update_snapshots.set_fixture_upstream(
        repo,
        "e".repeat(40),
        [("skills/gamma/SKILL.md".into(), NEW.to_vec())].into(),
    );
    tap(cx, "retry-mirror");
    wait(cx, "mirror-review-0");
    assert!(cx.debug_bounds("mirror-review-1").is_some());
    assert!(cx.debug_bounds("mirror-review-2").is_none());
    tap(cx, "approve-decisions");
    settle(cx, |cx| !h.central.read(cx).mutating());
    redraw(cx);
    assert_eq!(std::fs::read(dir.join("SKILL.md")).unwrap(), NEW);
    assert!(!other.exists());
    state.central_update_snapshots.clear_fixture_upstream();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            assert!(db::list_pending_fs_db_operations(&state.db, "local")
                .await
                .unwrap()
                .is_empty());
            assert_eq!(
                db::get_skill_by_id(&state.db, "gamma")
                    .await
                    .unwrap()
                    .unwrap()
                    .uid,
                "gamma-uid"
            );
            assert_eq!(
                db::get_skill_update_states(&state.db)
                    .await
                    .unwrap()
                    .into_iter()
                    .find(|s| s.skill_id == "gamma")
                    .unwrap()
                    .status,
                db::SkillUpdateStatus::UpToDate
            );
        }))
        .unwrap();
    close(cx);
    tap(cx, "central-facet-repo-all");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(9));
    cx.simulate_resize(size(px(1200.), px(800.)));
}
