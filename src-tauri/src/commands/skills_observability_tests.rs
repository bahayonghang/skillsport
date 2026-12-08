use super::*;
use crate::db::{self, OperationLogFilter};
use crate::observability::OperationLifecycle;
use crate::OperationRunner;
use sqlx::SqlitePool;

fn test_app_state(pool: SqlitePool) -> crate::AppState {
    crate::test_support::app_state(pool)
}

#[test]
fn destructive_skill_commands_have_one_registered_operation_owner() {
    let source = include_str!("skills.rs");
    let production = source.split("#[cfg(test)]").next().unwrap();
    for command in [
        "delete_central_skill",
        "delete_central_skills",
        "reset_unknown_source_skills",
        "delete_skill_repository",
    ] {
        let definition = OperationRunner::definition(command);
        assert_eq!(
            definition.lifecycle(),
            OperationLifecycle::StartedThenTerminal
        );
        assert!(production.contains(&format!("\"{command}\"")));
    }
    assert!(!production.contains("OperationLogEvent"));
    assert!(!production.contains("record_operation_log_best_effort"));
    assert!(!production.contains(".subject("));
    assert!(!production.contains(".details("));

    let definition = OperationRunner::definition("open_in_file_manager");
    assert_eq!(definition.lifecycle(), OperationLifecycle::TerminalOnly);
    assert!(production.contains("OperationRunner::definition(\"open_in_file_manager\")"));
}

#[test]
fn reviewed_central_failure_does_not_retain_remote_transport_text() {
    let definition = OperationRunner::definition("delete_central_skill");
    let planted = r"C:\Users\private ssh stderr ghp_private_token";
    let failure = reviewed_central_failure(
        definition,
        &central_skills::CentralSkillsError::Remote(planted.to_string()),
    );
    let serialized = format!("{failure:?}");
    assert!(!serialized.contains(planted));
    assert!(serialized.contains("central_skills.remote_failed"));
}

#[tokio::test]
async fn open_file_manager_terminal_entry_contains_no_input_path() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = OperationRunner::definition("open_in_file_manager");
    let planted_path = r"C:\Users\private\skills\secret";

    state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()),
            |_| open_file_manager_result(),
            || async {
                let _business_input_stays_outside_audit = planted_path;
                Ok::<_, ReviewedFailure>(())
            },
        )
        .await
        .unwrap();

    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    let entry = &page.entries[0];
    assert_eq!(entry.action, "open_in_file_manager");
    assert_eq!(entry.status, "succeeded");
    let details: serde_json::Value =
        serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["operationId"], entry.id);
    assert_eq!(details["affectedCount"], 1);
    assert_eq!(details["mode"], "file_manager");
    assert!(!serde_json::to_string(entry).unwrap().contains(planted_path));
}

#[tokio::test]
async fn open_file_manager_failure_correlation_matches_safe_terminal_row() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = OperationRunner::definition("open_in_file_manager");
    let planted = r"C:\Users\private ssh stderr ghp_private_token";
    let result = state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()),
            |_| open_file_manager_result(),
            || async {
                Err::<(), _>(reviewed_file_open_failure(
                    definition,
                    &central_skills::CentralSkillsError::Remote(planted.to_string()),
                ))
            },
        )
        .await;
    let error = result.unwrap_err();
    assert_eq!(error.code, "central_skills.remote_failed");
    let correlation_id = error.correlation_id.unwrap();

    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].id, correlation_id);
    assert_eq!(page.entries[0].status, "failed");
    assert!(!serde_json::to_string(&page.entries[0])
        .unwrap()
        .contains(planted));
}
