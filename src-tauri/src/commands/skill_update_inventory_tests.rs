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
    let dispatch = tracing::Dispatch::new(subscriber);
    // `Dispatch::new` registers this always-interested formatter with tracing's
    // callsite registry. A process-global rebuild_interest_cache would race with
    // parallel capture tests; keep the guard scoped to this current-thread test.
    let guard = tracing::dispatcher::set_default(&dispatch);
    (logs, guard)
}

fn test_app_state(pool: DbPool) -> AppState {
    AppState {
        db: pool,
        ai_tag_jobs: crate::AiTagJobRegistry::default(),
        central_update_jobs: crate::services::exclusive_job::ExclusiveJobRegistry::new(
            "job.central_update_busy",
            "A Central update job is already running.",
        ),
        central_update_snapshots: crate::CentralUpdateSnapshotCache::default(),
        portable_bundle_jobs: crate::services::exclusive_job::ExclusiveJobRegistry::new(
            "job.portability_busy",
            "A portability job is already running.",
        ),
        skills_cli_jobs: crate::services::exclusive_job::ExclusiveJobRegistry::new(
            "job.skills_cli_busy",
            "A Skills CLI job is already running.",
        ),
        central_clear_jobs: crate::services::exclusive_job::ExclusiveJobRegistry::new(
            "job.central_clear_busy",
            "A Central clear job is already running.",
        ),
        secrets: std::sync::Arc::new(crate::secrets::MockSecretStore::default()),
        targets: crate::targets::TargetRegistry::default(),
    }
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
async fn apply_batch_partial_details_are_counts_only() {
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
    assert_eq!(details.as_object().unwrap().len(), 4);
    assert!(!serde_json::to_string(entry).unwrap().contains(raw_seed));
}
