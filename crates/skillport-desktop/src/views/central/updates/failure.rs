//! 更新结果只根据受控阶段和提交事实解释错误，不向用户显示原始异常。
use crate::i18n::{self, keys::central::updateCenter as u, t};
use gpui::SharedString;
use skillport_core::services::central_updates::inventory::{
    CommitState, SkillUpdateApplyFailure, UpdatableSkill, UpdateCenterJobKind as Kind,
};
use std::collections::HashMap;

use crate::models::central::{library::Library, updates::Report};

/// 行号只用于布局。只在本批次和当前清单中都能唯一定位同一技能时才显示行内说明。
pub(crate) fn match_failures(
    report: &Report,
    items: &[UpdatableSkill],
    library: &Library,
    epoch: u64,
    earlier: usize,
) -> HashMap<usize, usize> {
    let mut candidates = HashMap::new();
    let mut request = None;
    for (index, failure) in report.failures.iter().enumerate() {
        let Some(reference) = &failure.reference else {
            continue;
        };
        if index < report.failures.len() - earlier
            && *request.get_or_insert(reference.request()) != reference.request()
        {
            return HashMap::new();
        }
        if !reference.is_current(&library.target, epoch)
            || reference.uid().is_empty()
            || reference.repository().is_empty()
            || reference.source_path().is_none()
            || report.kind != Some(reference.kind())
            || !matches!(
                (reference.kind(), failure.step.as_str()),
                (Kind::Apply, "update")
                    | (Kind::ForceUpdate, "force_update")
                    | (Kind::ForceMirror, "mirror")
            )
        {
            continue;
        }
        candidates
            .entry(reference.skill())
            .and_modify(|slot| *slot = None)
            .or_insert(Some((index, reference)));
    }
    let mut matches = HashMap::new();
    if candidates.is_empty() {
        return matches;
    }
    let mut verified = HashMap::new();
    for row in &library.rows {
        let skill = &row.skill;
        let Some(Some((index, reference))) = candidates.get(skill.id.as_str()) else {
            continue;
        };
        let Some(repo) = &skill.repository else {
            continue;
        };
        if let Some(key) = reference.repository_key() {
            // 分支名可包含斜线。仓库 ID 未变也不能接受换过来源的记录。
            let mut parts = key.splitn(3, '/');
            let (owner, name, branch) = (parts.next(), parts.next(), parts.next());
            if repo.owner.as_deref().is_some_and(|s| Some(s) != owner)
                || repo.repo.as_deref().is_some_and(|s| Some(s) != name)
                || repo.branch.as_deref().is_some_and(|s| Some(s) != branch)
            {
                continue;
            }
        }
        if skill.uid == reference.uid()
            && skill.source_path.as_deref() == reference.source_path()
            && repo.id == reference.repository()
        {
            verified.insert(skill.id.as_str(), (*index, *reference, repo));
        }
    }
    let mut seen = HashMap::new();
    for (row, item) in items.iter().enumerate() {
        let state = &item.state;
        let Some((index, reference, repo)) = verified.get(state.skill_id.as_str()) else {
            continue;
        };
        if item.repository_id.as_deref() != Some(reference.repository())
            || state.source_path.as_deref() != reference.source_path()
            || state.source_type != repo.source_type
            || state
                .source_url
                .as_ref()
                .zip(repo.url.as_ref())
                .is_some_and(|(url, current)| url != current)
            || state.ref_name.as_deref().is_some_and(|branch| {
                reference
                    .repository_key()
                    .and_then(|key| key.splitn(3, '/').nth(2))
                    .or(repo.branch.as_deref())
                    != Some(branch)
            })
            || state
                .latest_remote_hash
                .as_deref()
                .zip(reference.new_fingerprint())
                .is_some_and(|(current, expected)| current != expected)
        {
            continue;
        }
        if let Some(first) = seen.insert(*index, row) {
            matches.remove(&first);
        } else {
            matches.insert(row, *index);
        }
    }
    matches
}

pub fn failure_message(f: &SkillUpdateApplyFailure) -> SharedString {
    let code = f.error_code.as_deref();
    if matches!(
        code,
        Some("central_updates.inventory_refresh_required" | "central_updates.snapshot_changed")
    ) {
        return t(if f.phase.as_deref() == Some("recovery") {
            u::retryChanged
        } else {
            u::additionChanged
        });
    }
    let key = match f.phase.as_deref() {
        Some("source_fetch") => u::fetchFailure,
        Some("prepare") => u::prepareFailure,
        Some("mutation_lock") => u::lockFailure,
        Some("stage") => u::stageFailure,
        Some("fingerprint") => u::fingerprintFailure,
        Some(phase @ ("backup_rename" | "install_new")) => {
            let reason = t(if phase == "backup_rename" {
                u::backupFailure
            } else {
                u::installFailure
            });
            let impact = t(if f.old_version_verified {
                u::oldVerified
            } else {
                u::recoveryUnknown
            });
            let hint = t(match code {
                Some("central_updates.sharing_violation") => u::sharing,
                Some("central_updates.access_denied") => u::denied,
                _ => u::ioFailure,
            });
            return format!("{reason} {impact} {hint}").into();
        }
        Some("restore_backup") => u::restoreFailure,
        Some("swap" | "recovery") => u::recoveryUnknown,
        Some("commit_unknown") => u::commitUnknown,
        Some("database_commit") => u::commitFailure,
        Some("copy_refresh") if f.commit == Some(CommitState::Committed) => u::copiesFailure,
        Some("result_finalization") if f.commit == Some(CommitState::Committed) => {
            u::cleanupFailure
        }
        _ => {
            if let Some(code) =
                code.filter(|code| skillport_core::ipc_error::is_reviewed_ipc_code(code))
            {
                return i18n::format_backend_error(&skillport_core::ipc_error::IpcError::from(
                    format!("{code}:"),
                ));
            }
            u::unknownFailure
        }
    };
    t(key)
}

pub fn failure_action(step: &str) -> SharedString {
    t(match step {
        "mirror" => u::mirrorAction,
        "force_update" => u::forceAction,
        "import_addition" => u::importAction,
        "delete_missing" => u::deleteAction,
        "keep_missing" => u::keepAction,
        "skip_addition" => u::skipAction,
        "unskip_addition" => u::unskipAction,
        "remove_platform_duplicate" | "remove_deleted_platform_copy" => u::cleanupAction,
        "repository" => u::repositoryAction,
        _ => u::writeAction,
    })
}
