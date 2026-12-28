//! 首屏按实际打开的标签定高；切换、选项和保留原清单的错误不改变档位。
use super::*;
use skillport_core::services::central_updates::inventory::SkillUpdateApplyFailure;

fn mixed(rows: usize) -> Review {
    let mut review = updates(rows);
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
    review
}

pub(super) fn check_opening_list(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    open(cx, h, pool, mixed(1));
    wait(cx, "update-tab-updates-active");
    assert_frame(
        cx,
        Compact,
        "one update before 70 leftovers and 12 unsupported",
    );
    let compact = surface(cx);
    tap(cx, "update-tab-leftovers");
    wait(cx, "update-tab-leftovers-active");
    assert_eq!(surface(cx), compact);
    let card = cx.debug_bounds("update-list-surface").unwrap();
    let bar = assert_in_action_bar(cx, &["apply-decisions"], "before scrolling");
    wheel(cx, card, -10000.);
    let last = cx.debug_bounds("edit-cleanup-69").expect("last leftover");
    assert_inside(card, last, "last leftover");
    assert_eq!(cx.debug_bounds("update-action-bar"), Some(bar));
    tap(cx, "edit-cleanup-69");
    tap(cx, "cleanup-path-0");
    tap(cx, "done-edit");
    assert_footer_selection(cx, "1 update, 1 cleanup path", "Apply selected (2)");
    assert_eq!(surface(cx), compact);

    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    assert_frame(cx, Workbench, "checking while the long tab is active");
    answer(cx, h, Err(failure()));
    wait(cx, "update-tab-leftovers-active");
    assert_eq!(surface(cx), compact, "failed check keeps the original cap");
    held.release(cx, h);
    assert_footer_selection(cx, "1 update, 1 cleanup path", "Apply selected (2)");

    // 写后回读沿用仍有内容的标签，新清单应按这个标签而不是默认标签定高。
    tap(cx, "apply-decisions");
    let held = Held::new(pool);
    tap(cx, "approve-decisions");
    assert_frame(cx, Workbench, "writing from the compact list");
    answer(
        cx,
        h,
        Ok(Outcome {
            report: Some(Report {
                failures: vec![SkillUpdateApplyFailure::new("update", "left-69")],
                ..Default::default()
            }),
            ..outcome(mixed(1))
        }),
    );
    held.release(cx, h);
    wait(cx, "update-tab-leftovers-active");
    assert_frame(cx, Workbench, "new list opens on retained leftovers");
    tap(cx, "update-tab-updates");
    assert_frame(cx, Workbench, "switching back to one update");
    close(cx);

    open(cx, h, pool, mixed(0));
    wait(cx, "update-tab-leftovers-active");
    assert_frame(cx, Workbench, "70 leftovers are first");
    close(cx);

    // 平台扫描应从扫描结果进入，不按其他桶的优先级或数量定高。
    let mut scan = mixed(4);
    scan.data.deleted_platform_copies.truncate(1);
    h.central.update(cx, |_, cx| {
        cx.emit(skillport_desktop::models::central::updates::Scanned {
            target: "local".into(),
            agent: "fixture".into(),
            review: std::sync::Arc::new(scan),
        })
    });
    wait(cx, "update-tab-leftovers-active");
    assert_frame(cx, Compact, "one scanned leftover before unrelated lists");
    close(cx);
}

pub(super) fn scaled_layout(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    let select = concat!(
        "update-select-review-with-a-long-skill-identifier-over-several-lines-",
        "when-the-user-chooses-large-type-in-a-narrow-window"
    );
    for (rows, frame) in [(1, Compact), (4, Workbench)] {
        let mut review = mixed(rows);
        let first = &mut review.data.updatable[0];
        first.state.skill_id = select.strip_prefix("update-select-").unwrap().into();
        first.repository_id = Some("acme/repository-with-a-long-name-".repeat(5));
        first.state.source_path = Some("skills/a-very-deep-path/".repeat(9));
        open(cx, h, pool, review);
        for (width, height, w, short, tall) in [
            (760., 480., 728., 408., 408.),
            (760., 936., 728., 480., 760.),
            (1568., 480., 1024., 408., 408.),
            (1024., 640., 992., 480., 568.),
            (1568., 936., 1024., 480., 760.),
            (1920., 1080., 1024., 480., 760.),
        ] {
            cx.simulate_resize(size(px(width), px(height)));
            for percent in [150, 80, 100] {
                set_font_percent(cx, percent);
                for language in [Language::Zh, Language::En] {
                    switch_text_language(cx, language);
                    let label = format!("{frame:?} {language:?} {percent}% @ {width}x{height}");
                    match frame {
                        Compact => assert_compact_dialog_size(cx, width, height, w, short, &label),
                        Workbench => {
                            assert_workbench_dialog_size(cx, width, height, w, tall, &label)
                        }
                    }
                    let panel = surface(cx);
                    let top = panel.origin.y - token_size::TITLE_BAR;
                    let bottom = px(height) - panel.bottom();
                    assert!((top - bottom).abs() <= px(1.) && top >= px(15.), "{label}");
                    assert_wrapped_tabs_do_not_overlap(cx, &label);
                    check_toolbar(cx, &label);
                    let bar = assert_in_action_bar(
                        cx,
                        &[
                            "toggle-selection",
                            "force-update",
                            "clear-inventory",
                            "apply-decisions",
                        ],
                        &label,
                    );
                    let body = cx.debug_bounds("center-body").unwrap();
                    assert!(!rects_overlap(bar, body), "{label}");
                    let row = cx.debug_bounds("update-row-0").expect("first update");
                    let checkbox = cx.debug_bounds(select).unwrap();
                    let detail = cx.debug_bounds("update-source-0").unwrap();
                    let metadata = cx.debug_bounds("update-row-0-chips").unwrap();
                    for part in [checkbox, detail, metadata] {
                        assert_inside(row, part, &label);
                    }
                    assert!(!rects_overlap(checkbox, detail), "{label}");
                    assert!(!rects_overlap(checkbox, metadata), "{label}");
                    if rows == 1 {
                        let text = cx.debug_bounds("toggle-label").unwrap();
                        assert_inside(checkbox, text, &label);
                        assert!(
                            text.size.height <= token_size::CONTROL_H,
                            "{label}: {text:?}"
                        );
                    }
                }
            }
        }
        cx.simulate_resize(size(px(1200.), px(800.)));
        close(cx);
    }
}

pub(super) fn check_failure_layout(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    let mut review = review_with(&["update-tab-failed"], 10);
    let failure = review.data.failed_repositories.last_mut().unwrap();
    failure.error_code = Some("github_import.transport_failed".into());
    failure.diagnostic_category = Some("github_import.archive_timeout".into());
    open(cx, h, pool, review);
    cx.simulate_resize(size(px(760.), px(480.)));
    set_font_percent(cx, 150);
    let body = cx.debug_bounds("center-body").unwrap();
    let bar = assert_in_action_bar(cx, &["apply-decisions"], "check errors");
    wheel(cx, body, -4000.);
    let list = cx.debug_bounds("update-list-surface").unwrap();
    wheel(cx, list, -4000.);
    let row = cx.debug_bounds("update-row-9").unwrap();
    let reason = cx.debug_bounds("check-error-9").unwrap();
    let retry = cx.debug_bounds("retry-repository-9").unwrap();
    assert_inside(body, row, "last check failure");
    assert_inside(row, retry, "retry action");
    assert_inside(row, reason, "check failure reason");
    assert!(
        reason.size.height > token_size::CONTROL_H,
        "reason must wrap: {reason:?}"
    );
    assert!(reason.origin.y >= retry.bottom() && reason.bottom() <= bar.origin.y);
    let held = Held::new(pool);
    tap(cx, "retry-repository-9");
    wait(cx, "close-check");
    assert_frame(cx, Workbench, "retry from the last row");
    held.release(cx, h);
    close(cx);
    set_font_percent(cx, 100);
}

fn check_toolbar(cx: &mut VisualTestContext, label: &str) {
    let toolbar = cx.debug_bounds("update-toolbar").unwrap();
    let tabs = cx.debug_bounds("update-bucket-tabs").unwrap();
    assert!(!rects_overlap(toolbar, tabs), "{label}");
    let controls = [
        "update-scope",
        "update-mode",
        "refresh-inventory",
        "update-last-refreshed",
    ]
    .map(|id| cx.debug_bounds(id).unwrap());
    for (i, &rect) in controls.iter().enumerate() {
        assert_inside(toolbar, rect, label);
        for &other in &controls[..i] {
            assert!(
                !rects_overlap(rect, other),
                "{label}: {rect:?} vs {other:?}"
            );
        }
    }
}
