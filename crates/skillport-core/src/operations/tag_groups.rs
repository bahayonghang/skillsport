//! Tag Groups commands — Central Skills V2 / M3.
//!
//! 6 IPC：list / create / update / delete / reorder / set_tag_group。

use crate::db::TagGroup;
use crate::observability::{
    OperationSubjectKind, SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
use crate::services::tag_groups::*;
use crate::AppState;

// ─── Tauri commands ──────────────────────────────────────────────────────────

pub async fn list_tag_groups(state: &AppState) -> crate::ipc_error::IpcResult<Vec<TagGroup>> {
    crate::ipc_boundary!(
        "list_tag_groups",
        async move {
            let pool = state.active_db().await?;
            crate::services::tag_groups::list_tag_groups(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn create_tag_group(
    state: &AppState,
    input: CreateTagGroupInput,
) -> crate::ipc_error::IpcResult<TagGroup> {
    state
        .run_on_active_target(
            "create_tag_group",
            None,
            |group: &TagGroup| {
                SafeOperationResult::succeeded("Tag group created.")
                    .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&group.id))
            },
            |pool| async move { crate::services::tag_groups::create_tag_group(&pool, input).await },
        )
        .await
}

pub async fn update_tag_group(
    state: &AppState,
    id: String,
    input: UpdateTagGroupInput,
) -> crate::ipc_error::IpcResult<TagGroup> {
    state
        .run_on_active_target(
            "update_tag_group",
            Some((OperationSubjectKind::TagGroup, SafeIdentifier::new(&id))),
            |_| SafeOperationResult::succeeded("Tag group updated."),
            |pool| async move {
                crate::services::tag_groups::update_tag_group(&pool, &id, input).await
            },
        )
        .await
}

pub async fn delete_tag_group(state: &AppState, id: String) -> crate::ipc_error::IpcResult<()> {
    state
        .run_on_active_target(
            "delete_tag_group",
            Some((OperationSubjectKind::TagGroup, SafeIdentifier::new(&id))),
            |_| SafeOperationResult::succeeded("Tag group deleted."),
            |pool| async move { crate::services::tag_groups::delete_tag_group(&pool, &id).await },
        )
        .await
}

pub async fn reorder_tag_groups(
    state: &AppState,
    ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    let requested_count = ids.len() as u64;
    state
        .run_on_active_target(
            "reorder_tag_groups",
            None,
            move |_| {
                SafeOperationResult::succeeded("Tag groups reordered.")
                    .count(SafeDetailKey::RequestedCount, requested_count)
            },
            |pool| async move { crate::services::tag_groups::reorder_tag_groups(&pool, ids).await },
        )
        .await
}

pub async fn set_tag_group(
    state: &AppState,
    tag_id: String,
    group_id: Option<String>,
) -> crate::ipc_error::IpcResult<()> {
    let mode = if group_id.is_some() {
        "assigned"
    } else {
        "cleared"
    };
    state
        .run_on_active_target(
            "set_tag_group",
            Some((OperationSubjectKind::Tag, SafeIdentifier::new(&tag_id))),
            move |_| {
                SafeOperationResult::succeeded("Tag group assignment updated.")
                    .stable(SafeDetailKey::Mode, mode)
            },
            |pool| async move {
                crate::services::tag_groups::set_tag_group(&pool, &tag_id, group_id.as_deref())
                    .await
            },
        )
        .await
}
