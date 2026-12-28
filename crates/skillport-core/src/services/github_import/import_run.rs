use super::*;
use crate::services::central_updates::CentralFs;

/// 整仓校验失败时尚未写入；进入逐项写入后，失败不得抹掉已提交的结果。
#[derive(Debug)]
pub(crate) struct ImportRun {
    pub(crate) completed: GitHubRepoImportResult,
    pub(crate) interruption: Option<ImportInterruption>,
}

#[derive(Debug)]
pub(crate) struct ImportInterruption {
    pub(crate) source_path: String,
    pub(crate) skill_id: String,
    pub(crate) error: GithubImportError,
    pub(crate) unstarted: usize,
}

impl ImportRun {
    /// 非更新中心的严格导入仍向调用方返回首个原始错误。
    pub(super) fn into_result(self) -> Result<GitHubRepoImportResult, GithubImportError> {
        match self.interruption {
            Some(failure) => Err(failure.error),
            None => Ok(self.completed),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_staged_imports(
    pool: &DbPool,
    fs: &CentralFs,
    repo: &GitHubRepoRef,
    snapshot: &GitHubRepoSnapshot,
    central_root: &Path,
    staging_ops: Vec<StagedImport>,
    skipped_skills: Vec<String>,
    provenance: Option<&ImportProvenance>,
    events: Option<&dyn EventSink>,
) -> ImportRun {
    let local = matches!(fs, CentralFs::Local);
    let mut progress = GitHubImportProgressState::default();
    if local {
        for op in &staging_ops {
            progress.total_files += op.source_files.len();
            progress.total_bytes += op
                .source_files
                .iter()
                .map(|f| f.byte_len as u64)
                .sum::<u64>();
        }
    } else {
        progress.total_files = staging_ops.len();
    }
    let emit = |phase, state: &GitHubImportProgressState| {
        emit_github_import_progress(
            events,
            GitHubImportProgressPayload {
                phase,
                current_skill: None,
                current_path: None,
                completed_files: state.completed_files,
                total_files: state.total_files,
                completed_bytes: state.completed_bytes,
                total_bytes: state.total_bytes,
            },
        );
    };
    emit(GitHubImportProgressPhase::Writing, &progress);
    let mut completed = GitHubRepoImportResult {
        repo: repo.clone(),
        imported_skills: Vec::new(),
        skipped_skills,
    };
    let mut pending = staging_ops.into_iter();
    while let Some(op) = pending.next() {
        match import_single_staged_skill(
            pool,
            fs,
            repo,
            snapshot,
            central_root,
            &op,
            provenance,
            &mut progress,
            events,
            local,
        )
        .await
        {
            Ok(summary) => completed.imported_skills.push(summary),
            Err(error) => {
                return ImportRun {
                    completed,
                    interruption: Some(ImportInterruption {
                        source_path: op.candidate.source_path,
                        skill_id: op.final_skill_id,
                        error,
                        unstarted: pending.len(),
                    }),
                };
            }
        }
    }
    emit(GitHubImportProgressPhase::Finalizing, &progress);
    ImportRun {
        completed,
        interruption: None,
    }
}
