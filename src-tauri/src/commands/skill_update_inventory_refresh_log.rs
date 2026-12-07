//! Refresh/retry progress and bounded repository diagnostics.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::observability::{
    SafeDetailKey, SafeDiagnosticLabel, SafeFailureItem, SafeIdentifier, SafeOperationResult,
};
use crate::services::central_updates::inventory::{safe_logical_identifier, SkillUpdateInventory};
use crate::services::central_updates::{
    SnapshotProgressEvent, SnapshotProgressReporter, SnapshotProgressStatus,
};

const UPDATE_INVENTORY_PROGRESS_EVENT: &str = "central://skill-update-inventory-progress";
const MAX_REFRESH_FAILURE_ITEMS: usize = 50;
const REFRESH_FAILURE_CODE_FALLBACK: &str = "central_updates.repository_check_failed";
const REFRESH_FAILURE_CATEGORY_FALLBACK: &str = "central_updates.repository_failure";
pub(super) const REFRESH_RUNTIME_ACTION: &str = "update_center.refresh";
pub(super) const RETRY_RUNTIME_ACTION: &str = "update_center.retry_repositories";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SkillUpdateInventoryProgressPayload {
    operation_id: String,
    status: &'static str,
    total: usize,
    completed: usize,
    repository_key: Option<String>,
    repository_name: Option<String>,
}

struct RefreshFailureDiagnostics {
    failure_codes: Vec<SafeDiagnosticLabel>,
    failure_categories: Vec<SafeDiagnosticLabel>,
    failure_items: Vec<SafeFailureItem>,
    failure_items_truncated: usize,
    retry_attempted: u32,
    retry_recovered: u32,
}

pub(super) fn inventory_progress_reporter(
    app: AppHandle,
    operation_id: String,
) -> SnapshotProgressReporter {
    let progress_app = Arc::new(app);
    Arc::new(move |event: SnapshotProgressEvent| {
        let payload = SkillUpdateInventoryProgressPayload {
            operation_id: operation_id.clone(),
            status: match event.status {
                SnapshotProgressStatus::Started => "started",
                SnapshotProgressStatus::RepositoryStarted => "repository_started",
                SnapshotProgressStatus::RepositoryCompleted => "repository_completed",
                SnapshotProgressStatus::RepositoryFailed => "repository_failed",
                SnapshotProgressStatus::Finalizing => "finalizing",
            },
            total: event.total,
            completed: event.completed,
            repository_key: event.repository_key,
            repository_name: event.repository_name,
        };
        let _ = progress_app.emit(UPDATE_INVENTORY_PROGRESS_EVENT, payload);
    })
}

fn refresh_failure_diagnostics(result: &SkillUpdateInventory) -> RefreshFailureDiagnostics {
    let mut failure_codes = Vec::new();
    let mut failure_categories = Vec::new();
    let mut failure_items = Vec::new();

    for failure in &result.failed_repositories {
        let error_code =
            SafeDiagnosticLabel::new(failure.error_code.as_deref(), REFRESH_FAILURE_CODE_FALLBACK);
        let error_category = SafeDiagnosticLabel::new(
            failure.diagnostic_category.as_deref(),
            REFRESH_FAILURE_CATEGORY_FALLBACK,
        );
        failure_codes.push(error_code.clone());
        failure_categories.push(error_category.clone());
        if failure_items.len() < MAX_REFRESH_FAILURE_ITEMS {
            failure_items.push(SafeFailureItem {
                repository_id: SafeIdentifier::new_with_fallback(
                    safe_logical_identifier(failure.repository_id.clone()),
                    "batch",
                ),
                error_code,
                error_category,
            });
        }
    }

    failure_codes.sort_unstable();
    failure_codes.dedup();
    failure_categories.sort_unstable();
    failure_categories.dedup();

    RefreshFailureDiagnostics {
        failure_codes,
        failure_categories,
        failure_items,
        failure_items_truncated: result
            .failed_repositories
            .len()
            .saturating_sub(MAX_REFRESH_FAILURE_ITEMS),
        retry_attempted: result.snapshot_retry_attempted.unwrap_or_default(),
        retry_recovered: result.snapshot_retry_recovered.unwrap_or_default(),
    }
}

pub(super) fn inventory_operation_result(
    action: &'static str,
    result: &SkillUpdateInventory,
    summary: &'static str,
) -> SafeOperationResult {
    let diagnostics = refresh_failure_diagnostics(result);
    if !result.failed_repositories.is_empty() || diagnostics.retry_attempted > 0 {
        let failure_code_strs: Vec<&str> = diagnostics
            .failure_codes
            .iter()
            .map(SafeDiagnosticLabel::as_str)
            .collect();
        let failure_category_strs: Vec<&str> = diagnostics
            .failure_categories
            .iter()
            .map(SafeDiagnosticLabel::as_str)
            .collect();
        tracing::warn!(
            target: "skillport::update_center",
            action,
            failure_count = result.failed_repositories.len(),
            failure_codes = ?failure_code_strs,
            failure_categories = ?failure_category_strs,
            retry_attempted = diagnostics.retry_attempted,
            retry_recovered = diagnostics.retry_recovered,
            "Update inventory repository acquisition settled with diagnostics"
        );
    }

    let safe = if result.failed_repositories.is_empty() {
        SafeOperationResult::succeeded(summary)
    } else {
        SafeOperationResult::partial("Update inventory completed with repository failures.")
    };

    safe.count(
        SafeDetailKey::AffectedCount,
        (result.updatable.len() + result.remote_added.len() + result.remote_missing.len()) as u64,
    )
    .count(
        SafeDetailKey::FailedCount,
        result.failed_repositories.len() as u64,
    )
    .count(
        SafeDetailKey::SnapshotRetryAttempted,
        u64::from(diagnostics.retry_attempted),
    )
    .count(
        SafeDetailKey::SnapshotRetryRecovered,
        u64::from(diagnostics.retry_recovered),
    )
    .diagnostic_labels(SafeDetailKey::FailureCodes, diagnostics.failure_codes)
    .diagnostic_labels(
        SafeDetailKey::FailureCategories,
        diagnostics.failure_categories,
    )
    .failure_items(diagnostics.failure_items)
    .count(
        SafeDetailKey::FailureItemsTruncated,
        diagnostics.failure_items_truncated as u64,
    )
}
