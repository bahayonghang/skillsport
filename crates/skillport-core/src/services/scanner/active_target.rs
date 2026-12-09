//! Scan the active target and keep the `scan_state` / `scan_last_completed_at`
//! settings in step with the outcome. Shells add only audit and IPC mapping.

use std::future::Future;
use std::time::Duration;

use chrono::Utc;

use super::{scan_all_skills_impl, scan_remote_skills_impl, ScanResult, ScannerError};
use crate::db::{self, DbPool};
use crate::targets::ActiveTarget;

/// Remote scans give up after this long so a stalled SSH/WSL session cannot
/// leave the dashboard in `refreshing` forever.
pub const REMOTE_SCAN_TIMEOUT: Duration = Duration::from_secs(90);

/// Scan `active_target` into `pool`. Marks `scan_state` as `refreshing`
/// first, then `idle` (with `scan_last_completed_at`) or `error`. Settings
/// writes are best effort and never replace the scan result.
pub async fn scan_active_target(
    pool: &DbPool,
    active_target: &ActiveTarget,
) -> Result<ScanResult, ScannerError> {
    db::set_setting_best_effort(pool, "scan_state", "refreshing").await;
    let scan_result = match active_target {
        ActiveTarget::Local => scan_all_skills_impl(pool).await,
        ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
            run_remote_scan_with_timeout(
                scan_remote_skills_impl(pool, active_target),
                REMOTE_SCAN_TIMEOUT,
            )
            .await
        }
    };

    if scan_result.is_ok() {
        let completed_at = Utc::now().to_rfc3339();
        db::set_setting_best_effort(pool, "scan_last_completed_at", &completed_at).await;
        db::set_setting_best_effort(pool, "scan_state", "idle").await;
    } else {
        db::set_setting_best_effort(pool, "scan_state", "error").await;
    }
    scan_result
}

pub async fn run_remote_scan_with_timeout<F>(
    future: F,
    timeout: Duration,
) -> Result<ScanResult, ScannerError>
where
    F: Future<Output = Result<ScanResult, ScannerError>>,
{
    match tokio::time::timeout(timeout, future).await {
        Ok(result) => result,
        Err(_) => Err(ScannerError::Timeout(timeout.as_secs())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn remote_scan_timeout_returns_timeout_variant() {
        let result = run_remote_scan_with_timeout(
            async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                Ok(ScanResult {
                    total_skills: 0,
                    agents_scanned: 0,
                    skills_by_agent: Default::default(),
                })
            },
            Duration::from_millis(5),
        )
        .await;

        let error = result.unwrap_err();
        assert!(matches!(error, ScannerError::Timeout(_)));
        // User-visible text stays equivalent to the pre-thiserror message.
        assert_eq!(error.to_string(), "Remote skill scan timed out after 0s.");
    }

    #[tokio::test]
    async fn remote_scan_within_timeout_passes_result_through() {
        let result = run_remote_scan_with_timeout(
            async {
                Ok(ScanResult {
                    total_skills: 3,
                    agents_scanned: 1,
                    skills_by_agent: Default::default(),
                })
            },
            Duration::from_secs(5),
        )
        .await;

        assert_eq!(result.unwrap().total_skills, 3);
    }

    #[tokio::test]
    async fn remote_scan_inner_error_is_not_reported_as_timeout() {
        let result = run_remote_scan_with_timeout(
            async { Err(ScannerError::Remote("connection refused".to_string())) },
            Duration::from_secs(5),
        )
        .await;

        let error = result.unwrap_err();
        assert!(!matches!(error, ScannerError::Timeout(_)));
        assert_eq!(error.to_string(), "connection refused");
    }
}
