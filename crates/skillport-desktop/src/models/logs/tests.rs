use super::*;
use serde_json::json;
use skillport_core::db;

#[tokio::test]
async fn filtered_read_detail_export_and_clear_distinguish_page_limit_from_full_scope() {
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::new(dir.path().join("test.db"));
    let state = core.get().await.unwrap();
    for n in 0..502 {
        db::insert_operation_log(
            &state.db,
            serde_json::from_value(json!({
                "level":"info","targetKind":"local","targetId":"private.host","category":"logs",
                "action":"clear_operation_logs","status":if n==0{"succeeded"}else{"failed"},
                "summary":"private.host", "detailsJson":"bad",
            }))
            .unwrap(),
        )
        .await
        .unwrap();
    }
    let filter = Filter {
        status: "failed".into(),
        ..Filter::default()
    };
    let scope = Scope::operations(&filter).unwrap();
    let page = scope.page(&core, 100).await.unwrap();
    assert_eq!(
        (page.total, page.offset, page.entries.len()),
        (501, 100, 100)
    );
    let id = page.entries[0].id.clone();
    assert_eq!(detail(&core, id.clone()).await.unwrap().id, id);
    let path = dir.path().join("export.json");
    scope.save(&core, path.clone()).await.unwrap();
    let file = std::fs::read_to_string(path).unwrap();
    assert!(!file.contains("private.host"));
    let export: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(export["entries"].as_array().unwrap().len(), 500);
    assert_eq!(export["total"], 501);
    assert!(scope.save(&core, dir.path().to_owned()).await.is_err());
    assert_eq!(scope.clear(&core).await.unwrap(), 501);
    assert_eq!(scope.page(&core, 0).await.unwrap().total, 0);
    let all = Scope::operations(&Filter::default())
        .unwrap()
        .page(&core, 0)
        .await
        .unwrap();
    assert!(all
        .entries
        .iter()
        .any(|row| row.action == "export_operation_logs"));
    assert!(all.total >= 3);
}

#[test]
fn filters_trim_and_fail_closed_with_separate_local_and_utc_day_ranges() {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
    let mut filter = Filter {
        query: "   ".into(),
        category: " install ".into(),
        id: "legacy".into(),
        ..Default::default()
    };
    assert!(Scope::operations(&filter).is_none());
    filter.id.clear();
    filter.utc_day = Some(day);
    let utc = Scope::operations(&filter).unwrap().0;
    assert_eq!(utc.query, None);
    assert_eq!(utc.category.as_deref(), Some("install"));
    assert_eq!(utc.created_after.as_deref(), Some("2026-08-27T00:00:00"));
    assert_eq!(utc.created_before.as_deref(), Some("2026-08-27T23:59:59Z"));
    filter.utc_day = None;
    filter.from = day.to_string();
    filter.to = day.to_string();
    let local = Scope::operations(&filter).unwrap().0;
    let start =
        chrono::NaiveDateTime::parse_from_str(&local.created_after.unwrap(), "%Y-%m-%dT%H:%M:%S")
            .unwrap();
    assert_eq!(
        start.and_utc().with_timezone(&chrono::Local).date_naive(),
        day
    );
    filter.from = "bad".into();
    assert!(Scope::operations(&filter).is_none());
}
