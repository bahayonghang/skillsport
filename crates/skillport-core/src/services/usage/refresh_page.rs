//! Usage page refresh: cache-first reads, local background rescans on the
//! core runtime, remote refresh with cached fallback, and the skill badge
//! queries. Shells resolve nothing but the request; audit stays in
//! `OperationRunner`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::aggregate::{RecentSkillCall, UsageOverview};
use super::{ProviderHealth, RefreshSummary, Scope};
use crate::db::DbPool;
use crate::events::EventSink;
use crate::ipc_error::IpcError;
use crate::observability::{SafeDetailKey, SafeOperationResult};
use crate::targets::{connect_remote_target, ActiveTarget, TargetRegistry};

/// 本地后台重扫在途标记（按 target id 去重，避免页面反复进入时叠加扫描）。
static USAGE_SCAN_IN_FLIGHT: std::sync::LazyLock<std::sync::Mutex<HashSet<String>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(HashSet::new()));

#[derive(Debug, Clone)]
pub struct ActiveUsageTarget {
    pub active: ActiveTarget,
    pub target_id: String,
    pub label: String,
    pub is_remote: bool,
}

/// Resolve the active target the usage pages read for. Usage facts always
/// live in the Local pool (`db`), partitioned by target id.
pub async fn active_usage_target(
    targets: &TargetRegistry,
    db: &DbPool,
) -> Result<ActiveUsageTarget, String> {
    let active = targets.active_target(db).await.map_err(|e| e.to_string())?;
    Ok(ActiveUsageTarget {
        target_id: active.id().to_string(),
        label: active.label().to_string(),
        is_remote: active.is_remote_like(),
        active,
    })
}

pub fn usage_refresh_operation_result(
    result: &UsageRefreshResult,
    force: bool,
) -> SafeOperationResult {
    let (mut safe, mode) = if result.refresh_error.is_some() {
        (
            SafeOperationResult::partial("Usage refresh fell back to cached data."),
            "fallback",
        )
    } else if result.scanning {
        (
            SafeOperationResult::partial("Usage refresh continues in the background."),
            "background",
        )
    } else if result.used_cached_data {
        (
            SafeOperationResult::succeeded("Usage refresh used cached data."),
            "cached",
        )
    } else {
        (
            SafeOperationResult::succeeded("Usage refresh completed."),
            "refreshed",
        )
    };
    let scope = if result.scope.is_remote {
        "remote"
    } else {
        "local"
    };
    safe = safe
        .count(
            SafeDetailKey::AffectedCount,
            result.summary.calls_written.max(0) as u64,
        )
        .count(
            SafeDetailKey::SucceededCount,
            result.summary.providers_available.max(0) as u64,
        )
        .flag(SafeDetailKey::Changed, force)
        .stable(SafeDetailKey::Mode, mode)
        .stable(SafeDetailKey::Scope, scope);
    safe
}

pub fn scope_info_for_target(
    target: &ActiveUsageTarget,
    remote_reachable: Option<bool>,
) -> UsageScopeInfo {
    UsageScopeInfo {
        target_id: target.target_id.clone(),
        label: target.label.clone(),
        is_remote: target.is_remote,
        remote_reachable: if target.is_remote {
            remote_reachable.unwrap_or(true)
        } else {
            false
        },
    }
}

pub fn cached_fallback_summary(last_scan_ms: Option<i64>) -> RefreshSummary {
    RefreshSummary {
        cached: last_scan_ms.is_some(),
        calls_written: 0,
        providers_available: 0,
        scanned_at_ms: last_scan_ms.unwrap_or(0),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRefreshResult {
    pub summary: RefreshSummary,
    pub overview: UsageOverview,
    pub recent: Vec<RecentSkillCall>,
    pub providers: Vec<ProviderHealth>,
    pub scope: UsageScopeInfo,
    pub used_cached_data: bool,
    /// 本地 target 存在过期缓存时为 true：本次返回的是缓存页，后台重扫
    /// 进行中，完成后经 `usage://scan-completed` 事件（payload = target id）
    /// 通知前端静默重取。增量字段，旧前端忽略即可。
    pub scanning: bool,
    pub refresh_error: Option<String>,
}

pub async fn build_refresh_page(
    db: &DbPool,
    page_scope: (&str, Option<&str>),
    summary: RefreshSummary,
    scope: UsageScopeInfo,
    used_cached_data: bool,
    scanning: bool,
    refresh_error: Option<String>,
) -> Result<UsageRefreshResult, String> {
    let (target_id, source) = page_scope;
    let page = super::build_page(db, target_id, source)
        .await
        .map_err(|e| e.to_string())?;
    Ok(UsageRefreshResult {
        summary,
        overview: page.overview,
        recent: page.recent,
        providers: page.providers,
        scope,
        used_cached_data,
        scanning,
        refresh_error,
    })
}

/// 本地分支是否走「缓存优先 + 后台重扫」：有历史扫描记录（缓存页可展示）、
/// 已过 5 分钟 TTL、且不是 force 强刷。首次扫描（无记录）维持阻塞。
pub fn should_background_rescan(force: bool, last_scan_ms: Option<i64>, now_ms: i64) -> bool {
    !force && matches!(last_scan_ms, Some(last) if now_ms - last >= super::CACHE_TTL_MS)
}

/// 启动本地后台重扫：同一 target 同时只允许一个在途任务；完成后（无论
/// 成败）emit `usage://scan-completed`（payload = target id）。
pub fn spawn_background_usage_scan(events: Arc<dyn EventSink>, pool: DbPool, target_id: String) {
    {
        let mut in_flight = USAGE_SCAN_IN_FLIGHT.lock().unwrap();
        if !in_flight.insert(target_id.clone()) {
            return;
        }
    }
    struct BackgroundGuard(String);
    impl Drop for BackgroundGuard {
        fn drop(&mut self) {
            USAGE_SCAN_IN_FLIGHT
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&self.0);
        }
    }
    let guard = BackgroundGuard(target_id.clone());
    crate::runtime::spawn(async move {
        let _guard = guard;
        super::refresh_local_and_notify(&pool, target_id, events.as_ref()).await;
    })
    .detach();
}

pub fn usage_error_to_ipc(error: super::UsageError) -> IpcError {
    if error.is_target_fatal() {
        IpcError::new(
            error.stable_code(),
            error.public_message(),
            error.retryable(),
        )
    } else {
        IpcError::from_display(error)
    }
}

/// Refresh the usage page for `target`. Local targets with a stale cache
/// return the cached page at once (`scanning = true`) and rescan in the
/// background, emitting `CoreEvent::UsageScanCompleted` when done.
pub async fn refresh_usage(
    db: &DbPool,
    events: &Arc<dyn EventSink>,
    force: bool,
    source: Option<&str>,
    target: ActiveUsageTarget,
) -> Result<UsageRefreshResult, IpcError> {
    if target.is_remote && !force {
        if let Some(last_scan_ms) = crate::db::get_last_scan_ms(db, &target.target_id)
            .await
            .map_err(|e| IpcError::from(e.to_string()))?
        {
            let now_ms = Utc::now().timestamp_millis();
            if now_ms - last_scan_ms < super::CACHE_TTL_MS {
                return build_refresh_page(
                    db,
                    (&target.target_id, source),
                    RefreshSummary {
                        cached: true,
                        calls_written: 0,
                        providers_available: 0,
                        scanned_at_ms: last_scan_ms,
                    },
                    scope_info_for_target(&target, None),
                    true,
                    false,
                    None,
                )
                .await
                .map_err(IpcError::from);
            }
        }
    }

    match &target.active {
        ActiveTarget::Local => {
            if !force {
                if let Some(last_scan_ms) = crate::db::get_last_scan_ms(db, &target.target_id)
                    .await
                    .map_err(|e| IpcError::from(e.to_string()))?
                {
                    let now_ms = Utc::now().timestamp_millis();
                    if should_background_rescan(force, Some(last_scan_ms), now_ms) {
                        // 过期缓存立即返回 + 后台重扫；完成后前端经
                        // `usage://scan-completed` 静默重取。
                        spawn_background_usage_scan(
                            Arc::clone(events),
                            db.clone(),
                            target.target_id.clone(),
                        );
                        return build_refresh_page(
                            db,
                            (&target.target_id, source),
                            RefreshSummary {
                                cached: true,
                                calls_written: 0,
                                providers_available: 0,
                                scanned_at_ms: last_scan_ms,
                            },
                            scope_info_for_target(&target, Some(false)),
                            true,
                            true,
                            None,
                        )
                        .await
                        .map_err(IpcError::from);
                    }
                }
            }
            let summary = super::refresh(db, &Scope::Local, force)
                .await
                .map_err(usage_error_to_ipc)?;
            build_refresh_page(
                db,
                (&target.target_id, source),
                summary.clone(),
                scope_info_for_target(&target, Some(false)),
                summary.cached,
                false,
                None,
            )
            .await
            .map_err(IpcError::from)
        }
        remote @ (ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_)) => {
            let remote_home = remote.remote_home().unwrap_or("/").to_string();
            match connect_remote_target(remote).await {
                Ok(connection) => {
                    let scope = Scope::Remote {
                        target_id: target.target_id.clone(),
                        remote_home,
                        connection: Arc::new(connection),
                    };
                    let summary = super::refresh(db, &scope, force)
                        .await
                        .map_err(usage_error_to_ipc)?;
                    build_refresh_page(
                        db,
                        (&target.target_id, source),
                        summary.clone(),
                        scope_info_for_target(&target, Some(true)),
                        summary.cached,
                        false,
                        None,
                    )
                    .await
                    .map_err(IpcError::from)
                }
                Err(_error) => {
                    tracing::warn!(
                        "Skill Usage: remote refresh failed; returning cached local usage data"
                    );
                    let last_scan_ms = crate::db::get_last_scan_ms(db, &target.target_id)
                        .await
                        .map_err(|e| IpcError::from(e.to_string()))?;
                    build_refresh_page(
                        db,
                        (&target.target_id, source),
                        cached_fallback_summary(last_scan_ms),
                        scope_info_for_target(&target, Some(false)),
                        last_scan_ms.is_some(),
                        false,
                        Some("Remote usage refresh failed.".to_string()),
                    )
                    .await
                    .map_err(IpcError::from)
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillUsageStat {
    pub count: i64,
    pub last_used_ms: Option<i64>,
}

pub fn overlay_skill_usage_stats(
    skills: &[String],
    rows: Vec<crate::db::SkillUsageStatRow>,
) -> HashMap<String, SkillUsageStat> {
    let mut out: HashMap<String, SkillUsageStat> = HashMap::new();
    for skill in skills {
        out.insert(
            skill.clone(),
            SkillUsageStat {
                count: 0,
                last_used_ms: None,
            },
        );
    }
    for row in rows {
        out.insert(
            row.skill,
            SkillUsageStat {
                count: row.count,
                last_used_ms: row.last_used_ms,
            },
        );
    }
    out
}

/// Skill Usage 当前作用域信息 —— 给 UsageShell 顶部 ScopeBadge 显示。
///
/// `targetId` = "local" 或远程 target id；`isRemote` 让前端拍板是否
/// 显示降级提示；`label` 是 UI 上显示给人看的（例如 "alice@host"）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageScopeInfo {
    pub target_id: String,
    pub label: String,
    pub is_remote: bool,
    /// 远程 reachability。显式 refresh 会返回权威值；只读 getter 为避免额外
    /// SSH/WSL 建连，会对远程 target 乐观返回 true。
    pub remote_reachable: bool,
}

/// "近 N 天 K 次" badge counts: every requested skill is present (0 when it
/// has no calls). An empty request returns an empty map without a query.
pub async fn skill_counts(
    db: &DbPool,
    target_id: &str,
    skills: &[String],
    days: u32,
) -> Result<HashMap<String, i64>, String> {
    if skills.is_empty() {
        return Ok(HashMap::new());
    }
    let cutoff = (Utc::now() - chrono::Duration::days(days as i64)).timestamp_millis();
    let mut out: HashMap<String, i64> = skills.iter().map(|s| (s.clone(), 0)).collect();
    for (skill, count) in crate::db::list_skill_counts_since(db, target_id, skills, cutoff)
        .await
        .map_err(|e| e.to_string())?
    {
        out.insert(skill, count);
    }
    Ok(out)
}

/// All-history (`days = None`) or last-N-days count and last use per skill.
pub async fn skill_usage_stats(
    db: &DbPool,
    target_id: &str,
    skills: &[String],
    days: Option<u32>,
) -> Result<HashMap<String, SkillUsageStat>, String> {
    if skills.is_empty() {
        return Ok(HashMap::new());
    }
    let cutoff_ms =
        days.map(|n| (Utc::now() - chrono::Duration::days(n as i64)).timestamp_millis());
    let rows = crate::db::list_skill_usage_stats(db, target_id, skills, cutoff_ms)
        .await
        .map_err(|e| e.to_string())?;
    Ok(overlay_skill_usage_stats(skills, rows))
}
