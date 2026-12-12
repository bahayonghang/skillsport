//! Core-backed operation history and runtime files.

#[cfg(test)]
mod tests;

use crate::core_state::CoreState;
use crate::views::logs::{correlation_id, Diagnostic};
use skillport_core::{
    db::{OperationLogEntry, OperationLogFilter, OperationLogPage},
    fs_util::run_blocking_fs_with,
    operations::logs as ops,
};
use std::path::PathBuf;

#[derive(Clone, Default)]
pub struct Filter {
    pub query: String,
    pub utc_day: Option<NaiveDate>,
    pub from: String,
    pub to: String,
    pub source: String,
    pub event: String,
    pub status: String,
    pub id: String,
    pub level: String,
    pub target: String,
    pub category: String,
    pub action: String,
}
fn text(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

/// A snapshot of what the user saw when requesting a destructive action.
#[derive(Clone)]
pub struct Scope(OperationLogFilter);

impl Scope {
    pub fn operations(filter: &Filter) -> Option<Self> {
        let (created_after, created_before) = filter.bounds()?;
        let id = text(&filter.id);
        if id
            .as_deref()
            .is_some_and(|value| correlation_id(value).is_none())
        {
            return None;
        }
        Some(Self(OperationLogFilter {
            created_after,
            created_before,
            query: text(&filter.query),
            status: text(&filter.status),
            operation_id: id,
            level: text(&filter.level),
            target_kind: text(&filter.target),
            category: text(&filter.category),
            action: text(&filter.action),
            ..Default::default()
        }))
    }

    pub async fn page(
        &self,
        core: &CoreState,
        offset: usize,
    ) -> Result<OperationLogPage, LogError> {
        let state = core.get().await.map_err(|_| LogError)?;
        let mut page = ops::list_operation_logs(
            &state,
            OperationLogFilter {
                offset: Some(offset as i64),
                limit: Some(100),
                ..self.0.clone()
            },
        )
        .await
        .map_err(|_| LogError)?;
        for row in &mut page.entries {
            project(row);
            row.details_json = None;
        }
        Ok(page)
    }

    pub async fn clear(&self, core: &CoreState) -> Result<u64, LogError> {
        let state = core.get().await.map_err(|_| LogError)?;
        ops::clear_operation_logs(&state, self.0.clone())
            .await
            .map_err(|_| LogError)
    }

    pub async fn save(&self, core: &CoreState, path: PathBuf) -> Result<(), LogError> {
        let state = core.get().await.map_err(|_| LogError)?;
        let payload = ops::export_operation_logs(&state, self.0.clone())
            .await
            .map_err(|_| LogError)?;
        // Older databases can predate redaction. Never include free-form search
        // input, identities or unreviewed fields in a portable diagnostics file.
        let mut data: serde_json::Value = serde_json::from_str(&payload).map_err(|_| LogError)?;
        data["filter"] = serde_json::Value::Null;
        for item in data["entries"].as_array_mut().ok_or(LogError)? {
            let mut row: OperationLogEntry =
                serde_json::from_value(item.take()).map_err(|_| LogError)?;
            project(&mut row);
            if correlation_id(&row.id).is_none() {
                row.id.clear();
            }
            row.details_json = Diagnostic::parse(row.details_json.as_deref()).pretty();
            *item = serde_json::to_value(row).map_err(|_| LogError)?;
        }
        persist(
            path,
            serde_json::to_string_pretty(&data).map_err(|_| LogError)?,
        )
        .await
    }
}

async fn persist(path: PathBuf, payload: String) -> Result<(), LogError> {
    run_blocking_fs_with(
        "logs-export",
        move || {
            use std::io::Write;
            let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or(LogError)?)
                .map_err(|_| LogError)?;
            file.write_all(payload.as_bytes()).map_err(|_| LogError)?;
            file.persist(path).map_err(|_| LogError)?;
            Ok(())
        },
        |_, _| LogError,
    )
    .await
}

pub async fn detail(core: &CoreState, id: String) -> Result<OperationLogEntry, LogError> {
    let state = core.get().await.map_err(|_| LogError)?;
    let mut row = ops::get_operation_log(&state, id)
        .await
        .map_err(|_| LogError)?
        .ok_or(LogError)?;
    project(&mut row);
    Ok(row)
}

/// Keep the lookup key internal. Only correlation_id can release it to a view.
fn project(row: &mut OperationLogEntry) {
    use skillport_core::{ipc_registry::command_policy, observability::CommandLogPolicy};
    row.summary.clear();
    row.error_summary = None;
    row.target_id.clear();
    row.target_label = None;
    row.subject_type = None;
    row.subject_id = None;
    row.subject_label = None;
    row.batch_id = row
        .batch_id
        .take()
        .filter(|id| correlation_id(id).is_some());
    if row
        .created_at
        .parse::<chrono::DateTime<chrono::Utc>>()
        .is_err()
    {
        row.created_at.clear();
    }
    if !matches!(row.target_kind.as_str(), "local" | "ssh" | "wsl") {
        row.target_kind.clear();
    }
    if !matches!(
        row.status.as_str(),
        "started" | "succeeded" | "failed" | "partial" | "cancelled" | "interrupted"
    ) {
        row.status.clear();
    }
    if !matches!(
        row.level.as_str(),
        "info" | "warn" | "error" | "trace" | "debug"
    ) {
        row.level.clear();
    }
    if let Some(CommandLogPolicy::Operation(def)) =
        command_policy(&row.action).map(|entry| entry.policy)
    {
        row.category = def.category().as_str().into();
    } else {
        row.category.clear();
        row.action.clear();
    }
}

use skillport_core::logging::{
    RuntimeLogClearRequest, RuntimeLogReadRequest, RuntimeLogReadResult,
};

/// Only files returned by core's allowlisted directory scan can be selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeFile(String);
impl RuntimeFile {
    pub fn name(&self) -> &str {
        &self.0
    }
    pub async fn list() -> Result<Vec<Self>, LogError> {
        run_blocking_fs_with(
            "logs-runtime-list",
            || {
                Ok(ops::list_runtime_log_files()
                    .map_err(|_| LogError)?
                    .into_iter()
                    .map(|file| Self(file.file_name))
                    .collect())
            },
            |_, _| LogError,
        )
        .await
    }
    pub async fn read(&self, filter: Filter) -> Result<RuntimeLogReadResult, LogError> {
        let file_name = self.0.clone();
        let operation_id = text(&filter.id);
        if operation_id
            .as_deref()
            .is_some_and(|id| correlation_id(id).is_none())
        {
            return Err(LogError);
        }
        run_blocking_fs_with(
            "logs-runtime-tail",
            move || {
                let mut tail = ops::read_runtime_log_file(RuntimeLogReadRequest {
                    file_name,
                    operation_id,
                    query: text(&filter.query),
                    source: text(&filter.source),
                    event_source: text(&filter.event),
                    level: text(&filter.level),
                    tail: true,
                    limit: Some(200),
                    offset: None,
                })
                .map_err(|_| LogError)?;
                // Legacy raw text can still contain the rejected ID even when
                // core omits it from the parsed field. Do not expose it via copy.
                for line in &mut tail.lines {
                    let id = line.operation_id.as_deref().and_then(correlation_id);
                    if ["operation_id=", "operationId="].iter().any(|key| {
                        line.raw.split(key).skip(1).any(|rest| {
                            // tracing quotes string fields, including the empty
                            // optional ID emitted by unlinked frontend events.
                            let value = rest.split([' ', ',', ';']).next().unwrap_or_default();
                            !matches!(value, "" | "\"\"" | "''")
                                && !correlation_id(value.trim_matches(['"', '\''])).is_some_and(
                                    |value| id.is_some_and(|id| id.eq_ignore_ascii_case(value)),
                                )
                        })
                    }) {
                        line.raw.clear();
                        line.message.clear();
                        line.source.clear();
                        line.operation_id = None;
                    }
                }
                Ok(tail)
            },
            |_, _| LogError,
        )
        .await
    }
    pub async fn save(&self, core: &CoreState, path: PathBuf) -> Result<(), LogError> {
        let state = core.get().await.map_err(|_| LogError)?;
        let payload = ops::export_runtime_log_file(&state, self.0.clone())
            .await
            .map_err(|_| LogError)?;
        persist(path, payload).await
    }
    pub async fn clear(&self, core: &CoreState) -> Result<u64, LogError> {
        let state = core.get().await.map_err(|_| LogError)?;
        ops::clear_runtime_logs(
            &state,
            RuntimeLogClearRequest {
                file_name: Some(self.0.clone()),
                older_than_days: None,
                all: None,
            },
        )
        .await
        .map_err(|_| LogError)
    }
}

use chrono::{Local, NaiveDate, TimeZone};

impl Filter {
    // Core stores RFC3339 UTC strings and compares them lexically. A bare
    // second sorts before either a fraction or +00:00. Z sorts after both.
    fn bounds(&self) -> Option<(Option<String>, Option<String>)> {
        if let Some(day) = self.utc_day {
            return Some((
                Some(format!("{day}T00:00:00")),
                Some(format!("{day}T23:59:59Z")),
            ));
        }
        let midnight = |date: NaiveDate| {
            Local
                .from_local_datetime(&date.and_hms_opt(0, 0, 0)?)
                .earliest()
                .map(|time| time.naive_utc())
        };
        let start = match text(&self.from) {
            Some(s) => Some(midnight(s.parse().ok()?)?),
            None => None,
        };
        let end = match text(&self.to) {
            Some(s) => Some(
                midnight(s.parse::<NaiveDate>().ok()?.succ_opt()?)? - chrono::Duration::seconds(1),
            ),
            None => None,
        };
        if start.zip(end).is_some_and(|(s, e)| s > e) {
            return None;
        }
        Some((
            start.map(|t| t.format("%FT%T").to_string()),
            end.map(|t| t.format("%FT%TZ").to_string()),
        ))
    }
}

mod layer;
pub use layer::{Layer, Rows, Selection};
pub(crate) mod recovery;

/// Deliberately carries no untrusted core, file or host description.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("logs.unavailable")]
pub struct LogError;
