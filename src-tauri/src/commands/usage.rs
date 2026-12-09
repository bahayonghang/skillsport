//! Thin Tauri adapters over `skillport_core::operations::usage`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::usage::refresh_page::{
    SkillUsageStat, UsageRefreshResult, UsageScopeInfo,
};
use skillport_core::services::usage::{
    self,
    aggregate::{RecentSkillCall, SkillUsageDetail, UnusedSkillsReport, UsageOverview},
    ProviderHealth,
};
use skillport_core::AppState;
use std::collections::HashMap;
use tauri::State;

/// `usage_refresh(force)` —— 触发扫描。
///
/// 本地 target 的感知延迟优化：存在过期缓存时立即返回缓存页
/// （`scanning=true`）并 spawn 后台重扫，完成后 emit
/// `usage://scan-completed`；首次扫描（无任何缓存）与 force 强刷维持阻塞。
/// Remote target 的乐观缓存路径不变。
#[tauri::command]
pub async fn usage_refresh(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    force: bool,
    source: Option<String>,
) -> IpcResult<UsageRefreshResult> {
    operations::usage::usage_refresh(TauriEventSink::shared(&app), &state, force, source).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn usage_get_page(
    state: State<'_, AppState>,
    source: Option<String>,
) -> IpcResult<usage::UsagePageSnapshot> {
    operations::usage::usage_get_page(&state, source).await
}

#[tauri::command]
pub async fn usage_get_overview(
    state: State<'_, AppState>,
    top_skills_limit: Option<usize>,
    source: Option<String>,
) -> IpcResult<UsageOverview> {
    operations::usage::usage_get_overview(&state, top_skills_limit, source).await
}

#[tauri::command]
pub async fn usage_get_recent(
    state: State<'_, AppState>,
    limit: Option<i64>,
    source: Option<String>,
) -> IpcResult<Vec<RecentSkillCall>> {
    operations::usage::usage_get_recent(&state, limit, source).await
}

#[tauri::command]
pub async fn usage_get_providers(state: State<'_, AppState>) -> IpcResult<Vec<ProviderHealth>> {
    operations::usage::usage_get_providers(&state).await
}

#[tauri::command]
pub async fn usage_get_skill_detail(
    state: State<'_, AppState>,
    skill: String,
    source: Option<String>,
) -> IpcResult<SkillUsageDetail> {
    operations::usage::usage_get_skill_detail(&state, skill, source).await
}

/// 给 PlatformView / CentralSkillsView 的 skill 卡片注入 "近 N 天 K 次" 徽章。
/// 返回 `{ skill_name → count }` 的 map。空请求返回空 map。
#[tauri::command]
pub async fn usage_get_skill_counts(
    state: State<'_, AppState>,
    skills: Vec<String>,
    days: u32,
) -> IpcResult<HashMap<String, i64>> {
    operations::usage::usage_get_skill_counts(&state, skills, days).await
}

/// 给 PlatformView 排序 / 名次注入全历史（或近 N 天）次数与最近使用时间。
/// 返回 `{ skill_name → { count, lastUsedMs } }`。空请求返回空 map。
/// `days = None` 表示全部已记录历史；禁止调用方把 `0` 当成全历史。
#[tauri::command]
pub async fn usage_get_skill_usage_stats(
    state: State<'_, AppState>,
    skills: Vec<String>,
    days: Option<u32>,
) -> IpcResult<HashMap<String, SkillUsageStat>> {
    operations::usage::usage_get_skill_usage_stats(&state, skills, days).await
}

/// 名字匹配中央库 skill_id —— 给 SkillBarChart 点击跳 `/skill/:id`。
/// 大小写不敏感，agent 无关；优先返回 `is_central=1` 的记录。匹配不到返回 None。
#[tauri::command]
pub async fn usage_resolve_skill_id(
    state: State<'_, AppState>,
    skill_name: String,
) -> IpcResult<Option<String>> {
    operations::usage::usage_resolve_skill_id(&state, skill_name).await
}

/// 从未使用 / 长期未用报表：Central 库（`skills.is_central=1`）+ 平台安装
/// （`agent_skill_observations`）两个维度。只读派生，不改 `skill_calls` 语义。
///
/// usage 事实沿用本模块既有口径——always-local 池按 `target_id` 隔离；技能库
/// 侧用 `TargetRegistry::db_for_target` 从同一个已解析 target 派生缓存池
/// （local 时与 `state.db` 相同），不引入 AppState 迁移期 ambient helper。
#[tauri::command]
pub async fn usage_get_unused_skills(
    state: State<'_, AppState>,
    source: Option<String>,
    threshold_days: Option<u32>,
) -> IpcResult<UnusedSkillsReport> {
    operations::usage::usage_get_unused_skills(&state, source, threshold_days).await
}

#[tauri::command]
pub async fn usage_get_scope_info(state: State<'_, AppState>) -> IpcResult<UsageScopeInfo> {
    operations::usage::usage_get_scope_info(&state).await
}
