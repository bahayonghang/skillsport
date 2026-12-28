use serde_json::json;
use skillport_core::services::central_updates::inventory::{
    CommitState, ForceRepositoryMirrorResult, ForceSkillUpdateResult,
    SkillUpdateApplyFailure as Failure, SkillUpdateApplyResult, UpdateCenterJobKind as Kind,
    UpdateCenterJobStatus as Status, WriteRemainder,
};
use skillport_desktop::{
    i18n::{self, set_language, Language},
    models::central::updates::Report,
    views::central::updates::{failure_action, failure_message},
};

#[test]
fn write_summaries_keep_decision_counts_including_all_skips_and_unstarted() {
    for (succeeded, failed, skipped, unstarted, batch, status) in [
        (1, 0, 0, 0, false, Status::Completed),
        (0, 0, 2, 0, false, Status::Completed),
        (0, 1, 0, 0, false, Status::Failed),
        (0, 1, 1, 0, false, Status::Partial),
        (3, 1, 0, 0, false, Status::Partial),
        (0, 3, 0, 0, false, Status::Failed),
        (0, 2, 1, 0, false, Status::Partial),
        (1, 1, 1, 0, false, Status::Partial),
        (2, 0, 0, 1, false, Status::Cancelled),
        (0, 51, 0, 0, false, Status::Failed),
        (0, 0, 0, 0, true, Status::Failed),
    ] {
        let request = SkillUpdateApplyResult {
            updated_skill_ids: (0..succeeded).map(|i| i.to_string()).collect(),
            failures: (0..failed)
                .map(|i| Failure::new("update", i.to_string()))
                .collect(),
            cancelled: unstarted > 0,
            remainder: WriteRemainder {
                skipped_count: skipped,
                unstarted,
                batch_failures: if batch {
                    vec![Failure::new("update", "batch")]
                } else {
                    vec![]
                },
            },
            ..Default::default()
        };
        let report = Report::from(request);
        assert_eq!(report.summary().status(), status);
        assert_eq!(
            (
                report.succeeded,
                report.failures.len(),
                report.skipped,
                report.unstarted
            ),
            (succeeded, failed, skipped, unstarted)
        );
        if failed == 51 {
            assert_eq!(report.failures[50].identifier, "50");
        }
        if batch {
            assert!(report.failures.is_empty());
            assert!(report.batch_failures[0].reference.is_none());
        }
    }
}

#[test]
fn old_force_report_has_no_retry_authority_and_mirror_retains_each_action() {
    let result:ForceSkillUpdateResult=serde_json::from_value(json!({"overwritten":[],"skipped":[],"failed":[{"skillId":"old","error":"secret","sourcePath":"private"}]})).unwrap();
    let report = Report::from(result);
    let old = &report.failures[0];
    assert_eq!(old.identifier, "old");
    assert!(old.phase.is_none() && old.commit.is_none() && old.reference.is_none());
    assert!(!failure_message(old).contains("secret"));
    let result:ForceRepositoryMirrorResult=serde_json::from_value(json!({
        "overwritten":[{"skillId":"written","bytesChanged":true,"copyInstallationsRefreshed":true}],"imported":[],"skipped":[],"remainder":{"skippedCount":1},"deleted":{"succeeded":[],"failed":[]},"failedRepositories":[],"failedItems":[{"skillId":"new","identifier":"new","step":"import_addition","phase":"source_fetch","error":"private"}]
    })).unwrap();
    let report = Report::from(result);
    assert_eq!(report.kind, Some(Kind::ForceMirror));
    assert_eq!(report.failures[0].step, "import_addition");
    assert_eq!(
        (report.succeeded, report.failures.len(), report.skipped),
        (1, 1, 1)
    );
    assert_eq!(report.summary().status(), Status::Partial);
}

// Run with the mounted test: the catalog's language is process-wide.
pub(super) fn localized_results() {
    let initial = i18n::language();
    for lang in [Language::Zh, Language::En] {
        set_language(lang);
        for (phase, en, zh) in [
            ("source_fetch", "download", "下载失败"),
            ("stage", "staged files", "暂存文件"),
            ("fingerprint", "no longer match", "指纹不符"),
            ("backup_rename", "to backup", "移到备份"),
            ("install_new", "in place", "未能就位"),
            ("restore_backup", "restoring", "未能恢复"),
            ("commit_unknown", "uncertain", "无法确认"),
            ("copy_refresh", "remaining copies", "未完成的副本"),
            ("result_finalization", "cleanup", "清理"),
        ] {
            let mut failure = Failure::new("update", "sample");
            failure.phase = Some(phase.into());
            failure.error_code = Some("central_updates.access_denied".into());
            failure.commit = Some(if matches!(phase, "copy_refresh" | "result_finalization") {
                CommitState::Committed
            } else {
                CommitState::NotCommitted
            });
            let message = failure_message(&failure);
            assert!(
                message.contains(if lang == Language::Zh { zh } else { en }),
                "{message}"
            );
            if phase == "backup_rename" {
                assert!(!message.contains("unchanged") && !message.contains("原版本未变"));
                assert!(message.contains(if lang == Language::Zh {
                    "访问被拒绝"
                } else {
                    "Access denied"
                }));
                failure.old_version_verified = true;
                failure.error_code = Some("central_updates.sharing_violation".into());
                let verified = failure_message(&failure);
                assert!(verified.contains(if lang == Language::Zh {
                    "共享冲突"
                } else {
                    "sharing conflict"
                }));
                assert!(verified.contains(if lang == Language::Zh {
                    "原版本未变"
                } else {
                    "unchanged"
                }));
            }
        }
        assert_ne!(failure_action("force_update"), failure_action("mirror"));
    }
    set_language(initial);
}
