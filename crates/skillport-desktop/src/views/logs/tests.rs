use super::*;
use serde_json::json;

#[test]
fn malformed_or_unreviewed_fields_never_reach_the_dialog_or_clipboard() {
    assert!(Diagnostic::parse(Some("bad")).invalid);
    let secret = "private.invalid";
    let input = json!({
        "failureItems": vec![json!({"identifier":secret,"errorCode":"github_import.access_denied"});80],
        "errorCode":secret,"operationId":secret,"phase":"apply","status":secret,
        "requested":4,"retryable":true,"path":secret,"url":secret
    });
    let parsed = Diagnostic::parse(Some(&input.to_string()));
    assert_eq!(parsed.code(), Some("github_import.access_denied"));
    assert_eq!(parsed.failures.len(), 50);
    assert_eq!(parsed.truncated, 30);
    let text = parsed.pretty().unwrap();
    assert!(!text.contains(secret));
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["phase"], "apply");
    assert_eq!(value["requested"], 4);
    assert_eq!(value["retryable"], true);
}

#[test]
fn writes_keep_stage_and_truncation_but_export_no_identifiers_or_dynamic_labels() {
    let secret = "ghp_private_value";
    let input = json!({"failureItemsTruncated":1,"unstartedCount":3,"failureItems":[
        {"step":"mirror","identifier":secret,"phase":"restore_backup","originalPhase":"install_new","commit":"not_committed","errorCode":"central_updates.access_denied","errorCategory":secret,"reference":secret,"operationId":secret},
        {"step":secret,"errorCode":"central_updates.stage_failed","phase":secret,"commit":secret},
        {"errorCode":"central_updates.ghp_private_value_failed"}
    ],"batchFailures":[{"errorCode":"central_updates.update_failed","phase":"result_finalization","manifest":secret}]});
    let diag = Diagnostic::parse(Some(&input.to_string()));
    assert_eq!(diag.truncated, 1);
    let text = diag.pretty().unwrap();
    assert!(!text.contains(secret));
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(data["unstartedCount"], 3);
    assert_eq!(data["failureItems"][0]["phase"], "restore_backup");
    assert_eq!(data["failureItems"][0]["originalPhase"], "install_new");
    assert_eq!(data["batchFailures"][0]["phase"], "result_finalization");
}

fn entry(status: &str, time: &str, duration: Option<i64>) -> OperationLogEntry {
    serde_json::from_value(
        json!({"id":"legacy","status":status,"createdAt":time,"durationMs":duration,
        "action":"list_private","category":"hidden","targetKind":"ssh","targetId":"private",
        "level":"info","summary":"private"}),
    )
    .unwrap()
}

#[test]
fn loaded_summary_counts_failures_and_partial_and_anchors_activity_to_latest_valid_utc_date() {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
    let empty = Summary::new(&[], today);
    assert_eq!(empty.rate(), "—");
    assert_eq!(duration(empty.average()), "—");
    let rows = [
        entry("partial", "2026-08-26T23:59:00-04:00", Some(1200)),
        entry("failed", "broken", None),
        entry("succeeded", "2026-08-26T22:00:00Z", Some(400)),
        entry("cancelled", "2026-08-01T22:00:00Z", None),
    ];
    let summary = Summary::new(&rows, today);
    assert_eq!(summary.rate(), "25.0%");
    assert_eq!(duration(summary.average()), "800 ms");
    assert_eq!(summary.failures, 2);
    assert_eq!(
        &summary.activity[12..],
        &[(today.pred_opt().unwrap(), 1), (today, 1)]
    );
    assert_eq!(summary.activity.iter().map(|day| day.1).sum::<usize>(), 2);
    assert_eq!(duration(Some(1400.)), "1.4 s");
    assert_eq!(duration(Some(10500.)), "11 s");
    assert_eq!(duration(Some(92000.)), "1m 32s");
    assert_eq!(duration(Some(f64::NAN)), "—");
    let day = chrono::DateTime::parse_from_rfc3339(&rows[0].created_at)
        .unwrap()
        .with_timezone(&chrono::Local)
        .date_naive();
    assert_eq!(group(&rows[0], day), Group::Today);
    assert_eq!(group(&rows[0], day.succ_opt().unwrap()), Group::Yesterday);
    assert_eq!(group(&rows[1], day), Group::Earlier);
}

#[test]
fn relative_labels_use_the_original_instant_and_invalid_timestamps_are_not_echoed() {
    let now = "2026-08-27T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        relative("2026-08-27T07:56:00-04:00", now),
        Some((-4, Unit::Minutes))
    );
    assert_eq!(relative("2026-08-29T12:00:00Z", now), Some((2, Unit::Days)));
    assert_eq!(relative("private.invalid", now), None);
}
