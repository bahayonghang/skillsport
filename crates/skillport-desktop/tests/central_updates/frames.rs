//! UC-08: two dialog heights per phase, stable bounds inside a phase, the list
//! surface and its empty states. Runs inside the one mounted shell of the parent.
use super::*;
use skillport_core::ipc_error::IpcError;
use skillport_desktop::models::central::updates::{Confirm, Outcome, Report};
use skillport_desktop::views::central::updates::Review;
use support::shell::{settle, Harness};

#[path = "first_screen.rs"]
mod first_screen;
#[cfg(windows)]
#[path = "holders.rs"]
mod holders;
#[path = "readback.rs"]
pub(super) mod readback;

const REGULAR_ROWS: [&str; 8] = [
    "update-tab-updates",
    "update-tab-added",
    "update-tab-missing",
    "update-tab-failed",
    "update-tab-duplicates",
    "update-tab-leftovers",
    "update-tab-orphans",
    "update-tab-unsupported",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Frame {
    Compact,
    Workbench,
}
use Frame::{Compact, Workbench};

impl Frame {
    fn for_rows(rows: usize) -> Self {
        if rows > 3 {
            Workbench
        } else {
            Compact
        }
    }
}

pub(super) fn check_frames_and_empty_states(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    // Let earlier toasts expire: they would cover the bottom-right action bar.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(9));
    redraw(cx);
    first_screen::scaled_layout(cx, h, pool);
    check_form_fits_the_compact_frame(cx);
    short_lists_fit_the_compact_frame(cx, h, pool);
    small_windows_and_large_text_reach_the_last_item(cx, h, pool);

    // A manual skill is checked without contacting a provider.
    tap(cx, "skill-card-select-fail-skill-0");
    readback::ordinary(cx, h, pool);
    first_screen::check_opening_list(cx, h, pool);
    first_screen::check_failure_layout(cx, h, pool);
    every_phase_has_its_frame(cx, h, pool);
    confirmations_and_results_have_their_frame(cx, h, pool);
    repository_review_measures_its_four_buckets(cx, h, pool);
    bounds_stay_fixed_inside_an_inventory(cx, h, pool);
    reloads_keep_the_frame_until_data_arrives(cx, h, pool);
    empty_buckets_say_what_is_known(cx, h, pool);
    write_rows::check_write_results(cx, h, pool);
    #[cfg(windows)]
    holders::check(cx, h, pool);
    tap(cx, "skill-card-select-fail-skill-0");
    write_rows::leave_target(cx, h, pool);
}

/// While the only SQLite connection is held, commands of the dialog stay
/// pending, so a test decides when and with what they finish.
pub(super) struct Held {
    release: std::sync::mpsc::Sender<()>,
    // Dropping the handle would abort the task and free the connection.
    _task: runtime::TaskHandle<()>,
}

impl Held {
    pub(super) fn new(pool: &db::DbPool) -> Self {
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let pool = pool.clone();
        let task = runtime::spawn(async move {
            let _conn = pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");
        Self {
            release: release_tx,
            _task: task,
        }
    }

    /// Let the real command finish and report its own result.
    pub(super) fn finish(self, cx: &mut VisualTestContext, h: &Harness) {
        let _ = self.release.send(());
        settle(cx, |cx| !h.central.read(cx).mutating());
        redraw(cx);
    }

    /// Changing generation already cleared `mutating`. Wait for the actual
    /// command (including readback) to exit, then drain its GPUI continuation.
    pub(super) fn finish_stale(self, cx: &mut VisualTestContext, h: &Harness) {
        let runtime = cx
            .foreground_executor()
            .block_test(runtime::spawn(async {
                tokio::runtime::Handle::current().metrics()
            }))
            .unwrap();
        self.release.send(()).unwrap();
        settle(cx, |cx| {
            runtime.num_alive_tasks() == 0 && h.central.read(cx).library().is_some()
        });
        cx.run_until_parked();
    }

    /// Let the real command finish; the dialog no longer waits for it.
    pub(super) fn release(self, cx: &mut VisualTestContext, h: &Harness) {
        self.finish(cx, h);
        // The dialog must ignore the late event of the real command.
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);
    }
}

pub(super) fn answer(cx: &mut VisualTestContext, h: &Harness, result: Result<Outcome, IpcError>) {
    h.central
        .update(cx, |model, cx| cx.emit(updated(model, result)));
    redraw(cx);
    redraw(cx);
}

pub(super) fn outcome(review: Review) -> Outcome {
    Outcome {
        mirror: None,
        reset: None,
        before_sync: Vec::new(),
        report: None,
        review: Ok(std::sync::Arc::new(review)),
    }
}

pub(super) fn failure() -> IpcError {
    IpcError::from("central.fixture:unreachable")
}

/// `rows` rows in every bucket that `tabs` names, with delete previews.
pub(super) fn review_with(tabs: &[&str], rows: usize) -> Review {
    let mut source = multi_digit_regular_review();
    let mut review = Review::empty();
    review.data.generated_at = "2026-12-22T08:00:00Z".into();
    for tab in tabs {
        match *tab {
            "update-tab-updates" => {
                review.data.updatable = source.data.updatable.drain(..rows).collect()
            }
            "update-tab-added" => {
                review.data.remote_added = source.data.remote_added.drain(..rows).collect()
            }
            "update-tab-skipped" => {
                review.skipped = source.data.remote_added.drain(..rows).collect()
            }
            "update-tab-missing" => {
                review.data.remote_missing = source.data.remote_missing.drain(..rows).collect()
            }
            "update-tab-failed" => {
                review.data.failed_repositories =
                    source.data.failed_repositories.drain(..rows).collect()
            }
            "update-tab-duplicates" => {
                review.data.platform_duplicates =
                    source.data.platform_duplicates.drain(..rows).collect()
            }
            "update-tab-leftovers" => {
                review.data.deleted_platform_copies =
                    source.data.deleted_platform_copies.drain(..rows).collect()
            }
            "update-tab-orphans" => {
                review.data.orphans = source.data.orphans.drain(..rows).collect()
            }
            "update-tab-unsupported" => {
                review.data.unsupported = source.data.unsupported.drain(..rows).collect()
            }
            other => panic!("unknown bucket {other}"),
        }
    }
    for item in &review.data.remote_missing {
        let id = item.state.skill_id.clone();
        review.previews.insert(
            id.clone(),
            serde_json::from_value(serde_json::json!({
                "skill_id": id, "skill_name": id, "central_path": "/tmp/uc08",
                "copy_installations": [], "auto_removed_agent_ids": []
            }))
            .unwrap(),
        );
    }
    review
}

pub(super) fn updates(rows: usize) -> Review {
    review_with(&["update-tab-updates"], rows)
}

pub(super) fn open(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool, review: Review) {
    open_center_with_review(cx, h, pool, review, "update-inventory-list");
}

pub(super) fn close(cx: &mut VisualTestContext) {
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

fn surface(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    redraw(cx);
    cx.debug_bounds("modal-surface").expect("modal-surface")
}

/// The frame of the current phase in every supported viewport.
pub(super) fn assert_frame(cx: &mut VisualTestContext, frame: Frame, label: &str) {
    for (vw, vh, ew, compact, workbench) in [
        (760., 480., 728., 408., 408.),
        (1024., 640., 992., 480., 568.),
        (1920., 1080., 1024., 480., 760.),
        // Restores the default window of the parent test.
        (1200., 800., 1024., 480., 728.),
    ] {
        cx.simulate_resize(size(px(vw), px(vh)));
        redraw(cx);
        redraw(cx);
        let label = format!("{label}, {frame:?} @ {vw}x{vh}");
        match frame {
            Compact => assert_compact_dialog_size(cx, vw, vh, ew, compact, &label),
            Workbench => assert_workbench_dialog_size(cx, vw, vh, ew, workbench, &label),
        }
    }
}

pub(super) fn wheel(cx: &mut VisualTestContext, over: Bounds<Pixels>, dy: f32) {
    cx.simulate_event(ScrollEvent {
        position: over.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(dy))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
}

/// `last` is fully inside `area` and the wheel moves nothing.
pub(super) fn assert_no_scroll(
    cx: &mut VisualTestContext,
    area: &'static str,
    last: &'static str,
    label: &str,
) {
    let outer = cx.debug_bounds(area).unwrap();
    let before = cx
        .debug_bounds(last)
        .unwrap_or_else(|| panic!("{label}: missing {last}"));
    assert_inside(outer, before, label);
    let bar = cx.debug_bounds("update-action-bar").expect("action bar");
    assert!(
        before.bottom() <= bar.origin.y + px(1.),
        "{label}: {last} {before:?} runs under the action bar {bar:?}"
    );
    wheel(cx, before, -400.);
    assert_eq!(
        cx.debug_bounds(last),
        Some(before),
        "{label}: must not scroll"
    );
}

fn check_form_fits_the_compact_frame(cx: &mut VisualTestContext) {
    tap(cx, "central-check-updates");
    wait(cx, "check-default-preference");
    assert_frame(cx, Compact, "check form");
    for (vw, vh) in [(1024., 640.), (1920., 1080.)] {
        cx.simulate_resize(size(px(vw), px(vh)));
        for language in [Language::Zh, Language::En] {
            switch_text_language(cx, language);
            for mode in ["update-mode-regular", "update-mode-sync"] {
                tap(cx, mode);
                redraw(cx);
                assert_eq!(
                    cx.debug_bounds("preview-repository").is_some(),
                    mode == "update-mode-sync"
                );
                let label = format!("check form {mode} {language:?} @ {vw}x{vh}");
                assert_no_scroll(cx, "center-body", "check-default-preference", &label);
            }
        }
    }

    // Small windows and large text scroll inside the dialog.
    for (vw, vh, percent) in [(760., 480., 100), (1024., 640., 150), (760., 480., 150)] {
        cx.simulate_resize(size(px(vw), px(vh)));
        set_font_percent(cx, percent);
        for language in [Language::Zh, Language::En] {
            switch_text_language(cx, language);
            let label = format!("check form {language:?} {percent}% @ {vw}x{vh}");
            let bar = assert_in_action_bar(cx, &["update-check"], &label);
            let body = cx.debug_bounds("center-body").unwrap();
            wheel(cx, body, -4000.);
            let last = cx.debug_bounds("check-default-preference").unwrap();
            assert!(
                last.origin.y >= body.origin.y - px(1.) && last.bottom() <= bar.origin.y + px(1.),
                "{label}: cannot reach the last item: {last:?} in {body:?}"
            );
        }
    }
    set_font_percent(cx, 100);
    cx.simulate_resize(size(px(1200.), px(800.)));
    close(cx);
}

fn short_lists_fit_the_compact_frame(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    open(cx, h, pool, review_with(&REGULAR_ROWS, 3));
    assert_frame(cx, Compact, "three rows in every bucket");
    for (vw, vh) in [(1024., 640.), (1920., 1080.)] {
        cx.simulate_resize(size(px(vw), px(vh)));
        for language in [Language::Zh, Language::En] {
            switch_text_language(cx, language);
            for tab in REGULAR_ROWS {
                tap(cx, tab);
                let label = format!("{tab} {language:?} @ {vw}x{vh}");
                assert_no_scroll(cx, "update-list-surface", "update-row-2", &label);
                // The card surrounds the rows and leaves a gap above the footer.
                let list = cx.debug_bounds("update-inventory-list").unwrap();
                let card = cx.debug_bounds("update-list-surface").unwrap();
                let bar = cx.debug_bounds("update-action-bar").unwrap();
                assert_inside(list, card, &label);
                assert!(card.bottom() < bar.origin.y, "{label}: {card:?}, {bar:?}");
            }
        }
    }
    cx.simulate_resize(size(px(1200.), px(800.)));
    close(cx);
}

fn small_windows_and_large_text_reach_the_last_item(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    for (rows, last) in [(3, "update-row-2"), (10, "update-row-9")] {
        open(cx, h, pool, review_with(&REGULAR_ROWS, rows));
        for (vw, vh, percent) in [(760., 480., 100), (1024., 640., 150), (760., 480., 150)] {
            cx.simulate_resize(size(px(vw), px(vh)));
            set_font_percent(cx, percent);
            for language in [Language::Zh, Language::En] {
                switch_text_language(cx, language);
                // The bucket with the tallest controls, and the widest footer.
                for tab in ["update-tab-updates", "update-tab-leftovers"] {
                    let label = format!("{rows} rows {tab} {language:?} {percent}% @ {vw}x{vh}");
                    let body = cx.debug_bounds("center-body").unwrap();
                    wheel(cx, body, 4000.);
                    // Tabs may sit outside the visible part; the keyboard still reaches them.
                    tap(cx, tab);
                    let bar = assert_in_action_bar(
                        cx,
                        &["clear-inventory", "apply-decisions"],
                        &format!("{label} footer"),
                    );
                    let body = cx.debug_bounds("center-body").unwrap();
                    wheel(cx, body, -4000.);
                    // The strips are up now, so the pointer can rest on the list itself.
                    let list = cx.debug_bounds("update-list-surface").unwrap();
                    wheel(cx, list, -4000.);
                    let reached = cx
                        .debug_bounds(last)
                        .unwrap_or_else(|| panic!("{label}: {last} is not rendered"));
                    let card = cx.debug_bounds("update-list-surface").unwrap();
                    assert!(
                        reached.origin.y >= card.origin.y.max(body.origin.y) - px(1.)
                            && reached.bottom() <= card.bottom().min(bar.origin.y) + px(1.),
                        "{label}: cannot reach the last row: {reached:?} in {card:?}, bar {bar:?}"
                    );
                }
            }
        }
        set_font_percent(cx, 100);
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
        close(cx);
    }
}

fn reach_last_above_fixed_bar(
    cx: &mut VisualTestContext,
    region: &'static str,
    last: &'static str,
    action: &'static str,
) {
    cx.simulate_resize(size(px(760.), px(480.)));
    set_font_percent(cx, 150);
    let bar = assert_in_action_bar(cx, &[action], last);
    let body = cx.debug_bounds("center-body").unwrap();
    wheel(cx, body, -4000.);
    let list = cx.debug_bounds(region).unwrap();
    wheel(cx, list, -4000.);
    let row = cx
        .debug_bounds(last)
        .unwrap_or_else(|| panic!("cannot reach {last}"));
    assert!(
        row.origin.y >= body.origin.y - px(1.)
            && row.bottom() <= body.bottom().min(bar.origin.y) + px(1.),
        "{last}: cannot scroll the full row above the footer: {row:?} in {body:?}"
    );
    if region == "reset-preview-list" {
        // 150%：标题和路径各占一行，含间隙至少需要 57 个逻辑像素。
        assert!(row.size.height >= px(57.), "reset text clipped: {row:?}");
    }
    assert_eq!(assert_in_action_bar(cx, &[action], last), bar);
    set_font_percent(cx, 100);
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);
}

fn every_phase_has_its_frame(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    // The first load starts compact, then the opening list decides.
    let held = Held::new(pool);
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    assert_frame(cx, Compact, "first load");
    answer(cx, h, Ok(outcome(updates(4))));
    assert_frame(cx, Workbench, "four rows");
    held.release(cx, h);

    // A failed check returns to the inventory it kept.
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    assert!(cx.debug_bounds("update-inventory-list").is_none());
    assert_frame(cx, Workbench, "check progress");
    answer(cx, h, Err(failure()));
    wait(cx, "update-select-upd-003");
    assert_frame(cx, Workbench, "failed check keeps the inventory");
    held.release(cx, h);

    // A retry that leaves three rows.
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    answer(cx, h, Ok(outcome(review_with(&["update-tab-failed"], 4))));
    assert_frame(cx, Workbench, "four failed repositories");
    held.release(cx, h);
    let held = Held::new(pool);
    tap(cx, "retry-repository-0");
    assert_frame(cx, Workbench, "retry progress");
    answer(cx, h, Ok(outcome(review_with(&["update-tab-failed"], 3))));
    assert_frame(cx, Compact, "three failed repositories");
    held.release(cx, h);
    close(cx);

    // The reset preview is measured by its own list.
    for (inventory, preview) in [(4, 1), (4, 3), (1, 4)] {
        let mut review = updates(inventory);
        review.data.unsupported = review_with(&["update-tab-unsupported"], 1).data.unsupported;
        open(cx, h, pool, review);
        tap(cx, "update-tab-unsupported");
        let label = format!("{inventory} rows, {preview} in the reset preview");
        let before = surface(cx);
        let held = Held::new(pool);
        tap(cx, "preview-reset");
        assert_eq!(surface(cx), before, "{label}: preparing keeps the frame");
        assert!(cx.debug_bounds("apply-decisions").is_none());
        assert!(cx.debug_bounds("confirm-reset").is_none());
        let previews: Vec<_> = (0..preview)
            .map(|i| {
                serde_json::json!({
                    "skill_id": format!("uc08-reset-{i}"), "skill_name": format!("Reset {i}"),
                    "central_path": "/tmp/uc08", "copy_installations": [],
                    "auto_removed_agent_ids": []
                })
            })
            .collect();
        let reset = serde_json::from_value(serde_json::json!({
            "previews": previews, "failed": []
        }))
        .unwrap();
        answer(
            cx,
            h,
            Ok(Outcome {
                reset: Some(std::sync::Arc::new(reset)),
                ..outcome(Review::empty())
            }),
        );
        wait(cx, "reset-uc08-reset-0");
        assert_frame(cx, Frame::for_rows(preview), &label);
        assert_in_action_bar(cx, &["cancel-reset", "confirm-reset"], &label);
        assert!(cx.debug_bounds("apply-decisions").is_none());
        if preview == 4 {
            reach_last_above_fixed_bar(
                cx,
                "reset-preview-list",
                "reset-uc08-reset-3",
                "confirm-reset",
            );
        }
        held.release(cx, h);
        tap(cx, "cancel-reset");
        wait(cx, "update-tab-unsupported-active");
        assert_in_action_bar(cx, &["apply-decisions"], &label);
        assert!(cx.debug_bounds("confirm-reset").is_none());
        assert_frame(
            cx,
            Frame::for_rows(inventory),
            &format!("{label}, cancelled"),
        );
        close(cx);
    }
}

fn confirmations_and_results_have_their_frame(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    let report = |failures: usize| Report {
        succeeded: 1,
        failures: (0..failures)
            .map(|i| {
                skillport_core::services::central_updates::inventory::SkillUpdateApplyFailure::new(
                    "update",
                    format!("uc08-failure-{i}"),
                )
            })
            .collect(),
        ..Default::default()
    };
    for rows in [1, 3, 4] {
        let target = cx.update(|_, cx| h.central.read(cx).library().unwrap().target.clone());
        let held = Held::new(pool);
        h.central.update(cx, |model, cx| {
            model.confirm_update(
                Confirm {
                    id: "fail-skill-0".into(),
                    target,
                },
                cx,
            )
        });
        wait(cx, "modal-surface");
        assert_frame(cx, Compact, "loading the confirmation");
        answer(cx, h, Ok(outcome(updates(rows))));
        wait(cx, "confirm-update");
        assert_frame(
            cx,
            Frame::for_rows(rows),
            &format!("{rows} updates to confirm"),
        );
        if rows == 4 {
            reach_last_above_fixed_bar(cx, "update-list-surface", "update-row-3", "confirm-update");
        }
        held.release(cx, h);

        let held = Held::new(pool);
        tap(cx, "confirm-update");
        wait(cx, "update-stop");
        assert_frame(cx, Compact, "write progress");
        answer(
            cx,
            h,
            Ok(Outcome {
                report: Some(report(5)),
                ..outcome(updates(rows))
            }),
        );
        wait(cx, "update-result");
        assert_frame(cx, Compact, "result summary");
        tap(cx, "view-update-errors");
        wait(cx, "update-errors-list");
        assert_frame(cx, Compact, "failure details of the summary");
        held.release(cx, h);
        close(cx);
    }

    // A result above a remaining inventory keeps the frame of that inventory.
    for rows in [3, 4] {
        open(cx, h, pool, updates(rows));
        tap(cx, "apply-decisions");
        wait(cx, "approve-decisions");
        assert!(
            cx.debug_bounds("update-approval-body").is_some()
                && cx.debug_bounds("approval-review-list").is_some()
                && cx.debug_bounds("apply-review-0").is_some(),
            "non-destructive approval ({rows} updates) must render summary + review list"
        );
        let held = Held::new(pool);
        tap(cx, "approve-decisions");
        wait(cx, "update-progress-hero");
        assert!(
            cx.debug_bounds("update-progress-metrics").is_some()
                && cx.debug_bounds("update-progress-activity").is_some(),
            "write progress must render structured hero, metrics, and activity cards"
        );
        assert_frame(cx, Compact, "apply progress");
        answer(
            cx,
            h,
            Ok(Outcome {
                report: Some(report(5)),
                ..outcome(updates(rows))
            }),
        );
        wait(cx, "update-inventory-list");
        let label = format!("result above {rows} rows");
        assert_frame(cx, Frame::for_rows(rows), &label);
        let before = surface(cx);
        tap(cx, "view-update-errors");
        wait(cx, "update-errors-list");
        assert_eq!(surface(cx), before, "{label}: expanded failures");
        assert!(cx.debug_bounds("update-inventory-list").is_none());
        if rows == 4 {
            reach_last_above_fixed_bar(
                cx,
                "update-list-surface",
                "update-error-4",
                "apply-decisions",
            );
        }
        held.release(cx, h);
        close(cx);
    }
}

fn repository_review_measures_its_four_buckets(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    // Rows of buckets that a repository review hides do not count.
    let hidden = [
        "update-tab-updates",
        "update-tab-orphans",
        "update-tab-unsupported",
    ];
    for tab in [
        "update-tab-added",
        "update-tab-skipped",
        "update-tab-missing",
        "update-tab-failed",
    ] {
        for rows in [3, 4] {
            let mut review = review_with(&hidden, 10);
            let visible = review_with(&[tab], rows);
            review.repository = true;
            review.skipped = visible.skipped;
            review.previews = visible.previews;
            review.data.remote_added = visible.data.remote_added;
            review.data.remote_missing = visible.data.remote_missing;
            review.data.failed_repositories = visible.data.failed_repositories;
            open(cx, h, pool, review);
            assert_frame(cx, Frame::for_rows(rows), &format!("{rows} rows in {tab}"));
            let before = surface(cx);
            for other in [
                "update-tab-added",
                "update-tab-skipped",
                "update-tab-failed",
            ] {
                tap(cx, other);
                assert_eq!(
                    surface(cx),
                    before,
                    "{rows} rows in {tab}, {other} selected"
                );
            }
            close(cx);
        }
    }
}

fn bounds_stay_fixed_inside_an_inventory(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    for rows in [3, 4] {
        // One long bucket next to short and empty ones.
        let mut review = updates(rows);
        let short = review_with(&["update-tab-missing", "update-tab-leftovers"], 1);
        review.data.remote_missing = short.data.remote_missing;
        review.data.deleted_platform_copies = short.data.deleted_platform_copies;
        review.previews = short.previews;
        review.data.remote_added = review_with(&["update-tab-added"], 2).data.remote_added;
        open(cx, h, pool, review);
        assert_frame(cx, Frame::for_rows(rows), "mixed inventory");
        let before = surface(cx);
        let same = |cx: &mut VisualTestContext, step: &str| {
            assert_eq!(surface(cx), before, "{rows} rows: {step}");
        };
        for tab in REGULAR_ROWS {
            tap(cx, tab);
            same(cx, tab);
        }

        tap(cx, "update-tab-updates");
        for (step, ready) in [
            ("update-select-upd-000", "update-inventory-list"),
            ("toggle-selection", "update-inventory-list"),
            ("update-source-0", "source-details"),
            ("done-edit", "update-inventory-list"),
            ("force-update", "approve-decisions"),
            ("cancel-decisions", "update-inventory-list"),
            ("clear-inventory", "approve-decisions"),
            ("cancel-decisions", "update-inventory-list"),
            ("apply-decisions", "approve-decisions"),
            ("cancel-decisions", "update-inventory-list"),
            ("update-tab-added", "edit-addition-0"),
            ("edit-addition-0", "done-edit"),
            ("done-edit", "update-inventory-list"),
            ("update-tab-missing", "update-missing-detail-0"),
            ("update-missing-toggle-0", "update-inventory-list"),
            ("update-missing-detail-0", "done-edit"),
            ("done-edit", "update-inventory-list"),
            ("apply-decisions", "delete-review-miss-0"),
            ("cancel-decisions", "update-inventory-list"),
            ("update-tab-leftovers", "cleanup-all"),
            ("cleanup-select", "update-inventory-list"),
            ("edit-cleanup-0", "cleanup-path-0"),
            ("done-edit", "update-inventory-list"),
            ("cleanup-all", "cleanup-review-0"),
            ("cancel-decisions", "update-inventory-list"),
        ] {
            tap(cx, step);
            wait(cx, ready);
            same(cx, step);
        }
        close(cx);
    }
}

fn reloads_keep_the_frame_until_data_arrives(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
) {
    let change = |cx: &mut VisualTestContext, select: &'static str, key: &str| {
        tap(cx, select);
        press(cx, key);
        press(cx, "enter");
        assert!(
            cx.debug_bounds("update-inventory-list").is_none(),
            "{select}: the reload is pending"
        );
        assert!(cx.debug_bounds("update-toolbar").is_none());
        assert!(cx.debug_bounds("update-action-bar").is_none());
        assert!(cx.debug_bounds("apply-decisions").is_none());
    };
    open(cx, h, pool, updates(4));

    // Observe the same unconstrained viewport throughout both scope changes.
    cx.simulate_resize(size(px(1920.), px(1080.)));
    redraw(cx);
    let loaded = |cx: &mut VisualTestContext, rows| {
        let label = "scope readback";
        assert_in_action_bar(cx, &["apply-decisions", "clear-inventory"], label);
        assert!(cx.debug_bounds("update-select-upd-002").is_some());
        assert_eq!(
            cx.debug_bounds("update-select-upd-003").is_some(),
            rows == 4
        );
        if rows == 4 {
            assert_workbench_dialog_size(cx, 1920., 1080., 1024., 760., label);
            assert_footer_selection(cx, "4 updates", "Apply selected (4)");
        } else {
            assert_compact_dialog_size(cx, 1920., 1080., 1024., 480., label);
            assert_footer_selection(cx, "3 updates", "Apply selected (3)");
        }
    };
    loaded(cx, 4);
    for (key, scope, rows) in [
        ("up", "Scope: All", 3),
        ("down", "Scope: Current results", 4),
    ] {
        tap(cx, "update-select-upd-000");
        let before = surface(cx);
        let held = Held::new(pool);
        change(cx, "update-scope", key);
        assert_eq!(surface(cx), before, "{scope} pending");
        answer(cx, h, Ok(outcome(updates(rows))));
        loaded(cx, rows);
        assert_eq!(accessible_nodes(cx, "select-trigger")[0].0, scope);
        held.release(cx, h);
    }
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);
    let workbench = surface(cx);

    // Mode: a long inventory becomes short, and back.
    tap(cx, "update-select-upd-000");
    let held = Held::new(pool);
    change(cx, "update-mode", "down");
    assert_eq!(surface(cx), workbench, "long: reload pending");
    answer(cx, h, Ok(outcome(updates(1))));
    assert_footer_selection(cx, "1 update", "Apply selected (1)");
    assert_frame(cx, Compact, "long became short");
    held.release(cx, h);
    let compact = surface(cx);
    let held = Held::new(pool);
    change(cx, "update-mode", "up");
    assert_eq!(surface(cx), compact, "short: reload pending");
    answer(cx, h, Ok(outcome(updates(4))));
    assert_frame(cx, Workbench, "short became long");
    held.release(cx, h);

    // Scope: same rule, then a load that fails offers Retry in the compact frame.
    let held = Held::new(pool);
    change(cx, "update-scope", "up");
    assert_eq!(surface(cx), workbench, "scope: reload pending");
    assert!(cx.debug_bounds("load").is_none());
    answer(cx, h, Err(failure()));
    wait(cx, "load");
    assert_frame(cx, Compact, "failed load");
    held.release(cx, h);
    let held = Held::new(pool);
    tap(cx, "load");
    assert_eq!(surface(cx), compact, "retry pending");
    answer(cx, h, Ok(outcome(updates(4))));
    assert_frame(cx, Workbench, "retry succeeded");
    held.release(cx, h);
    close(cx);
}

pub(super) fn assert_empty(cx: &mut VisualTestContext, title: &str, guides: bool, label: &str) {
    let selector: &'static str = Box::leak(format!("update-empty:{title}").into_boxed_str());
    redraw(cx);
    let empty = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{label}: expected {title:?}"));
    let card = cx.debug_bounds("update-list-surface").unwrap();
    assert_inside(card, empty, label);
    assert!(
        (empty.center().x - card.center().x).abs() <= px(1.)
            && (empty.center().y - card.center().y).abs() <= px(1.),
        "{label}: {empty:?} must be centred in {card:?}"
    );
    assert_eq!(
        cx.debug_bounds("empty-start-check").is_some(),
        guides,
        "{label}: check action"
    );
}

fn empty_buckets_say_what_is_known(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    const BUCKET: &str = "No entries in this category";
    const ORPHANS: &str = "Orphan detection not yet implemented";
    const CLEAN: &str = "Everything is up to date";
    const UNKNOWN: &str = "No recorded results";
    let bucket_text = |tab: &str| {
        if tab == "update-tab-orphans" {
            ORPHANS
        } else {
            BUCKET
        }
    };

    // 1) One empty bucket next to a filled one, even right after a check.
    open(cx, h, pool, updates(1));
    for tab in &REGULAR_ROWS[1..] {
        tap(cx, tab);
        assert_empty(cx, bucket_text(tab), false, tab);
    }
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    answer(cx, h, Ok(outcome(updates(1))));
    tap(cx, "update-tab-added");
    assert_empty(cx, BUCKET, false, "one bucket after a check");
    held.release(cx, h);

    // 2) A check that succeeded and left every bucket empty.
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    answer(cx, h, Ok(outcome(Review::empty())));
    held.release(cx, h);
    assert_frame(cx, Compact, "empty inventory");
    for tab in REGULAR_ROWS {
        tap(cx, tab);
        assert_empty(cx, CLEAN, false, tab);
    }
    switch_text_language(cx, Language::Zh);
    assert_empty(cx, "所有内容都是最新的", false, "clean check, ZH");
    switch_text_language(cx, Language::En);

    // A stored inventory of another mode proves nothing.
    let held = Held::new(pool);
    tap(cx, "update-mode");
    press(cx, "down enter");
    answer(cx, h, Ok(outcome(Review::empty())));
    assert_empty(cx, UNKNOWN, true, "reloaded after a clean check");
    held.release(cx, h);

    // 3) Clear, through the real command.
    let held = Held::new(pool);
    tap(cx, "refresh-inventory");
    answer(cx, h, Ok(outcome(Review::empty())));
    assert_empty(cx, CLEAN, false, "clean again");
    held.release(cx, h);
    tap(cx, "clear-inventory");
    tap(cx, "approve-decisions");
    settle(cx, |cx| !h.central.read(cx).mutating());
    wait(cx, "update-inventory-list");
    for tab in REGULAR_ROWS {
        tap(cx, tab);
        assert_empty(cx, UNKNOWN, true, tab);
    }
    for (language, title) in [(Language::Zh, "没有检查结果记录"), (Language::En, UNKNOWN)] {
        switch_text_language(cx, language);
        cx.simulate_resize(size(px(1024.), px(640.)));
        redraw(cx);
        assert_empty(cx, title, true, "cleared @ 1024x640");
        assert_no_scroll(
            cx,
            "update-list-surface",
            "empty-start-check",
            "cleared @ 1024x640",
        );
    }
    // On the smallest window with large text the guidance is reachable by scrolling.
    cx.simulate_resize(size(px(760.), px(480.)));
    set_font_percent(cx, 150);
    let body = cx.debug_bounds("center-body").unwrap();
    wheel(cx, body, -4000.);
    let bar = assert_in_action_bar(
        cx,
        &["clear-inventory", "apply-decisions"],
        "cleared, small",
    );
    let start = cx.debug_bounds("empty-start-check").unwrap();
    assert!(
        start.origin.y >= body.origin.y && start.bottom() <= bar.origin.y,
        "start check {start:?} is reachable above {bar:?}"
    );
    set_font_percent(cx, 100);
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);
    // The guidance starts the check of the shown scope.
    let held = Held::new(pool);
    tap(cx, "empty-start-check");
    assert!(cx.debug_bounds("update-inventory-list").is_none());
    assert_frame(cx, Workbench, "check started from the empty inventory");

    // 4) Only failures: no bucket claims to be up to date.
    answer(cx, h, Ok(outcome(review_with(&["update-tab-failed"], 1))));
    held.release(cx, h);
    wait(cx, "update-tab-failed-active");
    wait(cx, "update-row-0");
    wait(cx, "retry-repository-0");
    for tab in REGULAR_ROWS {
        if tab != "update-tab-failed" {
            tap(cx, tab);
            assert_empty(cx, bucket_text(tab), false, tab);
        }
    }
    tap(cx, "update-tab-failed");
    wait(cx, "retry-repository-0");
    close(cx);
}

#[cfg(windows)]
#[path = "retry.rs"]
pub(super) mod retry;
#[path = "write_rows.rs"]
mod write_rows;
