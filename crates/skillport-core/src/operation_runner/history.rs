//! Read side of the Operation Log owned by [`OperationRunner`]: list, fetch,
//! change marker, clear, export and the dashboard daily counts. Errors keep
//! the 1.x `Display` text; the command boundary classifies them.

use super::OperationRunner;
use crate::db::{
    self, DailyOperationCount, OperationLogEntry, OperationLogFilter, OperationLogPage,
};

impl OperationRunner {
    pub async fn list_logs(&self, filter: OperationLogFilter) -> Result<OperationLogPage, String> {
        db::list_operation_logs(&self.log_pool, filter)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn get_log(&self, log_id: &str) -> Result<Option<OperationLogEntry>, String> {
        db::get_operation_log(&self.log_pool, log_id)
            .await
            .map_err(|e| e.to_string())
    }

    /// Monotonic marker that changes whenever a row is inserted.
    pub async fn data_change_marker(&self) -> Result<i64, String> {
        db::data_change_marker(&self.log_pool)
            .await
            .map_err(|e| e.to_string())
    }

    /// Delete the rows matching `filter`; returns the number removed.
    pub async fn clear_logs(&self, filter: OperationLogFilter) -> Result<u64, String> {
        db::clear_operation_logs(&self.log_pool, filter)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn export_logs_json(&self, filter: OperationLogFilter) -> Result<String, String> {
        db::export_operation_logs_json(&self.log_pool, filter)
            .await
            .map_err(|e| e.to_string())
    }

    /// Per-day operation counts for the `days` local calendar days ending
    /// today (zero-filled; the repository clamps `days` to 1..=60).
    pub async fn daily_counts(&self, days: u32) -> Result<Vec<DailyOperationCount>, String> {
        let today = chrono::Local::now().date_naive();
        db::list_daily_operation_counts(&self.log_pool, today, days)
            .await
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::{OperationTarget, SafeOperationResult};

    #[tokio::test]
    async fn history_reads_clears_and_exports_runner_rows() {
        let runner = OperationRunner::new(crate::test_support::mem_pool().await);
        let empty_marker = runner.data_change_marker().await.unwrap();
        let id = runner
            .record_terminal(
                OperationRunner::definition("exit_startup"),
                OperationTarget::local(),
                SafeOperationResult::succeeded("Startup exit requested."),
            )
            .await;

        assert!(runner.data_change_marker().await.unwrap() > empty_marker);
        let page = runner
            .list_logs(OperationLogFilter::default())
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.entries[0].id, id.as_str());
        let row = runner.get_log(id.as_str()).await.unwrap().unwrap();
        assert_eq!(row.action, "exit_startup");
        let exported = runner
            .export_logs_json(OperationLogFilter::default())
            .await
            .unwrap();
        assert!(exported.contains(id.as_str()));
        assert_eq!(runner.daily_counts(7).await.unwrap().len(), 7);

        assert_eq!(
            runner
                .clear_logs(OperationLogFilter::default())
                .await
                .unwrap(),
            1
        );
        assert!(runner.get_log(id.as_str()).await.unwrap().is_none());
    }
}
