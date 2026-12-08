//! Every `CoreEvent` variant maps to its 1.x webview event name and the exact
//! JSON bytes 1.x emitted. Expected payloads are literal wire captures of the
//! 1.x DTOs, so a renamed field or event fails here before the webview sees it.

use skillport_core::events::{CoreEvent, MigrationProgress};
use skillport_core::services::ai_provider::{
    ExplanationChunkPayload, ExplanationCompletePayload, ExplanationErrorInfo,
    ExplanationErrorKind, ExplanationErrorPayload,
};
use skillport_core::services::ai_tagging::{AiTagProgressPayload, AiTagProgressStatus};
use skillport_core::services::central_skills::{
    ClearCentralPhase, ClearCentralProgress, ClearCentralProgressStatus,
};
use skillport_core::services::central_updates::inventory::{
    SkillUpdateInventoryProgressPayload, UpdateCenterJobKind, UpdateCenterJobPhase,
    UpdateCenterJobProgressPayload, UpdateCenterJobStatus,
};
use skillport_core::services::central_updates::CentralSkillUpdateProgressPayload;
use skillport_core::services::deep_link::ImportIntent;
use skillport_core::services::github_import::{
    GitHubImportProgressPayload, GitHubImportProgressPhase,
};
use skillport_core::services::portable_bundle::{
    PortableBundleJobStatus, PortableBundlePhase, PortableBundleProgressPayload,
};
use skillport_core::services::projects::ProjectScannedPayload;
use skillport_core::services::skills_cli::updates::SkillsCliUpdateProgress;

use super::{tauri_event, TauriEvent};

fn mapped(event: CoreEvent) -> TauriEvent {
    tauri_event(&event).expect("every core event serializes")
}

fn assert_maps(event: CoreEvent, name: &str, payload_json: &str) {
    let event = mapped(event);
    assert_eq!(event.name, name);
    assert_eq!(event.payload_json, payload_json);
}

#[test]
fn migration_progress_keeps_the_phase_tagged_payload() {
    let name = "system://migration-progress";
    assert_maps(
        CoreEvent::MigrationProgress(MigrationProgress::Started),
        name,
        r#"{"phase":"started"}"#,
    );
    assert_maps(
        CoreEvent::MigrationProgress(MigrationProgress::Completed {
            copied: 3,
            skipped: 1,
            failed: 0,
        }),
        name,
        r#"{"phase":"completed","copied":3,"skipped":1,"failed":0}"#,
    );
    assert_maps(
        CoreEvent::MigrationProgress(MigrationProgress::Failed {
            error: "boom".to_string(),
        }),
        name,
        r#"{"phase":"failed","error":"boom"}"#,
    );
}

#[test]
fn project_scanned() {
    assert_maps(
        CoreEvent::ProjectScanned(ProjectScannedPayload {
            project_id: "p1".to_string(),
            skill_count: 4,
        }),
        "project:scanned",
        r#"{"projectId":"p1","skillCount":4}"#,
    );
}

#[test]
fn central_clear_progress() {
    assert_maps(
        CoreEvent::CentralClearProgress(ClearCentralProgress {
            job_id: "job-1".to_string(),
            phase: ClearCentralPhase::ProjectLinks,
            status: ClearCentralProgressStatus::Running,
            completed: 2,
            total: 5,
        }),
        "central://clear-progress",
        r#"{"jobId":"job-1","phase":"projectLinks","status":"running","completed":2,"total":5}"#,
    );
}

#[test]
fn ai_tag_progress_omits_absent_optional_fields() {
    assert_maps(
        CoreEvent::AiTagProgress(AiTagProgressPayload {
            job_id: "job-1".to_string(),
            skill_id: Some("skill-a".to_string()),
            skill_name: None,
            status: AiTagProgressStatus::Running,
            total: 2,
            completed: 1,
            succeeded: 1,
            failed: 0,
            suggestions: None,
            proposals: None,
            error: None,
            low_confidence_count: 0,
        }),
        "central://ai-tag-progress",
        r#"{"jobId":"job-1","skillId":"skill-a","status":"running","total":2,"completed":1,"succeeded":1,"failed":0,"lowConfidenceCount":0}"#,
    );
}

#[test]
fn central_skill_update_progress() {
    assert_maps(
        CoreEvent::SkillUpdateProgress(CentralSkillUpdateProgressPayload {
            job_id: "job-1".to_string(),
            phase: "checking".to_string(),
            status: "started".to_string(),
            total: 3,
            completed: 0,
            succeeded: 0,
            failed: 0,
            skipped: 0,
            skill_id: None,
            skill_name: None,
            error: Some("x".to_string()),
        }),
        "central://skill-update-progress",
        r#"{"jobId":"job-1","phase":"checking","status":"started","total":3,"completed":0,"succeeded":0,"failed":0,"skipped":0,"error":"x"}"#,
    );
}

#[test]
fn update_center_job_progress() {
    assert_maps(
        CoreEvent::UpdateCenterJobProgress(UpdateCenterJobProgressPayload {
            job_id: "job-1".to_string(),
            kind: UpdateCenterJobKind::ForceMirror,
            status: UpdateCenterJobStatus::Running,
            phase: UpdateCenterJobPhase::DownloadingSnapshots,
            step_index: 1,
            step_total: 3,
            completed: 2,
            total: 9,
            succeeded: 2,
            failed: 0,
            skipped: 0,
            current_item: Some("repo/a".to_string()),
            batch_index: None,
            batch_total: None,
            sub_completed: None,
            sub_total: None,
        }),
        "central://update-center-job-progress",
        r#"{"jobId":"job-1","kind":"force_mirror","status":"running","phase":"downloading_snapshots","stepIndex":1,"stepTotal":3,"completed":2,"total":9,"succeeded":2,"failed":0,"skipped":0,"currentItem":"repo/a","batchIndex":null,"batchTotal":null,"subCompleted":null,"subTotal":null}"#,
    );
}

#[test]
fn update_inventory_progress() {
    assert_maps(
        CoreEvent::UpdateInventoryProgress(SkillUpdateInventoryProgressPayload {
            operation_id: "op-1".to_string(),
            status: "repository_started",
            total: 4,
            completed: 1,
            repository_key: Some("github.com/o/r".to_string()),
            repository_name: None,
        }),
        "central://skill-update-inventory-progress",
        r#"{"operationId":"op-1","status":"repository_started","total":4,"completed":1,"repositoryKey":"github.com/o/r","repositoryName":null}"#,
    );
}

#[test]
fn portable_bundle_progress() {
    assert_maps(
        CoreEvent::PortableBundleProgress(PortableBundleProgressPayload {
            job_id: "job-1".to_string(),
            phase: PortableBundlePhase::Export,
            status: PortableBundleJobStatus::Running,
            total: 2,
            completed: 1,
            current_item: None,
        }),
        "central://portable-bundle-progress",
        r#"{"jobId":"job-1","phase":"export","status":"running","total":2,"completed":1,"currentItem":null}"#,
    );
}

#[test]
fn skills_cli_update_progress() {
    assert_maps(
        CoreEvent::SkillsCliUpdateProgress(SkillsCliUpdateProgress {
            job_id: "job-1".to_string(),
            phase: "checking".to_string(),
            repository_total: 2,
            repository_completed: 1,
            current_repository_key: Some("o/r".to_string()),
            selected_total: 0,
            selected_completed: 0,
            terminal_status: None,
        }),
        "skills-cli://update-progress",
        r#"{"jobId":"job-1","phase":"checking","repositoryTotal":2,"repositoryCompleted":1,"currentRepositoryKey":"o/r","selectedTotal":0,"selectedCompleted":0,"terminalStatus":null}"#,
    );
}

#[test]
fn github_import_progress() {
    assert_maps(
        CoreEvent::GithubImportProgress(GitHubImportProgressPayload {
            phase: GitHubImportProgressPhase::Writing,
            current_skill: Some("skill-a".to_string()),
            current_path: None,
            completed_files: 1,
            total_files: 3,
            completed_bytes: 10,
            total_bytes: 30,
        }),
        "github-import:progress",
        r#"{"phase":"writing","currentSkill":"skill-a","currentPath":null,"completedFiles":1,"totalFiles":3,"completedBytes":10,"totalBytes":30}"#,
    );
}

#[test]
fn import_intent() {
    assert_maps(
        CoreEvent::ImportIntent(ImportIntent {
            source: "https://github.com/o/r".to_string(),
        }),
        "skillport://import-intent",
        r#"{"source":"https://github.com/o/r"}"#,
    );
}

#[test]
fn explanation_chunk_and_complete_keep_snake_case_keys() {
    assert_maps(
        CoreEvent::ExplanationChunk(ExplanationChunkPayload {
            skill_id: "skill-a".to_string(),
            text: "hi".to_string(),
        }),
        "skill:explanation:chunk",
        r#"{"skill_id":"skill-a","text":"hi"}"#,
    );
    assert_maps(
        CoreEvent::ExplanationComplete(ExplanationCompletePayload {
            skill_id: "skill-a".to_string(),
            explanation: Some("done".to_string()),
        }),
        "skill:explanation:complete",
        r#"{"skill_id":"skill-a","explanation":"done"}"#,
    );
}

fn rate_limit_info() -> ExplanationErrorInfo {
    ExplanationErrorInfo {
        code: Some("ai.rate_limit".to_string()),
        message: "Slow down".to_string(),
        details: "HTTP 429".to_string(),
        kind: ExplanationErrorKind::Response,
        retryable: true,
        fallback_tried: false,
    }
}

#[test]
fn explanation_error_matches_the_sorted_key_bytes_of_the_1x_json_macro() {
    let info = rate_limit_info();
    // The exact expression 1.x passed to `emit`. 1.x shipped without serde_json's
    // `preserve_order`, so its maps were sorted; sort here too because a
    // workspace test build unifies that feature in through gpui-pre.
    let mut legacy = serde_json::json!({
        "skill_id": "skill-a",
        "error": &info.message,
        "error_info": info,
    });
    legacy.sort_all_objects();
    let legacy = serde_json::to_string(&legacy).unwrap();

    let event = mapped(CoreEvent::ExplanationError(ExplanationErrorPayload {
        skill_id: "skill-a".to_string(),
        error: "Slow down".to_string(),
        error_info: rate_limit_info(),
    }));

    assert_eq!(event.name, "skill:explanation:error");
    assert_eq!(event.payload_json, legacy);
    assert_eq!(
        event.payload_json,
        r#"{"error":"Slow down","error_info":{"code":"ai.rate_limit","details":"HTTP 429","fallbackTried":false,"kind":"response","message":"Slow down","retryable":true},"skill_id":"skill-a"}"#
    );
}

#[test]
fn usage_events_carry_the_bare_target_id_string() {
    assert_maps(
        CoreEvent::UsageScanCompleted {
            target_id: "local".to_string(),
        },
        "usage://scan-completed",
        r#""local""#,
    );
    assert_maps(
        CoreEvent::UsageTargetChanged {
            target_id: "ssh-1".to_string(),
        },
        "usage://target-changed",
        r#""ssh-1""#,
    );
}
