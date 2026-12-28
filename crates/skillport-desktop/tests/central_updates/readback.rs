use super::*;

fn write_marker(cx: &mut VisualTestContext, pool: &db::DbPool) -> i64 {
    let pool = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            db::data_change_marker(&pool).await.unwrap()
        }))
        .unwrap()
}

fn failed_read() -> Outcome {
    Outcome {
        report: Some(Report {
            succeeded: 1,
            ..Default::default()
        }),
        review: Err(failure()),
        ..outcome(Review::empty())
    }
}

fn assert_paused(cx: &mut VisualTestContext) {
    assert!(cx.debug_bounds("update-result").is_some());
    assert!(cx.debug_bounds("reread-inventory").is_some());
    for id in [
        "load",
        "apply-decisions",
        "confirm-update",
        "defer-updates",
        "force-update",
        "update-tab-skipped",
    ] {
        assert!(cx.debug_bounds(id).is_none(), "unexpected {id}");
    }
}

pub(super) fn ordinary(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    switch_text_language(cx, Language::En);
    open(cx, h, pool, updates(32));
    tap(cx, "update-select-upd-000");
    let list = cx.debug_bounds("update-list-surface").unwrap();
    wheel(cx, list, -800.);
    let position = |cx: &mut VisualTestContext| {
        cx.debug_bounds("update-row-12")
            .expect("scrolled row")
            .origin
            .y
            - cx.debug_bounds("update-list-surface").unwrap().origin.y
    };
    let before = position(cx);
    let request = |cx: &mut VisualTestContext| {
        h.central.update(cx, |model, _| {
            assert_eq!(
                model.update_kind(),
                Some(&skillport_desktop::models::central::updates::Kind::Load)
            );
            model.update_request()
        })
    };
    tap(cx, "apply-decisions");
    let held = Held::new(pool);
    tap(cx, "approve-decisions");
    answer(cx, h, Ok(failed_read()));
    held.release(cx, h);
    assert_paused(cx);
    assert_eq!(position(cx), before);

    let marker = write_marker(cx, pool);
    let held = Held::new(pool);
    tap(cx, "reread-inventory");
    let first = request(cx);
    assert_paused(cx);
    tap(cx, "reread-inventory");
    assert_eq!(request(cx), first);
    let late = h
        .central
        .update(cx, |model, _| updated(model, Ok(outcome(updates(1)))));
    // 即使请求号正确，读取也不可能返回写入报告。
    answer(
        cx,
        h,
        Ok(Outcome {
            report: Some(Report::default()),
            ..outcome(Review::empty())
        }),
    );
    assert_paused(cx);
    answer(cx, h, Err(failure()));
    held.release(cx, h);
    assert_paused(cx);
    assert_eq!(position(cx), before);

    let held = Held::new(pool);
    tap(cx, "reread-inventory");
    assert_ne!(request(cx), first);
    h.central.update(cx, |_, cx| cx.emit(late));
    redraw(cx);
    assert_paused(cx);
    assert_eq!(position(cx), before);
    let mut remaining = updates(32);
    remaining.data.failed_repositories = review_with(&["update-tab-failed"], 1)
        .data
        .failed_repositories;
    answer(cx, h, Ok(outcome(remaining)));
    held.release(cx, h);
    assert_eq!(write_marker(cx, pool), marker);
    assert!(cx.debug_bounds("update-result").is_some());
    assert!(cx.debug_bounds("reread-inventory").is_none());
    assert_footer_selection(cx, "31 updates", "Apply selected (31)");
    tap(cx, "update-tab-failed");
    let held = Held::new(pool);
    tap(cx, "retry-repository-0");
    answer(cx, h, Ok(outcome(updates(1))));
    held.release(cx, h);
    assert!(cx.debug_bounds("update-result").is_some());
    close(cx);
}

pub(crate) fn queued(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    use crate::progress::{preview_repository, BeforeSync};

    let repository = || {
        let mut review = review_with(&["update-tab-added"], 1);
        review.repository = true;
        review
    };
    // None 让真实回读完成：离线夹具里并不存在注入的来源。
    for changed in [Some(true), Some(false), None] {
        preview_repository(cx, h, pool, repository(), BeforeSync::Retry(3));
        tap(cx, "update-select-upd-000");
        let held = Held::new(pool);
        tap(cx, "confirm-update");
        answer(cx, h, Ok(failed_read()));
        held.release(cx, h);
        assert_paused(cx);
        let held = Held::new(pool);
        tap(cx, "reread-inventory");
        answer(cx, h, Err(failure()));
        held.release(cx, h);
        assert_paused(cx);

        let marker = write_marker(cx, pool);
        let held = Held::new(pool);
        tap(cx, "reread-inventory");
        if let Some(changed) = changed {
            let mut fresh = repository();
            if changed {
                fresh.data.remote_added[0].source_path = "other/add-0".into();
            }
            answer(cx, h, Ok(outcome(fresh)));
        }
        held.release(cx, h);
        assert_eq!(write_marker(cx, pool), marker);
        assert!(cx.debug_bounds("update-result").is_some());
        assert!(cx.debug_bounds("reread-inventory").is_none());
        if changed != Some(false) {
            assert!(cx.debug_bounds("update-recheck-required").is_some());
            assert!(cx.debug_bounds("apply-decisions").is_none());
            assert!(cx.debug_bounds("addition-add-0").is_none());
        } else {
            assert!(cx.debug_bounds("addition-add-0").is_some());
            assert!(cx.debug_bounds("update-tab-skipped").is_some());
            assert!(cx.debug_bounds("apply-decisions").is_some());
        }
        close(cx);
    }
}
