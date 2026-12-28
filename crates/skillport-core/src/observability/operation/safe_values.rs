use serde::Serialize;
use serde_json::Value;

use super::OperationStatus;

pub(super) const MAX_SAFE_DETAIL_ITEMS: usize = 50;

fn is_non_private_token(value: &str) -> bool {
    crate::redaction::redact_operation_details(Value::String(value.to_string())).as_str()
        == Some(value)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SafeIdentifier(String);

impl SafeIdentifier {
    pub fn new(value: impl AsRef<str>) -> Self {
        Self::new_with_fallback(value, "unknown")
    }

    pub fn new_with_fallback(value: impl AsRef<str>, fallback: &'static str) -> Self {
        let value = value.as_ref();
        let valid = !value.is_empty()
            && value.len() <= 160
            && value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':')
            })
            && is_non_private_token(value);
        if valid {
            Self(value.to_string())
        } else {
            Self(fallback.to_string())
        }
    }

    pub(crate) fn into_string(self) -> String {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct SafeDiagnosticLabel(String);

impl SafeDiagnosticLabel {
    pub fn new(value: Option<&str>, fallback: &'static str) -> Self {
        let valid = value.filter(|candidate| {
            !candidate.is_empty()
                && candidate.len() <= 160
                && candidate
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
                && is_non_private_token(candidate)
        });
        Self(valid.unwrap_or(fallback).to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(super) fn into_string(self) -> String {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeFailureItem {
    pub repository_id: SafeIdentifier,
    pub error_code: SafeDiagnosticLabel,
    pub error_category: SafeDiagnosticLabel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeWriteFailure {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identifier: Option<SafeIdentifier>,
    pub step: SafeDiagnosticLabel,
    pub phase: SafeDiagnosticLabel,
    pub error_code: SafeDiagnosticLabel,
    pub error_category: SafeDiagnosticLabel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_phase: Option<SafeDiagnosticLabel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<SafeDiagnosticLabel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafeDetailKey {
    AffectedCount,
    RequestedCount,
    SucceededCount,
    FailedCount,
    SkippedCount,
    UnstartedCount,
    BatchFailures,
    Changed,
    Mode,
    Scope,
    Identifier,
    SnapshotRetryAttempted,
    SnapshotRetryRecovered,
    FailureCodes,
    FailureCategories,
    FailureItems,
    FailureItemsTruncated,
}

impl SafeDetailKey {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::AffectedCount => "affectedCount",
            Self::RequestedCount => "requestedCount",
            Self::SucceededCount => "succeededCount",
            Self::FailedCount => "failedCount",
            Self::SkippedCount => "skippedCount",
            Self::UnstartedCount => "unstartedCount",
            Self::BatchFailures => "batchFailures",
            Self::Changed => "changed",
            Self::Mode => "mode",
            Self::Scope => "scope",
            Self::Identifier => "identifier",
            Self::SnapshotRetryAttempted => "snapshotRetryAttempted",
            Self::SnapshotRetryRecovered => "snapshotRetryRecovered",
            Self::FailureCodes => "failureCodes",
            Self::FailureCategories => "failureCategories",
            Self::FailureItems => "failureItems",
            Self::FailureItemsTruncated => "failureItemsTruncated",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SafeDetailValue {
    Count(u64),
    Bool(bool),
    Static(&'static str),
    Identifier(SafeIdentifier),
    DiagnosticLabels(Vec<SafeDiagnosticLabel>),
    FailureItems(Vec<SafeFailureItem>),
    WriteFailures(Vec<SafeWriteFailure>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeOperationResult {
    pub(super) status: OperationStatus,
    pub(super) summary: &'static str,
    pub(super) details: Vec<(SafeDetailKey, SafeDetailValue)>,
}

impl SafeOperationResult {
    pub fn failed(summary: &'static str) -> Self {
        Self::new(OperationStatus::Failed, summary)
    }

    pub(crate) fn write_failures(
        mut self,
        key: SafeDetailKey,
        mut items: Vec<SafeWriteFailure>,
    ) -> Self {
        items.truncate(MAX_SAFE_DETAIL_ITEMS);
        self.details
            .push((key, SafeDetailValue::WriteFailures(items)));
        self
    }
    pub fn succeeded(summary: &'static str) -> Self {
        Self::new(OperationStatus::Succeeded, summary)
    }

    pub fn partial(summary: &'static str) -> Self {
        Self::new(OperationStatus::Partial, summary)
    }

    pub fn cancelled(summary: &'static str) -> Self {
        Self::new(OperationStatus::Cancelled, summary)
    }

    fn new(status: OperationStatus, summary: &'static str) -> Self {
        Self {
            status,
            summary,
            details: Vec::new(),
        }
    }

    pub fn count(mut self, key: SafeDetailKey, value: u64) -> Self {
        self.details.push((key, SafeDetailValue::Count(value)));
        self
    }

    pub fn flag(mut self, key: SafeDetailKey, value: bool) -> Self {
        self.details.push((key, SafeDetailValue::Bool(value)));
        self
    }

    pub fn stable(mut self, key: SafeDetailKey, value: &'static str) -> Self {
        self.details.push((key, SafeDetailValue::Static(value)));
        self
    }

    pub fn identifier(mut self, key: SafeDetailKey, value: SafeIdentifier) -> Self {
        self.details.push((key, SafeDetailValue::Identifier(value)));
        self
    }

    pub fn diagnostic_labels(
        mut self,
        key: SafeDetailKey,
        values: Vec<SafeDiagnosticLabel>,
    ) -> Self {
        let bounded = values.into_iter().take(MAX_SAFE_DETAIL_ITEMS).collect();
        self.details
            .push((key, SafeDetailValue::DiagnosticLabels(bounded)));
        self
    }

    pub fn failure_items(mut self, items: Vec<SafeFailureItem>) -> Self {
        let bounded = items.into_iter().take(MAX_SAFE_DETAIL_ITEMS).collect();
        self.details.push((
            SafeDetailKey::FailureItems,
            SafeDetailValue::FailureItems(bounded),
        ));
        self
    }
}
