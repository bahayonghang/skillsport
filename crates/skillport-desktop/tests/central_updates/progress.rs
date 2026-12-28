//! UC-09: live status of every repository in a check, and checks that outlive
//! their dialog. Runs inside the one mounted shell of the parent.
use super::frames::{
    answer, assert_empty, assert_frame, assert_no_scroll, close, failure, open, outcome,
    review_with, updates, wheel, Frame, Held,
};
use super::*;
use skillport_core::events::CoreEvent;
use skillport_core::ipc_error::IpcError;
use skillport_core::services::central_updates::inventory::SkillUpdateInventoryProgressPayload;
use skillport_desktop::models::central::updates::{
    Confirm, Kind, Outcome, Report, Scanned, Updated,
};
use skillport_desktop::views::central::updates::Review;
use support::shell::{settle, Harness};
use support::ui::toast_messages;

const FINISHED: &str = "Update check finished. Open Update Center to review the results.";
const ONE_FAILED: &str =
    "Update check finished, but 1 repository failed. Open Update Center for details.";
const CLEAN: &str = "Everything is up to date";

pub(super) fn check_progress_and_background_results(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    expire_toasts(cx);
    // A manual skill is checked without contacting a provider.
    tap(cx, "skill-card-select-fail-skill-0");
    rows_follow_the_events(cx, h, pool);
    six_rows_fit_and_longer_lists_scroll_inside(cx, h, pool);
    an_open_dialog_reports_only_retries(cx, h, pool);
    a_background_result_opens_once(cx, h, pool);
    first_load_failure_keeps_evidence_only_in_that_dialog(cx, h, pool);
    a_failed_background_check_keeps_the_default_opening(cx, h, pool);
    loads_and_target_switches_stay_silent(cx, h, pool);
    repositories_that_fail_in_the_background(cx, h, pool);
    later_writes_and_checks_outdate_a_background_result(cx, h, pool);
    clear_before_first_open_keeps_only_the_long_checks_scope(cx, h, pool);
    every_delivered_write_invalidates_the_single_slot(cx, h, pool);
    a_write_from_a_previous_generation_is_not_delivered(cx, h, pool);
    other_entries_do_not_claim_a_check(cx, h, pool);
    repository_review_after_preview_or_confirmation(cx, h, pool);
    repository_reviews_distinguish_direct_queued_and_written(cx, h, pool);
    super::frames::readback::queued(cx, h, pool);
}

fn expire_toasts(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(9));
    redraw(cx);
    assert!(toast_messages(cx).is_empty());
}

fn selector(id: String) -> &'static str {
    Box::leak(id.into_boxed_str())
}

/// Feed the running check one event, as core would.
fn send(
    cx: &mut VisualTestContext,
    h: &Harness,
    status: &'static str,
    repository: Option<&str>,
    completed: usize,
    total: usize,
) {
    h.central.update(cx, |model, cx| {
        let operation_id = model
            .tasks()
            .inventory()
            .expect("a running check")
            .id
            .clone();
        model.on_progress(
            &CoreEvent::UpdateInventoryProgress(SkillUpdateInventoryProgressPayload {
                operation_id,
                status,
                total,
                completed,
                repository_key: repository.map(|name| format!("key:{name}")),
                repository_name: repository.map(str::to_owned),
            }),
            cx,
        );
    });
    redraw(cx);
}

/// What the model emits when a check of `kind` ends with `result`.
fn end(cx: &mut VisualTestContext, h: &Harness, kind: Kind, result: Result<Outcome, IpcError>) {
    h.central.update(cx, |model, cx| {
        cx.emit(Updated {
            request: model.update_request(),
            kind,
            result,
        });
    });
    redraw(cx);
    redraw(cx);
}

fn status_rows(cx: &mut VisualTestContext) -> Vec<String> {
    accessible_nodes(cx, "check-row-")
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// The accessibility properties of the node with exactly this element id.
fn aria(cx: &mut VisualTestContext, id: &str) -> serde_json::Value {
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let id = format!("Name(\"{id}\")");
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["element_id"] == id.as_str())
        .unwrap_or_else(|| panic!("no accessible {id}"))["aria"]
        .clone()
}

fn bar_value(cx: &mut VisualTestContext) -> f64 {
    aria(cx, "inventory-progress")["numeric_value"]
        .as_f64()
        .expect("progress value")
}

/// Labels of the scope and mode fields of the inventory toolbar.
fn stored_scope(cx: &mut VisualTestContext) -> Vec<String> {
    accessible_nodes(cx, "select-trigger")
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

const DEFAULT_SCOPE: [&str; 2] = ["Scope: Current results", "Refresh mode: Regular check"];
const SYNC_SCOPE: [&str; 2] = [
    "Scope: Current results",
    "Refresh mode: Incremental and removal",
];
const SYNC_ALL_SCOPE: [&str; 2] = ["Scope: All", "Refresh mode: Incremental and removal"];

/// Open Update Center from Central with its real load, and name what it shows.
fn reopen(cx: &mut VisualTestContext, h: &Harness) -> Vec<String> {
    tap(cx, "central-update-center");
    wait(cx, "update-inventory-list");
    settle(cx, |cx| !h.central.read(cx).mutating());
    stored_scope(cx)
}

fn rows_follow_the_events(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    open(cx, h, pool, updates(1));
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    wait(cx, "close-check");
    wait(cx, "check-continues");
    assert!(status_rows(cx).is_empty(), "nothing is known yet");

    assert_frame(cx, Frame::Workbench, "check before the first event");
    let initial = cx.debug_bounds("modal-surface").unwrap();
    send(cx, h, "started", None, 0, 6);
    wait(cx, "check-count:0/6");
    assert_eq!(bar_value(cx), 0.);
    assert!(status_rows(cx).is_empty(), "the total stands for the queue");
    // First appearance, not the name, orders a group.
    for name in ["acme/d", "acme/c", "acme/b", "acme/a"] {
        send(cx, h, "repository_started", Some(name), 0, 6);
    }
    assert_eq!(
        status_rows(cx),
        [
            "acme/d: Checking",
            "acme/c: Checking",
            "acme/b: Checking",
            "acme/a: Checking"
        ]
    );
    // Served from the cache: completed without a start.
    send(cx, h, "repository_completed", Some("acme/cached"), 1, 6);
    wait(cx, "check-count:1/6");
    send(cx, h, "repository_failed", Some("acme/c"), 2, 6);
    wait(cx, "check-count:2/6");
    wait(cx, "check-failed-count:1");
    send(cx, h, "repository_completed", Some("acme/d"), 3, 6);
    send(cx, h, "repository_started", Some("acme/last"), 3, 6);
    wait(cx, "check-count:3/6");
    assert_eq!(bar_value(cx), 50.);
    assert_eq!(cx.debug_bounds("modal-surface"), Some(initial));
    assert_eq!(
        status_rows(cx),
        [
            "acme/b: Checking",
            "acme/a: Checking",
            "acme/last: Checking",
            "acme/c: Failed",
            "acme/d: Checked",
            "acme/cached: Checked"
        ]
    );
    for (name, completed) in [("acme/b", 4), ("acme/a", 5), ("acme/last", 6)] {
        send(cx, h, "repository_completed", Some(name), completed, 6);
    }
    send(cx, h, "finalizing", None, 6, 6);
    wait(cx, "check-count:6/6");
    assert_eq!(bar_value(cx), 100.);
    assert_eq!(cx.debug_bounds("modal-surface"), Some(initial));
    assert_eq!(status_rows(cx).len(), 6);
    assert_eq!(status_rows(cx)[0], "acme/c: Failed");
    answer(cx, h, Ok(outcome(updates(1))));
    held.release(cx, h);
    close(cx);
}

/// A running check with `total` repositories, one in each other state first.
fn start_check_with(cx: &mut VisualTestContext, h: &Harness, total: usize) {
    tap(cx, "refresh-inventory");
    wait(cx, "close-check");
    send(cx, h, "started", None, 0, total);
    for i in 0..total {
        let name = format!("acme/a-rather-long-repository-name-{i}");
        let (status, completed) = match i {
            0 => ("repository_completed", 1),
            1 => ("repository_failed", 2),
            _ => ("repository_started", 2),
        };
        send(cx, h, status, Some(&name), completed, total);
    }
}

fn six_rows_fit_and_longer_lists_scroll_inside(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    // Progress never shrinks the workbench, even with few repositories.
    open(cx, h, pool, updates(4));
    let held = Held::new(pool);
    start_check_with(cx, h, 6);
    assert_frame(cx, Frame::Workbench, "six repositories");
    for (vw, vh) in [(1024., 640.), (1200., 800.), (1920., 1080.)] {
        cx.simulate_resize(size(px(vw), px(vh)));
        for (language, failed) in [(Language::Zh, "失败"), (Language::En, "Failed")] {
            switch_text_language(cx, language);
            let label = format!("six repositories {language:?} @ {vw}x{vh}");
            assert_no_scroll(cx, "check-list", "check-row-5", &label);
            let area = cx.debug_bounds("check-list").unwrap();
            for i in 0..6 {
                let row = cx.debug_bounds(selector(format!("check-row-{i}"))).unwrap();
                assert_inside(area, row, &label);
                assert_eq!(row.size.height, token_size::UPDATE_PROGRESS_ROW_H);
            }
            let rows = status_rows(cx);
            assert!(rows[4].ends_with(failed), "{label}: {rows:?}");
        }
    }
    answer(cx, h, Ok(outcome(updates(4))));
    held.release(cx, h);

    for (total, last) in [(6, "check-row-5"), (14, "check-row-13")] {
        let held = Held::new(pool);
        start_check_with(cx, h, total);
        for (vw, vh) in [(760., 480.), (1024., 640.)] {
            if (total, vw) == (6, 1024.) {
                continue;
            }
            cx.simulate_resize(size(px(vw), px(vh)));
            for language in [Language::Zh, Language::En] {
                switch_text_language(cx, language);
                let label = format!("{total} repositories {language:?} @ {vw}x{vh}");
                let bar = assert_in_action_bar(cx, &["close-check"], &label);
                let list = cx.debug_bounds("check-list").unwrap();
                let first = cx.debug_bounds("check-row-0").unwrap();
                wheel(cx, list, -4000.);
                let body = cx.debug_bounds("center-body").unwrap();
                let list = cx.debug_bounds("check-list").unwrap();
                let reached = cx
                    .debug_bounds(last)
                    .unwrap_or_else(|| panic!("{label}: {last} is not rendered"));
                assert!(
                    reached.origin.y >= list.origin.y.max(body.origin.y) - px(1.)
                        && reached.bottom() <= list.bottom().min(bar.origin.y) + px(1.),
                    "{label}: cannot reach the last row: {reached:?} in {list:?}, bar {bar:?}"
                );
                assert_eq!(
                    assert_in_action_bar(cx, &["close-check"], &label),
                    bar,
                    "{label}: the footer must not move"
                );
                wheel(cx, list, 4000.);
                assert_eq!(cx.debug_bounds("check-row-0"), Some(first), "{label}: back");
            }
        }
        cx.simulate_resize(size(px(1200.), px(800.)));
        answer(cx, h, Ok(outcome(updates(4))));
        held.release(cx, h);
    }
    close(cx);
}

fn an_open_dialog_reports_only_retries(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    open(cx, h, pool, updates(1));
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    held.finish(cx, h);
    wait(cx, "update-inventory-list");
    assert!(toast_messages(cx).is_empty(), "the result is on screen");

    // Unlike a write readback, a fresh check or retry starts from the defaults.
    let mixed = || review_with(&["update-tab-updates", "update-tab-failed"], 1);
    close(cx);
    open(cx, h, pool, mixed());
    for (button, kind) in [
        ("refresh-inventory", Kind::Refresh),
        ("retry-repository-0", Kind::Retry(vec!["bad-repo-0".into()])),
    ] {
        tap(cx, "update-select-upd-000");
        assert_footer_selection(cx, "Nothing selected", "Apply selected (0)");
        tap(cx, "update-tab-failed");
        let held = Held::new(pool);
        tap(cx, button);
        end(cx, h, kind, Ok(outcome(mixed())));
        held.release(cx, h);
        assert_footer_selection(cx, "1 update", "Apply selected (1)");
    }

    // Retry only the first of two failed repositories. The second still fails
    // in both outcomes and must not be counted against this retry.
    let failed = || review_with(&["update-tab-failed"], 2);
    let retry = Kind::Retry(vec![failed().data.failed_repositories[0]
        .repository_id
        .clone()]);
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    end(cx, h, Kind::Refresh, Ok(outcome(failed())));
    assert!(toast_messages(cx).is_empty(), "failures are on screen");
    held.release(cx, h);
    let mut unrelated = failed();
    unrelated.data.failed_repositories.remove(0);
    for (review, message) in [
        (failed(), "Re-checked 0 repository(s); 1 still failing"),
        (unrelated, "Re-checked 1 repository(s) successfully"),
    ] {
        let held = Held::new(pool);
        tap(cx, "retry-repository-0");
        end(cx, h, retry.clone(), Ok(outcome(review)));
        assert_eq!(toast_messages(cx), [message]);
        held.release(cx, h);
    }
    let held = Held::new(pool);
    tap(cx, "retry-repository-0");
    end(
        cx,
        h,
        Kind::Retry(vec!["bad-repo-1".into()]),
        Ok(outcome(updates(1))),
    );
    assert_eq!(
        toast_messages(cx),
        ["Re-checked 1 repository(s) successfully"]
    );
    held.release(cx, h);
    close(cx);
}

/// Start a sync-mode check of the current scope and close the dialog.
fn leave_a_sync_check(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) -> Held {
    assert_eq!(reopen(cx, h), DEFAULT_SCOPE);
    tap(cx, "update-mode");
    press(cx, "down enter");
    wait(cx, "update-inventory-list");
    settle(cx, |cx| !h.central.read(cx).mutating());
    assert_eq!(stored_scope(cx), SYNC_SCOPE);
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    tap(cx, "close-check");
    assert!(modal_ids(cx).is_empty());
    assert!(
        cx.update(|_, cx| h.central.read(cx).mutating()),
        "closing the dialog must not stop the check"
    );
    assert!(toast_messages(cx).is_empty());
    held
}

fn a_background_result_opens_once(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    leave_a_sync_check(cx, h, pool).finish(cx, h);
    assert_eq!(toast_messages(cx), [FINISHED]);
    expire_toasts(cx);
    assert_eq!(reopen(cx, h), SYNC_SCOPE, "the first opening");
    close(cx);
    assert_eq!(reopen(cx, h), DEFAULT_SCOPE, "the second opening");
    close(cx);

    // An empty result is known to be up to date, once.
    leave_a_sync_check(cx, h, pool).finish(cx, h);
    assert_eq!(toast_messages(cx), [FINISHED]);
    expire_toasts(cx);
    open(cx, h, pool, Review::empty());
    assert_eq!(stored_scope(cx), SYNC_SCOPE);
    assert_empty(cx, CLEAN, false, "after a clean background check");
    close(cx);
    open(cx, h, pool, Review::empty());
    assert_eq!(stored_scope(cx), DEFAULT_SCOPE);
    assert_empty(cx, "No recorded results", true, "a stored inventory");
    close(cx);
}

fn first_load_failure_keeps_evidence_only_in_that_dialog(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    for retry_here in [true, false] {
        leave_a_sync_check(cx, h, pool).finish(cx, h);
        expire_toasts(cx);
        let held = Held::new(pool);
        tap(cx, "central-update-center");
        end(cx, h, Kind::Load, Err(failure()));
        wait(cx, "load");
        assert!(cx
            .debug_bounds("update-empty:Everything is up to date")
            .is_none());
        held.release(cx, h);

        if retry_here {
            let held = Held::new(pool);
            tap(cx, "load");
            end(cx, h, Kind::Load, Ok(outcome(Review::empty())));
            assert_eq!(stored_scope(cx), SYNC_SCOPE);
            assert_empty(cx, CLEAN, false, "first successful load in the same dialog");
            held.release(cx, h);

            let held = Held::new(pool);
            tap(cx, "update-mode");
            press(cx, "up enter");
            end(cx, h, Kind::Load, Ok(outcome(Review::empty())));
            assert_eq!(stored_scope(cx), DEFAULT_SCOPE);
            assert_empty(cx, "No recorded results", true, "different mode");
            held.release(cx, h);
        }
        close(cx);
        open(cx, h, pool, Review::empty());
        assert_eq!(stored_scope(cx), DEFAULT_SCOPE);
        assert_empty(cx, "No recorded results", true, "claim is not returned");
        close(cx);
    }
}

fn a_failed_background_check_keeps_the_default_opening(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    let inventory_failed = Outcome {
        review: Err(failure()),
        ..outcome(Review::empty())
    };
    for result in [Err(failure()), Ok(inventory_failed)] {
        let held = leave_a_sync_check(cx, h, pool);
        end(cx, h, Kind::Refresh, result);
        let toasts = toast_messages(cx);
        assert_eq!(toasts.len(), 1, "{toasts:?}");
        assert!(toasts[0].starts_with("Update check failed: "), "{toasts:?}");
        held.release(cx, h);
        assert_eq!(reopen(cx, h), DEFAULT_SCOPE);
        close(cx);
    }
}

fn switch(cx: &mut VisualTestContext, h: &Harness, target: &str) {
    h.target.update(cx, |m, cx| m.switch(target, cx));
    settle(cx, |cx| h.target.read(cx).state().active().id == target);
    redraw(cx);
}

fn loads_and_target_switches_stay_silent(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    let held = Held::new(pool);
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    close(cx);
    held.finish(cx, h);
    assert!(toast_messages(cx).is_empty(), "a plain load");

    let held = leave_a_sync_check(cx, h, pool);
    switch(cx, h, "wsl-ubuntu");
    switch(cx, h, "local");
    held.finish_stale(cx, h);
    assert!(toast_messages(cx).is_empty(), "a check of a left target");
    // The switch cleared the selection.
    assert_eq!(reopen(cx, h), DEFAULT_SCOPE);
    close(cx);
}

fn repositories_that_fail_in_the_background(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    // Local validation rejects this branch, so no provider is contacted.
    let repositories: Vec<_> = cx.update(|_, cx| {
        let library = h.central.read(cx).library().unwrap();
        let all = library.repositories.iter().map(|r| r.repository.clone());
        all.filter(|r| r.source_type == "github" && !r.is_unknown)
            .collect()
    });
    assert_eq!(repositories.len(), 1);
    let pool_for_seed = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            for r in repositories {
                db::create_or_update_skill_repository(
                    &pool_for_seed,
                    Some(&r.id),
                    &r.name,
                    &r.source_type,
                    r.owner.as_deref(),
                    r.repo.as_deref(),
                    Some("unsafe/branch"),
                    r.url.as_deref(),
                    false,
                )
                .await
                .unwrap();
            }
        }))
        .unwrap();

    tap(cx, "central-check-updates");
    tap(cx, "update-mode-sync");
    let held = Held::new(pool);
    tap(cx, "update-check");
    wait(cx, "close-check");
    close(cx);
    held.finish(cx, h);
    assert_eq!(toast_messages(cx), [ONE_FAILED]);
    expire_toasts(cx);

    assert_eq!(reopen(cx, h), SYNC_ALL_SCOPE);
    wait(cx, "update-tab-failed-active");
    let held = Held::new(pool);
    tap(cx, "retry-repository-0");
    tap(cx, "close-check");
    held.finish(cx, h);
    assert_eq!(
        toast_messages(cx),
        ["Re-checked 0 repository(s); 1 still failing"]
    );
    expire_toasts(cx);
    assert_eq!(reopen(cx, h), SYNC_ALL_SCOPE, "the retried result");
    wait(cx, "retry-repository-0");
    close(cx);
    assert_eq!(reopen(cx, h), DEFAULT_SCOPE);
    close(cx);
}

/// Both happen before the background result was read. The repository that a
/// check of all skills reads is rejected locally by now.
fn later_writes_and_checks_outdate_a_background_result(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    // Clear and every other write change the stored inventories, so an empty one
    // no longer proves that everything is up to date.
    leave_a_sync_check(cx, h, pool).finish(cx, h);
    end(cx, h, Kind::Write, Ok(outcome(Review::empty())));
    expire_toasts(cx);
    open(cx, h, pool, Review::empty());
    assert_eq!(stored_scope(cx), SYNC_SCOPE);
    assert_empty(cx, "No recorded results", true, "after a write");
    close(cx);

    // The result of a newer check was on screen. One that fails changes nothing.
    for (result, expected) in [
        (Err(failure()), SYNC_SCOPE),
        (Ok(outcome(updates(1))), DEFAULT_SCOPE),
    ] {
        leave_a_sync_check(cx, h, pool).finish(cx, h);
        tap(cx, "central-check-updates");
        let held = Held::new(pool);
        tap(cx, "update-check");
        wait(cx, "close-check");
        end(cx, h, Kind::Refresh, result);
        held.release(cx, h);
        close(cx);
        expire_toasts(cx);
        assert_eq!(reopen(cx, h), expected);
        close(cx);
    }
}

// DI-01 × DI-02: clear by delivery, not by opening the very result under test.
fn clear_before_first_open_keeps_only_the_long_checks_scope(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    tap(cx, "central-check-updates");
    tap(cx, "update-mode-sync");
    let held = Held::new(pool);
    tap(cx, "update-check");
    tap(cx, "close-check");
    assert!(modal_ids(cx).is_empty());
    end(cx, h, Kind::Refresh, Ok(outcome(updates(4))));
    held.finish(cx, h);
    assert_eq!(toast_messages(cx), [FINISHED]);
    expire_toasts(cx);
    end(cx, h, Kind::Write, Ok(outcome(Review::empty())));

    open(cx, h, pool, Review::empty());
    assert_eq!(stored_scope(cx), SYNC_ALL_SCOPE);
    assert_empty(cx, "No recorded results", true, "clear before first open");
    assert_frame(cx, Frame::Compact, "cleared long background inventory");
    close(cx);
    open(cx, h, pool, Review::empty());
    assert_eq!(stored_scope(cx), DEFAULT_SCOPE);
    assert_empty(cx, "No recorded results", true, "second opening");
    close(cx);
}

fn every_delivered_write_invalidates_the_single_slot(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    for other_target in [false, true] {
        leave_a_sync_check(cx, h, pool).finish(cx, h);
        expire_toasts(cx);
        if other_target {
            switch(cx, h, "wsl-ubuntu");
            end(cx, h, Kind::Write, Ok(outcome(Review::empty())));
            switch(cx, h, "local");
            settle(cx, |cx| h.central.read(cx).library().is_some());
        } else {
            end(cx, h, Kind::Write, Err(failure()));
        }
        assert!(toast_messages(cx).is_empty());
        open(cx, h, pool, Review::empty());
        assert_eq!(stored_scope(cx), SYNC_SCOPE);
        assert_empty(cx, "No recorded results", true, "invalidated by write");
        close(cx);
        assert_eq!(reopen(cx, h), DEFAULT_SCOPE);
        close(cx);
    }
}

fn a_write_from_a_previous_generation_is_not_delivered(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    use skillport_core::services::central_updates::inventory::{
        SkillRefreshMode, SkillRefreshScopeKind,
    };
    use skillport_desktop::models::central::updates::Command;
    use skillport_desktop::views::central::updates::Opener;

    leave_a_sync_check(cx, h, pool).finish(cx, h);
    expire_toasts(cx);
    // Unlike the delivered event above, let a real write cross a generation
    // change. It cannot affect the claim even after returning to Local.
    let held = Held::new(pool);
    let scope = Opener::default().request(SkillRefreshScopeKind::All, SkillRefreshMode::Regular);
    assert!(h.central.update(cx, |model, cx| {
        model.run_update("local", scope, Command::Clear, None, cx)
    }));
    switch(cx, h, "wsl-ubuntu");
    switch(cx, h, "local");
    held.finish_stale(cx, h);
    assert!(toast_messages(cx).is_empty(), "a write of a left target");
    open(cx, h, pool, Review::empty());
    assert_eq!(stored_scope(cx), SYNC_SCOPE);
    assert_empty(cx, CLEAN, false, "stale write ignored");
    close(cx);
}

fn other_entries_do_not_claim_a_check(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    leave_a_sync_check(cx, h, pool).finish(cx, h);
    expire_toasts(cx);
    tap(cx, "central-check-updates");
    wait(cx, "update-check");
    close(cx);

    let held = Held::new(pool);
    h.central.update(cx, |model, cx| {
        model.confirm_update(
            Confirm {
                id: "fail-skill-0".into(),
                target: "local".into(),
            },
            cx,
        )
    });
    end(cx, h, Kind::Preview, Ok(outcome(updates(1))));
    wait(cx, "confirm-update");
    held.release(cx, h);
    close(cx);

    h.central.update(cx, |_, cx| {
        cx.emit(Scanned {
            target: "local".into(),
            agent: "fixture".into(),
            review: std::sync::Arc::new(Review::empty()),
        });
    });
    wait(cx, "update-inventory-list");
    assert_empty(cx, "No recorded results", true, "scan cannot claim a check");
    assert_frame(cx, Frame::Compact, "empty Platform scan");
    close(cx);

    h.central.update(cx, |_, cx| {
        cx.emit(Scanned {
            target: "local".into(),
            agent: "fixture".into(),
            review: std::sync::Arc::new(review_with(&["update-tab-leftovers"], 4)),
        });
    });
    wait(cx, "edit-cleanup-3");
    assert_frame(cx, Frame::Workbench, "Platform scan with four leftovers");
    assert_in_action_bar(cx, &["apply-decisions"], "Platform scan");
    assert!(cx.debug_bounds("clear-inventory").is_none());
    close(cx);
    open(cx, h, pool, Review::empty());
    assert_eq!(stored_scope(cx), SYNC_SCOPE);
    assert_empty(cx, CLEAN, false, "only the ordinary opening claimed it");
    close(cx);
}

pub(super) enum BeforeSync {
    Direct,
    Retry(usize),
    StoredConfirmation,
}

/// The real preview uses the locally rejected branch set up above. Supply
/// the repository outcome through the same Preview event as the model.
pub(super) fn preview_repository(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
    mut review: Review,
    confirmation: BeforeSync,
) {
    tap(cx, "central-check-updates");
    tap(cx, "update-mode-sync");
    let held = Held::new(pool);
    tap(cx, "preview-repository");
    wait(cx, "update-stop");
    assert_workbench_dialog_size(cx, 1200., 800., 1024., 728., "running repository check");
    assert_in_action_bar(cx, &["update-stop"], "running repository preview");
    assert!(cx.debug_bounds("update-check").is_none());
    assert!(cx.debug_bounds("close-check").is_none());
    review.repository = true;
    let preview = |before_sync| {
        Ok(Outcome {
            before_sync,
            ..outcome(review)
        })
    };
    if matches!(confirmation, BeforeSync::StoredConfirmation) {
        end(cx, h, Kind::Preview, preview(vec!["fail-skill-0".into()]));
        held.release(cx, h);
        let pool = pool.clone();
        cx.foreground_executor()
            .block_test(runtime::spawn(async move {
                seed_manual_update(&pool, "fail-skill-0").await;
            }))
            .unwrap();
        tap(cx, "load");
        wait(cx, "update-select-fail-skill-0");
    } else if let BeforeSync::Retry(rows) = confirmation {
        // A busy model rejects the nested command. Retry from the error UI.
        end(cx, h, Kind::Preview, preview(vec!["upd-000".into()]));
        held.release(cx, h);
        let held = Held::new(pool);
        tap(cx, "load");
        end(cx, h, Kind::Preview, Ok(outcome(updates(rows))));
        held.release(cx, h);
    } else {
        end(cx, h, Kind::Preview, preview(Vec::new()));
        held.release(cx, h);
        return;
    }
    wait(cx, "defer-updates");
}

fn finish_write(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
    button: &'static str,
    review: Review,
) {
    let held = Held::new(pool);
    tap(cx, button);
    end(
        cx,
        h,
        Kind::Write,
        Ok(Outcome {
            report: Some(Report {
                succeeded: 1,
                ..Default::default()
            }),
            ..outcome(review)
        }),
    );
    held.release(cx, h);
}

fn repository_review_after_preview_or_confirmation(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    for (rows, confirm_rows, expected) in [(3, 4, Frame::Compact), (4, 3, Frame::Workbench)] {
        for queued in [false, true] {
            // Added opens first, even with a longer Skipped or hidden Unsupported list.
            let mut review = review_with(&["update-tab-added"], rows);
            review.skipped = review_with(&["update-tab-skipped"], 10).skipped;
            review.data.unsupported = review_with(&["update-tab-unsupported"], 10)
                .data
                .unsupported;
            let confirmation = if queued {
                BeforeSync::Retry(confirm_rows)
            } else {
                BeforeSync::Direct
            };
            preview_repository(cx, h, pool, review, confirmation);
            if queued {
                if rows == 3 {
                    assert_frame(cx, Frame::Workbench, "four queued updates");
                    tap(cx, "defer-updates");
                } else {
                    assert_frame(cx, Frame::Compact, "three queued updates");
                    let mut fresh = review_with(&["update-tab-added"], rows);
                    fresh.repository = true;
                    fresh.skipped = review_with(&["update-tab-skipped"], 10).skipped;
                    finish_write(cx, h, pool, "confirm-update", fresh);
                }
            }
            wait(cx, "update-tab-added-active");
            assert_frame(cx, expected, "repository review");
            assert_in_action_bar(cx, &["apply-decisions"], "repository review");
            for absent in [
                "update-tab-unsupported",
                "confirm-update",
                "defer-updates",
                "update-stop",
            ] {
                assert!(
                    cx.debug_bounds(absent).is_none(),
                    "{absent} in repository review"
                );
            }
            tap(cx, "update-tab-skipped");
            wait(cx, "update-tab-skipped-active");
            assert_frame(cx, expected, "skipped items");
            close(cx);
        }
    }
}

fn repository_reviews_distinguish_direct_queued_and_written(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    for existing in [false, true] {
        if existing {
            leave_a_sync_check(cx, h, pool).finish(cx, h);
            expire_toasts(cx);
        }
        preview_repository(cx, h, pool, Review::empty(), BeforeSync::Direct);
        assert_empty(cx, CLEAN, false, "direct repository preview");
        close(cx);
        open(cx, h, pool, Review::empty());
        if existing {
            assert_eq!(stored_scope(cx), SYNC_SCOPE);
            assert_empty(cx, CLEAN, false, "preview did not replace the result");
        } else {
            assert_eq!(stored_scope(cx), DEFAULT_SCOPE);
            assert_empty(cx, "No recorded results", true, "preview saved no result");
        }
        close(cx);
    }

    for apply in [false, true] {
        preview_repository(cx, h, pool, Review::empty(), BeforeSync::StoredConfirmation);
        if apply {
            let mut fresh = Review::empty();
            fresh.repository = true;
            finish_write(cx, h, pool, "confirm-update", fresh);
        } else {
            tap(cx, "defer-updates");
        }
        wait(cx, "update-tab-skipped");
        assert_empty(cx, "No entries in this category", false, "queued review");
        close(cx);
    }

    // Keep a missing skill. Sync now reads the regular inventory, rather than
    // resuming the repository preview that supplied the decision.
    preview_repository(
        cx,
        h,
        pool,
        review_with(&["update-tab-missing"], 1),
        BeforeSync::Direct,
    );
    tap(cx, "apply-decisions");
    finish_write(cx, h, pool, "approve-decisions", Review::empty());
    wait(cx, "update-tab-updates");
    assert_empty(cx, "No recorded results", true, "readback after Sync");
    close(cx);
}
