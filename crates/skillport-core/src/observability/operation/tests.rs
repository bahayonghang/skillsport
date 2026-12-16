use super::*;
use crate::observability::OperationCategory;
use sqlx::SqlitePool;
use std::io::Write;
use std::sync::{Arc, Mutex};

fn definition(lifecycle: OperationLifecycle) -> OperationDefinition {
    OperationDefinition::registered(
        "test_operation",
        OperationCategory::Central,
        OperationPhase::Filesystem,
        lifecycle,
    )
}

fn test_app_state(pool: SqlitePool) -> crate::AppState {
    crate::test_support::app_state(pool)
}

#[test]
fn safe_identifier_rejects_paths_whitespace_and_long_values() {
    assert_eq!(SafeIdentifier::new("skill::id").into_string(), "skill::id");
    for value in [
        r"C:\Users\alice\private",
        "https://private.invalid/repo",
        "host name",
        &"x".repeat(161),
    ] {
        assert_eq!(SafeIdentifier::new(value).into_string(), "unknown");
    }
}

#[test]
fn operation_target_accepts_only_logical_target_ids_not_hosts() {
    assert_eq!(
        OperationTarget::new(OperationTargetKind::Ssh, "ssh-demo")
            .id
            .into_string(),
        "ssh-demo"
    );
    assert_eq!(
        OperationTarget::new(OperationTargetKind::Wsl, "wsl-demo")
            .id
            .into_string(),
        "wsl-demo"
    );
    for (kind, value) in [
        (OperationTargetKind::Ssh, "private.example.com"),
        (OperationTargetKind::Ssh, "10.0.0.1"),
        (OperationTargetKind::Wsl, "Ubuntu-Private"),
        (OperationTargetKind::Local, "another-local"),
    ] {
        assert_eq!(
            OperationTarget::new(kind, value).id.into_string(),
            "unknown"
        );
    }
}

#[tokio::test]
async fn terminal_success_uses_row_id_as_operation_id_and_is_searchable() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let batch_id = OperationBatchId::new();
    let context = OperationContext::new(OperationTarget::local())
        .subject(
            OperationSubjectKind::Skill,
            SafeIdentifier::new("skill::id"),
        )
        .batch(batch_id.clone());
    let value = run_operation(
        &state.db,
        definition(OperationLifecycle::TerminalOnly),
        context,
        |_| {
            SafeOperationResult::succeeded("Operation completed.")
                .count(SafeDetailKey::AffectedCount, 3)
        },
        || async { Ok::<_, ReviewedFailure>(7) },
    )
    .await
    .unwrap();
    assert_eq!(value, 7);

    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    let entry = &page.entries[0];
    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["operationId"], entry.id);
    assert_eq!(details["affectedCount"], 3);
    assert_eq!(entry.subject_type.as_deref(), Some("skill"));
    assert_eq!(entry.subject_id.as_deref(), Some("skill::id"));
    assert_eq!(entry.batch_id.as_deref(), Some(batch_id.as_str()));
    assert_ne!(entry.batch_id.as_deref(), Some(entry.id.as_str()));

    let exported = db::export_operation_logs_json(
        &pool,
        db::OperationLogFilter {
            operation_id: Some(entry.id.clone()),
            ..db::OperationLogFilter::default()
        },
    )
    .await
    .unwrap();
    assert!(exported.contains(&entry.id));

    let exact = db::list_operation_logs(
        &pool,
        db::OperationLogFilter {
            operation_id: Some(entry.id.clone()),
            ..db::OperationLogFilter::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(exact.total, 1);
}

#[tokio::test]
async fn started_operation_finishes_by_updating_the_same_row() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let batch_id = OperationBatchId::new();
    run_operation(
        &state.db,
        definition(OperationLifecycle::StartedThenTerminal),
        OperationContext::new(OperationTarget::local()).batch(batch_id.clone()),
        |_| SafeOperationResult::partial("Operation partially completed."),
        || async { Ok::<_, ReviewedFailure>(()) },
    )
    .await
    .unwrap();

    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].status, "partial");
    assert_eq!(page.entries[0].batch_id.as_deref(), Some(batch_id.as_str()));
    assert!(page.entries[0].duration_ms.is_some());
}

#[tokio::test]
async fn reviewed_failure_has_correlation_without_raw_display_data() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let planted = r"C:\Users\alice\secret ghp_private ssh host output";
    let result = run_operation(
        &state.db,
        definition(OperationLifecycle::StartedThenTerminal),
        OperationTarget::local(),
        |_| SafeOperationResult::succeeded("Operation completed."),
        || async {
            let _raw_source_never_crosses_the_interface = planted;
            Err::<(), _>(ReviewedFailure::new(ReviewedDiagnostic::unexpected(
                definition(OperationLifecycle::StartedThenTerminal),
            )))
        },
    )
    .await;
    let error = result.unwrap_err();
    assert_eq!(error.code, "internal.unexpected");
    assert!(error.correlation_id.is_some());

    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].status, "failed");
    let serialized = serde_json::to_string(&page.entries[0]).unwrap();
    assert!(!serialized.contains(planted));
    assert!(serialized.contains(error.correlation_id.as_deref().unwrap()));
}

#[tokio::test]
async fn reviewed_cancellation_records_cancelled_terminal_state() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let result = run_operation(
        &state.db,
        definition(OperationLifecycle::StartedThenTerminal),
        OperationTarget::local(),
        |_| SafeOperationResult::succeeded("Operation completed."),
        || async {
            Err::<(), _>(ReviewedFailure::new(ReviewedDiagnostic::new(
                "operation.cancelled",
                "operation.control",
                OperationPhase::Job,
                "The operation was cancelled.",
                false,
            )))
        },
    )
    .await;
    let error = result.unwrap_err();
    assert_eq!(error.code, "operation.cancelled");
    assert!(error.correlation_id.is_some());

    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].status, "cancelled");
    assert_eq!(page.entries[0].level, "warn");
}

#[tokio::test]
async fn reviewed_skills_cli_cancellation_records_cancelled_terminal_state() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let result = run_operation(
        &state.db,
        definition(OperationLifecycle::StartedThenTerminal),
        OperationTarget::local(),
        |_| SafeOperationResult::succeeded("Operation completed."),
        || async {
            Err::<(), _>(ReviewedFailure::new(ReviewedDiagnostic::new(
                "skills_cli.cancelled",
                "skills_cli.operation",
                OperationPhase::Job,
                "The Skills CLI operation was cancelled.",
                false,
            )))
        },
    )
    .await;
    let error = result.unwrap_err();
    assert_eq!(error.code, "skills_cli.cancelled");
    assert!(error.correlation_id.is_some());

    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].status, "cancelled");
    assert_eq!(page.entries[0].level, "warn");
}

#[tokio::test]
async fn startup_sweep_marks_only_started_rows_interrupted() {
    let pool = crate::test_support::mem_pool().await;
    let started_id = OperationId::new();
    db::insert_operation_log_with_id(
        &pool,
        started_id.as_str(),
        started_entry(
            &started_id,
            definition(OperationLifecycle::StartedThenTerminal),
            &OperationContext::new(OperationTarget::local()),
        ),
    )
    .await
    .unwrap();
    record_terminal(
        &pool,
        definition(OperationLifecycle::TerminalOnly),
        OperationTarget::local(),
        SafeOperationResult::succeeded("Operation completed."),
    )
    .await;

    mark_interrupted_operations_best_effort(&pool).await;
    let started = db::get_operation_log(&pool, started_id.as_str())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(started.status, "interrupted");
    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(
        page.entries
            .iter()
            .filter(|entry| entry.status == "succeeded")
            .count(),
        1
    );
}

struct SharedLogBuffer(Arc<Mutex<Vec<u8>>>);

impl Write for SharedLogBuffer {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test(flavor = "current_thread")]
async fn unavailable_log_storage_never_changes_business_result() {
    let logs = Arc::new(Mutex::new(Vec::new()));
    let writer = Arc::clone(&logs);
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || SharedLogBuffer(Arc::clone(&writer)))
        .with_ansi(false)
        .compact()
        .finish();
    let _guard = crate::test_support::capture_logs(subscriber);

    // Exemption from test_support::mem_pool: this test needs no schema.
    let pool = SqlitePool::connect(":memory:").await.unwrap();
    let state = test_app_state(pool);
    let result = run_operation(
        &state.db,
        definition(OperationLifecycle::StartedThenTerminal),
        OperationTarget::local(),
        |_| SafeOperationResult::succeeded("Operation completed."),
        || async { Ok::<_, ReviewedFailure>(11) },
    )
    .await;
    assert_eq!(result.unwrap(), 11);

    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert_eq!(
        logged
            .matches("Could not persist operation lifecycle event")
            .count(),
        2,
        "started and terminal failures must each remain observable"
    );
    assert!(
        logged.contains("started"),
        "missing started phase: {logged}"
    );
    assert!(
        logged.contains("terminal"),
        "missing terminal phase: {logged}"
    );
    assert!(!logged.contains("no such table"));
}

#[test]
fn runtime_failure_context_supports_runtime_only_and_excluded_policies() {
    let logs = Arc::new(Mutex::new(Vec::new()));
    let writer = Arc::clone(&logs);
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || SharedLogBuffer(Arc::clone(&writer)))
        .with_ansi(false)
        .compact()
        .finish();
    let dispatch = crate::test_support::capture_dispatch(subscriber);

    let planted = r"C:\Users\alice\private.log ghp_super_secret";
    let error = tracing::dispatcher::with_default(&dispatch, || {
        record_runtime_failure(
            RuntimeFailureContext::new(
                crate::ipc_registry::command_policy("get_central_skills").unwrap(),
            )
            .target_kind(OperationTargetKind::Local),
            IpcError::from(planted.to_string()),
        )
    });
    let correlation_id = error.correlation_id.as_deref().unwrap();
    assert!(Uuid::parse_str(correlation_id).is_ok());
    assert!(!serde_json::to_string(&error).unwrap().contains(planted));

    let excluded = tracing::dispatcher::with_default(&dispatch, || {
        crate::ipc_boundary!(
            "record_frontend_runtime_log",
            Err::<(), String>(planted.to_string())
        )
        .unwrap_err()
    });
    assert!(excluded.correlation_id.is_none());

    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert_eq!(logged.matches("IPC operation failed").count(), 1);
    assert!(logged.contains("get_central_skills"));
    assert!(logged.contains("runtime"));
    assert!(logged.contains("command"));
    assert!(logged.contains(correlation_id));
    assert!(!logged.contains(planted));
}

#[test]
fn named_ipc_boundary_records_reviewed_target_kinds_without_raw_error() {
    let logs = Arc::new(Mutex::new(Vec::new()));
    let writer = Arc::clone(&logs);
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || SharedLogBuffer(Arc::clone(&writer)))
        .with_ansi(false)
        .compact()
        .finish();
    let dispatch = crate::test_support::capture_dispatch(subscriber);
    let planted = r"C:\Users\alice\private.log ghp_super_secret";

    let errors = tracing::dispatcher::with_default(&dispatch, || {
        [
            OperationTargetKind::Local,
            OperationTargetKind::Ssh,
            OperationTargetKind::Wsl,
        ]
        .into_iter()
        .map(|kind| {
            crate::ipc_boundary!(
                "get_central_skills",
                target_kind = kind,
                Err::<(), String>(planted.to_string())
            )
            .unwrap_err()
        })
        .collect::<Vec<_>>()
    });
    for error in errors {
        assert!(error.correlation_id.is_some());
    }

    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    for expected in ["local", "ssh", "wsl"] {
        assert!(
            logged.contains(&format!("target_kind={expected}"))
                || logged.contains(&format!("target_kind=\"{expected}\"")),
            "missing target kind {expected}: {logged}"
        );
    }
    assert_eq!(logged.matches("IPC operation failed").count(), 3);
    assert!(!logged.contains(planted));
}

#[tokio::test(flavor = "current_thread")]
async fn named_async_ipc_boundary_uses_the_same_safe_failure_path() {
    let logs = Arc::new(Mutex::new(Vec::new()));
    let writer = Arc::clone(&logs);
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || SharedLogBuffer(Arc::clone(&writer)))
        .with_ansi(false)
        .compact()
        .finish();
    let _guard = crate::test_support::capture_logs(subscriber);
    let planted = r"C:\Users\alice\private.log ghp_super_secret";
    let error = crate::ipc_boundary_async!(
        "get_central_skills",
        target_kind = OperationTargetKind::Ssh,
        { Err::<(), String>(planted.to_string()) }
    )
    .unwrap_err();

    assert!(error.correlation_id.is_some());
    assert_eq!(error.code, "internal.unexpected");
    assert!(!serde_json::to_string(&error).unwrap().contains(planted));

    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert_eq!(logged.matches("IPC operation failed").count(), 1);
    assert!(
        logged.contains("target_kind=ssh") || logged.contains("target_kind=\"ssh\""),
        "missing async SSH target kind: {logged}"
    );
    assert!(!logged.contains(planted));
}

#[test]
fn runtime_failure_reuses_the_operation_row_id() {
    let operation_id = OperationId::new();
    let error = record_runtime_failure(
        RuntimeFailureContext::new(
            crate::ipc_registry::command_policy("update_central_skills").unwrap(),
        ),
        IpcError::new("internal.unexpected", "The operation failed.", false)
            .with_correlation_id(operation_id.as_str()),
    );

    assert_eq!(error.correlation_id.as_deref(), Some(operation_id.as_str()));
}

#[tokio::test]
async fn failure_only_lifecycle_records_failures_but_never_successes() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let failure_only = definition(OperationLifecycle::FailureOnly);

    let value = run_operation(
        &state.db,
        failure_only,
        OperationTarget::local(),
        |_| SafeOperationResult::succeeded("Operation completed."),
        || async { Ok::<_, ReviewedFailure>(42) },
    )
    .await
    .unwrap();
    assert_eq!(value, 42);
    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 0, "success must not be audited");

    let error = run_operation(
        &state.db,
        failure_only,
        OperationTarget::local(),
        |_| SafeOperationResult::succeeded("Operation completed."),
        || async {
            Err::<(), _>(ReviewedFailure::new(
                ReviewedDiagnostic::new(
                    "github_import.branch_not_found",
                    "github_import.branch_not_found",
                    OperationPhase::Network,
                    "The selected branch was not found in the GitHub repository.",
                    false,
                )
                .with_failure_stage("commit_resolve")
                .with_http_status(Some(422)),
            ))
        },
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "github_import.branch_not_found");
    let correlation = error.correlation_id.clone().expect("correlation id");

    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    let entry = &page.entries[0];
    assert_eq!(entry.status, "failed");
    assert_eq!(entry.id, correlation);
    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["errorCode"], "github_import.branch_not_found");
    assert_eq!(details["failureStage"], "commit_resolve");
    assert_eq!(details["httpStatus"], 422);
    assert_eq!(details["retryable"], false);
}

#[tokio::test]
async fn diagnostics_without_stage_or_status_omit_the_optional_keys() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let terminal = definition(OperationLifecycle::TerminalOnly);
    run_operation(
        &state.db,
        terminal,
        OperationTarget::local(),
        |_| SafeOperationResult::succeeded("Operation completed."),
        || async {
            Err::<(), _>(ReviewedFailure::new(ReviewedDiagnostic::unexpected(
                terminal,
            )))
        },
    )
    .await
    .unwrap_err();
    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    let details: Value =
        serde_json::from_str(page.entries[0].details_json.as_deref().unwrap()).unwrap();
    assert!(details.get("failureStage").is_none());
    assert!(details.get("httpStatus").is_none());
}

#[test]
fn safe_identifier_with_fallback_sanitizes_and_downgrades_unsafe_values() {
    assert_eq!(
        SafeIdentifier::new_with_fallback("repo_1:main-v2.0", "batch").into_string(),
        "repo_1:main-v2.0"
    );
    for unsafe_value in [
        "",
        "repo with space",
        "https://github.com/org/repo?token=ghp_seed123",
        r"C:\Users\alice\repo",
        "/etc/passwd",
        &"a".repeat(161),
    ] {
        assert_eq!(
            SafeIdentifier::new_with_fallback(unsafe_value, "batch").into_string(),
            "batch",
            "expected unsafe identifier {unsafe_value:?} to downgrade to batch"
        );
    }
}

#[test]
fn safe_diagnostic_label_enforces_ascii_allowlist_and_fallback() {
    assert_eq!(
        SafeDiagnosticLabel::new(
            Some("github_import.archive_timeout"),
            "central_updates.repository_check_failed",
        )
        .as_str(),
        "github_import.archive_timeout"
    );
    for rejected in [
        None,
        Some(""),
        Some("code:with:colon"),
        Some("code with spaces"),
        Some("https://example.invalid/token=ghp_seed999"),
        Some(r"C:\Users\bob\secret"),
        Some("/var/private/path"),
    ] {
        assert_eq!(
            SafeDiagnosticLabel::new(rejected, "fallback.code").as_str(),
            "fallback.code",
            "expected label {rejected:?} to fall back"
        );
    }
    let too_long = "x".repeat(161);
    assert_eq!(
        SafeDiagnosticLabel::new(Some(&too_long), "fallback.code").as_str(),
        "fallback.code"
    );
}

#[tokio::test]
async fn safe_operation_result_caps_diagnostic_labels_and_failure_items_at_50_and_drops_seeds() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let pat_seed = "ghp_adversarial_pat_seed_81";
    let url_seed = "https://private.example.invalid/owner/repo";
    let path_seed = r"C:\Users\demo\private\skills";

    let labels: Vec<SafeDiagnosticLabel> = (0..65)
        .map(|idx| {
            SafeDiagnosticLabel::new(Some(&format!("github_import.code_{idx:02}")), "fallback")
        })
        .collect();
    let mut failure_items: Vec<SafeFailureItem> = (0..60)
        .map(|idx| SafeFailureItem {
            repository_id: SafeIdentifier::new_with_fallback(format!("repo-{idx:02}"), "batch"),
            error_code: SafeDiagnosticLabel::new(
                Some("github_import.transport_failed"),
                "central_updates.repository_check_failed",
            ),
            error_category: SafeDiagnosticLabel::new(
                Some("github_import.archive_timeout"),
                "central_updates.repository_failure",
            ),
        })
        .collect();
    failure_items[0] = SafeFailureItem {
        repository_id: SafeIdentifier::new_with_fallback(
            format!("{url_seed}?token={pat_seed}"),
            "batch",
        ),
        error_code: SafeDiagnosticLabel::new(
            Some(path_seed),
            "central_updates.repository_check_failed",
        ),
        error_category: SafeDiagnosticLabel::new(
            Some(pat_seed),
            "central_updates.repository_failure",
        ),
    };

    run_operation(
        &state.db,
        definition(OperationLifecycle::TerminalOnly),
        OperationTarget::local(),
        |_| {
            SafeOperationResult::partial("Completed with diagnostics.")
                .count(SafeDetailKey::SnapshotRetryAttempted, 3)
                .count(SafeDetailKey::SnapshotRetryRecovered, 1)
                .diagnostic_labels(SafeDetailKey::FailureCodes, labels.clone())
                .diagnostic_labels(SafeDetailKey::FailureCategories, labels.clone())
                .failure_items(failure_items.clone())
                .count(SafeDetailKey::FailureItemsTruncated, 10)
        },
        || async { Ok::<_, ReviewedFailure>(()) },
    )
    .await
    .unwrap();

    let page = db::list_operation_logs(&pool, db::OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    let entry = &page.entries[0];
    let serialized = serde_json::to_string(entry).unwrap();
    for seed in [pat_seed, url_seed, path_seed] {
        assert!(!serialized.contains(seed), "seed leaked: {seed}");
    }

    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["snapshotRetryAttempted"], 3);
    assert_eq!(details["snapshotRetryRecovered"], 1);
    assert_eq!(details["failureCodes"].as_array().unwrap().len(), 50);
    assert_eq!(details["failureCategories"].as_array().unwrap().len(), 50);
    let persisted_items = details["failureItems"].as_array().unwrap();
    assert_eq!(persisted_items.len(), 50);
    assert_eq!(details["failureItemsTruncated"], 10);
    assert_eq!(persisted_items[0]["repositoryId"], "batch");
    assert_eq!(
        persisted_items[0]["errorCode"],
        "central_updates.repository_check_failed"
    );
    assert_eq!(
        persisted_items[0]["errorCategory"],
        "central_updates.repository_failure"
    );
    assert_eq!(persisted_items[1]["repositoryId"], "repo-01");
}

#[test]
fn operation_target_for_active_keeps_kind_and_logical_id_only() {
    use crate::targets::{ActiveTarget, RemoteTargetConfig, WslTargetConfig};
    assert_eq!(
        OperationTarget::for_active(&ActiveTarget::Local),
        OperationTarget::local()
    );
    let ssh: RemoteTargetConfig = serde_json::from_value(serde_json::json!({
        "id": "ssh-demo",
        "label": "Private label",
        "host": "10.20.30.40",
        "username": "alice",
        "port": 22,
        "remoteHome": "/home/alice",
        "remoteOs": "linux",
        "symlinkEnabled": true
    }))
    .unwrap();
    let ssh_target = OperationTarget::for_active(&ActiveTarget::Ssh(Box::new(ssh)));
    assert_eq!(ssh_target.kind, OperationTargetKind::Ssh);
    assert_eq!(ssh_target.id.into_string(), "ssh-demo");
    let wsl = WslTargetConfig {
        id: "wsl-ubuntu".to_string(),
        label: "Private label".to_string(),
        distribution: "Ubuntu".to_string(),
        remote_home: "/home/alice".to_string(),
        remote_os: "linux".to_string(),
        symlink_enabled: true,
    };
    let wsl_target = OperationTarget::for_active(&ActiveTarget::Wsl(Box::new(wsl)));
    assert_eq!(wsl_target.kind, OperationTargetKind::Wsl);
    assert_eq!(wsl_target.id.into_string(), "wsl-ubuntu");
}
