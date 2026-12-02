use super::*;
use crate::db::{self, DbPool, OperationLogFilter};
use serde_json::{json, Value};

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
        assert_eq!(operation_definition(command).action().as_str(), command);
    }
}

#[tokio::test]
async fn failed_boundary_preserves_operation_id_and_drops_raw_seed() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = operation_definition("refresh_skill_update_inventory");
    let raw_seed = "token=boundary_secret_7f91 https://boundary-host-7f91.invalid \
                    C:\\Users\\boundary_user_7f91\\private HTTP boundary_status_301_7f91";
    let result = crate::observability::run_operation(
        &state,
        definition,
        OperationContext::new(OperationTarget::local()),
        |_| SafeOperationResult::succeeded("Skill update inventory refreshed."),
        || async {
            Err::<(), _>(central_failure(
                definition,
                CentralUpdatesError::GithubImport(
                    crate::services::github_import::GithubImportError::Http(raw_seed.to_string()),
                ),
            ))
        },
    )
    .await;
    let operation_error = result.unwrap_err();
    let operation_id = operation_error.correlation_id.clone().unwrap();
    let boundary_error = crate::ipc_error::complete_named_boundary(
        "refresh_skill_update_inventory",
        std::time::Instant::now(),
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
    let definition = operation_definition("retry_failed_update_repositories");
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

    crate::observability::run_operation(
        &state,
        definition,
        OperationContext::new(OperationTarget::local()).batch(progress_id.clone()),
        |result| inventory_result(result, "Failed update repositories retried."),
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
    assert!(!serde_json::to_string(entry).unwrap().contains(raw_seed));
}

#[tokio::test]
async fn apply_batch_partial_details_are_counts_only() {
    let pool = crate::test_support::mem_pool().await;
    let state = test_app_state(pool.clone());
    let definition = operation_definition("apply_skill_update_decisions");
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

    crate::observability::run_operation(
        &state,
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
