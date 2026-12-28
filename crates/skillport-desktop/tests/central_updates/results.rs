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

#[test]
fn apply_result_without_a_job_kind_keeps_its_legacy_action() {
    let legacy = serde_json::from_value::<SkillUpdateApplyResult>(json!({
        "updatedSkillIds": ["demo"], "keptMissingSkillIds": [], "deletedSkillIds": [],
        "importedSkillIds": [], "skippedAdditions": [], "unskippedAdditions": [],
        "removedPlatformDuplicatePaths": [], "removedDeletedPlatformCopyPaths": [],
        "failures": []
    }))
    .unwrap();
    let report = Report::from(legacy);
    assert_eq!(report.kind, Some(Kind::Apply));
    assert_eq!(report.succeeded, 1);
}

pub(super) fn cleanup_result(
    cx: &mut super::VisualTestContext,
    h: &super::support::shell::Harness,
    pool: &super::db::DbPool,
) {
    use super::{
        accessible_nodes, db, frames, paths, runtime, switch_text_language, tap, test_support, wait,
    };

    // 仅注入扫描清单。实际批准会删除隔离平台中已登记的副本。
    let mut review = frames::review_with(&["update-tab-leftovers"], 1);
    let item = &mut review.data.deleted_platform_copies[0];
    item.agent_id = "cursor".into();
    let path = paths::app_data_dir()
        .join("platforms/cursor")
        .join(&item.skill_id);
    test_support::write_skill_md(&path, &item.skill_id, None);
    item.writable_paths = vec![path.to_string_lossy().into_owned()];
    let mut skill = test_support::central_skill_row(&item.skill_id, &path);
    skill.is_central = false;
    skill.canonical_path = None;
    let install = db::SkillInstallation {
        skill_id: skill.id.clone(),
        agent_id: item.agent_id.clone(),
        installed_path: item.writable_paths[0].clone(),
        link_type: "copy".into(),
        symlink_target: None,
        created_at: "2026-01-02".into(),
    };
    let db = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            db::upsert_skill(&db, &skill).await.unwrap();
            db::upsert_skill_installation(&db, &install).await.unwrap();
        }))
        .unwrap();

    cx.simulate_accessibility_activation();
    frames::open(cx, h, pool, review);
    tap(cx, "cleanup-all");
    tap(cx, "approve-decisions");
    wait(cx, "update-result");
    assert!(!path.exists());
    for (language, expected) in [
        (Language::Zh, "本次清理完成 · 成功 1 · 失败 0 · 跳过 0"),
        (
            Language::En,
            "Cleanup complete · Succeeded 1 · Failed 0 · Skipped 0",
        ),
    ] {
        switch_text_language(cx, language);
        assert_eq!(accessible_nodes(cx, "update-write-summary")[0].0, expected);
    }
    frames::close(cx);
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
