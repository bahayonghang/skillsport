//! 只接受原报告的失败引用。先判定是否需要上游，再持同一把目标锁恢复与批量写入。
use super::super::{
    snapshots::{prepare_snapshots_for_repo_refs_collecting_failures, SharedGitHubSnapshots},
    types::{CentralUpdateItemError, GitHubUpdateSource, PreparedSkillUpdate},
    CentralSkillUpdateFailure, CentralUpdateFailurePhase as Phase,
};
use super::*;
use crate::db::{
    self,
    repos::{
        agents_repo, fs_db_operations_repo, installations_repo, update_inventory_repo,
        update_states_repo,
    },
};
use crate::services::{
    central_mutation,
    central_operation::{OperationManifest, OperationPhase, UpdateManifest, MANIFEST_VERSION},
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use CentralUpdatesError::InventoryRefreshRequired as Changed;

pub enum RetryWrites {
    Apply(Vec<WriteReference>),
    ConfirmOverwrite(WriteReference),
}

impl RetryWrites {
    pub fn kind(&self) -> UpdateCenterJobKind {
        match self {
            Self::Apply(_) => UpdateCenterJobKind::Apply,
            Self::ConfirmOverwrite(_) => UpdateCenterJobKind::ForceUpdate,
        }
    }

    fn selected(self, fs: &CentralFs) -> Result<Vec<WriteReference>, CentralUpdatesError> {
        let kind = self.kind();
        let mut items = match self {
            Self::Apply(items) => items,
            Self::ConfirmOverwrite(item) => vec![item],
        };
        let first = items.first().ok_or(Changed)?;
        if items.iter().any(|r| {
            !r.authorized(fs)
                || r.kind() != kind
                || r.refresh_copies() != first.refresh_copies()
                || r.origin().0 != first.origin().0
        }) {
            return Err(Changed);
        }
        // 重试产生新请求，但和先前未处理的项合选仍按同一原始计划。
        items.sort_unstable_by_key(|r| r.origin().1);
        items.dedup_by_key(|r| r.origin().1);
        Ok(items)
    }
}

struct Journal {
    row: db::FsDbOperationRow,
    phase: OperationPhase,
    manifest: UpdateManifest,
}
impl Journal {
    fn committed(&self) -> bool {
        matches!(
            self.phase,
            OperationPhase::DbCommitted | OperationPhase::CopiesPending | OperationPhase::Completed
        )
    }
}

async fn journal(
    pool: &DbPool,
    r: &WriteReference,
) -> Result<Option<Journal>, CentralUpdatesError> {
    let latest = fs_db_operations_repo::latest_skill_operation(pool, r.target(), r.skill()).await?;
    let row = match (r.journal(), latest) {
        (JournalBinding::NotCreated, None) => return Ok(None),
        (JournalBinding::NotCreated, Some(row))
            if matches!(row.phase.as_str(), "completed" | "rolled_back") =>
        {
            return Ok(None)
        }
        (JournalBinding::Bound(id), Some(row)) if id == &row.id => row,
        _ => return Err(Changed),
    };
    let journal = parse_journal(r, row)?;
    if matches!(
        r.action(),
        RecoveryAction::ResumeCopies | RecoveryAction::FinishCleanup
    ) && !journal.committed()
    {
        return Err(Changed);
    }
    Ok(Some(journal))
}

fn parse_journal(
    r: &WriteReference,
    row: db::FsDbOperationRow,
) -> Result<Journal, CentralUpdatesError> {
    if row.target_kind != r.target_kind()
        || row.operation_kind != "central_update"
        || row.manifest_version != MANIFEST_VERSION
        || row.old_fingerprint.as_deref() != r.old_fingerprint()
        || row.new_fingerprint.as_deref() != r.new_fingerprint()
    {
        return Err(Changed);
    }
    let phase: OperationPhase = row.phase.parse().map_err(|_| Changed)?;
    let manifest: OperationManifest =
        serde_json::from_str(&row.manifest_json).map_err(|_| Changed)?;
    manifest.validate(&row.id).map_err(|_| Changed)?;
    let OperationManifest::Update(manifest) = manifest else {
        return Err(Changed);
    };
    Ok(Journal {
        row,
        phase,
        manifest,
    })
}

impl WriteReference {
    pub(super) fn matches_source(&self, assignment: &db::SkillRepositoryAssignment) -> bool {
        let (Some(source), Some(path)) = (self.repo(), self.source_path()) else {
            return false;
        };
        let repo = &assignment.repository;
        !assignment.is_source_unknown
            && !repo.is_unknown
            && repo.source_type == "github"
            && repo.id == self.repository()
            && repo.owner.as_ref() == Some(&source.owner)
            && repo.repo.as_ref() == Some(&source.repo)
            && repo.branch.as_ref() == Some(&source.branch)
            && repo
                .url
                .as_ref()
                .is_none_or(|url| url == &source.normalized_url)
            && super::super::types::normalized_github_source_path(assignment).as_deref()
                == Some(path)
    }

    pub(super) fn owns_directory(&self, root: &Path, actual: &Path) -> bool {
        let Some(dir) = self.directory() else {
            return false;
        };
        let local = self.target_kind() == "local";
        if dir.parent() != Some(root)
            || actual.parent() != Some(root)
            || dir
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            || (local && !dir.is_absolute())
        {
            return false;
        }
        // 只比较受控根下的单个名称。此处不能 canonicalize，重解析点由后续无跟随检查拒绝。
        let matches_id = |path: &Path| {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                return false;
            };
            let id = self.skill();
            name == id
                || (cfg!(windows)
                    && local
                    && !id.contains(['/', '\\', ':', '\0'])
                    && name.trim() == name
                    && id.trim() == id
                    && crate::paths::path_comparison_key(Path::new(name))
                        == crate::paths::path_comparison_key(Path::new(id)))
        };
        matches_id(dir) && (actual == dir || matches_id(actual))
    }
}

async fn owner(
    pool: &DbPool,
    fs: &CentralFs,
    r: &WriteReference,
) -> Result<PreparedSkillUpdate, CentralUpdatesError> {
    let skill = skills_repo::get_skill_by_id(pool, r.skill())
        .await?
        .ok_or(Changed)?;
    let assignment = repositories_repo::get_skill_repository_assignment(pool, r.skill()).await?;
    let source = r.repo().ok_or(Changed)?;
    let path = r.source_path().ok_or(Changed)?;
    let dir = r.directory().ok_or(Changed)?;
    let central = agents_repo::get_agent_by_id(pool, "central")
        .await?
        .ok_or(Changed)?;
    let root = Path::new(&central.global_skills_dir);
    if !r.authorized(fs)
        || !skill.is_central
        || skill.uid != r.uid()
        || r.uid().is_empty()
        || !r.owns_directory(
            root,
            Path::new(skill.canonical_path.as_deref().ok_or(Changed)?),
        )
        || !r.matches_source(&assignment)
    {
        return Err(Changed);
    }
    Ok(PreparedSkillUpdate {
        skill,
        assignment,
        source: Some(GitHubUpdateSource {
            repo: source.clone(),
            source_path: path.to_owned(),
        }),
        target_dir: Some(dir.into()),
        previous_state: None,
        reuse_previous_local_hash: false,
        local_hash: r.old_fingerprint().map(str::to_owned),
        local_content_digest: None,
    })
}

async fn copy_paths(pool: &DbPool, r: &WriteReference) -> Result<Vec<String>, CentralUpdatesError> {
    let mut paths = Vec::new();
    if !r.refresh_copies() {
        return Ok(paths);
    }
    for copy in installations_repo::get_skill_installations(pool, r.skill()).await? {
        if copy.link_type != "copy" {
            continue;
        }
        let target = Path::new(&copy.installed_path);
        let agent = agents_repo::get_agent_by_id(pool, &copy.agent_id)
            .await?
            .ok_or(Changed)?;
        if target.parent() != Some(Path::new(&agent.global_skills_dir))
            || target.file_name().and_then(|n| n.to_str()) != Some(r.skill())
            || target
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            || (r.target_kind() == "local" && !target.is_absolute())
            || copy.agent_id == "central"
            || copy.symlink_target.is_some()
            || r.directory().is_some_and(|d| {
                if cfg!(windows) && r.target_kind() == "local" {
                    crate::paths::path_is_within(d, target)
                        || crate::paths::path_is_within(target, d)
                } else {
                    target.starts_with(d) || d.starts_with(target)
                }
            })
        {
            return Err(Changed);
        }
        if !paths.contains(&copy.installed_path) {
            paths.push(copy.installed_path);
        }
    }
    Ok(paths)
}

async fn inspect(
    pool: &DbPool,
    fs: &CentralFs,
    r: &WriteReference,
    j: Option<&Journal>,
) -> Result<(), CentralUpdatesError> {
    let copies = copy_paths(pool, r).await?;
    fs.preflight_retry(
        r.directory().ok_or(Changed)?,
        r.old_fingerprint().ok_or(Changed)?,
        r.new_fingerprint().ok_or(Changed)?,
        &copies,
        j.map(|j| (&j.manifest, j.phase)),
    )
    .await?;
    if !r.authorized(fs) {
        return Err(Changed);
    }
    Ok(())
}

/// 在插入新记录之前再次核对真实文件和归属，避免把准备阶段变动的内容当成旧快照。
pub(crate) async fn verify_retry_write(
    pool: &DbPool,
    fs: &CentralFs,
    r: &WriteReference,
    manifest: &UpdateManifest,
) -> Result<(), CentralUpdatesError> {
    owner(pool, fs, r).await?;
    if journal(pool, r)
        .await?
        .is_some_and(|j| j.phase != OperationPhase::RolledBack)
    {
        return Err(Changed);
    }
    let copies = copy_paths(pool, r).await?;
    fs.preflight_retry(
        r.directory().ok_or(Changed)?,
        r.old_fingerprint().ok_or(Changed)?,
        r.new_fingerprint().ok_or(Changed)?,
        &copies,
        Some((manifest, OperationPhase::Prepared)),
    )
    .await?;
    if !r.authorized(fs) {
        return Err(Changed);
    }
    Ok(())
}

async fn verify_committed_source(
    pool: &DbPool,
    r: &WriteReference,
) -> Result<(), CentralUpdatesError> {
    let (sha, digest) = repositories_repo::get_skill_repository_provenance(pool, r.skill())
        .await?
        .ok_or(Changed)?;
    if sha.as_deref() != r.version() || digest.as_deref() != r.content_digest() {
        return Err(Changed);
    }
    Ok(())
}

/// 新写入已有自己的操作 ID，不能再按原失败记录查找。每次变更前重读当前记录及现场。
pub(in crate::services::central_updates) async fn verify_retry_operation(
    pool: &DbPool,
    fs: &CentralFs,
    r: &WriteReference,
    manifest: &UpdateManifest,
    phase: OperationPhase,
) -> Result<(), CentralUpdatesError> {
    owner(pool, fs, r).await?;
    let row = fs_db_operations_repo::latest_skill_operation(pool, r.target(), r.skill())
        .await?
        .ok_or(Changed)?;
    let current = parse_journal(r, row)?;
    if current.phase != phase || current.manifest != *manifest {
        return Err(Changed);
    }
    if current.committed() {
        verify_committed_source(pool, r).await?;
    }
    inspect(pool, fs, r, Some(&current)).await
}

async fn prepare_retry(
    pool: &DbPool,
    fs: &CentralFs,
    r: &WriteReference,
    snapshots: &SharedGitHubSnapshots,
    index: usize,
    cancel: &AtomicBool,
) -> Result<Option<writes::Overwrite>, CentralUpdateItemError> {
    let recovery = |error| CentralUpdateItemError::new(Phase::Recovery, error);
    let prepared = owner(pool, fs, r).await.map_err(recovery)?;
    let mut j = journal(pool, r).await.map_err(recovery)?;
    let committed = j.as_ref().is_some_and(Journal::committed);
    let remote = if committed {
        verify_committed_source(pool, r).await.map_err(recovery)?;
        None
    } else {
        let remote = load_remote_skill_content(&prepared, snapshots)
            .map_err(|_| Changed)
            .and_then(|remote| remote.ok_or(Changed))
            .map_err(recovery)?;
        if remote.resolved_commit_sha.as_deref() != r.version()
            || remote.content_digest.as_deref() != r.content_digest()
            || Some(remote.remote_hash.as_str()) != r.new_fingerprint()
        {
            return Err(recovery(Changed));
        }
        Some(remote)
    };
    inspect(pool, fs, r, j.as_ref()).await.map_err(recovery)?;
    if cancel.load(Ordering::SeqCst) {
        return Err(recovery(CentralUpdatesError::BatchCancelled));
    }
    if let Some(j) = &mut j {
        if !j.phase.is_terminal() {
            if committed {
                super::super::core::recover_retry_update(pool, fs, r, &mut j.manifest, j.phase)
                    .await?;
            } else {
                super::super::recover_pending_update_operation(pool, fs, &j.row)
                    .await
                    .map_err(recovery)?;
            }
            let settled = journal(pool, r)
                .await
                .map_err(recovery)?
                .ok_or_else(|| recovery(Changed))?;
            if !settled.phase.is_terminal() || settled.committed() != committed {
                return Err(recovery(Changed));
            }
            inspect(pool, fs, r, Some(&settled))
                .await
                .map_err(recovery)?;
        }
    }
    let prepared = owner(pool, fs, r).await.map_err(recovery)?;
    if let Some(remote) = remote {
        return Ok(Some(writes::Overwrite {
            index,
            prepared,
            remote,
        }));
    }
    record_installation(pool, r, prepared)
        .await
        .map_err(|error| CentralUpdateItemError::new(Phase::ResultFinalization, error))?;
    Ok(None)
}

async fn record_installation(
    pool: &DbPool,
    r: &WriteReference,
    prepared: PreparedSkillUpdate,
) -> Result<(), CentralUpdatesError> {
    let source = prepared.source.ok_or(Changed)?;
    let installed = r.new_fingerprint().ok_or(Changed)?;
    let previous = update_states_repo::get_skill_update_states_for_skills(
        pool,
        std::slice::from_ref(&prepared.skill.id),
    )
    .await?
    .pop();
    let now = Utc::now().to_rfc3339();
    if let Some(mut state) = previous {
        // 只更新已安装的基线；同一来源后来查出的第三个版本仍待处理。
        if state.source_type == "github"
            && state.source_url.as_ref() == Some(&source.repo.normalized_url)
            && state.ref_name.as_ref() == Some(&source.repo.branch)
            && state.source_path.as_ref() == Some(&source.source_path)
        {
            if state.last_remote_hash.as_deref() == Some(installed) {
                return Ok(());
            }
            if state
                .latest_remote_hash
                .as_deref()
                .is_some_and(|latest| Some(latest) != r.old_fingerprint() && latest != installed)
            {
                state.last_remote_hash = Some(installed.to_owned());
                state.last_updated_at = Some(now);
                state.status = SkillUpdateStatus::UpdateAvailable;
                update_states_repo::upsert_skill_update_state(pool, &state).await?;
                return Ok(());
            }
        }
    }
    update_states_repo::upsert_skill_update_state(
        pool,
        &db::SkillUpdateState {
            skill_id: prepared.skill.id,
            source_type: "github".into(),
            source_url: Some(source.repo.normalized_url),
            ref_name: Some(source.repo.branch),
            source_path: Some(source.source_path),
            last_remote_hash: Some(installed.to_owned()),
            latest_remote_hash: Some(installed.to_owned()),
            last_checked_at: Some(now.clone()),
            last_updated_at: Some(now),
            status: SkillUpdateStatus::UpToDate,
            error: None,
        },
    )
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn retry_writes(
    pool: &DbPool,
    fs: &CentralFs,
    job_id: &str,
    cancel: &AtomicBool,
    auth: Option<&str>,
    client: &reqwest::Client,
    cache: &CentralUpdateSnapshotCache,
    policy: SnapshotCachePolicy,
    selection: RetryWrites,
    sink: Option<UpdateCenterProgressSink>,
) -> Result<ForceSkillUpdateResult, CentralUpdatesError> {
    let kind = selection.kind();
    let items = selection.selected(fs)?;
    let step = if kind == UpdateCenterJobKind::Apply {
        "update"
    } else {
        "force_update"
    };
    let copies = items[0].refresh_copies();
    let tracker = UpdateCenterProgressTracker::new(job_id, kind, 3, items.len(), sink);
    tracker.emit_started();
    let mut repos = Vec::new();
    for r in &items {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        match journal(pool, r).await {
            Ok(Some(j)) if j.committed() => continue,
            Err(Changed) => continue,
            Err(error) => return Err(error),
            _ => repos.push(r.repo().ok_or(Changed)?.clone()),
        }
    }
    let (snapshots, fetch_failures) = if repos.is_empty() {
        (HashMap::new(), Vec::new())
    } else {
        tracker.start_step(UpdateCenterJobPhase::DownloadingSnapshots, None);
        let round = prepare_snapshots_for_repo_refs_collecting_failures(
            client,
            auth,
            &repos,
            cache,
            policy,
            Some(tracker.snapshot_reporter()),
        )
        .await?;
        (round.snapshots, round.failures)
    };
    let guard = central_mutation::acquire_target_mutation_guard_by_id(
        fs.target_id(),
        fs.target_kind_value(),
        "retry Central updates",
        central_mutation::DEFAULT_CENTRAL_MUTATION_TIMEOUT,
    )
    .await
    .map_err(|e| CentralUpdatesError::CentralMutation(e.to_string()))?;
    let mut request = reference::WriteRequest::new(fs, kind, copies);
    let mut result = ForceSkillUpdateResult::default();
    let mut pending = Vec::new();
    tracker.start_step(UpdateCenterJobPhase::UpdatingSkills, None);
    for (index, r) in items.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            result.cancelled = true;
            break;
        }
        if let Some(failure) = fetch_failures.iter().find(|f| Some(&f.repo) == r.repo()) {
            if !journal(pool, r)
                .await
                .is_ok_and(|j| j.is_some_and(|j| j.committed()))
            {
                let mut diagnostic = SkillUpdateApplyFailure::source(step, r.skill().to_owned());
                diagnostic.error_code = Some(failure.error.stable_error_code());
                diagnostic.error_category =
                    Some(failure.error.snapshot_diagnostic_category().to_owned());
                diagnostic.reference = Some(request.reissue(index, r, r.action()));
                result.failed.push(ForceSkillUpdateFailure::new(
                    diagnostic,
                    Some(r.repository().into()),
                    r.source_path().map(str::to_owned),
                ));
                tracker.record_outcome(0, 1, 0, Some(r.skill()));
                continue;
            }
        }
        match prepare_retry(pool, fs, r, &snapshots, index, cancel).await {
            Ok(Some(plan)) => pending.push(plan),
            Ok(None) => {
                tracker.record_outcome(1, 0, 0, Some(r.skill()));
                result.completed.push(r.skill().into());
            }
            Err(error) if matches!(error.error(), CentralUpdatesError::BatchCancelled) => {
                result.cancelled = true;
                break;
            }
            Err(error) => {
                tracker.record_outcome(0, 1, 0, Some(r.skill()));
                let action = match (error.phase, error.error()) {
                    (_, Changed) => RecoveryAction::Recheck,
                    (Phase::CopyRefresh, _) => RecoveryAction::ResumeCopies,
                    (Phase::ResultFinalization, _) => RecoveryAction::FinishCleanup,
                    (_, CentralUpdatesError::Io { .. }) => RecoveryAction::Recover,
                    _ => RecoveryAction::Recheck,
                };
                let mut diagnostic = SkillUpdateApplyFailure::from_central_update(
                    CentralSkillUpdateFailure::from_item_error(r.skill().into(), &error),
                );
                diagnostic.step = step.into();
                diagnostic.reference = Some(request.reissue(index, r, action));
                result.failed.push(ForceSkillUpdateFailure::new(
                    diagnostic,
                    Some(r.repository().into()),
                    r.source_path().map(str::to_owned),
                ));
            }
        }
    }
    request.retry = Some((&guard, &items));
    writes::overwrite(
        pool,
        fs,
        cancel,
        &request,
        step,
        pending,
        copies,
        &tracker,
        &mut result,
    )
    .await;
    tracker.start_step(UpdateCenterJobPhase::PruningInventory, None);
    result
        .failed
        .sort_by_key(|f| f.diagnostic.reference.as_ref().expect("retry item").index());
    for failure in &result.failed {
        let reference = failure.diagnostic.reference.as_ref().expect("retry item");
        items[reference.index()].revoke();
    }
    let order = items
        .iter()
        .enumerate()
        .map(|(i, r)| (r.skill(), i))
        .collect::<HashMap<_, _>>();
    result
        .overwritten
        .sort_by_key(|s| order[s.skill_id.as_str()]);
    for skill in result
        .overwritten
        .iter()
        .map(|s| &s.skill_id)
        .chain(&result.completed)
    {
        let r = &items[order[skill.as_str()]];
        if let Err(error) = update_inventory_repo::prune_completed_update(
            pool,
            r.skill(),
            r.repository(),
            r.source_path().ok_or(Changed)?,
            &r.repo().ok_or(Changed)?.branch,
            r.old_fingerprint().ok_or(Changed)?,
            r.new_fingerprint().ok_or(Changed)?,
        )
        .await
        {
            writes::batch_error(
                &mut result.remainder,
                step,
                Phase::ResultFinalization,
                error.into(),
            );
        }
        r.revoke();
    }
    tracker.settle(result.summary(), &mut result.remainder);
    Ok(result)
}
