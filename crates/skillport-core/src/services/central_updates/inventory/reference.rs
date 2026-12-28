//! 失败引用只属于当前进程的原请求。不能从展示标识、进度 ID 或日志构造。
use super::super::{types::RemoteSkillContent, CentralFs, PreparedSkillUpdate};
use super::{CommitState, UpdateCenterJobKind};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    Recheck,
    Retry,
    Reconfirm,
    Preview,
    Recover,
    ResumeCopies,
    FinishCleanup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalBinding {
    NotCreated,
    Bound(String),
    Unknown,
}

// 目标代次由桌面模型在提交前绑定；非桌面调用不借用其他任务的会话。
tokio::task_local! { static TARGET_EPOCH: u64; }

#[derive(Clone)]
pub struct WriteReference(Arc<Attempt>);
struct Attempt {
    active: AtomicBool,
    holder_area: Option<super::HolderArea>,
    target: String,
    target_kind: &'static str,
    epoch: Option<u64>,
    request: uuid::Uuid,
    index: usize,
    origin: (uuid::Uuid, usize),
    kind: UpdateCenterJobKind,
    skill: String,
    uid: String,
    repository: String,
    source_path: Option<String>,
    repo_key: Option<String>,
    repo: Option<crate::services::github_import::GitHubRepoRef>,
    directory: Option<std::path::PathBuf>,
    old: Option<String>,
    version: Option<String>,
    fingerprint: Option<String>,
    digest: Option<String>,
    refresh_copies: bool,
    journal: JournalBinding,
    action: RecoveryAction,
}
impl std::fmt::Debug for WriteReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WriteReference(..)")
    }
}

pub(crate) struct PlannedVersion {
    pub(super) old: String,
    pub(super) version: Option<String>,
    pub(super) fingerprint: String,
    pub(super) digest: Option<String>,
}
impl From<&RemoteSkillContent> for PlannedVersion {
    fn from(remote: &RemoteSkillContent) -> Self {
        Self {
            old: remote.local_hash.clone(),
            version: remote.resolved_commit_sha.clone(),
            fingerprint: remote.remote_hash.clone(),
            digest: remote.content_digest.clone(),
        }
    }
}

impl WriteReference {
    /// 仅供桌面挂载测试。没有版本快照、日志绑定或写入权限。
    #[cfg(feature = "test-support")]
    pub fn display_fixture(
        epoch: u64,
        kind: UpdateCenterJobKind,
        skill: &crate::services::central_skills::SkillWithLinks,
    ) -> Self {
        let repository = skill.repository.as_ref().unwrap();
        let repo_key = match (&repository.owner, &repository.repo, &repository.branch) {
            (Some(owner), Some(repo), Some(branch)) => Some(format!("{owner}/{repo}/{branch}")),
            _ => None,
        };
        Self(Arc::new(Attempt {
            active: AtomicBool::new(true),
            holder_area: None,
            target: crate::targets::LOCAL_TARGET_ID.into(),
            target_kind: "local",
            epoch: Some(epoch),
            request: uuid::Uuid::new_v4(),
            index: 0,
            origin: (uuid::Uuid::nil(), 0),
            kind,
            skill: skill.id.clone(),
            uid: skill.uid.clone(),
            repository: repository.id.clone(),
            source_path: skill.source_path.clone(),
            repo_key,
            repo: None,
            directory: None,
            old: None,
            version: None,
            fingerprint: None,
            digest: None,
            refresh_copies: false,
            journal: JournalBinding::Unknown,
            action: RecoveryAction::Recheck,
        }))
    }

    pub async fn for_target_epoch<T>(epoch: u64, task: impl std::future::Future<Output = T>) -> T {
        TARGET_EPOCH.scope(epoch, task).await
    }
    pub fn revoke(&self) {
        self.0.active.store(false, Ordering::Release)
    }
    pub fn is_current(&self, target: &str, epoch: u64) -> bool {
        self.0.active.load(Ordering::Acquire)
            && self.0.target == target
            && self.0.epoch == Some(epoch)
    }
    /// 展示凭据或非目录交换错误不能触发系统查询。原请求被撤销时同步失效。
    pub fn can_inspect_holders(&self, epoch: u64) -> bool {
        cfg!(windows)
            && self.0.holder_area.is_some()
            && self.is_current(crate::targets::LOCAL_TARGET_ID, epoch)
            && self.target_kind() == "local"
            && matches!(self.journal(), JournalBinding::Bound(_))
    }
    #[cfg(windows)]
    pub(super) fn holder_area(&self) -> Option<super::HolderArea> {
        self.0.holder_area
    }
    pub fn target(&self) -> &str {
        &self.0.target
    }
    pub fn target_kind(&self) -> &str {
        self.0.target_kind
    }
    pub fn epoch(&self) -> Option<u64> {
        self.0.epoch
    }
    pub fn request(&self) -> uuid::Uuid {
        self.0.request
    }
    pub fn index(&self) -> usize {
        self.0.index
    }
    pub(super) fn origin(&self) -> (uuid::Uuid, usize) {
        self.0.origin
    }
    pub fn kind(&self) -> UpdateCenterJobKind {
        self.0.kind
    }
    pub fn skill(&self) -> &str {
        &self.0.skill
    }
    pub fn uid(&self) -> &str {
        &self.0.uid
    }
    pub fn repository(&self) -> &str {
        &self.0.repository
    }
    pub fn source_path(&self) -> Option<&str> {
        self.0.source_path.as_deref()
    }
    pub fn repository_key(&self) -> Option<&str> {
        self.0.repo_key.as_deref()
    }
    pub fn old_fingerprint(&self) -> Option<&str> {
        self.0.old.as_deref()
    }
    pub fn version(&self) -> Option<&str> {
        self.0.version.as_deref()
    }
    pub fn new_fingerprint(&self) -> Option<&str> {
        self.0.fingerprint.as_deref()
    }
    pub fn content_digest(&self) -> Option<&str> {
        self.0.digest.as_deref()
    }
    pub fn refresh_copies(&self) -> bool {
        self.0.refresh_copies
    }
    pub fn journal(&self) -> &JournalBinding {
        &self.0.journal
    }
    pub fn can_retry(&self) -> bool {
        matches!(
            self.kind(),
            UpdateCenterJobKind::Apply | UpdateCenterJobKind::ForceUpdate
        ) && !matches!(
            self.action(),
            RecoveryAction::Recheck | RecoveryAction::Preview
        ) && self.0.epoch.is_some()
            && !self.uid().is_empty()
            && !self.repository().is_empty()
            && self.source_path().is_some()
            && self.0.directory.is_some()
            && self.0.repo.is_some()
            && self.0.old.is_some()
            && self.0.fingerprint.is_some()
            && self.0.digest.is_some()
            && self
                .0
                .version
                .as_deref()
                .is_some_and(|sha| crate::services::github_import::validate_commit_sha(sha).is_ok())
            && !matches!(self.journal(), JournalBinding::Unknown)
    }
    pub(super) fn authorized(&self, fs: &CentralFs) -> bool {
        self.can_retry()
            && self.target_kind() == fs.target_kind()
            && TARGET_EPOCH
                .try_with(|epoch| self.is_current(fs.target_id(), *epoch))
                .unwrap_or(false)
    }
    pub(super) fn repo(&self) -> Option<&crate::services::github_import::GitHubRepoRef> {
        self.0.repo.as_ref()
    }
    pub(super) fn directory(&self) -> Option<&std::path::Path> {
        self.0.directory.as_deref()
    }
    pub fn action(&self) -> RecoveryAction {
        if self.0.active.load(Ordering::Acquire) {
            self.0.action
        } else {
            RecoveryAction::Recheck
        }
    }
}

pub(crate) struct WriteRequest<'a> {
    pub(super) retry: Option<(
        &'a crate::services::central_mutation::CentralMutationGuard,
        &'a [WriteReference],
    )>,
    fs: &'a CentralFs,
    request: uuid::Uuid,
    kind: UpdateCenterJobKind,
    refresh_copies: bool,
}
impl<'a> WriteRequest<'a> {
    pub(crate) fn new(fs: &'a CentralFs, kind: UpdateCenterJobKind, refresh_copies: bool) -> Self {
        Self {
            fs,
            kind,
            retry: None,
            refresh_copies,
            request: uuid::Uuid::new_v4(),
        }
    }
    /// 只更换这次尝试的身份，不用当前文件或来源重建旧授权。
    pub(super) fn reissue(
        &self,
        index: usize,
        original: &WriteReference,
        action: RecoveryAction,
    ) -> WriteReference {
        let r = &original.0;
        WriteReference(Arc::new(Attempt {
            active: AtomicBool::new(original.authorized(self.fs)),
            // 来源或恢复校验失败不是新一次目录交换，不能继承上次的占用查询权限。
            holder_area: None,
            request: self.request,
            index,
            action,
            origin: r.origin,
            kind: r.kind,
            target: r.target.clone(),
            target_kind: r.target_kind,
            epoch: r.epoch,
            skill: r.skill.clone(),
            uid: r.uid.clone(),
            repository: r.repository.clone(),
            source_path: r.source_path.clone(),
            repo_key: r.repo_key.clone(),
            repo: r.repo.clone(),
            directory: r.directory.clone(),
            old: r.old.clone(),
            version: r.version.clone(),
            fingerprint: r.fingerprint.clone(),
            digest: r.digest.clone(),
            refresh_copies: r.refresh_copies,
            journal: r.journal.clone(),
        }))
    }

    pub(crate) fn bind(
        &self,
        index: usize,
        prepared: &PreparedSkillUpdate,
        version: Option<PlannedVersion>,
        journal: JournalBinding,
        diagnostic: &super::SkillUpdateApplyFailure,
    ) -> WriteReference {
        let (old, version, fingerprint, digest) = match version {
            Some(v) => (Some(v.old), v.version, Some(v.fingerprint), v.digest),
            None => (
                prepared
                    .local_hash
                    .clone()
                    .or_else(|| prepared.previous_state.as_ref()?.last_remote_hash.clone()),
                None,
                None,
                None,
            ),
        };
        let source_path = prepared
            .source
            .as_ref()
            .map(|source| source.source_path.clone());
        let repo_key = prepared
            .source
            .as_ref()
            .map(|source| super::super::repo_cache_key(&source.repo));
        let complete = old.is_some()
            && version.as_deref().is_some_and(|sha| {
                crate::services::github_import::validate_commit_sha(sha).is_ok()
            })
            && fingerprint.is_some()
            && digest.is_some()
            && source_path.is_some()
            && !prepared.skill.uid.is_empty()
            && !prepared.assignment.repository.id.is_empty()
            && !matches!(journal, JournalBinding::Unknown);
        let action = match (self.kind, diagnostic.phase.as_deref(), diagnostic.commit) {
            (UpdateCenterJobKind::ForceMirror, ..) => RecoveryAction::Preview,
            _ if diagnostic.error_code.as_deref()
                == Some("central_updates.inventory_refresh_required") =>
            {
                RecoveryAction::Recheck
            }
            (_, Some("recovery" | "restore_backup"), _) | (_, _, Some(CommitState::Unknown)) => {
                RecoveryAction::Recover
            }
            (_, Some("swap"), _) => RecoveryAction::Recover,
            (_, Some("install_new" | "backup_rename"), _) if !diagnostic.old_version_verified => {
                RecoveryAction::Recover
            }
            (_, Some("fingerprint"), _) => RecoveryAction::Recheck,
            _ if !complete => RecoveryAction::Recheck,
            (_, Some("copy_refresh"), Some(CommitState::Committed)) => RecoveryAction::ResumeCopies,
            (_, Some("result_finalization"), Some(CommitState::Committed)) => {
                RecoveryAction::FinishCleanup
            }
            (UpdateCenterJobKind::Apply, _, Some(CommitState::NotCommitted)) => {
                RecoveryAction::Retry
            }
            (UpdateCenterJobKind::ForceUpdate, _, Some(CommitState::NotCommitted)) => {
                RecoveryAction::Reconfirm
            }
            _ => RecoveryAction::Recheck,
        };
        WriteReference(Arc::new(Attempt {
            active: AtomicBool::new(true),
            holder_area: match diagnostic.phase.as_deref() {
                Some("backup_rename" | "install_new") => Some(super::HolderArea::Current),
                Some("restore_backup") => Some(super::HolderArea::Backup),
                _ => None,
            },
            target: self.fs.target_id().to_owned(),
            target_kind: self.fs.target_kind(),
            epoch: TARGET_EPOCH.try_with(|value| *value).ok(),
            request: self.request,
            index,
            kind: self.kind,
            origin: self
                .retry
                .map_or((self.request, index), |(_, items)| items[index].origin()),
            skill: prepared.skill.id.clone(),
            uid: prepared.skill.uid.clone(),
            repository: prepared.assignment.repository.id.clone(),
            source_path,
            repo_key,
            repo: prepared.source.as_ref().map(|source| source.repo.clone()),
            directory: prepared.target_dir.clone(),
            old,
            version,
            fingerprint,
            digest,
            refresh_copies: self.refresh_copies,
            journal,
            action,
        }))
    }
}
