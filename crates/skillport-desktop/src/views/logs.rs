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
        let items = value["failureItems"].as_array();
        if let Some(rows) = items.or_else(|| value["failureCodes"].as_array()) {
            for item in rows {
                let code = if items.is_some() {
                    &item["errorCode"]
                } else {
                    item
                };
                if let Some(code) = code.as_str().filter(|code| is_reviewed_ipc_code(code)) {
                    if result.failures.len() < 50 {
                        result.failures.push(code.to_owned());
                    } else {
                        result.truncated += 1;
                    }
                }
            }
        }
        for (key, value) in object {
            if reviewed(key, value) {
                result.safe.insert(key.clone(), value.clone());
            }
        }
        if !result.failures.is_empty() {
            let failures = result
                .failures
                .iter()
                .map(|code| json!({"errorCode":code}))
                .collect();
            result
                .safe
                .insert("failureItems".into(), Value::Array(failures));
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
