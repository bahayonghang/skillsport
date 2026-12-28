//! 更新结果只根据受控阶段和提交事实解释错误，不向用户显示原始异常。
use crate::i18n::{self, keys::central::updateCenter as u, t};
use gpui::SharedString;
use skillport_core::services::central_updates::inventory::{CommitState, SkillUpdateApplyFailure};

pub fn failure_message(f: &SkillUpdateApplyFailure) -> SharedString {
    let code = f.error_code.as_deref();
    if matches!(
        code,
        Some("central_updates.inventory_refresh_required" | "central_updates.snapshot_changed")
    ) {
        return t(u::additionChanged);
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
        "repository" => u::repositoryAction,
        _ => u::writeAction,
    })
}
