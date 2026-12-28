//! Safe projections shared by the Operation and Runtime log views.
mod id;
pub use id::correlation_id;

#[cfg(test)]
mod tests;

use serde_json::{json, Map, Value};
use skillport_core::ipc_error::is_reviewed_ipc_code;

#[derive(Default)]
pub struct Diagnostic {
    safe: Map<String, Value>,
    pub invalid: bool,
    pub failures: Vec<String>,
    pub truncated: usize,
}

impl Diagnostic {
    pub fn parse(raw: Option<&str>) -> Self {
        let mut result = Self::default();
        let Some(raw) = raw.filter(|s| !s.is_empty()) else {
            return result;
        };
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            result.invalid = true;
            return result;
        };
        let Some(object) = value.as_object() else {
            return result;
        };
        let mut projected = Vec::new();
        let items = value["failureItems"].as_array();
        result.truncated = value["failureItemsTruncated"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or_default();
        if let Some(rows) = items.or_else(|| value["failureCodes"].as_array()) {
            for item in rows {
                let code = if items.is_some() {
                    &item["errorCode"]
                } else {
                    item
                };
                if let Some(code) = code.as_str().filter(|code| reviewed_failure_code(code)) {
                    if result.failures.len() < 50 {
                        result.failures.push(code.to_string());
                        projected.push(project_reason(item, code));
                    } else {
                        result.truncated = result.truncated.saturating_add(1);
                    }
                }
            }
        }
        if !projected.is_empty() {
            result
                .safe
                .insert("failureItems".into(), Value::Array(projected));
        }
        if let Some(rows) = value["batchFailures"].as_array() {
            let reasons = rows
                .iter()
                .filter_map(|item| {
                    let code = item["errorCode"]
                        .as_str()
                        .filter(|code| reviewed_failure_code(code))?;
                    Some(project_reason(item, code))
                })
                .take(50)
                .collect::<Vec<_>>();
            if !reasons.is_empty() {
                result
                    .safe
                    .insert("batchFailures".into(), Value::Array(reasons));
            }
        }
        for (key, value) in object {
            if reviewed(key, value) {
                result.safe.insert(key.clone(), value.clone());
            }
        }
        if result.truncated > 0 {
            result
                .safe
                .insert("truncatedFailureCount".into(), json!(result.truncated));
        }
        result
    }

    pub fn code(&self) -> Option<&str> {
        self.safe
            .get("errorCode")
            .and_then(Value::as_str)
            .or_else(|| self.failures.first().map(String::as_str))
    }

    pub fn phase(&self) -> Option<&str> {
        self.safe.get("phase")?.as_str()
    }

    pub fn retryable(&self) -> Option<bool> {
        self.safe.get("retryable")?.as_bool()
    }

    pub fn pretty(&self) -> Option<String> {
        if self.safe.is_empty() {
            return None;
        }
        serde_json::to_string_pretty(&self.safe).ok()
    }
}

fn update_phase(value: &Value) -> bool {
    use skillport_core::services::central_updates::CentralUpdateFailurePhase;
    value.as_str().is_some()
        && <CentralUpdateFailurePhase as serde::Deserialize>::deserialize(value).is_ok()
}

fn reviewed_failure_code(code: &str) -> bool {
    is_reviewed_ipc_code(code)
        || matches!(
            code,
            "central_updates.access_denied"
                | "central_updates.sharing_violation"
                | "central_updates.source_unavailable"
                | "central_updates.item_failure"
                | "central_updates.update_failed"
                | "central_updates.import_addition_failed"
                | "central_updates.skip_addition_failed"
                | "central_updates.unskip_addition_failed"
                | "central_updates.keep_missing_failed"
                | "central_updates.delete_missing_failed"
                | "central_updates.remove_platform_duplicate_failed"
                | "central_updates.remove_deleted_platform_copy_failed"
                | "central_operation.update_old_fingerprint"
                | "central_operation.update_staging_fingerprint"
                | "central_operation.update_remote_fingerprint"
                | "central_operation.update_swap_collision"
                | "central_operation.update_remote_swap"
                | "central_operation.update_remote_stage"
                | "central_operation.update_remote_finalize"
        )
        || code
            .strip_prefix("central_updates.")
            .and_then(|s| s.strip_suffix("_failed"))
            .is_some_and(|phase| update_phase(&json!(phase)))
}

fn project_reason(item: &Value, code: &str) -> Value {
    let mut row = json!({"errorCode":code});
    for field in ["step", "phase", "originalPhase", "commit", "errorCategory"] {
        let v = &item[field];
        let s = v.as_str().unwrap_or_default();
        let safe = match field {
            "step" => matches!(
                s,
                "mirror"
                    | "force_update"
                    | "update"
                    | "import_addition"
                    | "repository"
                    | "delete_missing"
                    | "keep_missing"
                    | "skip_addition"
                    | "unskip_addition"
                    | "remove_platform_duplicate"
                    | "remove_deleted_platform_copy"
            ),
            "phase" | "originalPhase" => update_phase(v),
            "commit" => matches!(s, "not_committed" | "committed" | "unknown"),
            "errorCategory" => matches!(
                s,
                "central_updates.access_denied"
                    | "central_updates.sharing_violation"
                    | "central_updates.remote"
                    | "central_updates.io"
                    | "central_updates.db"
                    | "central_updates.central_operation"
                    | "central_updates.central_mutation"
                    | "central_updates.installation"
                    | "central_updates.item_failure"
                    | "central_updates.remote_skill_load"
                    | "central_updates.validation"
                    | "github_import.http"
                    | "github_import.network"
            ),
            _ => false,
        };
        if safe {
            row[field] = v.clone();
        }
    }
    row
}

fn reviewed(key: &str, value: &Value) -> bool {
    let s = value.as_str().unwrap_or_default();
    match key {
        "errorCode" => is_reviewed_ipc_code(s),
        "retryable" => value.is_boolean(),
        "operationId" | "batchId" => correlation_id(s).is_some(),
        "phase" | "step" => matches!(
            s,
            "apply"
                | "archive_build"
                | "central_write"
                | "checking"
                | "completed"
                | "command"
                | "copy_refresh"
                | "database"
                | "db_persist"
                | "decision_apply"
                | "durable_archive_build"
                | "durable_stage"
                | "filesystem"
                | "local_or_remote_hash"
                | "job"
                | "network"
                | "prepare"
                | "recovery"
                | "snapshot_download"
                | "started"
                | "startup"
                | "target_open"
                | "terminal"
        ),
        "status" => matches!(
            s,
            "started" | "succeeded" | "failed" | "partial" | "cancelled" | "interrupted"
        ),
        "targetKind" => matches!(s, "local" | "ssh" | "wsl"),
        "eventSource" => matches!(s, "backend" | "frontend"),
        "correlationOrigin" => matches!(s, "operation" | "runtime"),
        "added"
        | "cancelled"
        | "created"
        | "deleted"
        | "exported"
        | "failed"
        | "failedCount"
        | "imported"
        | "installed"
        | "linked"
        | "partial"
        | "partialCount"
        | "removed"
        | "requested"
        | "requestedAgents"
        | "requestedRepositories"
        | "requestedSkills"
        | "scanned"
        | "skipped"
        | "skippedCount"
        | "succeeded"
        | "succeededCount"
        | "total"
        | "totalSkills"
        | "truncatedCount"
        | "unstartedCount"
        | "unchanged"
        | "unlinked"
        | "updated" => value.is_number(),
        _ => false,
    }
}

use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use skillport_core::db::OperationLogEntry;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Group {
    Today,
    Yesterday,
    Earlier,
}

pub fn group(row: &OperationLogEntry, today: NaiveDate) -> Group {
    match row
        .created_at
        .parse::<DateTime<Local>>()
        .map(|time| time.date_naive())
    {
        Ok(date) if date >= today => Group::Today,
        Ok(date) if Some(date) == today.pred_opt() => Group::Yesterday,
        _ => Group::Earlier,
    }
}

pub struct Summary {
    pub loaded: usize,
    pub successes: usize,
    pub failures: usize,
    duration_sum: f64,
    durations: usize,
    pub activity: [(NaiveDate, usize); 14],
}

impl Summary {
    pub fn new(rows: &[OperationLogEntry], today: NaiveDate) -> Self {
        let dates = || {
            rows.iter().filter_map(|row| {
                row.created_at
                    .parse::<DateTime<Utc>>()
                    .ok()
                    .map(|time| time.date_naive())
            })
        };
        let latest = dates().max().unwrap_or(today);
        let mut activity = std::array::from_fn(|i| (latest - Duration::days(13 - i as i64), 0));
        let first = activity[0].0;
        for date in dates() {
            if let Some((_, n)) = activity.get_mut((date - first).num_days() as usize) {
                *n += 1;
            }
        }
        let mut result = Self {
            loaded: rows.len(),
            successes: 0,
            failures: 0,
            duration_sum: 0.,
            durations: 0,
            activity,
        };
        for row in rows {
            match row.status.as_str() {
                "succeeded" => result.successes += 1,
                "failed" | "partial" => result.failures += 1,
                _ => {}
            }
            if let Some(ms) = row.duration_ms {
                result.duration_sum += ms as f64;
                result.durations += 1;
            }
        }
        result
    }
    pub fn average(&self) -> Option<f64> {
        (self.durations > 0).then(|| self.duration_sum / self.durations as f64)
    }
    pub fn rate(&self) -> String {
        if self.loaded == 0 {
            return "—".into();
        }
        let percent = self.successes as f64 * 100. / self.loaded as f64;
        if percent >= 99.95 {
            "100%".into()
        } else if percent <= 0.05 {
            "0%".into()
        } else {
            format!("{percent:.1}%")
        }
    }
}

/// Locale-independent SI abbreviations, as used for diagnostic measurements.
pub fn duration(ms: Option<f64>) -> String {
    let Some(ms) = ms.filter(|n| n.is_finite()) else {
        return "—".into();
    };
    let seconds = ms / 1000.;
    if ms < 1000. {
        format!("{} ms", ms.round())
    } else if seconds < 10. {
        format!("{seconds:.1} s")
    } else if seconds < 60. {
        format!("{} s", seconds.round())
    } else {
        let whole = seconds.round() as u64;
        format!("{}m {}s", whole / 60, whole % 60)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Seconds,
    Minutes,
    Hours,
    Days,
}

pub fn relative(iso: &str, now: DateTime<Utc>) -> Option<(i64, Unit)> {
    let seconds = (iso.parse::<DateTime<Utc>>().ok()? - now).num_seconds();
    let (scale, unit) = match seconds.unsigned_abs() {
        0..60 => (1., Unit::Seconds),
        60..3600 => (60., Unit::Minutes),
        3600..86400 => (3600., Unit::Hours),
        _ => (86400., Unit::Days),
    };
    Some(((seconds as f64 / scale).round() as i64, unit))
}
