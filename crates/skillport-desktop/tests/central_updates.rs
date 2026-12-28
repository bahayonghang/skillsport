//! One process owns the app-data override. No live network provider calls.
#[path = "central_updates/frames.rs"]
mod frames;
#[path = "central_updates/progress.rs"]
mod progress;
#[path = "central_updates/results.rs"]
mod results;
mod support;
use gpui::{
    point, px, size, Bounds, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::i18n::{set_language, Language};
use skillport_desktop::theme;
use skillport_desktop::theme::tokens::size as token_size;
use skillport_desktop::theme::typography::{FontPreference, FontScale};
use skillport_desktop::ui::clamp_dialog_size;
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

fn wait(cx: &mut VisualTestContext, id: &'static str) {
    let start = std::time::Instant::now();
    while start.elapsed() < support::shell::PATIENCE {
        redraw(cx);
        if cx.debug_bounds(id).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {id}, modals {:?}", modal_ids(cx))
}
/// What the model emits when a load ends with `result`.
fn updated(
    result: Result<
        skillport_desktop::models::central::updates::Outcome,
        skillport_core::ipc_error::IpcError,
    >,
) -> skillport_desktop::models::central::updates::Updated {
    skillport_desktop::models::central::updates::Updated {
        kind: skillport_desktop::models::central::updates::Kind::Load,
        result,
    }
}
fn tap(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let p = cx.debug_bounds(id).unwrap().center();
    click(cx, p.x, p.y)
}

fn assert_centered_dialog(
    cx: &mut VisualTestContext,
    viewport_w: f32,
    viewport_h: f32,
    label: &str,
) {
    wait(cx, "modal-surface");
    wait(cx, "dialog-close");
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let left_margin = surface.origin.x;
    let right_margin = px(viewport_w) - surface.right();
    assert!(
        (left_margin - right_margin).abs() <= px(2.),
        "{label}: expected centered dialog, got left={left_margin:?}, right={right_margin:?}, bounds={surface:?}"
    );
    assert!(
        left_margin > px(4.) && right_margin > px(4.),
        "{label}: centered dialog must not hug right edge like a sheet: {surface:?}"
    );
    assert!(
        surface.origin.y >= token_size::TITLE_BAR,
        "{label}: dialog must stay below title bar: {surface:?}"
    );
    assert!(
        surface.bottom() <= px(viewport_h) + px(1.),
        "{label}: dialog must not overflow viewport bottom {viewport_h}: {surface:?}"
    );
}

fn assert_compact_dialog_size(
    cx: &mut VisualTestContext,
    viewport_w: f32,
    viewport_h: f32,
    expected_w: f32,
    expected_h: f32,
    label: &str,
) {
    let cap = token_size::UPDATE_DIALOG_COMPACT_H;
    assert_dialog_size(
        cx, cap, viewport_w, viewport_h, expected_w, expected_h, label,
    );
}

fn assert_workbench_dialog_size(
    cx: &mut VisualTestContext,
    viewport_w: f32,
    viewport_h: f32,
    expected_w: f32,
    expected_h: f32,
    label: &str,
) {
    let cap = token_size::UPDATE_DIALOG_MAX_H;
    assert_dialog_size(
        cx, cap, viewport_w, viewport_h, expected_w, expected_h, label,
    );
}

fn assert_dialog_size(
    cx: &mut VisualTestContext,
    height_cap: Pixels,
    viewport_w: f32,
    viewport_h: f32,
    expected_w: f32,
    expected_h: f32,
    label: &str,
) {
    assert_centered_dialog(cx, viewport_w, viewport_h, label);
    let expected = clamp_dialog_size(
        size(px(viewport_w), px(viewport_h)),
        token_size::UPDATE_DIALOG_W,
        Some(height_cap),
    );
    assert_eq!(
        expected.width,
        px(expected_w),
        "{label}: shared clamp width"
    );
    assert_eq!(
        expected.height,
        px(expected_h),
        "{label}: shared clamp height"
    );
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    assert!(
        (surface.size.width - expected.width).abs() <= px(1.),
        "{label}: expected width {:?}, got {:?}",
        expected.width,
        surface.size.width
    );
    assert!(
        (surface.size.height - expected.height).abs() <= px(1.),
        "{label}: expected height {:?}, got {:?}",
        expected.height,
        surface.size.height
    );
}

fn assert_inside(outer: Bounds<Pixels>, inner: Bounds<Pixels>, label: &str) {
    assert!(
        inner.origin.x >= outer.origin.x - px(1.)
            && inner.right() <= outer.right() + px(1.)
            && inner.origin.y >= outer.origin.y - px(1.)
            && inner.bottom() <= outer.bottom() + px(1.),
        "{label}: expected {inner:?} inside {outer:?}"
    );
}

fn rects_overlap(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.origin.x < b.right() - px(0.5)
        && a.right() > b.origin.x + px(0.5)
        && a.origin.y < b.bottom() - px(0.5)
        && a.bottom() > b.origin.y + px(0.5)
}

fn assert_in_action_bar(
    cx: &mut VisualTestContext,
    ids: &[&'static str],
    label: &str,
) -> Bounds<Pixels> {
    let surface = cx
        .debug_bounds("modal-surface")
        .unwrap_or_else(|| panic!("{label}: missing modal-surface"));
    let bar = cx
        .debug_bounds("update-action-bar")
        .unwrap_or_else(|| panic!("{label}: missing update-action-bar"));
    assert_inside(
        surface,
        bar,
        &format!("{label}: update-action-bar inside surface"),
    );
    let mut rects: Vec<(&str, Bounds<Pixels>)> = Vec::new();
    for &id in ids {
        let rect = cx
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("{label}: missing {id}"));
        assert_inside(
            bar,
            rect,
            &format!("{label}: {id} inside update-action-bar"),
        );
        for &(other_id, other_rect) in &rects {
            assert!(
                !rects_overlap(rect, other_rect),
                "{label}: footer control {id} ({rect:?}) overlaps {other_id} ({other_rect:?})"
            );
        }
        rects.push((id, rect));
    }
    bar
}

fn assert_single_row_toolbar(cx: &mut VisualTestContext, label: &str) {
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let toolbar = cx.debug_bounds("update-toolbar").expect("update-toolbar");
    let scope = cx
        .debug_bounds("update-scope")
        .unwrap_or_else(|| panic!("{label}: missing update-scope"));
    let mode = cx
        .debug_bounds("update-mode")
        .unwrap_or_else(|| panic!("{label}: missing update-mode"));
    let refresh = cx
        .debug_bounds("refresh-inventory")
        .unwrap_or_else(|| panic!("{label}: missing refresh-inventory"));
    let refreshed = cx
        .debug_bounds("update-last-refreshed")
        .unwrap_or_else(|| panic!("{label}: missing update-last-refreshed"));
    let action_bar = cx
        .debug_bounds("update-action-bar")
        .expect("update-action-bar");
    let clear = cx
        .debug_bounds("clear-inventory")
        .unwrap_or_else(|| panic!("{label}: missing clear-inventory"));

    assert_inside(surface, toolbar, &format!("{label}: toolbar in surface"));
    for (name, rect) in [
        ("update-scope", scope),
        ("update-mode", mode),
        ("refresh-inventory", refresh),
        ("update-last-refreshed", refreshed),
    ] {
        assert_inside(toolbar, rect, &format!("{label}: {name} in toolbar"));
    }
    let items = [
        ("update-scope", scope),
        ("update-mode", mode),
        ("refresh-inventory", refresh),
        ("update-last-refreshed", refreshed),
    ];
    for i in 0..items.len() {
        for j in (i + 1)..items.len() {
            assert!(
                !rects_overlap(items[i].1, items[j].1),
                "{label}: {} ({:?}) overlaps {} ({:?})",
                items[i].0,
                items[i].1,
                items[j].0,
                items[j].1
            );
        }
    }
    assert!(
        (scope.origin.y - mode.origin.y).abs() <= px(1.)
            && (scope.origin.y - refresh.origin.y).abs() <= px(1.),
        "{label}: scope/mode/refresh must share one row: scope={scope:?}, mode={mode:?}, refresh={refresh:?}"
    );
    assert!(
        refreshed.origin.y < refresh.bottom() - px(1.)
            && refreshed.bottom() > refresh.origin.y + px(1.),
        "{label}: update-last-refreshed must share row with controls at wide viewport: refresh={refresh:?}, refreshed={refreshed:?}"
    );
    assert!(
        refresh.right() <= refreshed.origin.x + px(1.),
        "{label}: update-last-refreshed must sit to the right of refresh: refresh={refresh:?}, refreshed={refreshed:?}"
    );
    assert!(
        (toolbar.right() - refreshed.right()).abs() <= px(2.),
        "{label}: update-last-refreshed must be right-aligned to toolbar: toolbar={toolbar:?}, refreshed={refreshed:?}"
    );
    assert_inside(
        action_bar,
        clear,
        &format!("{label}: clear-inventory must live in update-action-bar"),
    );
    assert!(
        !rects_overlap(toolbar, clear),
        "{label}: clear-inventory ({clear:?}) must not live inside update-toolbar ({toolbar:?})"
    );
    if let Some(reset_btn) = cx.debug_bounds("preview-reset") {
        assert!(
            !rects_overlap(toolbar, reset_btn),
            "{label}: preview-reset ({reset_btn:?}) must not live inside update-toolbar ({toolbar:?})"
        );
    }
}

fn assert_narrow_toolbar_wraps_refreshed(cx: &mut VisualTestContext, label: &str) {
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let toolbar = cx.debug_bounds("update-toolbar").expect("update-toolbar");
    let scope = cx
        .debug_bounds("update-scope")
        .unwrap_or_else(|| panic!("{label}: missing update-scope"));
    let mode = cx
        .debug_bounds("update-mode")
        .unwrap_or_else(|| panic!("{label}: missing update-mode"));
    let refresh = cx
        .debug_bounds("refresh-inventory")
        .unwrap_or_else(|| panic!("{label}: missing refresh-inventory"));
    let refreshed = cx
        .debug_bounds("update-last-refreshed")
        .unwrap_or_else(|| panic!("{label}: missing update-last-refreshed"));

    assert_inside(surface, toolbar, &format!("{label}: toolbar in surface"));
    let controls = [
        ("update-scope", scope),
        ("update-mode", mode),
        ("refresh-inventory", refresh),
    ];
    for (name, rect) in controls {
        assert_inside(toolbar, rect, &format!("{label}: {name} in toolbar"));
        assert!(
            !rects_overlap(rect, refreshed),
            "{label}: {name} ({rect:?}) overlaps update-last-refreshed ({refreshed:?})"
        );
    }
    assert_inside(
        toolbar,
        refreshed,
        &format!("{label}: update-last-refreshed in toolbar"),
    );
    for i in 0..controls.len() {
        for j in (i + 1)..controls.len() {
            assert!(
                !rects_overlap(controls[i].1, controls[j].1),
                "{label}: {} ({:?}) overlaps {} ({:?})",
                controls[i].0,
                controls[i].1,
                controls[j].0,
                controls[j].1
            );
        }
    }
    let controls_bottom = scope.bottom().max(mode.bottom()).max(refresh.bottom());
    assert!(
        refreshed.origin.y >= controls_bottom - px(1.),
        "{label}: update-last-refreshed ({refreshed:?}) must wrap below toolbar controls (bottom={controls_bottom:?})"
    );
    let action_bar = cx
        .debug_bounds("update-action-bar")
        .expect("update-action-bar");
    let clear = cx
        .debug_bounds("clear-inventory")
        .unwrap_or_else(|| panic!("{label}: missing clear-inventory"));
    let apply = cx
        .debug_bounds("apply-decisions")
        .unwrap_or_else(|| panic!("{label}: missing apply-decisions"));
    assert_inside(action_bar, clear, &format!("{label}: clear in action bar"));
    assert_inside(action_bar, apply, &format!("{label}: apply in action bar"));
    assert!(
        !rects_overlap(toolbar, clear),
        "{label}: clear-inventory must stay outside update-toolbar"
    );
    assert!(
        !rects_overlap(clear, apply),
        "{label}: clear-inventory ({clear:?}) overlaps apply-decisions ({apply:?})"
    );
}

fn multi_digit_regular_review() -> skillport_desktop::views::central::updates::Review {
    use skillport_desktop::views::central::updates::Review;
    let mut review = Review::empty();
    review.data.generated_at = "2026-12-21T10:49:12.618168200+00:00".into();
    for i in 0..128 {
        review.data.updatable.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": format!("upd-{i:03}"),
                    "source_type": "manual",
                    "status": "update_available",
                    "source_path": format!("skills/upd-{i:03}")
                }
            }))
            .unwrap(),
        );
    }
    for i in 0..14 {
        review.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme/repo",
                "sourcePath": format!("skills/add-{i}"),
                "skillId": format!("add-{i}"),
                "skillName": format!("Added {i}"),
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
    }
    for i in 0..11 {
        review.data.remote_missing.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": format!("miss-{i}"),
                    "source_type": "manual",
                    "status": "remote_missing"
                }
            }))
            .unwrap(),
        );
    }
    for i in 0..10 {
        review.data.failed_repositories.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": format!("bad-repo-{i}"),
                "error": "timeout",
                "retry": "retryable"
            }))
            .unwrap(),
        );
    }
    for i in 0..12 {
        review.data.platform_duplicates.push(
            serde_json::from_value(serde_json::json!({
                "agentId": "fixture",
                "skillId": format!("dup-{i}"),
                "skillName": format!("Dup {i}"),
                "writablePaths": [format!("dup-{i}-a")],
                "pluginPaths": []
            }))
            .unwrap(),
        );
    }
    for i in 0..58 {
        review.data.deleted_platform_copies.push(
            serde_json::from_value(serde_json::json!({
                "agentId": "fixture",
                "skillId": format!("left-{i}"),
                "skillName": format!("Left {i}"),
                "writablePaths": [format!("left-{i}-a")]
            }))
            .unwrap(),
        );
    }
    for i in 0..10 {
        review.data.orphans.push(
            serde_json::from_value(serde_json::json!({
                "skillId": format!("orphan-{i}"),
                "brokenPath": format!("/broken/{i}")
            }))
            .unwrap(),
        );
    }
    for i in 0..12 {
        review.data.unsupported.push(
            serde_json::from_value(serde_json::json!({
                "skillId": format!("unsup-{i}"),
                "reasonCode": "unknown_source"
            }))
            .unwrap(),
        );
    }
    review
}

const REGULAR_TAB_SELECTORS: [(&str, &str, &str); 8] = [
    (
        "update-tab-updates",
        "update-tab-updates-label",
        "update-tab-updates-count",
    ),
    (
        "update-tab-added",
        "update-tab-added-label",
        "update-tab-added-count",
    ),
    (
        "update-tab-missing",
        "update-tab-missing-label",
        "update-tab-missing-count",
    ),
    (
        "update-tab-failed",
        "update-tab-failed-label",
        "update-tab-failed-count",
    ),
    (
        "update-tab-duplicates",
        "update-tab-duplicates-label",
        "update-tab-duplicates-count",
    ),
    (
        "update-tab-leftovers",
        "update-tab-leftovers-label",
        "update-tab-leftovers-count",
    ),
    (
        "update-tab-orphans",
        "update-tab-orphans-label",
        "update-tab-orphans-count",
    ),
    (
        "update-tab-unsupported",
        "update-tab-unsupported-label",
        "update-tab-unsupported-count",
    ),
];

fn assert_all_regular_tabs_single_row(cx: &mut VisualTestContext, label: &str) {
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let first = cx
        .debug_bounds(REGULAR_TAB_SELECTORS[0].0)
        .expect(REGULAR_TAB_SELECTORS[0].0);
    let mut prev_right = first.origin.x - px(1.);
    for (tab, _, pill_key) in REGULAR_TAB_SELECTORS {
        let rect = cx
            .debug_bounds(tab)
            .unwrap_or_else(|| panic!("{label}: missing {tab}"));
        let pill = cx
            .debug_bounds(pill_key)
            .unwrap_or_else(|| panic!("{label}: missing {pill_key}"));
        assert_inside(surface, rect, &format!("{label}: {tab} inside surface"));
        assert_inside(rect, pill, &format!("{label}: {pill_key} inside {tab}"));
        assert!(
            (rect.origin.y - first.origin.y).abs() <= px(1.),
            "{label}: {tab} wrapped to another row: first={first:?}, tab={rect:?}"
        );
        assert!(
            (rect.bottom() - first.bottom()).abs() <= px(1.),
            "{label}: {tab} bottom misaligned: first={first:?}, tab={rect:?}"
        );
        assert!(
            rect.origin.x >= prev_right - px(0.5),
            "{label}: {tab} overlaps previous tab: prev_right={prev_right:?}, tab={rect:?}"
        );
        prev_right = rect.right();
    }
}

fn assert_wrapped_tabs_do_not_overlap(cx: &mut VisualTestContext, label: &str) {
    let mut rects = Vec::new();
    for (tab, label_key, pill_key) in REGULAR_TAB_SELECTORS {
        let rect = cx
            .debug_bounds(tab)
            .unwrap_or_else(|| panic!("{label}: missing {tab}"));
        let label_rect = cx
            .debug_bounds(label_key)
            .unwrap_or_else(|| panic!("{label}: missing {label_key}"));
        let pill_rect = cx
            .debug_bounds(pill_key)
            .unwrap_or_else(|| panic!("{label}: missing {pill_key}"));
        assert!(
            !rects_overlap(label_rect, pill_rect),
            "{label}: {tab} label {label_rect:?} overlaps count pill {pill_rect:?}"
        );
        for (other_name, other_rect) in &rects {
            assert!(
                !rects_overlap(rect, *other_rect),
                "{label}: {tab} ({rect:?}) overlaps {other_name} ({other_rect:?})"
            );
        }
        rects.push((tab, rect));
    }
}

fn click_scrim_outside(cx: &mut VisualTestContext) {
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let x = (surface.origin.x * 0.5).max(px(4.));
    let y = token_size::TITLE_BAR + px(12.);
    click(cx, x, y);
}

fn hover_tooltip(cx: &mut VisualTestContext, target: &'static str, expected_tip: &str) {
    let rect = cx
        .debug_bounds(target)
        .unwrap_or_else(|| panic!("missing hover target {target}"));
    cx.simulate_mouse_move(rect.center(), None, Modifiers::default());
    redraw(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(1000));
    redraw(cx);
    redraw(cx);
    let selector: &'static str = Box::leak(format!("flat-tooltip:{expected_tip}").into_boxed_str());
    assert!(
        cx.debug_bounds(selector).is_some(),
        "hovering {target} must render flat tooltip with full value {expected_tip:?}"
    );
    // Dismiss tooltip cleanly by moving pointer to a neutral corner.
    cx.simulate_mouse_move(point(px(2.), px(2.)), None, Modifiers::default());
    redraw(cx);
}

/// One quiet metadata line: the named segments in order on a single line inside a 72 px
/// row, a 12 px gap between them, and no painted box or outline around any of them.
fn assert_quiet_meta_line(cx: &mut VisualTestContext, row: usize, kinds: &[&str], label: &str) {
    let find = |cx: &mut VisualTestContext, name: String| {
        let selector: &'static str = Box::leak(name.into_boxed_str());
        cx.debug_bounds(selector)
    };
    let bounds = find(cx, format!("update-row-{row}"))
        .unwrap_or_else(|| panic!("{label}: missing row {row}"));
    assert!(
        (bounds.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
        "{label}: row {row} must stay 72 px high: {bounds:?}"
    );
    if let Some(next) = find(cx, format!("update-row-{}", row + 1)) {
        assert!(
            next.origin.y >= bounds.bottom() - px(1.),
            "{label}: row {row} overlaps the next row: {bounds:?}, {next:?}"
        );
    }
    let strip = find(cx, format!("update-row-{row}-chips"))
        .unwrap_or_else(|| panic!("{label}: missing metadata line {row}"));
    assert_inside(bounds, strip, &format!("{label}: metadata line {row}"));

    let mut previous: Option<Bounds<Pixels>> = None;
    for kind in ["repo", "path", "url", "hash"] {
        let segment = find(cx, format!("update-row-{row}-chip-{kind}"));
        assert_eq!(
            segment.is_some(),
            kinds.contains(&kind),
            "{label}: row {row} must render exactly {kinds:?}"
        );
        let Some(segment) = segment else { continue };
        assert_inside(strip, segment, &format!("{label}: row {row} {kind}"));
        assert!(
            segment.size.width > px(20.),
            "{label}: row {row} {kind} must stay visible: {segment:?}"
        );
        if let Some(previous) = previous {
            assert!(
                (segment.origin.y - previous.origin.y).abs() <= px(1.)
                    && (segment.bottom() - previous.bottom()).abs() <= px(1.),
                "{label}: row {row} {kind} left the line: {previous:?}, {segment:?}"
            );
            assert!(
                (segment.origin.x - previous.right() - theme::tokens::spacing::MD).abs() <= px(1.),
                "{label}: row {row} {kind} must follow at the 12 px gap: {previous:?}, {segment:?}"
            );
        }
        previous = Some(segment);
    }

    // The page behind the dialog paints first, so only look above the dialog surface.
    let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
    let quads: Vec<Bounds<Pixels>> = cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .map(|quad| quad.bounds.map(|value| px(value.as_f32() / scale)))
            .collect()
    });
    let within = |outer: Bounds<Pixels>, inner: Bounds<Pixels>| {
        inner.origin.x >= outer.origin.x - px(0.5)
            && inner.right() <= outer.right() + px(0.5)
            && inner.origin.y >= outer.origin.y - px(0.5)
            && inner.bottom() <= outer.bottom() + px(0.5)
    };
    let dialog = quads
        .iter()
        .position(|quad| within(surface, *quad) && within(*quad, surface))
        .expect("painted dialog surface");
    let boxes: Vec<_> = quads[dialog + 1..]
        .iter()
        .filter(|quad| quad.size.width > px(0.) && within(strip, **quad))
        .collect();
    assert!(
        boxes.is_empty(),
        "{label}: row {row} metadata must not paint boxes or outlines: {boxes:?}"
    );
}

/// Accessible names of every node in the last rendered accessibility tree.
fn accessible_names(cx: &mut VisualTestContext) -> Vec<String> {
    fn collect(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::String(name)) = map.get("label") {
                    out.push(name.clone());
                }
                map.values().for_each(|value| collect(value, out));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|value| collect(value, out)),
            _ => {}
        }
    }
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree");
    let mut out = Vec::new();
    collect(&serde_json::from_str(&json).unwrap(), &mut out);
    out
}

/// Open Update Center and answer its first load with `review` while the only database
/// connection is held, so the real load cannot win the race.
fn open_with_review(
    cx: &mut VisualTestContext,
    central: &gpui::Entity<skillport_desktop::models::central::CentralModel>,
    pool: &db::DbPool,
    review: skillport_desktop::views::central::updates::Review,
) {
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let pool = pool.clone();
    let _hold_task = runtime::spawn(async move {
        let _conn = pool.acquire().await.expect("hold single sqlite conn");
        let _ = held_tx.send(());
        let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
    });
    held_rx.recv().expect("sqlite connection held");
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    central.update(cx, |_, cx| {
        use skillport_desktop::models::central::updates::Outcome;
        cx.emit(updated(Ok(Outcome {
            mirror: None,
            reset: None,
            before_sync: Vec::new(),
            report: None,
            review: Ok(std::sync::Arc::new(review)),
        })));
    });
    let _ = release_tx.send(());
    wait(cx, "update-row-0");
    support::shell::settle(cx, |cx| !central.read(cx).mutating());
}

async fn seed_manual_update(pool: &db::DbPool, id: &str) {
    let state: db::SkillUpdateState = serde_json::from_value(serde_json::json!({
        "skill_id": id,
        "source_type": "manual",
        "status": "update_available"
    }))
    .unwrap();
    db::upsert_skill_update_state(pool, &state).await.unwrap();
}

#[gpui::test]
fn checks_scoped_skills_and_reviews_local_results_without_contacting_a_provider(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    results::localized_results();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::pending();
    // Keep SQLite's long-lived pool maintenance off the command runtime so
    // the mounted test can drain all core work after a target change.
    let fixture = runtime::CoreRuntime::new(1).unwrap();
    let state=cx.foreground_executor().block_test(fixture.spawn(async{
        let state=test_support::app_state(test_support::mem_pool_single_conn().await);
        for agent in db::get_all_agents(&state.db).await.unwrap(){
            let root=if agent.id=="central"{paths::central_skills_dir()}else{paths::app_data_dir().join("platforms").join(&agent.id)};
            test_support::set_agent_dir(&state.db,&agent.id,&root).await;
        }
        for id in ["alpha","beta"]{
            test_support::seed_central_skill(&state.db,&paths::central_skills_dir().join(id),id,"fixture").await;
        }
        seed_manual_update(&state.db, "beta").await;
        db::upsert_pending_addition(&state.db,&db::SkillRepositoryPendingAddition{
             repository_id:db::get_local_unknown_repository(&state.db).await.unwrap().id,
             source_path:"skills/beta".into(),skill_id:"beta".into(),skill_name:"Beta".into(),
             conflict_existing_skill_id:Some("beta".into()),resolved_commit_sha:None,snapshot_digest:None,discovered_at:"2026-01-02".into()
        }).await.unwrap();
        let run=db::SkillUpdateInventoryRun{inventory_id:"skills:regular:alpha,beta".into(),scope_kind:"skills".into(),mode:"regular".into(),skill_ids_json:Some(r#"["alpha","beta"]"#.into()),repository_ids_json:None,agent_ids_json:None,cache_policy:"bypass".into(),generated_at:"2026-01-02".into()};
        let entry=|bucket:&str,key:&str,payload:serde_json::Value|->db::SkillUpdateInventoryEntry{
            serde_json::from_value(serde_json::json!({"inventory_id":run.inventory_id,"bucket":bucket,"entity_key":key,"cache_policy":"bypass","cache_hit":false,"generated_at":"2026-01-02","payload_json":payload.to_string()})).unwrap()
        };
        db::replace_skill_update_inventory(&state.db,&run,&[
            entry("updatable","beta",serde_json::json!({"state":{"skill_id":"beta","source_type":"manual","status":"update_available"}})),
            entry("remote_missing","alpha",serde_json::json!({"state":{"skill_id":"alpha","source_type":"manual","status":"remote_missing"}})),
            entry("failed_repository","bad",serde_json::json!({"repositoryId":"bad","error":"","retry":"retryable","errorCode":"github_import.transport_failed","diagnosticCategory":"github_import.archive_timeout"}))
        ]).await.unwrap();
        state
    })).unwrap();
    let pool = state.db.clone();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        use skillport_desktop::models::detail::{DetailServices, SkillKey};
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        );
        skillport_desktop::views::detail::open_drawer(SkillKey::central("beta"), w, cx);
    });
    support::shell::settle(cx, |cx| h.central.read(cx).library().is_some());
    tap(cx, "detail-update");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "detail Open::Confirm");
    assert_in_action_bar(
        cx,
        &["toggle-selection", "confirm-update"],
        "detail Open::Confirm footer",
    );
    assert!(
        cx.debug_bounds("defer-updates").is_none(),
        "plain detail confirmation must not show Skip"
    );
    assert!(
        cx.debug_bounds("clear-inventory").is_none(),
        "confirmation dialog must not show Clear inventory"
    );
    assert!(
        cx.debug_bounds("update-source-0").is_none(),
        "Open::Confirm must hide the Source details action button"
    );
    // Open::Confirm must NOT dismiss on backdrop click (explicit confirmation only).
    click_scrim_outside(cx);
    assert_eq!(
        modal_ids(cx).len(),
        2,
        "Open::Confirm must ignore scrim clicks"
    );
    press(cx, "escape");
    assert_eq!(modal_ids(cx).len(), 1);
    wait(cx, "detail-update");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Open::Check before any GitHub repo: Sync card is disabled, Regular card selected,
    // centered dialog closes on scrim click and restores focus back to the Check updates opener.
    tap(cx, "skill-card-select-alpha");
    tap(cx, "central-check-updates");
    wait(cx, "update-mode-regular-selected");
    wait(cx, "update-mode-sync-disabled");
    wait(cx, "update-default");
    assert_centered_dialog(cx, 1200., 800., "Open::Check");
    let modal_focus = cx
        .update(|w, cx| w.focused(cx))
        .expect("open dialog must hold focus");
    let pref_rect = cx.debug_bounds("check-default-preference").unwrap();
    let footer_rect = cx.debug_bounds("check-form-footer").unwrap();
    let check_bar = assert_in_action_bar(cx, &["update-check"], "Open::Check footer");
    assert_inside(
        check_bar,
        footer_rect,
        "check-form-footer inside update-action-bar",
    );
    assert!(
        pref_rect.bottom() <= footer_rect.origin.y + px(1.),
        "default-mode preference row must sit cleanly separated above Start check footer"
    );
    // Clicking disabled Sync card keeps Regular selected.
    tap(cx, "update-mode-sync");
    wait(cx, "update-mode-regular-selected");
    assert!(cx.debug_bounds("preview-repository").is_none());
    // Unlocked Open::Check dismisses on backdrop click and restores focus to the opener button.
    click_scrim_outside(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "unlocked Open::Check must dismiss on backdrop click"
    );
    let restored_opener = cx
        .update(|w, cx| w.focused(cx))
        .expect("scrim dismiss must restore focus to opener");
    assert_ne!(
        restored_opener, modal_focus,
        "restored focus must leave the closed modal"
    );

    // Pressing Enter without clicking proves focus returned to `central-check-updates` itself.
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["central-updates"]);
    wait(cx, "update-mode-regular-selected");
    tap(cx, "update-check");
    wait(cx, "update-unsupported-alpha");
    assert!(cx.debug_bounds("update-unsupported-beta").is_none());
    // UC-04: preview-reset appears in Unsupported bucket controls (never in update-toolbar),
    // hides outside Unsupported, and still previews target-wide skills (reset-beta) with scope note.
    wait(cx, "preview-reset");
    let check_toolbar = cx.debug_bounds("update-toolbar").expect("update-toolbar");
    let check_reset = cx.debug_bounds("preview-reset").expect("preview-reset");
    assert!(
        !rects_overlap(check_toolbar, check_reset)
            && check_reset.origin.y >= check_toolbar.bottom() - px(1.),
        "preview-reset ({check_reset:?}) must sit below update-toolbar ({check_toolbar:?})"
    );
    tap(cx, "update-tab-updates");
    wait(cx, "update-tab-updates-active");
    assert!(
        cx.debug_bounds("preview-reset").is_none(),
        "preview-reset must stay hidden when Updates bucket is active"
    );
    tap(cx, "update-tab-unsupported");
    wait(cx, "update-tab-unsupported-active");
    wait(cx, "preview-reset");
    tap(cx, "preview-reset");
    wait(cx, "reset-beta");
    assert_in_action_bar(
        cx,
        &["cancel-reset", "confirm-reset"],
        "reset preview footer",
    );
    wait(cx, "reset-target-scope-note");
    tap(cx, "cancel-reset");
    assert!(paths::central_skills_dir().join("beta").exists());
    // Close via header close button and verify focus returns to the same opener handle.
    tap(cx, "dialog-close");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(
        cx.update(|w, cx| w.focused(cx)),
        Some(restored_opener),
        "header close button must restore focus back to opener"
    );

    // Open::Load (Update Center): verify centered dialog, all 8 regular bucket tabs
    // (no Skipped), ARIA roving arrow keys + focus tracking, and unlocked backdrop dismiss.
    tap(cx, "skill-card-select-beta");
    tap(cx, "central-update-center");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "Open::Load");
    for regular_tab in [
        "update-tab-updates",
        "update-tab-added",
        "update-tab-missing",
        "update-tab-failed",
        "update-tab-duplicates",
        "update-tab-leftovers",
        "update-tab-orphans",
        "update-tab-unsupported",
    ] {
        assert!(
            cx.debug_bounds(regular_tab).is_some(),
            "regular inventory must expose tab {regular_tab}"
        );
    }
    assert!(
        cx.debug_bounds("update-tab-skipped").is_none(),
        "regular inventory must hide repository-sync-only Skipped tab"
    );
    // Roving keyboard arrow navigation across bucket tabs with live focus tracking.
    tap(cx, "update-tab-updates");
    wait(cx, "update-tab-updates-active");
    wait(cx, "update-tab-updates-focused");
    press(cx, "right");
    wait(cx, "update-tab-added-active");
    wait(cx, "update-tab-added-focused");
    press(cx, "end");
    wait(cx, "update-tab-unsupported-active");
    wait(cx, "update-tab-unsupported-focused");
    press(cx, "home");
    wait(cx, "update-tab-updates-active");
    wait(cx, "update-tab-updates-focused");

    // Short buckets use the compact frame at 760x480, 1024x640, and 1920x1080 (UC-08); the
    // workbench clamping is covered by the long inventories below. Then restore 1200x800.
    for (vw, vh, ew, eh, label) in [
        (760., 480., 728., 408., "Open::Load @ 760x480"),
        (1024., 640., 992., 480., "Open::Load @ 1024x640"),
        (1920., 1080., 1024., 480., "Open::Load @ 1920x1080"),
    ] {
        cx.simulate_resize(size(px(vw), px(vh)));
        redraw(cx);
        assert_compact_dialog_size(cx, vw, vh, ew, eh, label);
    }
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);

    // UC-01: Fixed surface across bucket switches + list bottom meets action bar top +
    // post-list actions live inside the 64 px action bar.
    let surface_on_updates = cx.debug_bounds("modal-surface").expect("modal-surface");
    let list_on_updates = cx
        .debug_bounds("update-inventory-list")
        .expect("update-inventory-list");
    let action_bar = cx
        .debug_bounds("update-action-bar")
        .expect("update-action-bar");
    assert!(
        (action_bar.size.height - token_size::UPDATE_ACTION_BAR_H).abs() <= px(1.),
        "action bar must use UPDATE_ACTION_BAR_H: {action_bar:?}"
    );
    assert!(
        (list_on_updates.bottom() - action_bar.origin.y).abs() <= px(1.),
        "inventory list bottom ({:?}) must meet action bar top ({:?})",
        list_on_updates.bottom(),
        action_bar.origin.y
    );
    for id in [
        "toggle-selection",
        "force-update",
        "clear-inventory",
        "apply-decisions",
    ] {
        let btn = cx
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("missing action bar control {id}"));
        assert_inside(action_bar, btn, id);
    }
    assert_in_action_bar(
        cx,
        &[
            "toggle-selection",
            "force-update",
            "clear-inventory",
            "apply-decisions",
        ],
        "regular inventory Updates footer",
    );
    let toolbar_rect = cx.debug_bounds("update-toolbar").expect("update-toolbar");
    let clear_rect = cx.debug_bounds("clear-inventory").expect("clear-inventory");
    assert!(
        !rects_overlap(toolbar_rect, clear_rect),
        "clear-inventory must live in footer, not toolbar: toolbar={toolbar_rect:?}, clear={clear_rect:?}"
    );
    // Non-RFC3339 fallback generated_at ("2026-01-02") still renders update-last-refreshed.
    assert!(
        cx.debug_bounds("update-last-refreshed").is_some(),
        "fallback generated_at timestamp must still render update-last-refreshed"
    );
    assert!(
        cx.debug_bounds("preview-reset").is_none(),
        "preview-reset must not appear on the Updates bucket"
    );
    tap(cx, "update-tab-unsupported");
    wait(cx, "update-tab-unsupported-active");
    assert!(
        cx.debug_bounds("preview-reset").is_none(),
        "preview-reset must not appear when Unsupported bucket is empty"
    );
    tap(cx, "update-tab-orphans");
    wait(cx, "update-tab-orphans-active");
    let surface_on_orphans = cx.debug_bounds("modal-surface").expect("modal-surface");
    assert_eq!(
        surface_on_orphans, surface_on_updates,
        "switching between populated and empty buckets must keep modal-surface bounds fixed"
    );
    tap(cx, "update-tab-updates");
    wait(cx, "update-tab-updates-active");

    tap(cx, "update-source-0");
    wait(cx, "source-details");
    assert_in_action_bar(cx, &["done-edit"], "source-details footer");
    assert!(
        cx.debug_bounds("approve-decisions").is_none()
            && cx.debug_bounds("apply-decisions").is_none()
            && cx.debug_bounds("confirm-update").is_none(),
        "read-only source-details footer must expose only done-edit"
    );
    tap(cx, "done-edit");
    assert!(cx.debug_bounds("force-mirror").is_none());
    tap(cx, "force-update");
    wait(cx, "approve-decisions");
    assert_in_action_bar(
        cx,
        &["cancel-decisions", "approve-decisions"],
        "force approval footer",
    );
    tap(cx, "cancel-decisions");
    tap(cx, "toggle-selection");
    tap(cx, "update-tab-added");
    wait(cx, "addition-beta");
    tap(cx, "edit-addition-0");
    assert_in_action_bar(cx, &["done-edit"], "edit addition footer");
    tap(cx, "choose-rename");
    wait(cx, "rename-field");
    tap(cx, "choose-skip");
    tap(cx, "done-edit");
    tap(cx, "update-tab-missing");
    wait(cx, "update-missing-alpha");
    tap(cx, "update-tab-failed");
    wait(cx, "retry-repository-0");
    tap(cx, "update-tab-missing");
    tap(cx, "update-delete-all");
    tap(cx, "apply-decisions");
    wait(cx, "approve-decisions");
    wait(cx, "delete-review-alpha");
    assert_in_action_bar(
        cx,
        &["cancel-decisions", "approve-decisions"],
        "apply destructive approval footer",
    );
    tap(cx, "cancel-decisions");
    tap(cx, "update-keep-all");
    tap(cx, "apply-decisions");
    wait(cx, "approve-decisions");
    assert_in_action_bar(
        cx,
        &["cancel-decisions", "approve-decisions"],
        "apply non-destructive approval footer",
    );

    // Deterministic lock_while test: hold the single SQLite pool connection while Apply
    // starts so Center stays locked across scrim click, header close button, and Esc,
    // then release the connection and confirm unlocked scrim click dismisses cleanly.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let hold_pool = pool.clone();
    let _hold_task = runtime::spawn(async move {
        let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
        let _ = held_tx.send(());
        let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
    });
    held_rx.recv().expect("sqlite connection held");

    tap(cx, "approve-decisions");
    wait(cx, "update-stop");
    assert_in_action_bar(cx, &["update-stop"], "progress locked footer");
    for blocked_control in [
        "apply-decisions",
        "force-update",
        "force-mirror",
        "clear-inventory",
        "refresh-inventory",
        "preview-reset",
    ] {
        assert!(
            cx.debug_bounds(blocked_control).is_none(),
            "mutation control {blocked_control} must not be reachable while locked in progress"
        );
    }
    tap(cx, "dialog-close");
    assert_eq!(
        modal_ids(cx),
        ["central-updates"],
        "header close button must stay blocked while lock_while is active"
    );
    click_scrim_outside(cx);
    assert_eq!(
        modal_ids(cx),
        ["central-updates"],
        "scrim click must stay blocked while lock_while is active"
    );
    press(cx, "escape");
    assert_eq!(
        modal_ids(cx),
        ["central-updates"],
        "Esc must stay blocked while lock_while is active"
    );

    let _ = release_tx.send(());
    wait(cx, "update-result");
    click_scrim_outside(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "unlocked Open::Load must dismiss on scrim click after commit completes"
    );
    // Confirm header close button and Esc also work cleanly after unlock.
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    tap(cx, "dialog-close");
    assert!(
        modal_ids(cx).is_empty(),
        "header close button must dismiss cleanly after lock_while unlocks"
    );
    // Dismissing a load does not cancel it. Wait for Central to accept the next command.
    support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    press(cx, "escape");
    assert!(
        modal_ids(cx).is_empty(),
        "Esc must dismiss cleanly after lock_while unlocks"
    );
    assert!(paths::central_skills_dir().join("alpha").exists());

    // Bulk Open::Confirm: centered, blocks scrim click, closes on Esc, no Skip button.
    support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
    tap(cx, "central-bulk-update");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "bulk Open::Confirm");
    assert_in_action_bar(
        cx,
        &["toggle-selection", "confirm-update"],
        "bulk Open::Confirm footer",
    );
    assert!(
        cx.debug_bounds("defer-updates").is_none(),
        "bulk confirmation must not show Skip"
    );
    assert!(
        cx.debug_bounds("clear-inventory").is_none(),
        "bulk confirmation must not show Clear inventory"
    );
    assert!(
        cx.debug_bounds("update-source-0").is_none(),
        "bulk Open::Confirm must hide the Source details action button"
    );
    assert!(cx.debug_bounds("update-select-alpha").is_none());
    click_scrim_outside(cx);
    assert_eq!(modal_ids(cx), ["central-updates"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Single-card Open::Confirm: centered, no Skip button, confirm applies, then Esc closes.
    tap(cx, "skill-card-action-beta-1");
    wait(cx, "update-select-beta");
    assert_centered_dialog(cx, 1200., 800., "card Open::Confirm");
    assert_in_action_bar(
        cx,
        &["toggle-selection", "confirm-update"],
        "card Open::Confirm footer",
    );
    assert!(
        cx.debug_bounds("defer-updates").is_none(),
        "single-card confirmation must not show Skip"
    );
    tap(cx, "confirm-update");
    wait(cx, "update-result");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    // UC-04: migrate reset flow to select a non-empty Unsupported bucket before clicking preview-reset.
    let pool_for_reset = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let run = db::SkillUpdateInventoryRun {
                inventory_id: "skills:regular:alpha,beta".into(),
                scope_kind: "skills".into(),
                mode: "regular".into(),
                skill_ids_json: Some(r#"["alpha","beta"]"#.into()),
                repository_ids_json: None,
                agent_ids_json: None,
                cache_policy: "bypass".into(),
                generated_at: "2026-12-21T10:49:12.618168200+00:00".into(),
            };
            let entry: db::SkillUpdateInventoryEntry = serde_json::from_value(serde_json::json!({
                "inventory_id": run.inventory_id,
                "bucket": "unsupported",
                "entity_key": "alpha",
                "skill_id": "alpha",
                "cache_policy": "bypass",
                "cache_hit": false,
                "generated_at": run.generated_at,
                "payload_json": serde_json::json!({
                    "skillId": "alpha",
                    "reasonCode": "unknown_source"
                })
                .to_string()
            }))
            .unwrap();
            db::replace_skill_update_inventory(&pool_for_reset, &run, &[entry])
                .await
                .unwrap();
        }))
        .unwrap();
    tap(cx, "central-update-center");
    wait(cx, "update-tab-unsupported");
    tap(cx, "update-tab-updates");
    wait(cx, "update-tab-updates-active");
    assert!(
        cx.debug_bounds("preview-reset").is_none(),
        "preview-reset must stay hidden on Updates before switching to Unsupported"
    );
    tap(cx, "update-tab-unsupported");
    wait(cx, "update-tab-unsupported-active");
    wait(cx, "update-unsupported-alpha");
    tap(cx, "preview-reset");
    wait(cx, "reset-alpha");
    assert_in_action_bar(
        cx,
        &["cancel-reset", "confirm-reset"],
        "reset preview confirm footer",
    );
    wait(cx, "reset-target-scope-note");
    tap(cx, "confirm-reset");
    wait(cx, "update-result");
    assert!(!paths::central_skills_dir().join("alpha").exists());
    press(cx, "escape");

    // Open::Scan (Platform cleanup scan): centered dialog, unlocked backdrop dismiss works.
    // Even with non-empty Unsupported rows, Platform scope hides both preview-reset and clear-inventory.
    use skillport_desktop::models::central::updates::Scanned;
    use skillport_desktop::views::central::updates::Review;
    let mut review = Review::empty();
    review.data.deleted_platform_copies.push(
        serde_json::from_value(serde_json::json!({
            "agentId":"fixture","skillId":"a","skillName":"A","writablePaths":["a1","a2"]
        }))
        .unwrap(),
    );
    review.data.unsupported.push(
        serde_json::from_value(serde_json::json!({
            "skillId": "scan-unsup",
            "reasonCode": "unknown_source"
        }))
        .unwrap(),
    );
    let target = cx.update(|_, cx| h.central.read(cx).library().unwrap().target.clone());
    h.central.update(cx, |_, cx| {
        cx.emit(Scanned {
            target: target.clone(),
            agent: "fixture".into(),
            review: std::sync::Arc::new(review),
        })
    });
    wait(cx, "edit-cleanup-0");
    assert_centered_dialog(cx, 1200., 800., "Open::Scan");
    assert!(
        cx.debug_bounds("clear-inventory").is_none(),
        "Platform scope must hide clear-inventory"
    );
    tap(cx, "update-tab-unsupported");
    wait(cx, "update-tab-unsupported-active");
    wait(cx, "update-unsupported-scan-unsup");
    assert!(
        cx.debug_bounds("preview-reset").is_none(),
        "Platform scope must hide preview-reset even when Unsupported bucket is non-empty"
    );
    tap(cx, "update-tab-leftovers");
    wait(cx, "update-tab-leftovers-active");
    wait(cx, "edit-cleanup-0");
    tap(cx, "edit-cleanup-0");
    assert_in_action_bar(cx, &["done-edit"], "cleanup edit footer");
    tap(cx, "cleanup-path-0");
    tap(cx, "done-edit");
    tap(cx, "cleanup-all");
    wait(cx, "approve-decisions");
    wait(cx, "cleanup-review-1");
    assert_in_action_bar(
        cx,
        &["cancel-decisions", "approve-decisions"],
        "cleanup approval footer",
    );
    tap(cx, "cancel-decisions");
    tap(cx, "cleanup-none");
    tap(cx, "apply-decisions");
    assert!(cx.debug_bounds("approve-decisions").is_none());
    tap(cx, "cleanup-select");
    tap(cx, "apply-decisions");
    wait(cx, "approve-decisions");
    click_scrim_outside(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "unlocked Open::Scan must dismiss on scrim click"
    );

    // Repository-sync 4-bucket review: Added / Skipped / Missing / Failed only,
    // scroll position resets on tab change, and Skipped edit flow works end-to-end.
    let mut sync_review = Review::empty();
    sync_review.repository = true;
    sync_review.data.unsupported.push(
        serde_json::from_value(serde_json::json!({
            "skillId": "sync-unsup",
            "reasonCode": "unknown_source"
        }))
        .unwrap(),
    );
    for idx in 0..10 {
        sync_review.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme-org/skills-pack",
                "sourcePath": format!("skills/add-{idx}"),
                "skillId": format!("add-{idx}"),
                "skillName": format!("Added Skill {idx}"),
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
    }
    sync_review.skipped.push(
        serde_json::from_value(serde_json::json!({
            "repositoryId": "acme-org/skills-pack",
            "sourcePath": "skills/skipped-one",
            "skillId": "skipped-one",
            "skillName": "Skipped Skill",
            "conflictExistingSkillId": null
        }))
        .unwrap(),
    );
    h.central.update(cx, |_, cx| {
        cx.emit(Scanned {
            target: target.clone(),
            agent: "fixture".into(),
            review: std::sync::Arc::new(sync_review),
        })
    });
    wait(cx, "update-tab-added-active");
    assert!(
        cx.debug_bounds("preview-reset").is_none(),
        "repository-sync review must hide preview-reset"
    );
    assert!(
        cx.debug_bounds("clear-inventory").is_none(),
        "repository-sync review must hide clear-inventory"
    );
    for sync_tab in [
        "update-tab-added",
        "update-tab-skipped",
        "update-tab-missing",
        "update-tab-failed",
    ] {
        assert!(
            cx.debug_bounds(sync_tab).is_some(),
            "repository-sync review must expose {sync_tab}"
        );
    }
    for hidden_tab in [
        "update-tab-updates",
        "update-tab-duplicates",
        "update-tab-leftovers",
        "update-tab-orphans",
        "update-tab-unsupported",
    ] {
        assert!(
            cx.debug_bounds(hidden_tab).is_none(),
            "repository-sync review must hide {hidden_tab}"
        );
    }
    // Verify scroll position resets on tab change.
    wait(cx, "addition-add-0");
    let first_y_before = cx.debug_bounds("addition-add-0").unwrap().origin.y;
    let list_bounds = cx.debug_bounds("update-inventory-list").unwrap();
    cx.simulate_event(ScrollEvent {
        position: list_bounds.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-220.))),
        ..Default::default()
    });
    redraw(cx);
    let scrolled = cx
        .debug_bounds("addition-add-0")
        .is_none_or(|b| b.origin.y < first_y_before);
    assert!(
        scrolled,
        "virtual inventory list must scroll before tab switch"
    );
    tap(cx, "update-tab-added");
    press(cx, "right");
    wait(cx, "update-tab-skipped-active");
    wait(cx, "update-tab-skipped-focused");
    wait(cx, "addition-skipped-one");
    let skipped_row0 = cx.debug_bounds("update-row-0").expect("skipped row 0");
    assert!(
        (skipped_row0.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
        "Skipped row must be 72 px high: {skipped_row0:?}"
    );
    assert!(cx.debug_bounds("update-row-0-chip-repo").is_some());
    assert!(cx.debug_bounds("update-row-0-chip-path").is_some());
    assert!(cx.debug_bounds("update-row-0-chip-url").is_none());
    assert!(cx.debug_bounds("update-row-0-chip-hash").is_none());
    // Exercise Skipped bucket edit regression (choose Reshow -> done).
    tap(cx, "edit-addition-0");
    tap(cx, "choose-reshow");
    tap(cx, "done-edit");
    wait(cx, "addition-skipped-one");
    // Navigate back to Added and confirm scroll reset to item 0 at top.
    tap(cx, "update-tab-skipped");
    press(cx, "left");
    wait(cx, "update-tab-added-active");
    wait(cx, "addition-add-0");
    let first_y_after = cx.debug_bounds("addition-add-0").unwrap().origin.y;
    assert_eq!(
        first_y_after, first_y_before,
        "switching tabs must reset virtual list scroll back to top"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Seed a fresh Central skill bound to a syncable GitHub repository and verify:
    // 1. Both Regular and Sync Radio Cards work with keyboard/mouse;
    // 2. Saving persistent default preference does NOT overwrite the active one-off selection;
    // 3. Reopening the dialog initializes from the new persisted default;
    // 4. Header CTA reacts live and empty-result disable guard holds.
    let pool_for_uc01 = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            test_support::seed_central_skill(
                &pool,
                &paths::central_skills_dir().join("gamma"),
                "gamma",
                "Gamma fixture",
            )
            .await;
            db::assign_github_repository_to_skill(
                &pool,
                "acme-org",
                "skills-pack",
                "main",
                "https://github.com/acme-org/skills-pack",
                "gamma",
                "skills/gamma",
            )
            .await
            .unwrap();
        }))
        .unwrap();
    h.central.update(cx, |m, cx| m.reload(cx));
    support::shell::settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.rows.iter().any(|r| r.skill.id == "gamma")
                && lib
                    .repositories
                    .iter()
                    .any(|r| r.repository.source_type == "github" && !r.repository.is_unknown)
        })
    });
    wait(cx, "skill-card-gamma");
    redraw(cx);
    redraw(cx);
    let regular_width = cx.debug_bounds("central-check-updates").unwrap().size.width;

    tap(cx, "central-check-updates");
    wait(cx, "update-mode-regular-selected");
    assert!(
        cx.debug_bounds("preview-repository").is_none(),
        "Regular default mode must not start in Sync mode"
    );
    // Explicitly choose Regular Radio Card, then save persistent default = Sync:
    // the active one-off selection must remain Regular (isolated from default preference).
    tap(cx, "update-mode-regular");
    wait(cx, "update-mode-regular-selected");
    tap(cx, "update-default");
    press(cx, "down");
    press(cx, "enter");
    redraw(cx);
    assert!(
        cx.debug_bounds("update-mode-regular-selected").is_some(),
        "changing default-mode preference must not overwrite current manual selection"
    );
    assert!(
        cx.debug_bounds("preview-repository").is_none(),
        "one-off Regular selection must stay Regular after saving Sync default"
    );
    // Switching Radio Card to Sync exposes Sync preview immediately.
    tap(cx, "update-mode-sync");
    wait(cx, "update-mode-sync-selected");
    wait(cx, "preview-repository");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Header button must update live to Sync repo-count label ("Check all repositories (1)"
    // is visibly wider than "Check all (1)") and re-open directly in Sync mode.
    redraw(cx);
    redraw(cx);
    let sync_width = cx.debug_bounds("central-check-updates").unwrap().size.width;
    assert!(
        sync_width > regular_width,
        "Sync mode repo-count CTA must update live: regular={regular_width:?}, sync={sync_width:?}"
    );
    tap(cx, "central-check-updates");
    wait(cx, "update-mode-sync-selected");
    wait(cx, "preview-repository");
    // Manual switch back to Regular stays Regular even if default dropdown is saved again.
    tap(cx, "update-mode-regular");
    wait(cx, "update-mode-regular-selected");
    assert!(cx.debug_bounds("preview-repository").is_none());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Empty filtered results disable Check updates while keeping Update Center openable,
    // and switching Active Target auto-closes an open Update Center dialog.
    tap(cx, "central-search");
    cx.simulate_input("no-such-skill-xyz");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(30));
    wait(cx, "central-no-match");
    tap(cx, "central-check-updates");
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "Check updates must stay disabled on empty filtered results"
    );

    // Clear search and test UC-01 multi-digit 8-tab single-line & 150% wrap, scrolling
    // invariance, and 4+ failure details replacing the inventory list at 760x480.
    tap(cx, "central-search");
    press(cx, "secondary-a backspace");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(30));
    wait(cx, "skill-card-gamma");

    // 1) Multi-digit regular inventory (Updates 128, Leftovers 58, Unsupported 12,
    //    other buckets two digits) injected via Open::Load while holding the DB lock.
    {
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        let review = std::sync::Arc::new(multi_digit_regular_review());
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(review),
            })));
        });
        let _ = release_tx.send(());
        wait(cx, "update-select-upd-000");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());

        // 1024x640 @ 100% EN & ZH: all 8 bucket tabs and count pills share one row,
        // and toolbar controls + right-aligned last-refreshed time stay on one row.
        cx.simulate_resize(size(px(1024.), px(640.)));
        redraw(cx);
        assert_workbench_dialog_size(cx, 1024., 640., 992., 568., "multi-digit @ 1024x640 EN");
        assert_all_regular_tabs_single_row(cx, "1024x640 EN 100%");
        assert_single_row_toolbar(cx, "1024x640 EN 100%");

        // Scrolling inventory list keeps toolbar, bucket tabs, and action bar fixed.
        let toolbar_before = cx.debug_bounds("update-toolbar").expect("update-toolbar");
        let tabs_before = cx
            .debug_bounds("update-bucket-tabs")
            .expect("update-bucket-tabs");
        let action_bar_before = cx
            .debug_bounds("update-action-bar")
            .expect("update-action-bar");
        let apply_before = cx.debug_bounds("apply-decisions").expect("apply-decisions");
        let surface_scroll = cx.debug_bounds("modal-surface").expect("modal-surface");
        let list_rect = cx
            .debug_bounds("update-inventory-list")
            .expect("update-inventory-list");
        let first_y_before = cx.debug_bounds("update-select-upd-000").unwrap().origin.y;
        assert!(
            (list_rect.bottom() - action_bar_before.origin.y).abs() <= px(1.),
            "list bottom must meet action bar top on multi-digit fixture"
        );
        // Scroll to the middle of the 128-row inventory.
        for _ in 0..8 {
            cx.simulate_event(ScrollEvent {
                position: list_rect.center(),
                delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-360.))),
                ..Default::default()
            });
            redraw(cx);
        }
        redraw(cx);
        let moved = cx
            .debug_bounds("update-select-upd-000")
            .is_none_or(|b| b.origin.y < first_y_before);
        assert!(moved, "inventory list must scroll internally to middle");
        assert!(
            cx.debug_bounds("update-select-upd-127").is_none(),
            "middle scroll position should not yet reach the final item"
        );
        assert_eq!(
            cx.debug_bounds("update-toolbar").unwrap(),
            toolbar_before,
            "toolbar must stay fixed while list scrolls to middle"
        );
        assert_eq!(
            cx.debug_bounds("update-bucket-tabs").unwrap(),
            tabs_before,
            "bucket tabs must stay fixed while list scrolls to middle"
        );
        assert_eq!(
            cx.debug_bounds("update-action-bar").unwrap(),
            action_bar_before,
            "action bar must stay fixed while list scrolls to middle"
        );
        assert_eq!(
            cx.debug_bounds("apply-decisions").unwrap(),
            apply_before,
            "apply-decisions must stay fixed while list scrolls to middle"
        );
        assert_inside(
            surface_scroll,
            apply_before,
            "apply-decisions inside surface at middle",
        );

        // Scroll all the way to the bottom of the 128-row inventory.
        for _ in 0..30 {
            if cx.debug_bounds("update-select-upd-127").is_some() {
                break;
            }
            cx.simulate_event(ScrollEvent {
                position: list_rect.center(),
                delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-360.))),
                ..Default::default()
            });
            redraw(cx);
        }
        redraw(cx);
        assert!(
            cx.debug_bounds("update-select-upd-127").is_some(),
            "long inventory list must scroll to the final row upd-127"
        );
        let list_bottom_after = cx
            .debug_bounds("update-inventory-list")
            .expect("update-inventory-list");
        assert!(
            (list_bottom_after.bottom() - action_bar_before.origin.y).abs() <= px(1.),
            "list bottom must still meet action bar top at bottom scroll"
        );
        assert_eq!(
            cx.debug_bounds("update-action-bar").unwrap(),
            action_bar_before,
            "action bar must stay fixed while list scrolls to bottom"
        );
        assert_eq!(
            cx.debug_bounds("apply-decisions").unwrap(),
            apply_before,
            "apply-decisions must stay fixed while list scrolls to bottom"
        );
        assert_inside(
            surface_scroll,
            apply_before,
            "apply-decisions inside surface at bottom",
        );

        // Switching buckets with different row counts leaves modal-surface bounds unchanged.
        let surface_before = cx.debug_bounds("modal-surface").unwrap();
        tap(cx, "update-tab-leftovers");
        wait(cx, "update-tab-leftovers-active");
        assert_eq!(cx.debug_bounds("modal-surface").unwrap(), surface_before);
        tap(cx, "update-tab-updates");
        wait(cx, "update-tab-updates-active");
        assert_eq!(cx.debug_bounds("modal-surface").unwrap(), surface_before);

        // ZH @ 100% font scale: still single row (tabs + toolbar).
        set_language(Language::Zh);
        redraw(cx);
        redraw(cx);
        assert_all_regular_tabs_single_row(cx, "1024x640 ZH 100%");
        assert_single_row_toolbar(cx, "1024x640 ZH 100%");

        // 760x480 @ 100% ZH & EN: update-last-refreshed wraps cleanly below toolbar controls with zero overlap.
        cx.simulate_resize(size(px(760.), px(480.)));
        redraw(cx);
        redraw(cx);
        assert_narrow_toolbar_wraps_refreshed(cx, "760x480 ZH 100%");
        set_language(Language::En);
        redraw(cx);
        redraw(cx);
        assert_narrow_toolbar_wraps_refreshed(cx, "760x480 EN 100%");
        cx.simulate_resize(size(px(1024.), px(640.)));
        set_language(Language::Zh);
        redraw(cx);
        redraw(cx);

        // 150% font scale (ZH and EN): wrapped tabs never overlap counts or labels.
        cx.update(|_, cx| {
            theme::set_font_preference(
                FontPreference {
                    scale: FontScale::from_percent(150).unwrap(),
                    ..Default::default()
                },
                cx,
            );
        });
        redraw(cx);
        redraw(cx);
        assert_wrapped_tabs_do_not_overlap(cx, "1024x640 ZH 150%");
        set_language(Language::En);
        redraw(cx);
        redraw(cx);
        assert_wrapped_tabs_do_not_overlap(cx, "1024x640 EN 150%");

        // Restore 100% EN and 1200x800.
        cx.update(|_, cx| theme::set_font_preference(FontPreference::default(), cx));
        redraw(cx);
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
    }

    // UC-04: repository-sync review opened from regular Central (opener.agents empty)
    // must also hide preview-reset and clear-inventory even if unsupported rows exist.
    {
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        let mut repo_review = Review::empty();
        repo_review.repository = true;
        repo_review.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme/repo",
                "sourcePath": "skills/repo-add",
                "skillId": "repo-add",
                "skillName": "Repo Add",
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
        repo_review.data.unsupported.push(
            serde_json::from_value(serde_json::json!({
                "skillId": "repo-unsup",
                "reasonCode": "unknown_source"
            }))
            .unwrap(),
        );
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(std::sync::Arc::new(repo_review)),
            })));
        });
        let _ = release_tx.send(());
        wait(cx, "addition-repo-add");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
        assert!(
            cx.debug_bounds("preview-reset").is_none(),
            "repository sync preview must never show preview-reset"
        );
        assert!(
            cx.debug_bounds("clear-inventory").is_none(),
            "repository sync preview must never show clear-inventory"
        );
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
    }

    // 2) At least 4 failure records + successfully reloaded inventory: expanding replaces
    //    the inventory list with scrollable failure details reaching the last item,
    //    collapsing restores the list, and 760x480 keeps the action bar reachable.
    {
        let pool_fail = pool_for_uc01.clone();
        cx.foreground_executor()
            .block_test(runtime::spawn(async move {
                for i in 0..5 {
                    let id = format!("fail-skill-{i}");
                    test_support::seed_central_skill(
                        &pool_fail,
                        &paths::central_skills_dir().join(&id),
                        &id,
                        "manual fail fixture",
                    )
                    .await;
                    seed_manual_update(&pool_fail, &id).await;
                }
            }))
            .unwrap();

        h.central.update(cx, |m, cx| m.reload(cx));
        support::shell::settle(cx, |cx| {
            h.central
                .read(cx)
                .library()
                .is_some_and(|lib| lib.rows.iter().any(|r| r.skill.id == "fail-skill-4"))
        });
        let mut skill_ids: Vec<String> = cx.update(|_, cx| {
            h.central
                .read(cx)
                .library()
                .unwrap()
                .rows
                .iter()
                .map(|r| r.skill.id.clone())
                .collect()
        });
        skill_ids.sort();
        skill_ids.dedup();
        let inventory_id = format!("skills:regular:{}", skill_ids.join(","));
        let skill_ids_json = serde_json::to_string(&skill_ids).unwrap();
        let pool_seed = pool_for_uc01.clone();
        cx.foreground_executor()
            .block_test(runtime::spawn(async move {
                let run = db::SkillUpdateInventoryRun {
                    inventory_id: inventory_id.clone(),
                    scope_kind: "skills".into(),
                    mode: "regular".into(),
                    skill_ids_json: Some(skill_ids_json),
                    repository_ids_json: None,
                    agent_ids_json: None,
                    cache_policy: "bypass".into(),
                    generated_at: "2026-12-21T10:49:12Z".into(),
                };
                let mut entries = Vec::new();
                for i in 0..5 {
                    let id = format!("fail-skill-{i}");
                    let payload = serde_json::json!({
                        "state": {
                            "skill_id": id,
                            "source_type": "manual",
                            "status": "update_available"
                        }
                    });
                    let entry: db::SkillUpdateInventoryEntry =
                        serde_json::from_value(serde_json::json!({
                            "inventory_id": run.inventory_id,
                            "bucket": "updatable",
                            "entity_key": id,
                            "skill_id": id,
                            "cache_policy": "bypass",
                            "cache_hit": false,
                            "generated_at": run.generated_at,
                            "payload_json": payload.to_string()
                        }))
                        .unwrap();
                    entries.push(entry);
                }
                let unknown_repo = db::get_local_unknown_repository(&pool_seed)
                    .await
                    .unwrap()
                    .id;
                for i in 0..5 {
                    db::upsert_pending_addition(
                        &pool_seed,
                        &db::SkillRepositoryPendingAddition {
                            repository_id: unknown_repo.clone(),
                            source_path: format!("../invalid-path-{i}"),
                            skill_id: format!("fail-skill-{i}"),
                            skill_name: format!("Fail Add {i}"),
                            conflict_existing_skill_id: Some(format!("fail-skill-{i}")),
                            resolved_commit_sha: None,
                            snapshot_digest: None,
                            discovered_at: "2026-12-21".into(),
                        },
                    )
                    .await
                    .unwrap();
                }
                db::replace_skill_update_inventory(&pool_seed, &run, &entries)
                    .await
                    .unwrap();
            }))
            .unwrap();

        tap(cx, "central-update-center");
        wait(cx, "update-select-fail-skill-0");
        cx.simulate_resize(size(px(760.), px(480.)));
        redraw(cx);
        tap(cx, "apply-decisions");
        wait(cx, "approve-decisions");
        tap(cx, "approve-decisions");
        wait(cx, "update-result");
        wait(cx, "view-update-errors");
        wait(cx, "update-inventory-list");

        let surface = cx.debug_bounds("modal-surface").expect("modal-surface");
        assert_workbench_dialog_size(cx, 760., 480., 728., 408., "result+inventory @ 760x480");
        let bar_before = cx.debug_bounds("update-action-bar").expect("action bar");
        assert_inside(surface, bar_before, "action bar before expanding errors");

        // Expand failure details: replaces inventory list and scrolls to last item (index 4).
        tap(cx, "view-update-errors");
        wait(cx, "update-errors-list");
        assert!(
            cx.debug_bounds("update-inventory-list").is_none(),
            "expanding failure details must replace the inventory list"
        );
        let bar_expanded = cx.debug_bounds("update-action-bar").expect("action bar");
        assert_inside(surface, bar_expanded, "action bar while errors expanded");
        assert_inside(
            bar_expanded,
            cx.debug_bounds("apply-decisions").expect("apply-decisions"),
            "apply-decisions reachable at 760x480 while errors expanded",
        );
        let err_list = cx.debug_bounds("update-errors-list").expect("errors list");
        for _ in 0..8 {
            if cx.debug_bounds("update-error-4").is_some() {
                break;
            }
            cx.simulate_event(ScrollEvent {
                position: err_list.center(),
                delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-120.))),
                ..Default::default()
            });
            redraw(cx);
            redraw(cx);
        }
        assert!(
            cx.debug_bounds("update-error-4").is_some(),
            "failure details list must scroll to the last failure row; list={err_list:?}, first={:?}, counts={:?}",cx.debug_bounds("update-error-0"),cx.update(|_,cx|{let j=h.central.read(cx).tasks().job(skillport_desktop::models::central::progress::Family::Update);(j.succeeded,j.failed,j.skipped)})
        );
        let err4 = cx.debug_bounds("update-error-4").unwrap();
        assert!(
            (err4.size.height - token_size::UPDATE_AUX_ROW_H).abs() <= px(1.),
            "failure details rows must keep 56 px auxiliary height: {err4:?}"
        );
        assert_eq!(
            err4.left() - err_list.left(),
            err_list.right() - err4.right(),
            "a failure row must span its list: {err4:?} in {err_list:?}"
        );

        // Entering an approval sub-pane while failure details are expanded must collapse
        // the error list so the approval preview body is never overwritten, and canceling
        // must restore the inventory list with the failure summary toggle intact.
        tap(cx, "apply-decisions");
        wait(cx, "approve-decisions");
        wait(cx, "update-approval-body");
        assert!(
            cx.debug_bounds("update-errors-list").is_none(),
            "expanded failure details must not overwrite the approval sub-pane body"
        );
        assert!(
            cx.debug_bounds("view-update-errors").is_none(),
            "failure details toggle must hide while reviewing an approval sub-pane"
        );
        tap(cx, "cancel-decisions");
        wait(cx, "update-inventory-list");
        wait(cx, "view-update-errors");
        assert!(
            cx.debug_bounds("update-errors-list").is_none(),
            "returning from approval must keep failure details collapsed"
        );

        // Re-expand and collapse failure details directly to verify toggle round-trip.
        tap(cx, "view-update-errors");
        wait(cx, "update-errors-list");
        tap(cx, "view-update-errors");
        wait(cx, "update-inventory-list");
        assert!(
            cx.debug_bounds("update-errors-list").is_none(),
            "collapsing failure details must hide the error list"
        );
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
    }

    // 3) UC-02: Progress stage `update-stop` inside footer is clickable while locked
    //    (Running -> Cancelling), while close/Esc/scrim & new mutations stay blocked;
    //    unlock restores normal inventory controls and closing.
    {
        use skillport_desktop::models::central::progress::{Family, Status};
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);
        tap(cx, "central-update-center");
        wait(cx, "update-select-fail-skill-0");
        tap(cx, "apply-decisions");
        wait(cx, "approve-decisions");

        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "approve-decisions");
        wait(cx, "update-stop");
        assert_in_action_bar(cx, &["update-stop"], "progress cancel footer while locked");
        assert_eq!(
            cx.update(|_, cx| h.central.read(cx).tasks().job(Family::Update).status),
            Status::Running,
            "running update job must start in Status::Running"
        );
        assert!(
            cx.update(|_, cx| h.central.read(cx).mutating()),
            "central model must stay mutating while commit lock is active"
        );
        for blocked in [
            "apply-decisions",
            "force-update",
            "force-mirror",
            "clear-inventory",
            "refresh-inventory",
            "preview-reset",
        ] {
            assert!(
                cx.debug_bounds(blocked).is_none(),
                "locked progress stage must hide mutation action {blocked}"
            );
        }
        tap(cx, "dialog-close");
        click_scrim_outside(cx);
        press(cx, "escape");
        assert_eq!(
            modal_ids(cx),
            ["central-updates"],
            "header close, scrim, and Esc must stay blocked while locked"
        );

        // Clicking `update-stop` while locked transitions Running -> Cancelling.
        tap(cx, "update-stop");
        assert_eq!(
            cx.update(|_, cx| h.central.read(cx).tasks().job(Family::Update).status),
            Status::Cancelling,
            "update-stop must remain enabled and clickable while locked"
        );
        assert_eq!(
            modal_ids(cx),
            ["central-updates"],
            "cancelling must keep dialog open until task completes"
        );

        let _ = release_tx.send(());
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
        wait(cx, "update-result");
        assert!(
            cx.debug_bounds("update-stop").is_none(),
            "update-stop must disappear once progress finishes"
        );
        assert_in_action_bar(
            cx,
            &[
                "toggle-selection",
                "force-update",
                "clear-inventory",
                "apply-decisions",
            ],
            "inventory footer restored after unlock",
        );
        tap(cx, "dialog-close");
        assert!(
            modal_ids(cx).is_empty(),
            "header close must recover after unlock"
        );
    }

    // 4) UC-02: Queued confirmation before repository sync shows `defer-updates` ("Skip")
    //    in the fixed footer; clicking Skip restores the queued repository sync review
    //    and its footer (with `apply-decisions` and without `clear-inventory`).
    {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);
        let mut queued_sync = Review::empty();
        queued_sync.repository = true;
        queued_sync.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme-org/skills-pack",
                "sourcePath": "skills/queued-new",
                "skillId": "queued-new",
                "skillName": "Queued New Skill",
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
        queued_sync.skipped.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme-org/skills-pack",
                "sourcePath": "skills/queued-skip",
                "skillId": "queued-skip",
                "skillName": "Queued Skipped Skill",
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );

        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: vec!["fail-skill-0".into()],
                report: None,
                review: Ok(std::sync::Arc::new(queued_sync)),
            })));
        });
        let _ = release_tx.send(());
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
        // Retry loading the confirmation review now that the earlier Load released mutating.
        tap(cx, "load");
        wait(cx, "update-select-fail-skill-0");
        assert_in_action_bar(
            cx,
            &["toggle-selection", "defer-updates", "confirm-update"],
            "queued confirmation footer with Skip",
        );
        assert!(
            cx.debug_bounds("clear-inventory").is_none(),
            "queued confirmation must not show Clear inventory"
        );

        // Clicking Skip resumes the queued repository sync inventory review & footer.
        tap(cx, "defer-updates");
        wait(cx, "addition-queued-new");
        wait(cx, "update-tab-added-active");
        wait(cx, "update-tab-skipped");
        assert!(
            cx.debug_bounds("defer-updates").is_none(),
            "Skip must disappear after resuming queued sync review"
        );
        assert!(
            cx.debug_bounds("confirm-update").is_none(),
            "confirm-update must disappear after resuming queued sync review"
        );
        assert_in_action_bar(
            cx,
            &["apply-decisions"],
            "resumed repository sync inventory footer",
        );
        assert!(
            cx.debug_bounds("clear-inventory").is_none(),
            "repository sync preview must hide clear-inventory even when opener.agents is empty"
        );
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
    }

    // 5) UC-02: Narrow 760x480 footer non-overlap with ALL left controls including
    //    `force-mirror` + `clear-inventory` + `toggle-selection` + `force-update` + `apply-decisions`,
    //    plus `clear-inventory` cancel & confirm paths on regular inventory.
    {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);

        // Select the syncable GitHub repository in Central facets so scope = Repositories
        // and `force-mirror` is enabled alongside `clear-inventory`.
        cx.simulate_resize(size(px(1440.), px(800.)));
        redraw(cx);
        let gh_repo_id = cx.update(|_, cx| {
            h.central
                .read(cx)
                .library()
                .unwrap()
                .repositories
                .iter()
                .find(|r| r.repository.source_type == "github" && !r.repository.is_unknown)
                .expect("seeded github repository")
                .repository
                .id
                .clone()
        });
        let repo_facet_tag: &'static str =
            Box::leak(format!("central-facet-repo-{gh_repo_id}").into_boxed_str());
        tap(cx, repo_facet_tag);
        redraw(cx);

        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        let review_with_updates = std::sync::Arc::new(multi_digit_regular_review());
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(review_with_updates),
            })));
        });
        let _ = release_tx.send(());
        wait(cx, "update-select-upd-000");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());

        cx.simulate_resize(size(px(760.), px(480.)));
        redraw(cx);
        redraw(cx);
        assert_in_action_bar(
            cx,
            &[
                "toggle-selection",
                "force-update",
                "force-mirror",
                "clear-inventory",
                "apply-decisions",
            ],
            "narrow 760x480 footer with force-mirror and clear-inventory",
        );

        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.simulate_resize(size(px(1440.), px(800.)));
        redraw(cx);
        tap(cx, "central-facet-repo-all");
        redraw(cx);
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);

        // Clear inventory cancel & confirm paths on regular inventory (lives in footer, never toolbar).
        tap(cx, "central-update-center");
        wait(cx, "update-select-fail-skill-0");
        assert_in_action_bar(
            cx,
            &[
                "toggle-selection",
                "force-update",
                "clear-inventory",
                "apply-decisions",
            ],
            "regular inventory before clear cancel",
        );
        let clear_toolbar = cx.debug_bounds("update-toolbar").expect("update-toolbar");
        let clear_btn = cx.debug_bounds("clear-inventory").expect("clear-inventory");
        assert!(
            !rects_overlap(clear_toolbar, clear_btn),
            "clear-inventory must not appear inside update-toolbar"
        );
        tap(cx, "update-tab-added");
        wait(cx, "addition-fail-skill-0");
        // Cancel path preserves pending additions and inventory entries.
        tap(cx, "clear-inventory");
        wait(cx, "approve-decisions");
        assert_in_action_bar(
            cx,
            &["cancel-decisions", "approve-decisions"],
            "clear inventory confirmation footer",
        );
        tap(cx, "cancel-decisions");
        wait(cx, "addition-fail-skill-0");
        // Confirm path clears persisted inventory entries & pending additions, then reloads.
        tap(cx, "clear-inventory");
        wait(cx, "approve-decisions");
        tap(cx, "approve-decisions");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
        wait(cx, "update-inventory-list");
        assert!(
            cx.debug_bounds("update-select-fail-skill-0").is_none(),
            "confirming clear-inventory must empty the loaded inventory"
        );
        tap(cx, "update-tab-added");
        redraw(cx);
        redraw(cx);
        assert!(
            cx.debug_bounds("addition-fail-skill-0").is_none(),
            "confirming clear-inventory must clear persisted pending additions"
        );
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
    }

    // 6) UC-02: Keyboard Tab order across all 6 regions:
    //    header close button -> toolbar -> bucket tabs -> per-bucket controls -> list -> footer
    //    -> wraps back to header close button.
    {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);
        let mut tab_review = Review::empty();
        tab_review.data.remote_missing.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": "gamma",
                    "source_type": "manual",
                    "status": "remote_missing"
                }
            }))
            .unwrap(),
        );
        tab_review.previews.insert(
            "gamma".into(),
            serde_json::from_value(serde_json::json!({
                "skill_id": "gamma",
                "skill_name": "Gamma",
                "central_path": "/tmp/gamma",
                "auto_removed_agent_ids": [],
                "copy_installations": []
            }))
            .unwrap(),
        );

        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(std::sync::Arc::new(tab_review)),
            })));
        });
        let _ = release_tx.send(());
        wait(cx, "update-missing-gamma");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());

        // Start on the active bucket tab (`update-tab-missing-focused`), then walk Tab
        // step-by-step through per-bucket controls -> list -> footer -> header close -> toolbar -> bucket tab.
        tap(cx, "update-tab-missing");
        wait(cx, "update-tab-missing-focused");
        let tab_focus = cx.update(|w, cx| w.focused(cx)).expect("bucket tab focus");

        // Tab +1: per-bucket control #1 (`update-keep-all`), Tab +2: `update-delete-all`.
        press(cx, "tab");
        assert!(
            cx.debug_bounds("update-tab-missing-focused").is_none(),
            "Tab from bucket tab must enter per-bucket controls"
        );
        press(cx, "tab");
        // Pressing Enter on `update-delete-all` marks `gamma` for deletion and enables `apply-decisions`.
        press(cx, "enter");

        // Tab +3: list row #1 (`missing-detail`), verify Enter opens source-details.
        press(cx, "tab");
        press(cx, "enter");
        wait(cx, "source-details");
        assert_in_action_bar(cx, &["done-edit"], "tab-opened source-details footer");
        tap(cx, "done-edit");
        wait(cx, "update-missing-gamma");

        // Resume from bucket tab: Tab x2 (context controls) + Tab x2 (list controls) + Tab x1 -> footer `clear-inventory`.
        tap(cx, "update-tab-missing");
        wait(cx, "update-tab-missing-focused");
        press(cx, "tab tab tab tab tab enter");
        wait(cx, "approve-decisions");
        assert_in_action_bar(
            cx,
            &["cancel-decisions", "approve-decisions"],
            "tab-opened clear-inventory confirmation footer",
        );
        tap(cx, "cancel-decisions");
        wait(cx, "update-missing-gamma");

        // Next footer stop (Tab x6 from bucket tab) -> `apply-decisions`.
        tap(cx, "update-tab-missing");
        wait(cx, "update-tab-missing-focused");
        press(cx, "tab tab tab tab tab tab enter");
        wait(cx, "delete-review-gamma");
        assert_in_action_bar(
            cx,
            &["cancel-decisions", "approve-decisions"],
            "tab-opened apply-decisions approval footer",
        );
        tap(cx, "cancel-decisions");
        wait(cx, "update-missing-gamma");

        // Wrap past footer (Tab x7 from bucket tab) -> header close button (`dialog-close`),
        // then 3 single-row toolbar stops (`update-scope`, `update-mode`, `refresh-inventory`)
        // -> back to the active bucket tab (`tab_focus`)!
        tap(cx, "update-tab-missing");
        wait(cx, "update-tab-missing-focused");
        press(cx, "tab tab tab tab tab tab tab");
        let close_focus = cx
            .update(|w, cx| w.focused(cx))
            .expect("header close focus");
        assert_ne!(close_focus, tab_focus);
        // 3 toolbar stops (`update-scope`, `update-mode`, `refresh-inventory`), then 4th Tab
        // lands right back on `update-tab-missing-focused`!
        press(cx, "tab tab tab");
        assert!(
            cx.debug_bounds("update-tab-missing-focused").is_none(),
            "toolbar stops must precede bucket tabs"
        );
        press(cx, "tab");
        wait(cx, "update-tab-missing-focused");
        assert_eq!(
            cx.update(|w, cx| w.focused(cx)),
            Some(tab_focus.clone()),
            "Tab order must complete full loop: header close -> toolbar -> bucket tabs -> controls -> list -> footer"
        );

        // Verify Tab x7 from bucket tab lands on `dialog-close` and Enter closes the modal.
        tap(cx, "update-tab-missing");
        wait(cx, "update-tab-missing-focused");
        press(cx, "tab tab tab tab tab tab tab enter");
        assert!(
            modal_ids(cx).is_empty(),
            "wrapping past footer must land on header close button and Enter must close modal"
        );
    }

    // 7) UC-03: 72 px inventory rows, meta chip order & omission, Source details label,
    //    Removed unavailable preview row, 1024x640 single-line truncation + full-value
    //    hover tooltips, and multi-row 56 px reset preview scrolling to the last item.
    {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);
        let known_repo_id = cx.update(|_, cx| {
            h.central
                .read(cx)
                .library()
                .unwrap()
                .repositories
                .iter()
                .find(|r| r.repository.name == "acme-org/skills-pack")
                .map(|r| r.repository.id.clone())
                .expect("seeded acme-org/skills-pack repository")
        });
        let long_repo =
            "acme-enterprise-organization-with-extremely-long-repository-name-for-truncation-01";
        let long_path =
            "packages/workspace/deeply/nested/category/skills/extremely-long-skill-source-path/sub";
        let long_url = "https://github.com/acme-enterprise-organization/monorepo-skills-collection/tree/main/packages/workspace/deeply/nested/extremely-long-url";
        let long_hash_full = "abcdef1234567890 \u{2192} 9876543210fedcba";

        let mut uc03 = Review::empty();
        uc03.data.generated_at = "2026-12-21T10:49:12Z".into();
        // Updates row 0: known repository, root path "." and prefixed diagnostics hashes.
        uc03.data.updatable.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": known_repo_id,
                "state": {
                    "skill_id": "uc03-root",
                    "source_type": "github",
                    "source_path": ".",
                    "source_url": "https://github.com/acme-org/skills-pack",
                    "status": "update_available"
                },
                "diagnostics": {
                    "localHash": "sha256-manifest:abcdef1234567890",
                    "remoteHash": "sha256-manifest:9876543210fedcba",
                    "cachePolicy": "bypass",
                    "cacheHit": false
                }
            }))
            .unwrap(),
        );
        // Updates row 1: missing path, URL, hashes, and repo id -> only Repository chip renders.
        uc03.data.updatable.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": "uc03-sparse",
                    "source_type": "manual",
                    "status": "update_available"
                }
            }))
            .unwrap(),
        );
        // Updates rows 2 & 3: long repo, long path, long URL, and hash for 1024x640 truncation.
        for idx in 0..2 {
            uc03.data.updatable.push(
                serde_json::from_value(serde_json::json!({
                    "repositoryId": long_repo,
                    "state": {
                        "skill_id": format!("uc03-long-{idx}"),
                        "source_type": "github",
                        "source_path": long_path,
                        "source_url": long_url,
                        "last_remote_hash": "abcdef1234567890",
                        "latest_remote_hash": "9876543210fedcba",
                        "status": "update_available"
                    }
                }))
                .unwrap(),
            );
        }
        // Removed row 0: unavailable delete preview -> notice instead of chips, buttons disabled.
        uc03.data.remote_missing.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": known_repo_id,
                "state": {
                    "skill_id": "uc03-missing-unavail",
                    "source_type": "github",
                    "source_path": "skills/gone-unavail",
                    "source_url": "https://github.com/acme-org/skills-pack",
                    "last_remote_hash": "1111111aaaa",
                    "latest_remote_hash": "2222222bbbb",
                    "status": "remote_missing"
                }
            }))
            .unwrap(),
        );
        // Removed row 1: available delete preview -> renders repo, path and hash.
        uc03.data.remote_missing.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": known_repo_id,
                "state": {
                    "skill_id": "uc03-missing-avail",
                    "source_type": "github",
                    "source_path": ".",
                    "source_url": "https://github.com/acme-org/skills-pack",
                    "last_remote_hash": "1111111aaaa",
                    "latest_remote_hash": "2222222bbbb",
                    "status": "remote_missing"
                }
            }))
            .unwrap(),
        );
        uc03.previews.insert(
            "uc03-missing-avail".into(),
            serde_json::from_value(serde_json::json!({
                "skill_id": "uc03-missing-avail",
                "skill_name": "uc03-missing-avail",
                "central_path": "/tmp/uc03-missing-avail",
                "copy_installations": [],
                "auto_removed_agent_ids": []
            }))
            .unwrap(),
        );
        // Added row 0: Repo + root path only.
        uc03.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": known_repo_id,
                "sourcePath": ".",
                "skillId": "uc03-added-root",
                "skillName": "Added Root",
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
        // Unsupported row 0: unlocks contextual `preview-reset` under Tab::Unsupported (UC-04).
        uc03.data.unsupported.push(
            serde_json::from_value(serde_json::json!({
                "skillId": "uc03-unsup",
                "reasonCode": "unknown_source"
            }))
            .unwrap(),
        );

        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        cx.simulate_resize(size(px(1024.), px(640.)));
        redraw(cx);
        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(std::sync::Arc::new(uc03)),
            })));
        });
        let _ = release_tx.send(());
        wait(cx, "update-select-uc03-root");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());

        // Row 0: 72 px height, repo -> path -> hash on a single line; the URL stays out of
        // the row because the repository is known (UC-10).
        let row0 = cx.debug_bounds("update-row-0").expect("update-row-0");
        let row1 = cx.debug_bounds("update-row-1").expect("update-row-1");
        assert!(
            (row0.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
            "Updates row 0 must be 72 px high: {row0:?}"
        );
        assert!(
            (row1.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
            "Updates row 1 must be 72 px high: {row1:?}"
        );
        assert!(
            row1.origin.y >= row0.bottom() - px(1.),
            "adjacent rows must not overlap: row0={row0:?}, row1={row1:?}"
        );
        let r0_repo = cx
            .debug_bounds("update-row-0-chip-repo")
            .expect("row 0 repo chip");
        let r0_path = cx
            .debug_bounds("update-row-0-chip-path")
            .expect("row 0 path chip");
        assert!(
            cx.debug_bounds("update-row-0-chip-url").is_none(),
            "a known repository must keep its URL out of the row"
        );
        let r0_hash = cx
            .debug_bounds("update-row-0-chip-hash")
            .expect("row 0 hash chip");
        for (name, rect) in [("repo", r0_repo), ("path", r0_path), ("hash", r0_hash)] {
            assert_inside(row0, rect, &format!("row 0 {name} chip inside row"));
            assert!(
                (rect.origin.y - r0_repo.origin.y).abs() <= px(1.)
                    && (rect.bottom() - r0_repo.bottom()).abs() <= px(1.),
                "row 0 {name} chip must sit on one line: repo={r0_repo:?}, {name}={rect:?}"
            );
        }
        assert!(
            r0_repo.right() <= r0_path.origin.x + px(0.5)
                && r0_path.right() <= r0_hash.origin.x + px(0.5),
            "row 0 chips must render in Repo -> Path -> Hash order without overlap"
        );
        // Root path "." maps to localized "Repository root" / "仓库根目录".
        hover_tooltip(cx, "update-row-0-chip-path", "Repository root");

        // Updates row action reads "Source details" in EN and "来源详情" in ZH, and opens source-details.
        assert!(
            cx.debug_bounds("update-source-0-text:Source details")
                .is_some(),
            "Updates row action must read 'Source details' in EN"
        );
        set_language(Language::Zh);
        redraw(cx);
        redraw(cx);
        assert!(
            cx.debug_bounds("update-source-0-text:来源详情").is_some(),
            "Updates row action must read '来源详情' in ZH"
        );
        hover_tooltip(cx, "update-row-0-chip-path", "仓库根目录");
        set_language(Language::En);
        redraw(cx);
        redraw(cx);
        tap(cx, "update-source-0");
        wait(cx, "source-details");
        tap(cx, "done-edit");
        wait(cx, "update-row-0");

        // Row 1 (missing path, URL, hashes): renders only Repo chip, zero empty chips.
        assert!(cx.debug_bounds("update-row-1-chip-repo").is_some());
        assert!(cx.debug_bounds("update-row-1-chip-path").is_none());
        assert!(cx.debug_bounds("update-row-1-chip-url").is_none());
        assert!(cx.debug_bounds("update-row-1-chip-hash").is_none());

        // Rows 2 & 3 (long repo, long path, long URL at 1024x640): single-line truncation,
        // 72 px row height, non-overlapping adjacent rows, shrink priority URL -> Path -> Repo,
        // and hovering truncated chips shows the full value.
        let row2 = cx.debug_bounds("update-row-2").expect("update-row-2");
        let row3 = cx.debug_bounds("update-row-3").expect("update-row-3");
        assert!(
            (row2.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
            "long row 2 must stay 72 px high: {row2:?}"
        );
        assert!(
            (row3.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
            "long row 3 must stay 72 px high: {row3:?}"
        );
        assert!(
            row3.origin.y >= row2.bottom() - px(1.),
            "long adjacent rows must not overlap: row2={row2:?}, row3={row3:?}"
        );
        let l_repo = cx
            .debug_bounds("update-row-2-chip-repo")
            .expect("long row repo chip");
        let l_path = cx
            .debug_bounds("update-row-2-chip-path")
            .expect("long row path chip");
        let l_url = cx
            .debug_bounds("update-row-2-chip-url")
            .expect("long row url chip");
        let l_hash = cx
            .debug_bounds("update-row-2-chip-hash")
            .expect("long row hash chip");
        for (name, rect) in [
            ("repo", l_repo),
            ("path", l_path),
            ("url", l_url),
            ("hash", l_hash),
        ] {
            assert!(
                rect.size.width > px(40.),
                "long row {name} chip must keep visible width: {rect:?}"
            );
            assert_inside(row2, rect, &format!("long row {name} chip inside 72px row"));
            assert!(
                (rect.origin.y - l_repo.origin.y).abs() <= px(1.)
                    && (rect.bottom() - l_repo.bottom()).abs() <= px(1.),
                "long row {name} chip must not wrap onto a second line: repo={l_repo:?}, {name}={rect:?}"
            );
        }
        assert!(
            !rects_overlap(l_repo, l_path)
                && !rects_overlap(l_path, l_url)
                && !rects_overlap(l_url, l_hash),
            "long row chips must not overlap: repo={l_repo:?}, path={l_path:?}, url={l_url:?}, hash={l_hash:?}"
        );
        assert!(
            l_url.size.width < l_path.size.width && l_path.size.width < l_repo.size.width,
            "shrink priority must compress URL first, then Path, then Repo: url={:?}, path={:?}, repo={:?}",
            l_url.size.width,
            l_path.size.width,
            l_repo.size.width
        );
        hover_tooltip(cx, "update-row-2-chip-repo", long_repo);
        hover_tooltip(cx, "update-row-2-chip-path", long_path);
        hover_tooltip(cx, "update-row-2-chip-url", long_url);
        hover_tooltip(cx, "update-row-2-chip-hash", long_hash_full);

        // Added bucket: Repo + Path only, 72 px height.
        tap(cx, "update-tab-added");
        wait(cx, "addition-uc03-added-root");
        let added_row0 = cx.debug_bounds("update-row-0").expect("added row 0");
        assert!(
            (added_row0.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
            "Added row must be 72 px high: {added_row0:?}"
        );
        assert!(cx.debug_bounds("update-row-0-chip-repo").is_some());
        assert!(cx.debug_bounds("update-row-0-chip-path").is_some());
        assert!(cx.debug_bounds("update-row-0-chip-url").is_none());
        assert!(cx.debug_bounds("update-row-0-chip-hash").is_none());

        // Removed bucket: row 0 lacks delete preview -> unavailable notice, no chips,
        // both actions disabled, row height still 72 px; row 1 has preview -> repo, path, hash.
        tap(cx, "update-tab-missing");
        wait(cx, "update-missing-uc03-missing-unavail");
        let missing0 = cx.debug_bounds("update-row-0").expect("missing row 0");
        let missing1 = cx.debug_bounds("update-row-1").expect("missing row 1");
        assert!(
            (missing0.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
            "Removed row without preview must stay 72 px high: {missing0:?}"
        );
        assert!(
            (missing1.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
            "Removed row with preview must stay 72 px high: {missing1:?}"
        );
        assert!(
            cx.debug_bounds("update-row-0-preview-unavailable")
                .is_some(),
            "Removed row without preview must display the unavailable notice"
        );
        for sel in [
            "update-row-0-chip-repo",
            "update-row-0-chip-path",
            "update-row-0-chip-url",
            "update-row-0-chip-hash",
        ] {
            assert!(
                cx.debug_bounds(sel).is_none(),
                "Removed row without preview must not render {sel}"
            );
        }
        // Clicking both disabled buttons on row 0 must do nothing.
        tap(cx, "update-missing-detail-0");
        redraw(cx);
        assert!(
            cx.debug_bounds("done-edit").is_none(),
            "disabled copy-installs button on unavailable Removed row must not open edit pane"
        );
        tap(cx, "update-missing-toggle-0");
        redraw(cx);
        tap(cx, "apply-decisions");
        wait(cx, "approve-decisions");
        assert!(
            cx.debug_bounds("delete-review-uc03-missing-unavail")
                .is_none(),
            "disabled Keep/Delete button on unavailable Removed row must not schedule deletion"
        );
        tap(cx, "cancel-decisions");
        wait(cx, "update-missing-uc03-missing-unavail");
        // Row 1 (preview available, known repository) renders Repo -> Path -> Hash without URL.
        let [m1_repo, m1_path, m1_hash] = [
            "update-row-1-chip-repo",
            "update-row-1-chip-path",
            "update-row-1-chip-hash",
        ]
        .map(|sel| {
            cx.debug_bounds(sel)
                .unwrap_or_else(|| panic!("Removed row with preview must render {sel}"))
        });
        assert!(
            m1_repo.right() <= m1_path.origin.x + px(0.5)
                && m1_path.right() <= m1_hash.origin.x + px(0.5),
            "Removed row 1 must render in Repo -> Path -> Hash order without overlap"
        );
        assert!(
            cx.debug_bounds("update-row-1-chip-url").is_none(),
            "a known repository must keep its URL out of the Removed row"
        );

        // Multi-row reset preview (>= 6 rows) uses its own 56 px sizer and scrolls to the last item.
        let reset_previews: Vec<serde_json::Value> = (0..7)
            .map(|i| {
                serde_json::json!({
                    "skill_id": format!("reset-item-{i}"),
                    "skill_name": format!("Reset Skill {i}"),
                    "central_path": format!("/central/reset-item-{i}"),
                    "copy_installations": [],
                    "auto_removed_agent_ids": []
                })
            })
            .collect();
        let reset_result: skillport_core::services::central_skills::BatchDeleteCentralSkillPreviewResult =
            serde_json::from_value(serde_json::json!({
                "previews": reset_previews,
                "failed": []
            }))
            .unwrap();
        let (held_tx2, held_rx2) = std::sync::mpsc::channel();
        let (release_tx2, release_rx2) = std::sync::mpsc::channel::<()>();
        let hold_pool2 = pool_for_uc01.clone();
        let _hold_task2 = runtime::spawn(async move {
            let _conn = hold_pool2.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx2.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx2.recv()).await;
        });
        held_rx2.recv().expect("sqlite connection held");
        tap(cx, "update-tab-unsupported");
        wait(cx, "update-tab-unsupported-active");
        wait(cx, "preview-reset");
        tap(cx, "preview-reset");
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: Some(std::sync::Arc::new(reset_result)),
                before_sync: Vec::new(),
                report: None,
                review: Ok(std::sync::Arc::new(Review::empty())),
            })));
        });
        let _ = release_tx2.send(());
        wait(cx, "reset-reset-item-0");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());

        let reset0 = cx.debug_bounds("reset-reset-item-0").expect("reset row 0");
        assert!(
            (reset0.size.height - token_size::UPDATE_AUX_ROW_H).abs() <= px(1.),
            "reset preview rows must keep 56 px auxiliary height: {reset0:?}"
        );
        let reset_list = cx
            .debug_bounds("reset-preview-list")
            .expect("reset-preview-list");
        for _ in 0..8 {
            if cx.debug_bounds("reset-reset-item-6").is_some() {
                break;
            }
            cx.simulate_event(ScrollEvent {
                position: reset_list.center(),
                delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-120.))),
                ..Default::default()
            });
            redraw(cx);
            redraw(cx);
        }
        let reset6 = cx
            .debug_bounds("reset-reset-item-6")
            .expect("multi-row reset preview must scroll to its last row");
        assert!(
            (reset6.size.height - token_size::UPDATE_AUX_ROW_H).abs() <= px(1.),
            "scrolled last reset row must keep 56 px height: {reset6:?}"
        );
        tap(cx, "cancel-reset");
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
    }

    // 7b) UC-10: one quiet metadata line per row (repo, path, short hash), URL inline only for
    //     unresolved repositories, full values in tooltips and accessible names, source details
    //     for GitHub and other addresses, and the real confirmation of an installed skill.
    {
        const GITHUB_URL: &str = "https://github.com/acme-org/skills-pack";
        const OTHER_URL: &str = "https://git.example.test/acme/skills-pack.git";
        const LOCAL_HASH: &str = "sha256-manifest:0123456789abcdef";
        const REMOTE_HASH: &str = "sha256-manifest:fedcba9876543210";
        let long_repo =
            "acme-enterprise-organization-with-extremely-long-repository-name-for-truncation-01";
        let long_path =
            "packages/workspace/deeply/nested/category/skills/extremely-long-skill-source-path/sub";
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);
        let (known_id, unknown_id) = cx.update(|_, cx| {
            let library = h.central.read(cx).library().unwrap();
            let find = |known: bool| {
                library
                    .repositories
                    .iter()
                    .map(|r| &r.repository)
                    .find(|r| {
                        if known {
                            r.name == "acme-org/skills-pack"
                        } else {
                            r.is_unknown
                        }
                    })
                    .expect("seeded repository")
                    .id
                    .clone()
            };
            (find(true), find(false))
        });
        let state = |id: &str, path: &str, url: &str, status: &str| {
            serde_json::json!({
                "skill_id": id, "source_type": "github", "source_path": path, "source_url": url,
                "last_remote_hash": LOCAL_HASH, "latest_remote_hash": REMOTE_HASH, "status": status
            })
        };
        let added = |repo: &str, path: &str, id: &str| {
            serde_json::from_value(serde_json::json!({
                "repositoryId": repo, "sourcePath": path, "skillId": id, "skillName": id,
                "conflictExistingSkillId": null
            }))
            .unwrap()
        };

        let mut review = Review::empty();
        review.data.generated_at = "2026-12-22T08:00:00Z".into();
        for (repo, id, path, url) in [
            (known_id.as_str(), "uc10-github", "skills/a", GITHUB_URL),
            (known_id.as_str(), "uc10-other", "skills/b", OTHER_URL),
            (unknown_id.as_str(), "uc10-unknown", "skills/c", OTHER_URL),
        ] {
            review.data.updatable.push(
                serde_json::from_value(serde_json::json!({
                    "repositoryId": repo,
                    "state": state(id, path, url, "update_available")
                }))
                .unwrap(),
            );
        }
        for (repo, id, path) in [
            (known_id.as_str(), "uc10-gone", "skills/gone"),
            (long_repo, "uc10-gone-long", long_path),
        ] {
            review.data.remote_missing.push(
                serde_json::from_value(serde_json::json!({
                    "repositoryId": repo,
                    "state": state(id, path, GITHUB_URL, "remote_missing")
                }))
                .unwrap(),
            );
            review.previews.insert(
                id.into(),
                serde_json::from_value(serde_json::json!({
                    "skill_id": id, "skill_name": id, "central_path": "/tmp/uc10",
                    "copy_installations": [], "auto_removed_agent_ids": []
                }))
                .unwrap(),
            );
        }
        review
            .data
            .remote_added
            .push(added(&known_id, "skills/new", "uc10-new"));
        review
            .data
            .remote_added
            .push(added(long_repo, long_path, "uc10-new-long"));

        cx.simulate_resize(size(px(1024.), px(640.)));
        redraw(cx);
        open_with_review(cx, &h.central, &pool_for_uc01, review);

        let resolved = ["repo", "path", "hash"];
        let unresolved = ["repo", "path", "url", "hash"];
        assert_quiet_meta_line(cx, 0, &resolved, "Updates, known repository");
        assert_quiet_meta_line(cx, 1, &resolved, "Updates, known repository, other host");
        assert_quiet_meta_line(cx, 2, &unresolved, "Updates, seeded unknown repository");
        let github_source: &'static str =
            Box::leak(format!("acme-org/skills-pack\n{GITHUB_URL}").into_boxed_str());
        hover_tooltip(cx, "update-row-0-chip-repo", github_source);
        hover_tooltip(cx, "update-row-0-chip-path", "skills/a");
        hover_tooltip(
            cx,
            "update-row-0-chip-hash",
            &format!("{LOCAL_HASH} \u{2192} {REMOTE_HASH}"),
        );
        hover_tooltip(cx, "update-row-2-chip-url", OTHER_URL);

        // A connected screen reader gets the field name with the full value of each segment.
        cx.simulate_accessibility_activation();
        redraw(cx);
        redraw(cx);
        let names = accessible_names(cx);
        for expected in [
            format!("Repository: acme-org/skills-pack, URL: {GITHUB_URL}"),
            format!("Repository: acme-org/skills-pack, URL: {OTHER_URL}"),
            "Path: skills/a".to_string(),
            format!("Hash: {LOCAL_HASH} \u{2192} {REMOTE_HASH}"),
            format!("URL: {OTHER_URL}"),
        ] {
            assert!(
                names.contains(&expected),
                "missing accessible name {expected:?} in {names:?}"
            );
        }

        // Source details keep the URL; an address outside GitHub is shown as recorded.
        tap(cx, "update-source-0");
        wait(
            cx,
            "source-details-url:https://github.com/acme-org/skills-pack",
        );
        tap(cx, "done-edit");
        tap(cx, "update-source-1");
        wait(
            cx,
            "source-details-url:https://git.example.test/acme/skills-pack.git",
        );
        tap(cx, "done-edit");
        wait(cx, "update-row-0");

        tap(cx, "update-tab-missing");
        wait(cx, "update-missing-uc10-gone");
        assert_quiet_meta_line(cx, 0, &resolved, "Removed, known repository");
        assert_quiet_meta_line(cx, 1, &unresolved, "Removed, long repository and path");
        tap(cx, "update-tab-added");
        wait(cx, "addition-uc10-new");
        assert_quiet_meta_line(cx, 0, &["repo", "path"], "Added, known repository");
        assert_quiet_meta_line(cx, 1, &["repo", "path"], "Added, long repository and path");
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());

        // Skipped rows only exist in a repository-sync review.
        let mut review = Review::empty();
        review.repository = true;
        review.skipped = vec![
            added(&known_id, ".", "uc10-skip"),
            added(long_repo, long_path, "uc10-skip-long"),
        ];
        open_with_review(cx, &h.central, &pool_for_uc01, review);
        wait(cx, "addition-uc10-skip");
        assert_quiet_meta_line(cx, 0, &["repo", "path"], "Skipped, known repository");
        assert_quiet_meta_line(
            cx,
            1,
            &["repo", "path"],
            "Skipped, long repository and path",
        );
        hover_tooltip(cx, "update-row-1-chip-repo", long_repo);
        hover_tooltip(cx, "update-row-1-chip-path", long_path);
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());

        // The confirmation loads the installed state itself and has no Source details action,
        // so the repository segment is the only place that carries the URL.
        let set_gamma = |cx: &mut VisualTestContext, status: &str| {
            let update: db::SkillUpdateState =
                serde_json::from_value(state("gamma", "skills/gamma", GITHUB_URL, status)).unwrap();
            let pool = pool_for_uc01.clone();
            cx.foreground_executor()
                .block_test(runtime::spawn(async move {
                    db::upsert_skill_update_state(&pool, &update).await.unwrap();
                }))
                .unwrap();
        };
        set_gamma(cx, "update_available");
        let target = cx.update(|_, cx| h.central.read(cx).library().unwrap().target.clone());
        h.central.update(cx, |model, cx| {
            model.confirm_update(
                skillport_desktop::models::central::updates::Confirm {
                    id: "gamma".into(),
                    target,
                },
                cx,
            )
        });
        wait(cx, "confirm-update");
        wait(cx, "update-select-gamma");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
        assert!(cx.debug_bounds("update-source-0").is_none());
        assert_quiet_meta_line(cx, 0, &resolved, "Confirmation, known repository");
        hover_tooltip(cx, "update-row-0-chip-repo", github_source);
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        set_gamma(cx, "up_to_date");
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
    }

    // 8) UC-05: Merged final visible-row lower-bound assertions (72 px rows, single-row toolbar,
    //    pinned 64 px footer) with >= 20 regular Updates rows:
    //    760x480 >= 1 full row, 1024x640 >= 3 full rows, 1920x1080 >= 6 full rows.
    {
        const ROW_SELECTORS: [&str; 24] = [
            "update-row-0",
            "update-row-1",
            "update-row-2",
            "update-row-3",
            "update-row-4",
            "update-row-5",
            "update-row-6",
            "update-row-7",
            "update-row-8",
            "update-row-9",
            "update-row-10",
            "update-row-11",
            "update-row-12",
            "update-row-13",
            "update-row-14",
            "update-row-15",
            "update-row-16",
            "update-row-17",
            "update-row-18",
            "update-row-19",
            "update-row-20",
            "update-row-21",
            "update-row-22",
            "update-row-23",
        ];
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(9));
        redraw(cx);
        let known_repo_id = cx.update(|_, cx| {
            h.central
                .read(cx)
                .library()
                .unwrap()
                .repositories
                .iter()
                .find(|r| r.repository.name == "acme-org/skills-pack")
                .map(|r| r.repository.id.clone())
                .expect("seeded acme-org/skills-pack repository")
        });
        let mut uc05 = multi_digit_regular_review();
        uc05.data.updatable.clear();
        for i in 0..24 {
            uc05.data.updatable.push(
                serde_json::from_value(serde_json::json!({
                    "repositoryId": known_repo_id,
                    "state": {
                        "skill_id": format!("uc05-skill-{i:02}"),
                        "source_type": "github",
                        "source_path": format!("skills/group-{}/uc05-skill-{i:02}", i % 4),
                        "source_url": format!("https://github.com/acme-org/skills-pack/tree/main/skills/uc05-skill-{i:02}"),
                        "last_remote_hash": format!("aaaa{i:02}00112233"),
                        "latest_remote_hash": format!("bbbb{i:02}99887766"),
                        "status": "update_available"
                    }
                }))
                .unwrap(),
            );
        }

        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let hold_pool = pool_for_uc01.clone();
        let _hold_task = runtime::spawn(async move {
            let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
            let _ = held_tx.send(());
            let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
        });
        held_rx.recv().expect("sqlite connection held");

        tap(cx, "central-update-center");
        wait(cx, "modal-surface");
        h.central.update(cx, |_, cx| {
            use skillport_desktop::models::central::updates::Outcome;
            cx.emit(updated(Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(std::sync::Arc::new(uc05)),
            })));
        });
        let _ = release_tx.send(());
        wait(cx, "update-select-uc05-skill-00");
        support::shell::settle(cx, |cx| !h.central.read(cx).mutating());

        for (vw, vh, ew, eh, min_rows, wide_toolbar, label) in [
            (760., 480., 728., 408., 1usize, false, "UC-05 @ 760x480"),
            (1024., 640., 992., 568., 3usize, true, "UC-05 @ 1024x640"),
            (1920., 1080., 1024., 760., 6usize, true, "UC-05 @ 1920x1080"),
        ] {
            cx.simulate_resize(size(px(vw), px(vh)));
            redraw(cx);
            redraw(cx);
            assert_workbench_dialog_size(cx, vw, vh, ew, eh, label);
            if wide_toolbar {
                assert_all_regular_tabs_single_row(cx, label);
                assert_single_row_toolbar(cx, label);
            } else {
                assert_narrow_toolbar_wraps_refreshed(cx, label);
            }
            let bar = assert_in_action_bar(
                cx,
                &[
                    "toggle-selection",
                    "force-update",
                    "clear-inventory",
                    "apply-decisions",
                ],
                label,
            );
            let list = cx
                .debug_bounds("update-inventory-list")
                .unwrap_or_else(|| panic!("{label}: missing update-inventory-list"));
            assert!(
                (list.bottom() - bar.origin.y).abs() <= px(1.),
                "{label}: inventory list bottom ({:?}) must meet action bar top ({:?})",
                list.bottom(),
                bar.origin.y
            );
            let mut fully_visible = 0usize;
            for sel in ROW_SELECTORS {
                if let Some(row) = cx.debug_bounds(sel) {
                    assert!(
                        (row.size.height - token_size::UPDATE_INVENTORY_ROW_H).abs() <= px(1.),
                        "{label}: {sel} must be 72 px high: {row:?}"
                    );
                    if row.origin.y >= list.origin.y - px(1.)
                        && row.bottom() <= list.bottom() + px(1.)
                    {
                        fully_visible += 1;
                    }
                }
            }
            assert!(
                fully_visible >= min_rows,
                "{label}: expected >= {min_rows} fully visible 72 px rows inside list {list:?}, measured {fully_visible}"
            );
        }

        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.simulate_resize(size(px(1200.), px(800.)));
        redraw(cx);
    }

    check_footer_selection_and_count_tabs(cx, &h, &pool_for_uc01);
    frames::check_frames_and_empty_states(cx, &h, &pool_for_uc01);
    progress::check_progress_and_background_results(cx, &h, &pool_for_uc01);

    tap(cx, "central-update-center");
    redraw(cx);
    assert_eq!(modal_ids(cx), ["central-updates"]);
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "switching Active Target must auto-close the open Update Center dialog"
    );
}

// UC-11: footer selection summary and muted zero-count tabs.

/// Open Update Center from Central and replace its first load with `review`.
fn open_center_with_review(
    cx: &mut VisualTestContext,
    h: &support::shell::Harness,
    pool: &db::DbPool,
    review: skillport_desktop::views::central::updates::Review,
    ready: &'static str,
) {
    use skillport_desktop::models::central::updates::Outcome;
    // Hold the only SQLite connection so the real load settles after the fixture.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let hold_pool = pool.clone();
    let _hold_task = runtime::spawn(async move {
        let _conn = hold_pool.acquire().await.expect("hold single sqlite conn");
        let _ = held_tx.send(());
        let _ = tokio::task::spawn_blocking(move || release_rx.recv()).await;
    });
    held_rx.recv().expect("sqlite connection held");
    tap(cx, "central-update-center");
    wait(cx, "modal-surface");
    h.central.update(cx, |_, cx| {
        cx.emit(updated(Ok(Outcome {
            mirror: None,
            reset: None,
            before_sync: Vec::new(),
            report: None,
            review: Ok(std::sync::Arc::new(review)),
        })));
    });
    let _ = release_tx.send(());
    wait(cx, ready);
    support::shell::settle(cx, |cx| !h.central.read(cx).mutating());
}

/// `updates` rows `uc11-upd-N` plus `additions` conflict-free `uc11-add-N`.
fn uc11_review(
    updates: usize,
    additions: usize,
) -> skillport_desktop::views::central::updates::Review {
    let mut review = skillport_desktop::views::central::updates::Review::empty();
    review.data.generated_at = "2026-12-21T10:49:12Z".into();
    for i in 0..updates {
        review.data.updatable.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": format!("uc11-upd-{i}"),
                    "source_type": "manual",
                    "status": "update_available"
                }
            }))
            .unwrap(),
        );
    }
    for i in 0..additions {
        review.data.remote_added.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": "acme/repo",
                "sourcePath": format!("skills/uc11-add-{i}"),
                "skillId": format!("uc11-add-{i}"),
                "skillName": format!("Added {i}"),
                "conflictExistingSkillId": null
            }))
            .unwrap(),
        );
    }
    review
}

fn uc11_failed_repository() -> skillport_core::services::central_updates::inventory::FailedRepository
{
    serde_json::from_value(serde_json::json!({
        "repositoryId": "acme/broken", "error": "timeout", "retry": "retryable"
    }))
    .unwrap()
}

/// `(name, selected)` of the accessibility nodes whose element id starts with
/// `id`, in reading order.
fn accessible_nodes(cx: &mut VisualTestContext, id: &str) -> Vec<(String, bool)> {
    let id = format!("Name(\"{id}");
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    let tree = support::ui::accessible_tree(&tree);
    let mut nodes = Vec::new();
    let mut stack = vec![tree["root"].as_str().expect("tree root").to_owned()];
    while let Some(key) = stack.pop() {
        let node = &tree["nodes"][&key];
        if node["element_id"]
            .as_str()
            .is_some_and(|name| name.starts_with(&id))
        {
            nodes.push((
                node["aria"]["label"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                node["aria"]["selected"].as_bool().unwrap_or(false),
            ));
        }
        if let Some(children) = node["children"].as_array() {
            stack.extend(
                children
                    .iter()
                    .rev()
                    .filter_map(|c| Some(c.as_str()?.into())),
            );
        }
    }
    nodes
}

fn assert_footer_selection(cx: &mut VisualTestContext, summary: &str, primary: &str) {
    for (id, expected) in [
        ("update-selection-summary", summary),
        ("apply-decisions", primary),
    ] {
        let found = accessible_nodes(cx, id);
        assert_eq!(found, [(expected.to_owned(), false)], "footer {id}");
    }
    wait(cx, "update-selection-summary");
}

/// The rendered tab strip: accessible names with their counts, the selected
/// tab, and a pill only behind non-zero counts.
fn assert_count_tabs(
    cx: &mut VisualTestContext,
    tabs: &[(&'static str, &'static str, &str, usize)],
    selected: usize,
    label: &str,
) {
    let names = accessible_nodes(cx, "update-tab-");
    let expected: Vec<_> = tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| (tab.2.to_owned(), i == selected))
        .collect();
    assert_eq!(names, expected, "{label}: tab names, order and selection");
    for &(tab, count, _, n) in tabs {
        let badge = cx
            .debug_bounds(count)
            .unwrap_or_else(|| panic!("{label}: missing {count}"));
        assert_inside(cx.debug_bounds(tab).unwrap(), badge, label);
        let pill = badge.size.width >= token_size::BADGE_H - px(0.5)
            && badge.size.height >= token_size::BADGE_H - px(0.5);
        assert_eq!(
            pill,
            n > 0,
            "{label}: {tab} counts {n}, badge bounds {badge:?}"
        );
    }
}

fn set_font_percent(cx: &mut VisualTestContext, percent: u16) {
    cx.update(|_, cx| {
        theme::set_font_preference(
            FontPreference {
                scale: FontScale::from_percent(percent).unwrap(),
                ..Default::default()
            },
            cx,
        );
    });
    redraw(cx);
    redraw(cx);
}

fn switch_text_language(cx: &mut VisualTestContext, language: Language) {
    set_language(language);
    redraw(cx);
    redraw(cx);
}

fn check_footer_selection_and_count_tabs(
    cx: &mut VisualTestContext,
    h: &support::shell::Harness,
    pool: &db::DbPool,
) {
    // Let earlier toasts expire: they would cover the bottom-right action bar.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(9));
    redraw(cx);
    cx.simulate_accessibility_activation();
    footer_summary_follows_the_selection(cx, h, pool);
    a_write_keeps_the_choices_of_the_remaining_items(cx, h, pool);
    footer_note_truncates_before_the_primary_button_moves(cx, h, pool);
    zero_counts_have_no_pill_in_any_tab_state(cx, h, pool);
}

fn footer_summary_follows_the_selection(
    cx: &mut VisualTestContext,
    h: &support::shell::Harness,
    pool: &db::DbPool,
) {
    open_center_with_review(cx, h, pool, uc11_review(4, 5), "update-select-uc11-upd-0");
    assert_footer_selection(cx, "4 updates, 5 additions", "Apply selected (9)");
    tap(cx, "update-select-uc11-upd-0");
    assert_footer_selection(cx, "3 updates, 5 additions", "Apply selected (8)");
    // Select all and Deselect all only touch updates; additions stay counted.
    tap(cx, "toggle-selection");
    assert_footer_selection(cx, "4 updates, 5 additions", "Apply selected (9)");
    tap(cx, "toggle-selection");
    assert_footer_selection(cx, "5 additions", "Apply selected (5)");
    switch_text_language(cx, Language::Zh);
    assert_footer_selection(cx, "5 项新增", "应用已选项 (5)");
    tap(cx, "toggle-selection");
    assert_footer_selection(cx, "4 项更新，5 项新增", "应用已选项 (9)");
    switch_text_language(cx, Language::En);

    // A renamed import is still one addition; an invalid name replaces the note.
    tap(cx, "update-tab-added");
    tap(cx, "edit-addition-0");
    tap(cx, "choose-rename");
    tap(cx, "done-edit");
    assert_footer_selection(cx, "4 updates, 5 additions", "Apply selected (9)");
    tap(cx, "edit-addition-0");
    tap(cx, "rename-field");
    press(cx, "secondary-a backspace");
    tap(cx, "done-edit");
    assert_footer_selection(cx, "Enter a new skill ID.", "Apply selected (0)");
    press(cx, "escape");

    // Updates only: clearing them leaves nothing selected.
    open_center_with_review(cx, h, pool, uc11_review(2, 0), "update-select-uc11-upd-0");
    assert_footer_selection(cx, "2 updates", "Apply selected (2)");
    tap(cx, "update-select-uc11-upd-1");
    assert_footer_selection(cx, "1 update", "Apply selected (1)");
    tap(cx, "update-select-uc11-upd-0");
    assert_footer_selection(cx, "Nothing selected", "Apply selected (0)");
    tap(cx, "apply-decisions");
    assert!(
        cx.debug_bounds("approve-decisions").is_none(),
        "an empty selection must not open the approval pane"
    );
    switch_text_language(cx, Language::Zh);
    assert_footer_selection(cx, "未选择任何项", "应用已选项 (0)");
    switch_text_language(cx, Language::En);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

/// A failed or partial write reloads the inventory. Items the user had left out
/// must not come back selected, or the next Apply would update them as well.
fn a_write_keeps_the_choices_of_the_remaining_items(
    cx: &mut VisualTestContext,
    h: &support::shell::Harness,
    pool: &db::DbPool,
) {
    use skillport_desktop::models::central::updates::{Outcome, Report};
    let write = |cx: &mut VisualTestContext, review, succeeded, failed: usize| {
        tap(cx, "apply-decisions");
        wait(cx, "approve-decisions");
        let held = frames::Held::new(pool);
        tap(cx, "approve-decisions");
        let report = Report {
            succeeded,
            failures: (0..failed).map(|i| skillport_core::services::central_updates::inventory::SkillUpdateApplyFailure::new("update",format!("item-{i}"))).collect(),
            ..Default::default()
        };
        frames::answer(
            cx,
            h,
            Ok(Outcome {
                report: Some(report),
                ..frames::outcome(review)
            }),
        );
        wait(cx, "update-result");
        held.release(cx, h);
    };
    open_center_with_review(cx, h, pool, uc11_review(3, 1), "update-select-uc11-upd-0");
    tap(cx, "update-select-uc11-upd-0");
    tap(cx, "update-select-uc11-upd-1");
    assert_footer_selection(cx, "1 update, 1 addition", "Apply selected (2)");

    // Everything failed: the same items are offered again with the same choices.
    write(cx, uc11_review(3, 1), 0, 2);
    assert_footer_selection(cx, "1 update, 1 addition", "Apply selected (2)");

    // The chosen items are done: the ones that were left out stay left out.
    let mut remaining = uc11_review(3, 0);
    remaining.data.updatable.pop();
    write(cx, remaining, 2, 0);
    assert_footer_selection(cx, "Nothing selected", "Apply selected (0)");
    press(cx, "escape");

    // Opening the dialog again starts from the defaults.
    open_center_with_review(cx, h, pool, uc11_review(2, 0), "update-select-uc11-upd-0");
    assert_footer_selection(cx, "2 updates", "Apply selected (2)");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Partial success: #0 was left out, #1 succeeded, #2 failed and #3
    // appeared. An addition that gained a conflict must default to Skip.
    open_center_with_review(cx, h, pool, uc11_review(3, 1), "update-select-uc11-upd-0");
    tap(cx, "update-select-uc11-upd-0");
    let mut after = uc11_review(4, 2);
    after.data.updatable.remove(1);
    after.data.remote_added[0].conflict_existing_skill_id = Some("existing".into());
    write(cx, after, 1, 1);
    assert_footer_selection(
        cx,
        "2 updates, 1 addition, 1 skipped addition",
        "Apply selected (4)",
    );
    tap(cx, "update-select-uc11-upd-2");
    tap(cx, "update-select-uc11-upd-3");
    assert_footer_selection(cx, "1 addition, 1 skipped addition", "Apply selected (2)");
    frames::close(cx);
}

fn footer_note_truncates_before_the_primary_button_moves(
    cx: &mut VisualTestContext,
    h: &support::shell::Harness,
    pool: &db::DbPool,
) {
    const BUTTONS: [&str; 4] = [
        "toggle-selection",
        "force-update",
        "clear-inventory",
        "apply-decisions",
    ];
    open_center_with_review(
        cx,
        h,
        pool,
        multi_digit_regular_review(),
        "update-select-upd-000",
    );
    for (language, summary, primary) in [
        (
            Language::En,
            "128 updates, 14 additions, 11 kept skills",
            "Apply selected (153)",
        ),
        (
            Language::Zh,
            "128 项更新，14 项新增，11 项保留",
            "应用已选项 (153)",
        ),
    ] {
        switch_text_language(cx, language);
        for percent in [100, 150] {
            let label = format!("{language:?} {percent}%");
            set_font_percent(cx, percent);
            // A bucket without its own actions leaves room for the whole note.
            tap(cx, "update-tab-orphans");
            cx.simulate_resize(size(px(1920.), px(1080.)));
            redraw(cx);
            redraw(cx);
            assert_footer_selection(cx, summary, primary);
            let full = cx.debug_bounds("update-selection-summary").unwrap();
            let full_apply = cx.debug_bounds("apply-decisions").unwrap();

            tap(cx, "update-tab-updates");
            cx.simulate_resize(size(px(760.), px(480.)));
            redraw(cx);
            redraw(cx);
            assert_footer_selection(cx, summary, primary);
            assert_in_action_bar(cx, &BUTTONS, &label);
            let bar =
                assert_in_action_bar(cx, &["update-selection-summary", "apply-decisions"], &label);
            let note = cx.debug_bounds("update-selection-summary").unwrap();
            let apply = cx.debug_bounds("apply-decisions").unwrap();
            assert_eq!(
                note.size.height, full.size.height,
                "{label}: the note must stay on one line"
            );
            assert_eq!(
                apply.size, full_apply.size,
                "{label}: the primary button keeps its size"
            );
            assert!(
                (note.center().y - apply.center().y).abs() <= px(1.)
                    && note.right() <= apply.origin.x,
                "{label}: note {note:?} sits left of apply {apply:?} on its row"
            );
            assert!(
                bar.right() - apply.right() <= px(25.),
                "{label}: apply {apply:?} stays at the end of the bar {bar:?}"
            );
            hover_tooltip(cx, "update-selection-summary", summary);
            // Only the short Chinese line at 100% fits this width.
            if language == Language::En || percent == 150 {
                assert!(
                    note.size.width > px(40.) && note.size.width < full.size.width - px(1.),
                    "{label}: note must truncate: {note:?}, natural {full:?}"
                );
            } else {
                assert_eq!(note.size, full.size, "{label}: the whole note fits");
            }
            if language == Language::En {
                let first = cx.debug_bounds("toggle-selection").unwrap();
                let last = cx.debug_bounds("clear-inventory").unwrap();
                assert!(
                    last.origin.y >= first.bottom(),
                    "{label}: the button group takes the wrap: {first:?}, {last:?}"
                );
            }
        }
    }
    set_font_percent(cx, 100);
    switch_text_language(cx, Language::En);

    // Multi-digit counts still fit one tab row at a 1024 px wide window.
    cx.simulate_resize(size(px(1024.), px(640.)));
    for language in [Language::Zh, Language::En] {
        switch_text_language(cx, language);
        assert_all_regular_tabs_single_row(cx, "UC-11 multi-digit @ 1024x640");
        let bar = assert_in_action_bar(cx, &BUTTONS, "UC-11 multi-digit @ 1024x640");
        assert!(
            (bar.size.height - token_size::UPDATE_ACTION_BAR_H).abs() <= px(1.),
            "{language:?}: a long note must not add a second button row: {bar:?}"
        );
    }
    cx.simulate_resize(size(px(1200.), px(800.)));
    redraw(cx);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

fn zero_counts_have_no_pill_in_any_tab_state(
    cx: &mut VisualTestContext,
    h: &support::shell::Harness,
    pool: &db::DbPool,
) {
    let mut regular = uc11_review(4, 5);
    regular
        .data
        .failed_repositories
        .push(uc11_failed_repository());
    let counts = [4, 5, 0, 1, 0, 0, 0, 0];
    let names = [
        "Updatable (4)",
        "Added (5)",
        "Removed (0)",
        "Check failures (1)",
        "Platform duplicates (0)",
        "Platform leftovers (0)",
        "Orphans (0)",
        "Unsupported (0)",
    ];
    let tabs: Vec<_> = REGULAR_TAB_SELECTORS
        .iter()
        .zip(names)
        .zip(counts)
        .map(|((&(tab, _, count), name), n)| (tab, count, name, n))
        .collect();
    open_center_with_review(cx, h, pool, regular, "update-select-uc11-upd-0");
    for (i, tab) in tabs.iter().enumerate() {
        tap(cx, tab.0);
        assert_count_tabs(cx, &tabs, i, tab.0);
    }
    for (key, selected) in [
        ("home", 0),
        ("right", 1),
        ("right", 2),
        ("right", 3),
        ("left", 2),
        ("end", 7),
        ("right", 0),
        ("left", 7),
    ] {
        press(cx, key);
        assert_count_tabs(cx, &tabs, selected, key);
    }
    press(cx, "escape");

    let mut sync = uc11_review(0, 3);
    sync.repository = true;
    sync.data.failed_repositories.push(uc11_failed_repository());
    let tabs = [
        ("update-tab-added", "update-tab-added-count", "Added (3)", 3),
        (
            "update-tab-skipped",
            "update-tab-skipped-count",
            "Skipped additions 0",
            0,
        ),
        (
            "update-tab-missing",
            "update-tab-missing-count",
            "Removed (0)",
            0,
        ),
        (
            "update-tab-failed",
            "update-tab-failed-count",
            "Check failures (1)",
            1,
        ),
    ];
    open_center_with_review(cx, h, pool, sync, "addition-uc11-add-0");
    tap(cx, "update-tab-added");
    assert_count_tabs(cx, &tabs, 0, "repository sync");
    for (key, selected) in [("right", 1), ("end", 3), ("left", 2), ("home", 0)] {
        press(cx, key);
        assert_count_tabs(cx, &tabs, selected, key);
    }
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}
