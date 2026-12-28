use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::process::{Command, Stdio};

#[test]
#[ignore = "仅由挂载测试启动"]
fn hold() {
    let _file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(7)
        .custom_flags(0x02000000)
        .open(std::env::var_os("SKILLPORT_TEST_OPEN_CHILD").unwrap())
        .unwrap();
    println!("READY");
    std::io::stdout().flush().unwrap();
    let _ = std::io::stdin().read_exact(&mut [0]);
}

pub(super) fn open_folder(dir: &std::path::Path) -> std::process::Child {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--nocapture",
            "--exact",
            "frames::holders::hold",
        ])
        .env("SKILLPORT_TEST_OPEN_CHILD", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.as_mut().unwrap());
    let mut line = String::new();
    while !line.contains("READY") {
        assert_ne!(output.read_line(&mut line).unwrap(), 0);
    }
    child
}

pub(super) fn release(mut child: std::process::Child) {
    child.stdin.take().unwrap().write_all(&[1]).unwrap();
    assert!(child.wait().unwrap().success());
}

pub(super) fn check(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) {
    cx.simulate_resize(size(px(1568.), px(936.)));
    let dir = paths::central_skills_dir().join("gamma/scripts");
    std::fs::create_dir_all(&dir).unwrap();
    let child = open_folder(&dir);
    let report = failed_swap(cx, h, pool);
    let reference = report.failures[0].reference.clone().unwrap();
    show_after_reread(cx, h, pool, report);
    tap(cx, "view-write-result-0");
    wait(cx, "update-error-0");
    assert!(cx.debug_bounds("view-holders-0").is_some());
    tap(cx, "view-holders-0");
    wait(cx, "holder-entry-0");
    tap(cx, "view-update-errors");
    wait(cx, "write-failure-0");
    assert!(cx.debug_bounds("holder-entry-0").is_none());
    let action = cx
        .debug_bounds("view-holders-0")
        .expect("available only after a real swap failure");
    assert_inside(
        cx.debug_bounds("center-body").unwrap(),
        action,
        "manual query",
    );
    assert!(cx.debug_bounds("holder-entry-0").is_none());
    let held = Held::new(pool);
    tap(cx, "view-holders-0");
    wait(cx, "holders-checking");
    tap(cx, "stop-holders");
    held.release(cx, h);
    wait(cx, "holders-cancelled");
    assert!(cx.debug_bounds("holder-entry-0").is_none());

    // 查询在父窗被遮住时才完成。普通失败行继续绘制，占用区从第一帧起不参与绘制。
    let held = Held::new(pool);
    tap(cx, "recheck-holders");
    wait(cx, "holders-checking");
    cover(cx);
    held.finish_stale(cx, h);
    redraw(cx);
    assert!(cx.debug_bounds("write-failure-0").is_some());
    assert!(cx.debug_bounds("holder-entry-0").is_none());
    press(cx, "escape");
    wait(cx, "holder-entry-0");
    let labels = accessible_nodes(cx, "holder-entry-0");
    let name = std::env::current_exe().unwrap();
    let name = name.file_name().unwrap().to_str().unwrap();
    assert!(labels.iter().any(|(label, _)| label.contains(name)
        && label.contains(&child.id().to_string())
        && label.contains("scripts")
        && !label.contains('\\')
        && !label.contains(&dir.to_string_lossy()[..])));
    cover(cx);
    cx.simulate_resize(size(px(1024.), px(640.)));
    redraw(cx);
    assert!(cx.debug_bounds("write-failure-0").is_some());
    assert!(cx.debug_bounds("holder-entry-0").is_none());
    press(cx, "escape");
    wait(cx, "holder-entry-0");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(31));
    wait(cx, "holders-expired");
    assert!(accessible_nodes(cx, "holder-entry-0").is_empty());
    tap(cx, "recheck-holders");
    wait(cx, "holder-entry-0");
    cx.simulate_resize(size(px(760.), px(480.)));
    set_font_percent(cx, 150);
    for language in [Language::Zh, Language::En] {
        switch_text_language(cx, language);
        let body = cx.debug_bounds("center-body").unwrap();
        wheel(cx, body, -10000.);
        assert_inside(
            body,
            cx.debug_bounds("recheck-holders").unwrap(),
            "manual recheck",
        );
        assert_inside(
            body,
            cx.debug_bounds("holder-entry-0").unwrap(),
            "relative position",
        );
    }
    set_font_percent(cx, 100);
    cx.simulate_resize(size(px(1568.), px(936.)));
    redraw(cx);
    tap(cx, "view-holders-0");
    assert!(accessible_nodes(cx, "holder-entry-0").is_empty());
    let held = Held::new(pool);
    tap(cx, "view-holders-0");
    wait(cx, "holders-checking");
    tap(cx, "view-holders-0");
    held.release(cx, h);
    assert!(cx.debug_bounds("recheck-holders").is_none());
    tap(cx, "view-holders-0");
    wait(cx, "holder-entry-0");
    write_rows::leave_and_return(cx, h, &reference, reference.epoch().unwrap());
    let report = failed_swap(cx, h, pool);
    let (review, _) = write_rows::sample(cx, h);
    write_rows::show(cx, h, pool, review, report);
    tap(cx, "view-holders-0");
    wait(cx, "holder-entry-0");
    release(child);
    tap(cx, "recheck-holders");
    wait(cx, "holders-empty");
    assert!(cx.debug_bounds("holder-entry-0").is_none());
    assert!(cx.debug_bounds("write-failure-0").is_some());
    assert!(!cx.update(|_, cx| h.central.read(cx).mutating()));
    let held = Held::new(pool);
    tap(cx, "recheck-holders");
    wait(cx, "holders-checking");
    close(cx);
    held.release(cx, h);
    assert!(cx.debug_bounds("holder-entry-0").is_none());
}

fn failed_swap(cx: &mut VisualTestContext, h: &Harness, pool: &db::DbPool) -> Report {
    let epoch = cx.update(|_, cx| h.central.read(cx).target_epoch());
    let db = pool.clone();
    let report = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            skillport_core::services::central_updates::inventory::held_update(&db, epoch).await
        }))
        .unwrap();
    let report = Report::from(report);
    assert_eq!(report.failures[0].phase.as_deref(), Some("backup_rename"));
    let reference = report.failures[0].reference.as_ref().unwrap();
    assert!(reference.can_inspect_holders(epoch));
    report
}

fn show_after_reread(
    cx: &mut VisualTestContext,
    h: &Harness,
    pool: &db::DbPool,
    mut report: Report,
) {
    use skillport_core::services::central_updates::inventory::SkillUpdateApplyFailure;

    // 第一项是真实的换目录失败；第二项用于检查解锁后的按钮是否压住相邻行。
    report
        .failures
        .push(SkillUpdateApplyFailure::new("force_update", "other"));
    open(cx, h, pool, updates(1));
    tap(cx, "apply-decisions");
    let held = Held::new(pool);
    tap(cx, "approve-decisions");
    answer(
        cx,
        h,
        Ok(Outcome {
            report: Some(report),
            review: Err(failure()),
            ..outcome(Review::empty())
        }),
    );
    held.release(cx, h);
    tap(cx, "view-update-errors");
    wait(cx, "update-error-1");
    assert!(cx.debug_bounds("retry-write-0").is_none());
    assert!(cx.debug_bounds("view-holders-0").is_none());

    let (review, _) = write_rows::sample(cx, h);
    let held = Held::new(pool);
    tap(cx, "reread-inventory");
    answer(cx, h, Ok(outcome(review)));
    held.release(cx, h);
    let row = cx.debug_bounds("update-error-0").unwrap();
    let next = cx.debug_bounds("update-error-1").unwrap();
    for id in ["retry-write-0", "view-holders-0"] {
        let button = cx.debug_bounds(id).unwrap();
        assert_inside(row, button, id);
        assert!(!rects_overlap(button, next), "{id} overlaps next result");
    }
    tap(cx, "retry-write-0");
    assert_eq!(modal_ids(cx), ["central-updates", "retry-overwrite"]);
    press(cx, "escape");
    tap(cx, "view-update-errors");
    wait(cx, "write-failure-0");
}

fn cover(cx: &mut VisualTestContext) {
    cx.update(|w, cx| {
        skillport_desktop::ui::Dialog::new("safe-child", "Review")
            .closable()
            .open(w, cx)
    });
    redraw(cx);
    assert_eq!(modal_ids(cx).len(), 2);
    assert!(cx.debug_bounds("holders-checking").is_none());
    assert!(cx.debug_bounds("recheck-holders").is_none());
    assert!(cx.debug_bounds("holder-entry-0").is_none());
}
