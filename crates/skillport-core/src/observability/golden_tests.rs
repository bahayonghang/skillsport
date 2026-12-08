//! Golden Operation Log rows for representative registered commands.
//!
//! These literals pin the exact persisted fields (category, action, status,
//! level, target, subject, summaries, details JSON, batch id) and the IPC
//! rejection shape. They were recorded against the pre-`OperationRunner`
//! command path; the runner must reproduce them byte-for-byte. Only values that
//! are random or clock-derived are normalized: the row UUID (which must equal
//! `details.operationId` and any correlation id), `created_at` and a non-zero
//! `duration_ms`.

use serde_json::{json, Value};

use crate::db::{self, DbPool, OperationLogFilter};
use crate::ipc_error::IpcError;
use crate::observability::{
    CommandLogPolicy, OperationBatchId, OperationContext, OperationDefinition, OperationPhase,
    OperationSubjectKind, OperationTarget, OperationTargetKind, ReviewedDiagnostic,
    ReviewedFailure, SafeDetailKey, SafeDiagnosticLabel, SafeFailureItem, SafeIdentifier,
    SafeOperationResult,
};
use crate::test_support::mem_pool;

const BATCH: &str = "8f14e45f-ceea-467a-9575-6b8f1c2d3e4f";
const PLANTED: [&str; 4] = [
    r"C:\Users\alice\secret",
    "ghp_plantedSecretToken0123456789",
    "alice@example.invalid",
    "10.20.30.40",
];

fn definition(command: &'static str) -> OperationDefinition {
    match crate::ipc_registry::command_policy(command).map(|entry| entry.policy) {
        Some(CommandLogPolicy::Operation(definition)) => definition,
        _ => panic!("{command} must be a registered Operation command"),
    }
}

fn is_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok()
}

async fn rows(pool: &DbPool) -> Vec<Value> {
    let page = db::list_operation_logs(pool, OperationLogFilter::default())
        .await
        .expect("list operation logs");
    let serialized = serde_json::to_string(&page.entries).unwrap();
    for planted in PLANTED {
        assert!(
            !serialized.contains(planted),
            "planted value leaked into Operation Log: {planted}"
        );
    }
    page.entries
        .into_iter()
        .map(|entry| {
            let mut row = serde_json::to_value(&entry).unwrap();
            let id = row["id"].as_str().unwrap().to_string();
            assert!(is_uuid(&id), "row id must be a UUID");
            assert!(!row["createdAt"].as_str().unwrap().is_empty());
            row["id"] = json!("<operation-id>");
            row["createdAt"] = json!("<created-at>");
            if let Some(ms) = row["durationMs"].as_i64() {
                assert!(ms >= 0);
                if ms > 0 {
                    row["durationMs"] = json!(0);
                }
            }
            if let Some(details) = row["detailsJson"].as_str() {
                let mut details: Value = serde_json::from_str(details).unwrap();
                assert_eq!(details["operationId"].as_str(), Some(id.as_str()));
                details["operationId"] = json!("<operation-id>");
                row["detailsJson"] = details;
            }
            row
        })
        .collect()
}

fn normalize_error(error: &IpcError) -> Value {
    let serialized = serde_json::to_string(error).unwrap();
    for planted in PLANTED {
        assert!(
            !serialized.contains(planted),
            "planted value leaked into IPC"
        );
    }
    let mut value = serde_json::to_value(error).unwrap();
    if let Some(id) = error.correlation_id.as_deref() {
        assert!(is_uuid(id), "correlation id must be a UUID");
        value["correlationId"] = json!("<operation-id>");
    }
    value
}

fn planted_error() -> String {
    format!(
        "failed at {} with token {} for {} via {}",
        PLANTED[0], PLANTED[1], PLANTED[2], PLANTED[3]
    )
}

// ── Operation policy: lifecycle rows ────────────────────────────────────────

async fn run_started_then_terminal_partial(pool: &DbPool) -> Result<u32, IpcError> {
    let definition = definition("refresh_skill_update_inventory");
    let context = OperationContext::new(OperationTarget::new(OperationTargetKind::Ssh, "ssh-demo"))
        .subject(
            OperationSubjectKind::Repository,
            SafeIdentifier::new("repo-1"),
        )
        .batch(OperationBatchId::parse(BATCH).unwrap());
    let state = crate::test_support::app_state(pool.clone());
    crate::observability::run_operation(
        &state,
        definition,
        context,
        |count: &u32| {
            SafeOperationResult::partial("Update inventory refreshed with failures.")
                .count(SafeDetailKey::RequestedCount, u64::from(*count))
                .count(SafeDetailKey::FailedCount, 1)
                .flag(SafeDetailKey::Changed, true)
                .stable(SafeDetailKey::Scope, "all")
                .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(PLANTED[0]))
                .diagnostic_labels(
                    SafeDetailKey::FailureCodes,
                    vec![
                        SafeDiagnosticLabel::new(Some("github.rate_limited"), "unknown"),
                        SafeDiagnosticLabel::new(Some(PLANTED[1]), "unknown"),
                    ],
                )
                .failure_items(vec![SafeFailureItem {
                    repository_id: SafeIdentifier::new_with_fallback(PLANTED[3], "batch"),
                    error_code: SafeDiagnosticLabel::new(Some("github.rate_limited"), "unknown"),
                    error_category: SafeDiagnosticLabel::new(Some("network"), "unknown"),
                }])
        },
        || async { Ok::<u32, ReviewedFailure>(3) },
    )
    .await
}

#[tokio::test]
async fn golden_started_then_terminal_partial_success_updates_one_row() {
    let pool = mem_pool().await;
    assert_eq!(run_started_then_terminal_partial(&pool).await.unwrap(), 3);
    assert_eq!(
        rows(&pool).await,
        vec![json!({
            "id": "<operation-id>",
            "createdAt": "<created-at>",
            "level": "warn",
            "targetKind": "ssh",
            "targetId": "ssh-demo",
            "targetLabel": null,
            "category": "update",
            "action": "refresh_skill_update_inventory",
            "status": "partial",
            "subjectType": "repository",
            "subjectId": "repo-1",
            "subjectLabel": null,
            "summary": "Update inventory refreshed with failures.",
            "errorSummary": null,
            "detailsJson": {
                "operationId": "<operation-id>",
                "phase": "network",
                "requestedCount": 3,
                "failedCount": 1,
                "changed": true,
                "scope": "all",
                "identifier": "unknown",
                "failureCodes": ["github.rate_limited", "unknown"],
                "failureItems": [{
                    "repositoryId": "batch",
                    "errorCode": "github.rate_limited",
                    "errorCategory": "network"
                }]
            },
            "durationMs": 0,
            "batchId": BATCH
        })]
    );
}

async fn run_started_then_terminal_failure(pool: &DbPool) -> Result<(), IpcError> {
    let definition = definition("delete_central_skills");
    let context = OperationContext::new(OperationTarget::new(OperationTargetKind::Wsl, PLANTED[3]))
        .subject(OperationSubjectKind::Skill, SafeIdentifier::new(PLANTED[0]));
    let state = crate::test_support::app_state(pool.clone());
    crate::observability::run_operation(
        &state,
        definition,
        context,
        |_: &()| SafeOperationResult::succeeded("Skills deleted."),
        || async {
            let raw = planted_error();
            Err::<(), _>(raw).map_err(|_| {
                ReviewedFailure::new(
                    ReviewedDiagnostic::new(
                        "github_import.rate_limited",
                        "network",
                        OperationPhase::Network,
                        "GitHub rate limited the request. Try again later.",
                        true,
                    )
                    .with_failure_stage("archive_download")
                    .with_http_status(Some(403)),
                )
            })
        },
    )
    .await
}

#[tokio::test]
async fn golden_started_then_terminal_failure_persists_only_reviewed_diagnostic() {
    let pool = mem_pool().await;
    let error = run_started_then_terminal_failure(&pool).await.unwrap_err();
    let rows = rows(&pool).await;
    assert_eq!(
        normalize_error(&error),
        json!({
            "code": "github_import.rate_limited",
            "message": "GitHub rate limited the request. Try again later.",
            "retryable": true,
            "correlationId": "<operation-id>"
        })
    );
    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(
        error.correlation_id.as_deref(),
        Some(page.entries[0].id.as_str())
    );
    assert_eq!(
        rows,
        vec![json!({
            "id": "<operation-id>",
            "createdAt": "<created-at>",
            "level": "error",
            "targetKind": "wsl",
            "targetId": "unknown",
            "targetLabel": null,
            "category": "central",
            "action": "delete_central_skills",
            "status": "failed",
            "subjectType": "skill",
            "subjectId": "unknown",
            "subjectLabel": null,
            "summary": "GitHub rate limited the request. Try again later.",
            "errorSummary": "GitHub rate limited the request. Try again later.",
            "detailsJson": {
                "operationId": "<operation-id>",
                "phase": "network",
                "errorCode": "github_import.rate_limited",
                "errorCategory": "network",
                "retryable": true,
                "failureStage": "archive_download",
                "httpStatus": 403
            },
            "durationMs": 0,
            "batchId": null
        })]
    );
}

async fn run_terminal_only(pool: &DbPool, cancelled: bool) -> Result<String, IpcError> {
    let definition = definition("create_saved_view");
    let state = crate::test_support::app_state(pool.clone());
    crate::observability::run_operation(
        &state,
        definition,
        OperationTarget::local(),
        |id: &String| {
            SafeOperationResult::succeeded("Saved view created.")
                .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(id))
        },
        || async move {
            if cancelled {
                Err(ReviewedFailure::new(ReviewedDiagnostic::new(
                    "operation.cancelled",
                    "catalog",
                    OperationPhase::Database,
                    "The operation was cancelled.",
                    false,
                )))
            } else {
                Ok("view-1".to_string())
            }
        },
    )
    .await
}

#[tokio::test]
async fn golden_terminal_only_success_and_cancel_rows() {
    let pool = mem_pool().await;
    assert_eq!(run_terminal_only(&pool, false).await.unwrap(), "view-1");
    assert_eq!(
        rows(&pool).await,
        vec![json!({
            "id": "<operation-id>",
            "createdAt": "<created-at>",
            "level": "info",
            "targetKind": "local",
            "targetId": "local",
            "targetLabel": null,
            "category": "catalog",
            "action": "create_saved_view",
            "status": "succeeded",
            "subjectType": null,
            "subjectId": null,
            "subjectLabel": null,
            "summary": "Saved view created.",
            "errorSummary": null,
            "detailsJson": {
                "operationId": "<operation-id>",
                "phase": "database",
                "identifier": "view-1"
            },
            "durationMs": 0,
            "batchId": null
        })]
    );

    let pool = mem_pool().await;
    let error = run_terminal_only(&pool, true).await.unwrap_err();
    assert_eq!(
        normalize_error(&error),
        json!({
            "code": "operation.cancelled",
            "message": "The operation was cancelled.",
            "retryable": false,
            "correlationId": "<operation-id>"
        })
    );
    assert_eq!(
        rows(&pool).await,
        vec![json!({
            "id": "<operation-id>",
            "createdAt": "<created-at>",
            "level": "warn",
            "targetKind": "local",
            "targetId": "local",
            "targetLabel": null,
            "category": "catalog",
            "action": "create_saved_view",
            "status": "cancelled",
            "subjectType": null,
            "subjectId": null,
            "subjectLabel": null,
            "summary": "The operation was cancelled.",
            "errorSummary": "The operation was cancelled.",
            "detailsJson": {
                "operationId": "<operation-id>",
                "phase": "database",
                "errorCode": "operation.cancelled",
                "errorCategory": "catalog",
                "retryable": false
            },
            "durationMs": 0,
            "batchId": null
        })]
    );
}

async fn run_failure_only(pool: &DbPool, fail: bool) -> Result<(), IpcError> {
    let definition = definition("preview_github_repo_import");
    let state = crate::test_support::app_state(pool.clone());
    crate::observability::run_operation(
        &state,
        definition,
        OperationTarget::local(),
        |_: &()| SafeOperationResult::succeeded("Preview ready."),
        || async move {
            if fail {
                Err(ReviewedFailure::new(ReviewedDiagnostic::unexpected(
                    definition,
                )))
            } else {
                Ok(())
            }
        },
    )
    .await
}

#[tokio::test]
async fn golden_failure_only_writes_nothing_on_success_and_one_row_on_failure() {
    let pool = mem_pool().await;
    run_failure_only(&pool, false).await.unwrap();
    assert_eq!(rows(&pool).await, Vec::<Value>::new());

    let error = run_failure_only(&pool, true).await.unwrap_err();
    assert_eq!(
        normalize_error(&error),
        json!({
            "code": "internal.unexpected",
            "message": "The operation failed. See runtime logs for details.",
            "retryable": false,
            "correlationId": "<operation-id>"
        })
    );
    assert_eq!(
        rows(&pool).await,
        vec![json!({
            "id": "<operation-id>",
            "createdAt": "<created-at>",
            "level": "error",
            "targetKind": "local",
            "targetId": "local",
            "targetLabel": null,
            "category": "import",
            "action": "preview_github_repo_import",
            "status": "failed",
            "subjectType": null,
            "subjectId": null,
            "subjectLabel": null,
            "summary": "The operation failed. See runtime logs for details.",
            "errorSummary": "The operation failed. See runtime logs for details.",
            "detailsJson": {
                "operationId": "<operation-id>",
                "phase": "network",
                "errorCode": "internal.unexpected",
                "errorCategory": "import",
                "retryable": false
            },
            "durationMs": 0,
            "batchId": null
        })]
    );
}

#[tokio::test]
async fn golden_record_terminal_row() {
    let pool = mem_pool().await;
    let id = crate::observability::record_terminal(
        &pool,
        definition("exit_startup"),
        OperationTarget::local(),
        SafeOperationResult::succeeded("Startup exit requested."),
    )
    .await;
    assert!(is_uuid(id.as_str()));
    assert_eq!(
        rows(&pool).await,
        vec![json!({
            "id": "<operation-id>",
            "createdAt": "<created-at>",
            "level": "info",
            "targetKind": "local",
            "targetId": "local",
            "targetLabel": null,
            "category": "startup",
            "action": "exit_startup",
            "status": "succeeded",
            "subjectType": null,
            "subjectId": null,
            "subjectLabel": null,
            "summary": "Startup exit requested.",
            "errorSummary": null,
            "detailsJson": {
                "operationId": "<operation-id>",
                "phase": "startup"
            },
            "durationMs": 0,
            "batchId": null
        })]
    );
}

// ── Command boundary: Runtime-only, Operation pre-work and Excluded ─────────

fn boundary(
    command: &'static str,
    target_kind: Option<OperationTargetKind>,
    result: Result<(), String>,
) -> Result<(), IpcError> {
    crate::ipc_error::complete_named_boundary_with_target(
        command,
        std::time::Instant::now(),
        target_kind,
        result,
    )
}

#[tokio::test]
async fn golden_boundary_failures_write_no_operation_rows() {
    let pool = mem_pool().await;

    boundary("get_central_skills", None, Ok(())).unwrap();

    let runtime_only = boundary(
        "get_central_skills",
        Some(OperationTargetKind::Ssh),
        Err(planted_error()),
    )
    .unwrap_err();
    assert_eq!(
        normalize_error(&runtime_only),
        json!({
            "code": "internal.unexpected",
            "message": "The operation failed. See runtime logs for details.",
            "retryable": false,
            "correlationId": "<operation-id>"
        })
    );

    let coded = boundary(
        "create_saved_view",
        None,
        Err("Central update was cancelled.".to_string()),
    )
    .unwrap_err();
    assert_eq!(
        normalize_error(&coded),
        json!({
            "code": "operation.cancelled",
            "message": "The operation was cancelled.",
            "retryable": false,
            "correlationId": "<operation-id>"
        })
    );

    let excluded = boundary("record_frontend_runtime_log", None, Err(planted_error())).unwrap_err();
    assert_eq!(
        normalize_error(&excluded),
        json!({
            "code": "internal.unexpected",
            "message": "The operation failed. See runtime logs for details.",
            "retryable": false
        })
    );

    assert_eq!(rows(&pool).await, Vec::<Value>::new());
}
