use super::*;
use crate::db::{self, DbPool, OperationLogFilter};
use crate::OperationRunner;
use serde_json::{json, Value};
use std::io::Write;
use std::sync::{Arc, Mutex};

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

fn capture_logs() -> (Arc<Mutex<Vec<u8>>>, tracing::subscriber::DefaultGuard) {
    let logs = Arc::new(Mutex::new(Vec::new()));
    let writer = Arc::clone(&logs);
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || SharedLogBuffer(Arc::clone(&writer)))
        .with_ansi(false)
        .with_target(true)
        .compact()
        .finish();
    let dispatch = crate::test_support::capture_dispatch(subscriber);
    let guard = tracing::dispatcher::set_default(&dispatch);
    (logs, guard)
}

fn test_app_state(pool: DbPool) -> crate::AppState {
    crate::test_support::app_state(pool)
}

#[test]
fn every_owned_mutation_uses_the_registry_operation_definition() {
    for command in [
        "refresh_skill_update_inventory",
        "retry_failed_update_repositories",
        "clear_skill_update_inventory",
        "apply_skill_update_decisions",
        "force_update_central_skills",
        "force_mirror_central_repositories",
        "scan_platform_duplicate_skills",
        "scan_deleted_platform_copies",
    ] {
        assert_eq!(
            OperationRunner::definition(command).action().as_str(),
            command
        );
    }
}

#[tokio::test]
async fn repository_sync_skips_rejects_as_a_target_scoped_read() {
    use crate::observability::{CommandLogPolicy, RuntimeOnlyReason};
    use crate::operations::central_updates::get_repository_sync_skips;

    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let ids = ["private-repo-79ab".to_string()];
    assert!(get_repository_sync_skips(&state, &ids)
        .await
        .unwrap()
        .is_empty());
    assert!(
        AppState::for_target("ssh-other", get_repository_sync_skips(&state, &ids))
            .await
            .is_err()
    );

    sqlx::query("ALTER TABLE skill_repository_sync_skips RENAME TO unavailable_skips")
        .execute(&pool)
        .await
        .unwrap();
    let (logs, _guard) = capture_logs();
    let error = get_repository_sync_skips(&state, &ids).await.unwrap_err();
    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert_eq!(logged.matches("IPC operation failed").count(), 1);
    assert!(logged.contains("command=\"get_repository_sync_skips\""));
    assert!(logged.contains("target_kind=\"local\""));
    assert!(logged.contains(error.correlation_id.as_deref().unwrap()));
    assert!(!logged.contains(&ids[0]));
    assert!(matches!(
        OperationRunner::policy("get_repository_sync_skips").policy,
        CommandLogPolicy::RuntimeOnly(RuntimeOnlyReason::ReadOnly)
    ));
    assert_eq!(
        db::list_operation_logs(&pool, OperationLogFilter::default())
            .await
            .unwrap()
            .total,
        0
    );
}

#[tokio::test]
async fn failed_boundary_preserves_operation_id_and_drops_raw_seed() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = OperationRunner::definition("refresh_skill_update_inventory");
    let raw_seed = "token=boundary_secret_7f91 https://boundary-host-7f91.invalid \
                    C:\\Users\\boundary_user_7f91\\private HTTP boundary_status_301_7f91";
    let result = state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()),
            |_| SafeOperationResult::succeeded("Skill update inventory refreshed."),
            || async {
                Err::<(), _>(central_failure(
                    definition,
                    CentralUpdatesError::GithubImport(
                        crate::services::github_import::GithubImportError::Http(
                            raw_seed.to_string(),
                        ),
                    ),
                ))
            },
        )
        .await;
    let operation_error = result.unwrap_err();
    let operation_id = operation_error.correlation_id.clone().unwrap();
    let boundary_error = crate::OperationRunner::complete_boundary(
        "refresh_skill_update_inventory",
        std::time::Instant::now(),
        None,
        Err::<(), _>(operation_error),
    )
    .unwrap_err();
    assert_eq!(
        boundary_error.correlation_id.as_deref(),
        Some(operation_id.as_str())
    );

    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let entry = &page.entries[0];
    assert_eq!(entry.id, operation_id);
    assert_eq!(entry.status, "failed");
    assert_eq!(entry.action, "refresh_skill_update_inventory");
    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["operationId"], operation_id);
    assert_eq!(details["errorCode"], "github_import.transport_failed");
    assert_eq!(details["errorCategory"], "github_import.transport_failed");
    assert_eq!(details["phase"], "network");
    let serialized = serde_json::to_string(entry).unwrap();
    for seed in [
        "boundary_secret_7f91",
        "boundary-host-7f91.invalid",
        "boundary_user_7f91",
        "boundary_status_301_7f91",
    ] {
        assert!(!serialized.contains(seed), "leaked {seed}");
    }
}

#[tokio::test]
async fn partial_inventory_uses_one_row_and_keeps_progress_id_as_batch_only() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = OperationRunner::definition("retry_failed_update_repositories");
    let progress_id = OperationBatchId::new();
    let raw_seed = "token=secret https://example.invalid/C:/Users/private";
    let inventory: SkillUpdateInventory = serde_json::from_value(json!({
        "updatable": [],
        "remoteAdded": [],
        "remoteMissing": [],
        "unsupported": [],
        "platformDuplicates": [],
        "deletedPlatformCopies": [],
        "orphans": [],
        "failedRepositories": [{
            "repositoryId": raw_seed,
            "error": raw_seed,
            "errorCode": "github_import.transport_failed",
            "diagnosticCategory": "github_import.archive_timeout",
            "retry": "retryable"
        }],
        "generatedAt": "2026-08-09T00:00:00Z"
    }))
    .unwrap();

    state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()).batch(progress_id.clone()),
            |result| {
                refresh_log::inventory_operation_result(
                    refresh_log::RETRY_RUNTIME_ACTION,
                    result,
                    "Failed update repositories retried.",
                )
            },
            || async { Ok::<_, ReviewedFailure>(inventory) },
        )
        .await
        .unwrap();

    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let entry = &page.entries[0];
    assert_eq!(entry.status, "partial");
    assert_eq!(entry.batch_id.as_deref(), Some(progress_id.as_str()));
    assert_ne!(entry.id, progress_id.as_str());
    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["affectedCount"], 0);
    assert_eq!(details["failedCount"], 1);
    assert_eq!(details["failureItems"][0]["repositoryId"], "batch");
    assert!(!serde_json::to_string(entry).unwrap().contains(raw_seed));
}

#[tokio::test(flavor = "current_thread")]
async fn refresh_inventory_logs_bounded_diagnostics_and_drops_adversarial_seeds() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = OperationRunner::definition("refresh_skill_update_inventory");

    let pat_seed = "ghp_refresh_secret_seed_81";
    let url_seed = "https://private-refresh-81.invalid/org/repo";
    let win_path_seed = r"C:\Users\demo_81\private\skills";
    let posix_path_seed = "/home/demo_81/.ssh/id_ed25519";

    let mut failed_repositories = vec![
        json!({
            "repositoryId": format!("{url_seed}?token={pat_seed}"),
            "error": format!("raw error {win_path_seed} {posix_path_seed} {pat_seed}"),
            "errorCode": "github_import.transport_failed",
            "diagnosticCategory": "github_import.archive_timeout",
            "retry": "retryable"
        }),
        json!({
            "repositoryId": "repo-alpha",
            "error": format!("leaked {pat_seed}"),
            "errorCode": format!("bad {win_path_seed}"),
            "diagnosticCategory": pat_seed,
            "retry": "retryable"
        }),
        json!({
            "repositoryId": "repo-beta",
            "error": posix_path_seed,
            "errorCode": "github_import.configured_token_failed",
            "diagnosticCategory": "github_import.archive_response_body",
            "retry": "retryable"
        }),
    ];
    for idx in 3..55 {
        failed_repositories.push(json!({
            "repositoryId": format!("repo-{idx:02}"),
            "error": "This repository could not be checked.",
            "errorCode": "github_import.transport_failed",
            "diagnosticCategory": "github_import.archive_timeout",
            "retry": "retryable"
        }));
    }

    let inventory: SkillUpdateInventory = serde_json::from_value(json!({
        "updatable": [],
        "remoteAdded": [],
        "remoteMissing": [],
        "unsupported": [],
        "platformDuplicates": [],
        "deletedPlatformCopies": [],
        "orphans": [],
        "failedRepositories": failed_repositories,
        "snapshotRetryAttempted": 4,
        "snapshotRetryRecovered": 2,
        "generatedAt": "2026-08-09T00:00:00Z"
    }))
    .unwrap();

    let (logs, _guard) = capture_logs();

    state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()),
            |result| {
                refresh_log::inventory_operation_result(
                    refresh_log::REFRESH_RUNTIME_ACTION,
                    result,
                    "Skill update inventory refreshed.",
                )
            },
            || async { Ok::<_, ReviewedFailure>(inventory) },
        )
        .await
        .unwrap();

    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert_eq!(
        logged
            .matches("Update inventory repository acquisition settled with diagnostics")
            .count(),
        1,
        "expected exactly one runtime warning: {logged}"
    );
    assert!(
        logged.contains("skillport::update_center"),
        "missing target in runtime log: {logged}"
    );
    assert!(
        logged.contains("update_center.refresh"),
        "missing refresh action in runtime log: {logged}"
    );
    assert!(
        logged.contains("failure_count=55"),
        "missing failure_count: {logged}"
    );
    assert!(
        logged.contains("retry_attempted=4"),
        "missing retry_attempted: {logged}"
    );
    assert!(
        logged.contains("retry_recovered=2"),
        "missing retry_recovered: {logged}"
    );
    assert!(
        logged.contains(
            r#"["central_updates.repository_check_failed", "github_import.configured_token_failed", "github_import.transport_failed"]"#
        ),
        "expected sorted deduplicated failure_codes in runtime log: {logged}"
    );
    assert!(
        logged.contains(
            r#"["central_updates.repository_failure", "github_import.archive_response_body", "github_import.archive_timeout"]"#
        ),
        "expected sorted deduplicated failure_categories in runtime log: {logged}"
    );

    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let entry = &page.entries[0];
    assert_eq!(entry.status, "partial");
    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["snapshotRetryAttempted"], 4);
    assert_eq!(details["snapshotRetryRecovered"], 2);
    assert_eq!(
        details["failureCodes"],
        json!([
            "central_updates.repository_check_failed",
            "github_import.configured_token_failed",
            "github_import.transport_failed"
        ])
    );
    assert_eq!(
        details["failureCategories"],
        json!([
            "central_updates.repository_failure",
            "github_import.archive_response_body",
            "github_import.archive_timeout"
        ])
    );
    let items = details["failureItems"].as_array().unwrap();
    assert_eq!(items.len(), 50);
    assert_eq!(details["failureItemsTruncated"], 5);
    assert_eq!(items[0]["repositoryId"], "batch");
    assert_eq!(items[0]["errorCode"], "github_import.transport_failed");
    assert_eq!(items[0]["errorCategory"], "github_import.archive_timeout");
    assert_eq!(items[1]["repositoryId"], "repo-alpha");
    assert_eq!(
        items[1]["errorCode"],
        "central_updates.repository_check_failed"
    );
    assert_eq!(
        items[1]["errorCategory"],
        "central_updates.repository_failure"
    );
    assert_eq!(items[2]["repositoryId"], "repo-beta");
    assert_eq!(items[49]["repositoryId"], "repo-49");

    let serialized_entry = serde_json::to_string(entry).unwrap();
    for seed in [pat_seed, url_seed, win_path_seed, posix_path_seed] {
        assert!(!logged.contains(seed), "runtime log leaked seed: {seed}");
        assert!(
            !serialized_entry.contains(seed),
            "operation log leaked seed: {seed}"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn retry_inventory_logs_retry_action_on_recovered_and_stays_silent_when_clean() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = OperationRunner::definition("retry_failed_update_repositories");

    let recovered_inventory: SkillUpdateInventory = serde_json::from_value(json!({
        "updatable": [],
        "remoteAdded": [],
        "remoteMissing": [],
        "unsupported": [],
        "platformDuplicates": [],
        "deletedPlatformCopies": [],
        "orphans": [],
        "failedRepositories": [],
        "snapshotRetryAttempted": 2,
        "snapshotRetryRecovered": 2,
        "generatedAt": "2026-08-09T00:00:00Z"
    }))
    .unwrap();

    let clean_inventory: SkillUpdateInventory = serde_json::from_value(json!({
        "updatable": [],
        "remoteAdded": [],
        "remoteMissing": [],
        "unsupported": [],
        "platformDuplicates": [],
        "deletedPlatformCopies": [],
        "orphans": [],
        "failedRepositories": [],
        "snapshotRetryAttempted": 0,
        "snapshotRetryRecovered": 0,
        "generatedAt": "2026-08-09T00:00:00Z"
    }))
    .unwrap();

    let (logs, _guard) = capture_logs();

    state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()),
            |result| {
                refresh_log::inventory_operation_result(
                    refresh_log::RETRY_RUNTIME_ACTION,
                    result,
                    "Failed update repositories retried.",
                )
            },
            || async { Ok::<_, ReviewedFailure>(recovered_inventory) },
        )
        .await
        .unwrap();

    state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()),
            |result| {
                refresh_log::inventory_operation_result(
                    refresh_log::RETRY_RUNTIME_ACTION,
                    result,
                    "Failed update repositories retried.",
                )
            },
            || async { Ok::<_, ReviewedFailure>(clean_inventory) },
        )
        .await
        .unwrap();

    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert_eq!(
        logged
            .matches("Update inventory repository acquisition settled with diagnostics")
            .count(),
        1,
        "only the run with retry_attempted > 0 should emit a runtime warning: {logged}"
    );
    assert!(
        logged.contains("update_center.retry_repositories"),
        "missing retry action in runtime log: {logged}"
    );
    assert!(
        logged.contains("retry_attempted=2"),
        "missing retry_attempted: {logged}"
    );
    assert!(
        logged.contains("retry_recovered=2"),
        "missing retry_recovered: {logged}"
    );

    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    let recovered_entry = page
        .entries
        .iter()
        .find(|entry| {
            let details: Value =
                serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
            details["snapshotRetryAttempted"] == 2
        })
        .expect("recovered operation log entry");
    assert_eq!(recovered_entry.status, "succeeded");
    let details: Value =
        serde_json::from_str(recovered_entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["snapshotRetryRecovered"], 2);
    assert_eq!(details["failureItems"], json!([]));
    assert_eq!(details["failureItemsTruncated"], 0);
}

#[tokio::test]
async fn all_failed_apply_is_failed_and_keeps_the_failed_step() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let result = SkillUpdateApplyResult {
        failures: vec![
            crate::services::central_updates::inventory::SkillUpdateApplyFailure::new(
                "update", "skill-a",
            ),
        ],
        ..Default::default()
    };
    state
        .operations()
        .run_operation(
            OperationRunner::definition("apply_skill_update_decisions"),
            OperationContext::new(OperationTarget::local()),
            apply_result,
            || async { Ok::<_, ReviewedFailure>(result) },
        )
        .await
        .unwrap();
    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let entry = &page.entries[0];
    assert_eq!(entry.status, "failed");
    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["failureItems"][0]["identifier"], "skill-a");
    assert_eq!(details["failureItems"][0]["phase"], "decision_apply");
}

#[tokio::test]
async fn write_log_counts_every_decision_once_and_bounds_only_details() {
    use crate::services::central_updates::inventory::{
        CommitState, SkillUpdateApplyFailure as Failure, WriteRemainder,
    };
    for (succeeded, failed, skipped, unstarted, batch, status) in [
        (1, 0, 0, 0, false, "succeeded"),
        (0, 0, 2, 0, false, "succeeded"),
        (0, 1, 0, 0, false, "failed"),
        (0, 1, 1, 0, false, "partial"),
        (3, 1, 0, 0, false, "partial"),
        (0, 3, 0, 0, false, "failed"),
        (0, 2, 1, 0, false, "partial"),
        (1, 1, 1, 0, false, "partial"),
        (2, 0, 0, 1, false, "cancelled"),
        (0, 50, 0, 0, false, "failed"),
        (0, 51, 0, 0, false, "failed"),
        (0, 0, 0, 0, true, "failed"),
    ] {
        let pool = crate::test_support::mem_pool().await;
        let state = test_app_state(pool.clone());
        let (logs, _guard) = capture_logs();
        let mut reason = Failure::new("update", "batch");
        reason.phase = Some("backup_rename".into());
        reason.error_code = Some("central_updates.access_denied".into());
        reason.error_category = reason.error_code.clone();
        reason.commit = Some(CommitState::NotCommitted);
        reason.error = "raw C:/Users/private/name.exe ghp_private_token manifest_json".into();
        let result = SkillUpdateApplyResult {
            updated_skill_ids: (0..succeeded).map(|i| i.to_string()).collect(),
            failures: (0..failed)
                .map(|i| Failure {
                    identifier: format!("private-id-{i}"),
                    ..reason.clone()
                })
                .collect(),
            cancelled: unstarted > 0,
            remainder: WriteRemainder {
                skipped_count: skipped,
                unstarted,
                batch_failures: if batch { vec![reason] } else { vec![] },
            },
            ..Default::default()
        };
        let result = state
            .operations()
            .run_operation(
                OperationRunner::definition("apply_skill_update_decisions"),
                OperationContext::new(OperationTarget::local()),
                apply_result,
                || async { Ok::<_, ReviewedFailure>(result) },
            )
            .await
            .unwrap();
        assert_eq!(result.failures.len(), failed);
        let page = db::list_operation_logs(&pool, OperationLogFilter::default())
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        let entry = &page.entries[0];
        assert_eq!(entry.status, status);
        let json = entry.details_json.as_deref().unwrap();
        let details: Value = serde_json::from_str(json).unwrap();
        for (key, n) in [
            ("succeededCount", succeeded),
            ("failedCount", failed),
            ("skippedCount", skipped),
            ("unstartedCount", unstarted),
            ("failureItemsTruncated", failed.saturating_sub(50)),
        ] {
            assert_eq!(details[key], n, "{json}");
        }
        let rows = details["failureItems"].as_array().unwrap();
        assert_eq!(rows.len(), failed.min(50));
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row["identifier"], format!("private-id-{i}"));
            assert_eq!(row["step"], "update");
            assert_eq!(row["phase"], "backup_rename");
            assert_eq!(row["commit"], "not_committed");
            assert_eq!(row["errorCode"], "central_updates.access_denied");
            assert_eq!(row["errorCategory"], "central_updates.access_denied");
        }
        if batch {
            assert!(details["batchFailures"][0].get("identifier").is_none());
            assert_eq!(details["batchFailures"][0]["phase"], "backup_rename");
        }
        let runtime = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
        assert!(!runtime.contains("private-id-"));
        assert_eq!(
            runtime
                .matches("Update Center write settled with diagnostics")
                .count(),
            usize::from(batch || failed > 0)
        );
        for seed in [
            "name.exe",
            "manifest_json",
            "ghp_private_token",
            "C:/Users",
            "reference",
        ] {
            assert!(!runtime.contains(seed) && !json.contains(seed));
        }
    }
}

#[tokio::test]
async fn apply_batch_partial_details_are_redacted() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = OperationRunner::definition("apply_skill_update_decisions");
    let batch_id = OperationBatchId::new();
    let raw_seed = "token=secret https://example.invalid/C:/Users/private";
    let result = SkillUpdateApplyResult {
        updated_skill_ids: vec![raw_seed.to_string()],
        failures: vec![
            crate::services::central_updates::inventory::SkillUpdateApplyFailure::new(
                "update", raw_seed,
            ),
        ],
        ..SkillUpdateApplyResult::default()
    };

    state
        .operations()
        .run_operation(
            definition,
            OperationContext::new(OperationTarget::local()).batch(batch_id.clone()),
            apply_result,
            || async { Ok::<_, ReviewedFailure>(result) },
        )
        .await
        .unwrap();

    let page = db::list_operation_logs(&pool, OperationLogFilter::default())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let entry = &page.entries[0];
    assert_eq!(entry.status, "partial");
    assert_eq!(entry.batch_id.as_deref(), Some(batch_id.as_str()));
    let details: Value = serde_json::from_str(entry.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["succeededCount"], 1);
    assert_eq!(details["failedCount"], 1);
    assert_eq!(details["failureItems"][0]["identifier"], "batch");
    assert_eq!(
        details["failureItems"][0]["errorCode"],
        "central_updates.update_failed"
    );
    assert!(!serde_json::to_string(entry).unwrap().contains(raw_seed));
}
