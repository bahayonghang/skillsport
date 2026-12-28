//! 挂载真实弹窗。用隔离库里的 UID 关联报告；实际提交只用不存在的手动项，不访问远端。
use super::*;
use skillport_core::services::central_updates::inventory::{
    CommitState, SkillUpdateApplyFailure, UpdateCenterJobKind as Kind, WriteReference,
};

pub(super) fn sample(cx: &mut VisualTestContext, h: &Harness) -> (Review, Report) {
    let mut review = updates(1);
    review.data.unsupported = review_with(&["update-tab-unsupported"], 12)
        .data
        .unsupported;
    review.data.deleted_platform_copies = (0..70)
        .map(|i| {
            serde_json::from_value(serde_json::json!({
                "agentId": "fixture", "skillId": format!("left-{i}"),
                "skillName": format!("Left {i}"), "writablePaths": [format!("left-{i}-a")]
            }))
            .unwrap()
        })
        .collect();
    let reference = cx.update(|_, cx| {
        let model = h.central.read(cx);
        let skill = &model
            .library()
            .unwrap()
            .rows
            .iter()
            .find(|r| r.skill.id == "gamma")
            .unwrap()
            .skill;
        let repository = skill.repository.as_ref().unwrap();
        let state = &mut review.data.updatable[0].state;
        state.source_url = repository.url.clone();
        state.ref_name = repository.branch.clone();
        WriteReference::display_fixture(model.target_epoch(), Kind::Apply, skill)
    });
    let item = &mut review.data.updatable[0];
    item.repository_id = Some(reference.repository().into());
    item.state.skill_id = reference.skill().into();
    item.state.source_path = Some(reference.source_path().unwrap().into());
    item.state.source_type = "github".into();
    let mut failure = SkillUpdateApplyFailure::new("update", "gamma");
    failure.phase = Some("backup_rename".into());
    failure.error_code = Some("central_updates.access_denied".into());
    failure.commit = Some(CommitState::NotCommitted);
    failure.old_version_verified = true;
    failure.reference = Some(reference);
    let report = Report {
        kind: Some(Kind::Apply),
        failures: vec![failure],
        ..Default::default()
    };
    (review, report)
}

pub(super) fn show(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
    review: Review,
    report: Report,
) {
    open(cx, h, pool, updates(1));
    tap(cx, "apply-decisions");
    let held = Held::new(pool);
    tap(cx, "approve-decisions");
    answer(
        cx,
        h,
        Ok(Outcome {
            report: Some(report),
            ..outcome(review)
        }),
    );
    held.release(cx, h);
    wait(cx, "update-result");
}

pub(super) fn check_write_results(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    cx.simulate_resize(size(px(1568.), px(936.)));
    let (review, report) = sample(cx, h);
    show(cx, h, pool, review, report);
    assert_frame(
        cx,
        Compact,
        "one failed update, 70 leftovers, 12 unsupported",
    );
    let row = cx.debug_bounds("update-row-0").unwrap();
    let reason = cx
        .debug_bounds("write-failure-0")
        .expect("failure on the original row");
    assert!(cx.debug_bounds("view-holders-0").is_none());
    assert_inside(row, reason, "inline reason");
    assert_inside(
        cx.debug_bounds("update-list-surface").unwrap(),
        row,
        "first screen",
    );
    let text = &accessible_nodes(cx, "write-failure-0")[0].0;
    assert!(
        text.contains("to backup")
            && text.contains("unchanged")
            && text.contains("Check permissions")
    );
    assert_eq!(
        accessible_nodes(cx, "update-tab-failed")[0].0,
        "Check failures (0)"
    );
    assert_eq!(
        accessible_nodes(cx, "update-write-summary")[0].0,
        "Update failed · Succeeded 0 · Failed 1 · Skipped 0"
    );
    tap(cx, "dismiss-updates");
    assert!(cx.debug_bounds("update-result").is_none());
    assert!(cx.debug_bounds("write-failure-0").is_some());
    assert!(!cx.update(|_, cx| h.central.read(cx).mutating()));
    tap(cx, "dismiss-updates");
    tap(cx, "view-write-result-0");
    assert!(accessible_names(cx)
        .iter()
        .any(|s| s.contains("gamma") && s.contains("to backup")));
    press(cx, "enter");
    wait(cx, "update-select-gamma");
    press(cx, "enter");
    wait(cx, "update-errors-list");
    press(cx, "enter");
    wait(cx, "update-inventory-list");

    cx.simulate_resize(size(px(760.), px(480.)));
    set_font_percent(cx, 150);
    for language in [Language::Zh, Language::En] {
        switch_text_language(cx, language);
        let body = cx.debug_bounds("center-body").unwrap();
        wheel(cx, body, -10000.);
        let action = cx.debug_bounds("view-write-result-0").unwrap();
        let reason = cx.debug_bounds("write-failure-0").unwrap();
        assert_inside(body, action, "inline action above the footer");
        assert_inside(body, reason, "large type wraps above the footer");
        assert!(!rects_overlap(action, reason));
        let message = &accessible_nodes(cx, "write-failure-0")[0].0;
        if language == Language::Zh {
            assert!(message.contains("无法将旧目录移到备份") && message.contains("检查权限"));
        } else {
            assert!(reason.size.height > token_size::CONTROL_H, "{reason:?}");
        }
        assert_text_fits(cx, reason, message);
        tap(cx, "view-write-result-0");
        wait(cx, "update-errors-list");
        let detail = cx.debug_bounds("update-error-0").unwrap();
        assert_inside(body, detail, "expanded result");
        let full = &accessible_nodes(cx, "update-error-0")[0].0;
        assert!(full.contains(message));
        assert_text_fits(cx, detail, full);
        if language == Language::En {
            assert!(
                detail.size.height > token_size::UPDATE_AUX_ROW_H,
                "{detail:?}"
            );
        }
        tap(cx, "view-update-errors");
        assert_eq!(cx.debug_bounds("view-write-result-0"), Some(action));
    }
    close(cx);
    set_font_percent(cx, 100);
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);
    recheck_retains_write_failure(cx, h, pool);
    long_result(cx, h, pool);
    unmatched(cx, h, pool);
    batch_result(cx, h, pool);
}

pub(super) fn leave_target(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    let (review, report) = sample(cx, h);
    let reference = report.failures[0].reference.clone().unwrap();
    let epoch = reference.epoch().unwrap();
    show(cx, h, pool, review, report);
    wait(cx, "write-failure-0");
    assert!(reference.is_current("local", epoch));
    leave_and_return(cx, h, &reference, epoch);
}

pub(super) fn leave_and_return(
    cx: &mut VisualTestContext,
    h: &Harness,
    reference: &WriteReference,
    epoch: u64,
) {
    for target in ["wsl-ubuntu", "local"] {
        h.target.update(cx, |model, cx| model.switch(target, cx));
        settle(cx, |cx| h.target.read(cx).state().active().id == target);
        redraw(cx);
        assert!(cx.debug_bounds("write-failure-0").is_none());
        assert!(cx.debug_bounds("holder-entry-0").is_none());
        assert!(!reference.is_current("local", epoch));
    }
    settle(cx, |cx| {
        let central = h.central.read(cx);
        central.target_epoch() != epoch
            && central.library().is_some_and(|lib| lib.target == "local")
    });
}
fn recheck_retains_write_failure(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    let (mut review, report) = sample(cx, h);
    let reference = report.failures[0].reference.clone().unwrap();
    let (target, epoch) = cx.update(|_, cx| {
        let model = h.central.read(cx);
        (
            model.library().unwrap().target.clone(),
            model.target_epoch(),
        )
    });
    review.data.failed_repositories = review_with(&["update-tab-failed"], 1)
        .data
        .failed_repositories;
    show(cx, h, pool, review, report);
    wait(cx, "write-failure-0");
    tap(cx, "update-tab-failed");
    let held = Held::new(pool);
    tap(cx, "retry-repository-0");
    let (remaining, _) = sample(cx, h);
    answer(cx, h, Ok(outcome(remaining)));
    held.release(cx, h);
    wait(cx, "update-tab-updates");
    tap(cx, "update-tab-updates");
    wait(cx, "write-failure-0");
    assert_eq!(
        accessible_nodes(cx, "update-tab-failed")[0].0,
        "Check failures (0)"
    );
    assert_eq!(
        accessible_nodes(cx, "update-write-summary")[0].0,
        "Update failed · Succeeded 0 · Failed 1 · Skipped 0"
    );
    assert!(reference.is_current(&target, epoch));
    close(cx);
    assert!(!reference.is_current(&target, epoch));
}

/// 用实际可用宽度独立排版，不能用一行或两行的假定高度代替。
fn assert_text_fits(cx: &mut VisualTestContext, bounds: Bounds<Pixels>, text: &str) {
    use skillport_desktop::theme::typography::TextRole;
    let role = TextRole::Body;
    let required = cx.update(|window, cx| {
        let run = gpui::TextRun {
            len: text.len(),
            font: role.font(),
            color: theme::tokens(cx).ink.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_text(
                text.to_owned().into(),
                role.scaled_size(),
                &[run],
                Some(bounds.size.width),
                None,
            )
            .unwrap()
            .iter()
            .map(|line| line.size(role.scaled_size() * role.line_height()).height)
            .sum::<Pixels>()
    });
    assert!(
        bounds.size.height + px(1.) >= required,
        "{bounds:?} clips {required:?}"
    );
}

fn long_result(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    let (mut review, mut report) = sample(cx, h);
    let last = review.data.updatable.pop().unwrap();
    review.data.updatable = updates(10).data.updatable;
    review.data.updatable.push(last);
    let original = report.failures.pop().unwrap();
    let reference = original.reference.clone().unwrap();
    for i in 0..50 {
        let mut failure = SkillUpdateApplyFailure::new("update", format!("removed-{i}"));
        failure.phase = Some("backup_rename".into());
        failure.error_code = Some("central_updates.access_denied".into());
        report.failures.push(failure);
    }
    report.failures.push(original);
    show(cx, h, pool, review, report);
    let card = cx.debug_bounds("update-list-surface").unwrap();
    wheel(cx, card, -10000.);
    let final_row = cx.debug_bounds("update-row-10").unwrap();
    assert_inside(card, final_row, "last failed update");
    let previous = cx.debug_bounds("update-row-9").unwrap();
    assert_eq!(previous.size.height, token_size::UPDATE_INVENTORY_ROW_H);
    assert!(previous.bottom() <= final_row.origin.y);
    tap(cx, "update-select-gamma");
    let selection = accessible_nodes(cx, "update-selection-summary");
    tap(cx, "view-write-result-50");
    let last = cx.debug_bounds("update-error-50").expect("51st failure");
    assert_inside(
        cx.debug_bounds("update-list-surface").unwrap(),
        last,
        "last detail",
    );
    assert!(accessible_names(cx)
        .iter()
        .any(|s| s.contains("gamma") && s.contains("to backup")));
    press(cx, "home");
    assert!(accessible_names(cx)
        .iter()
        .any(|s| s.contains("removed-0") && s.contains("to backup")));
    press(cx, "end");
    assert_eq!(cx.debug_bounds("update-error-50"), Some(last));
    press(cx, "enter");
    assert_eq!(cx.debug_bounds("update-row-10"), Some(final_row));
    assert_eq!(accessible_nodes(cx, "update-selection-summary"), selection);
    tap(cx, "update-select-gamma");
    assert_ne!(accessible_nodes(cx, "update-selection-summary"), selection);
    reference.revoke();
    redraw(cx);
    assert!(cx.debug_bounds("view-write-result-50").is_none());
    assert_eq!(
        cx.debug_bounds("update-row-10").unwrap().size.height,
        token_size::UPDATE_INVENTORY_ROW_H
    );
    tap(cx, "view-update-errors");
    press(cx, "end");
    wait(cx, "update-error-50");
    close(cx);
}

fn unmatched(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    let (mut duplicate, report) = sample(cx, h);
    duplicate
        .data
        .updatable
        .push(duplicate.data.updatable[0].clone());
    show(cx, h, pool, duplicate, report);
    assert!(cx.debug_bounds("write-failure-0").is_none());
    assert!(cx.debug_bounds("write-failure-1").is_none());
    tap(cx, "view-update-errors");
    wait(cx, "update-error-0");
    press(cx, "enter");
    close(cx);

    let (mut review, mut report) = sample(cx, h);
    review.data.updatable[0].state.source_path = Some("moved/gamma".into());
    review.data.failed_repositories = review_with(&["update-tab-failed"], 1)
        .data
        .failed_repositories;
    for id in ["gamma", "removed"] {
        let mut failure = SkillUpdateApplyFailure::new("update", id);
        failure.phase = Some("backup_rename".into());
        failure.error = "private-raw-error-3bf07d7e".into();
        report.failures.push(failure);
    }
    show(cx, h, pool, review, report);
    assert!(cx.debug_bounds("write-failure-0").is_none());
    assert_eq!(
        accessible_nodes(cx, "update-tab-failed")[0].0,
        "Check failures (1)"
    );
    tap(cx, "update-tab-failed");
    wait(cx, "retry-repository-0");
    assert!(cx.debug_bounds("view-write-result-0").is_none());
    tap(cx, "view-update-errors");
    let names = accessible_names(cx);
    for id in ["update-error-0", "update-error-1", "update-error-2"] {
        assert_inside(
            cx.debug_bounds("update-list-surface").unwrap(),
            cx.debug_bounds(id).unwrap(),
            "three individually explained failures",
        );
    }
    for id in ["gamma", "removed"] {
        assert!(names
            .iter()
            .any(|s| s.contains(id) && s.contains("to backup")));
    }
    assert!(names
        .iter()
        .all(|s| !s.contains("private-raw-error-3bf07d7e")));
    press(cx, "enter");
    wait(cx, "update-tab-failed-active");
    wait(cx, "retry-repository-0");
    close(cx);
}

fn batch_result(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    let (review, mut report) = sample(cx, h);
    report.batch_failures = std::mem::take(&mut report.failures);
    show(cx, h, pool, review, report);
    let summary = &accessible_nodes(cx, "update-write-summary")[0].0;
    assert!(summary.contains("Update failed") && summary.contains("Affected items unknown"));
    assert!(cx.debug_bounds("write-failure-0").is_none());
    tap(cx, "view-update-errors");
    let label = &accessible_nodes(cx, "update-error-0")[0].0;
    assert!(label.contains("Affected items unknown") && !label.contains("gamma"));
    press(cx, "enter");
    close(cx);

    let (review, mut report) = sample(cx, h);
    report.cancelled = true;
    report.unstarted = 2;
    report.skipped = 1;
    show(cx, h, pool, review, report);
    let summary = &accessible_nodes(cx, "update-write-summary")[0].0;
    assert!(summary.contains("Update cancelled") && summary.contains("Skipped 1"));
    assert!(summary.contains("Not started: 2"));
    close(cx);

    let report = Report {
        kind: Some(Kind::Apply),
        failures: vec![SkillUpdateApplyFailure::new("import_addition", "first")],
        unstarted: 2,
        ..Default::default()
    };
    show(cx, h, pool, updates(1), report);
    for (language, expected) in [
        (
            Language::Zh,
            "本次更新失败 · 成功 0 · 失败 1 · 跳过 0 · 未执行 2 项",
        ),
        (
            Language::En,
            "Update failed · Succeeded 0 · Failed 1 · Skipped 0 · Not started: 2",
        ),
    ] {
        switch_text_language(cx, language);
        assert_eq!(accessible_nodes(cx, "update-write-summary")[0].0, expected);
    }
    close(cx);
}
