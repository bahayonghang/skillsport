use super::*;
use crate::observability::{SafeDiagnosticLabel, SafeIdentifier, SafeWriteFailure};
use crate::services::central_updates::inventory::{
    SkillUpdateApplyFailure, UpdateCenterJobStatus, WriteSummary,
};
use std::collections::BTreeSet;

const MAX_FAILURE_ITEMS: usize = 50;

fn label(value: Option<&str>) -> SafeDiagnosticLabel {
    SafeDiagnosticLabel::new(value, "unknown")
}
fn item(f: &SkillUpdateApplyFailure) -> SafeWriteFailure {
    SafeWriteFailure {
        identifier: Some(SafeIdentifier::new_with_fallback(&f.identifier, "batch")),
        step: label(Some(&f.step)),
        phase: label(f.phase.as_deref()),
        original_phase: f.original_phase.as_deref().map(|p| label(Some(p))),
        commit: f.commit.map(|s| label(Some(s.as_str()))),
        error_code: label(f.error_code.as_deref()),
        error_category: label(f.error_category.as_deref()),
    }
}

fn write_result(
    action: &'static str,
    summary: WriteSummary,
    failures: impl Iterator<Item = SafeWriteFailure>,
    batch: &[SkillUpdateApplyFailure],
) -> SafeOperationResult {
    let mut codes = BTreeSet::new();
    let mut categories = BTreeSet::new();
    let mut items = Vec::with_capacity(summary.failed.min(MAX_FAILURE_ITEMS));
    let mut reasons = Vec::new();
    for failure in failures.chain(batch.iter().map(|f| SafeWriteFailure {
        identifier: None,
        ..item(f)
    })) {
        codes.insert(failure.error_code.clone());
        categories.insert(failure.error_category.clone());
        if failure.identifier.is_none() {
            reasons.push(failure);
        } else if items.len() < MAX_FAILURE_ITEMS {
            items.push(failure);
        }
    }
    if !codes.is_empty() {
        tracing::warn!(target:"skillport::update_center",action, succeeded=summary.succeeded,failed=summary.failed,skipped=summary.skipped,unstarted=summary.unstarted,batch_failed=summary.batch_failed,failure_codes=?codes,failure_categories=?categories,"Update Center write settled with diagnostics");
    }
    let safe = match summary.status() {
        UpdateCenterJobStatus::Cancelled => {
            SafeOperationResult::cancelled("Update Center write cancelled.")
        }
        UpdateCenterJobStatus::Completed => {
            SafeOperationResult::succeeded("Update Center write completed.")
        }
        UpdateCenterJobStatus::Failed => SafeOperationResult::failed("Update Center write failed."),
        UpdateCenterJobStatus::Partial => {
            SafeOperationResult::partial("Update Center write completed with failures.")
        }
        _ => unreachable!("summary is always terminal"),
    };
    safe.count(SafeDetailKey::SucceededCount, summary.succeeded as u64)
        .count(SafeDetailKey::FailedCount, summary.failed as u64)
        .count(SafeDetailKey::SkippedCount, summary.skipped as u64)
        .count(SafeDetailKey::UnstartedCount, summary.unstarted as u64)
        .count(
            SafeDetailKey::FailureItemsTruncated,
            summary.failed.saturating_sub(items.len()) as u64,
        )
        .diagnostic_labels(SafeDetailKey::FailureCodes, codes.into_iter().collect())
        .diagnostic_labels(
            SafeDetailKey::FailureCategories,
            categories.into_iter().collect(),
        )
        .write_failures(SafeDetailKey::FailureItems, items)
        .write_failures(SafeDetailKey::BatchFailures, reasons)
}

pub(super) fn apply_result(result: &SkillUpdateApplyResult) -> SafeOperationResult {
    write_result(
        "update_center.apply",
        result.summary(),
        result.failures.iter().map(item),
        &result.remainder.batch_failures,
    )
}
pub(super) fn retry_apply_result(result: &ForceSkillUpdateResult) -> SafeOperationResult {
    write_result(
        "update_center.apply",
        result.summary(),
        result.failed.iter().map(|f| item(&f.diagnostic)),
        &result.remainder.batch_failures,
    )
}
pub(super) fn force_update_result(result: &ForceSkillUpdateResult) -> SafeOperationResult {
    write_result(
        "update_center.force_update",
        result.summary(),
        result.failed.iter().map(|f| item(&f.diagnostic)),
        &result.remainder.batch_failures,
    )
}
pub(super) fn force_mirror_result(result: &ForceRepositoryMirrorResult) -> SafeOperationResult {
    let repos = result
        .failed_repositories
        .iter()
        .map(|f| item(&SkillUpdateApplyFailure::repository(f.clone())));
    let changes = result.failed_items.iter().map(|f| item(&f.diagnostic));
    let removals = result
        .deleted
        .failed
        .iter()
        .map(|f| item(&SkillUpdateApplyFailure::from_central_delete(f.clone())));
    write_result(
        "update_center.mirror",
        result.summary(),
        repos.chain(changes).chain(removals),
        &result.remainder.batch_failures,
    )
}
