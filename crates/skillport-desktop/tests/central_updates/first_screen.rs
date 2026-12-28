//! 首屏按实际打开的标签定高；切换、选项和保留原清单的错误不改变档位。
use super::*;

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
                failures: vec![("left-69".into(), None)],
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
}
