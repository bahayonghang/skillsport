use super::{HolderArea, HolderEntry, HolderObservation, HolderStatus as Status};
use crate::db::{
    repos::{fs_db_operations_repo, repositories_repo, skills_repo},
    DbPool,
};
use crate::services::central_operation::{OperationManifest, MANIFEST_VERSION};
use crate::services::central_updates::{
    content_digest_of,
    inventory::{JournalBinding, WriteReference},
    sha256_hex,
    types::normalized_github_source_path,
};
use crate::targets::ActiveTarget;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

mod handles;
use handles::{child, directory, holders, next_child, Access};

const MAX_ITEMS: usize = 12;
const MAX_DIRECTORIES: usize = 128;
const MAX_NODES: usize = 4096;
const MAX_DEPTH: usize = 32;
const MAX_PROOF_BYTES: usize = 64 * 1024 * 1024;
const BUDGET: Duration = Duration::from_secs(3);

#[derive(PartialEq, Eq)]
struct Scope {
    root: PathBuf,
    marker: String,
    original: String,
    staging: String,
    area: HolderArea,
}

/// 路径只从当前库根、技能 ID 和原操作 ID 派生。不采纳日志中提供的自由路径。
async fn resolve(pool: &DbPool, reference: &WriteReference) -> Option<Scope> {
    let JournalBinding::Bound(id) = reference.journal() else {
        return None;
    };
    let skill = skills_repo::get_skill_by_id(pool, reference.skill())
        .await
        .ok()??;
    if !skill.is_central
        || skill.uid.is_empty()
        || skill.uid != reference.uid()
        || !handles::component(&skill.id)
    {
        return None;
    }
    let mut assignments = repositories_repo::get_skill_repository_assignments_for_skills(
        pool,
        std::slice::from_ref(&skill.id),
    )
    .await
    .ok()?;
    let assignment = assignments.remove(&skill.id)?;
    let repo = &assignment.repository;
    let source = reference.repo()?;
    if assignment.is_source_unknown
        || repo.is_unknown
        || repo.source_type != "github"
        || repo.id != reference.repository()
        || normalized_github_source_path(&assignment)?.as_str() != reference.source_path()?
        || repo.owner.as_ref() != Some(&source.owner)
        || repo.repo.as_ref() != Some(&source.repo)
        || repo.branch.as_ref() != Some(&source.branch)
        || repo
            .url
            .as_ref()
            .is_some_and(|url| url != &source.normalized_url)
    {
        return None;
    }
    let root = crate::services::github_import::central_skills_root(pool)
        .await
        .ok()?;
    let target = root.join(&skill.id);
    let actual = skill
        .canonical_path
        .as_deref()
        .map(Path::new)
        .or_else(|| Path::new(&skill.file_path).parent())?;
    if actual != target || reference.directory()? != target {
        return None;
    }
    // idx_fs_db_operations_one_active_skill 保证目标内同一技能最多一笔在途操作。
    let row = fs_db_operations_repo::get_fs_db_operation(pool, id)
        .await
        .ok()??;
    if row.target_id != reference.target()
        || row.target_kind != "local"
        || row.skill_id != skill.id
        || row.phase != "fs_staged"
        || row.completed_at.is_some()
        || row.operation_kind != "central_update"
    {
        return None;
    }
    let manifest: OperationManifest = serde_json::from_str(&row.manifest_json).ok()?;
    manifest.validate(id).ok()?;
    let OperationManifest::Update(manifest) = manifest else {
        return None;
    };
    if row.manifest_version != MANIFEST_VERSION
        || !manifest.had_target
        || Path::new(&manifest.target) != target
        || manifest.old_fingerprint.as_deref()? != reference.old_fingerprint()?
        || manifest.new_fingerprint != reference.new_fingerprint()?
        || row.old_fingerprint != manifest.old_fingerprint
        || row.new_fingerprint.as_ref()? != &manifest.new_fingerprint
    {
        return None;
    }
    let digest = sha256_hex(manifest.target.as_bytes());
    let sibling = |role| format!(".skillport-{role}-{id}-{}", &digest[..16]);
    let marker = sibling("operation-marker");
    let backup = sibling("update-backup");
    let staging = sibling("update-staging");
    if root.join(&marker) != Path::new(&manifest.marker)
        || root.join(&staging) != Path::new(&manifest.staging)
        || root.join(&backup) != Path::new(&manifest.backup)
    {
        return None;
    }
    let area = reference.holder_area()?;
    let original = if area == HolderArea::Backup {
        backup
    } else {
        skill.id
    };
    Some(Scope {
        root,
        marker,
        original,
        staging,
        area,
    })
}

pub(crate) async fn observe_holders(
    pool: &DbPool,
    target: &ActiveTarget,
    epoch: u64,
    reference: &WriteReference,
    cancel: Arc<AtomicBool>,
) -> HolderObservation {
    if !matches!(target, ActiveTarget::Local) || !reference.can_inspect_holders(epoch) {
        return Status::Expired.into();
    }
    if cancel.load(Ordering::Acquire) {
        return Status::Cancelled.into();
    }
    let Some(scope) = resolve(pool, reference).await else {
        return Status::Expired.into();
    };
    let token = reference.clone();
    let stop = cancel.clone();
    let deadline = Instant::now() + BUDGET;
    #[cfg(test)]
    let probes = super::PROBE_COUNT.try_with(Arc::clone).ok();
    let result = crate::fs_util::run_blocking_fs_with(
        "update holder observation",
        move || {
            let mut scan = Scan {
                deadline,
                stop: &stop,
                reference: &token,
                epoch,
                candidates: Vec::new(),
                status: Status::Complete,
                #[cfg(test)]
                probes,
            };
            match scan.run(&scope) {
                Ok(()) => (),
                Err(status @ (Status::TimedOut | Status::Partial)) => scan.status = status,
                Err(status) => return Err(status),
            }
            Ok((scope, scan.finish()?))
        },
        |_, _| Status::Partial,
    );
    // 软时限到达后，给已找到的持有者留出核验时间；最外层还限制数据库等待。
    let Ok(result) = tokio::time::timeout(BUDGET + Duration::from_millis(500), result).await else {
        return Status::TimedOut.into();
    };
    let (scope, observation) = match result {
        Ok(pair) => pair,
        Err(status) => return status.into(),
    };
    if cancel.load(Ordering::Acquire) {
        return Status::Cancelled.into();
    }
    if !reference.can_inspect_holders(epoch)
        || resolve(pool, reference).await.as_ref() != Some(&scope)
    {
        return Status::Expired.into();
    }
    observation
}

struct Scan<'a> {
    deadline: Instant,
    stop: &'a AtomicBool,
    reference: &'a WriteReference,
    epoch: u64,
    candidates: Vec<Candidate>,
    status: Status,
    #[cfg(test)]
    probes: Option<Arc<std::sync::atomic::AtomicUsize>>,
}

struct Candidate {
    pid: u32,
    sampled: u64,
    area: HolderArea,
    location: String,
}

struct VerifiedTrees {
    dirs: Vec<Directory>,
    files: Vec<(usize, String, File)>,
}

struct Directory {
    file: File,
    area: HolderArea,
    location: String,
    depth: usize,
}

impl Directory {
    fn relative(&self, name: &str) -> String {
        if self.location.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{name}", self.location)
        }
    }
}

impl Scan<'_> {
    fn check(&self) -> Result<(), Status> {
        if self.stop.load(Ordering::Acquire) {
            return Err(Status::Cancelled);
        }
        if !self.reference.can_inspect_holders(self.epoch) {
            return Err(Status::Expired);
        }
        if Instant::now() >= self.deadline {
            return Err(Status::TimedOut);
        }
        Ok(())
    }

    fn run(&mut self, scope: &Scope) -> Result<(), Status> {
        // 两棵树全部核验后才允许查询 PID，且只查询核验时留下的同一批句柄。
        let VerifiedTrees { dirs, files } = self.verify(scope)?;
        for dir in &dirs {
            self.query(&dir.file, dir.area, || {
                if dir.location.is_empty() {
                    ".".into()
                } else {
                    dir.location.clone()
                }
            })?;
        }
        for (parent, name, file) in files {
            let dir = &dirs[parent];
            self.query(&file, dir.area, || dir.relative(&name))?;
        }
        self.check()
    }

    fn verify(&self, scope: &Scope) -> Result<VerifiedTrees, Status> {
        self.check()?;
        let root = directory(&scope.root)?;
        let JournalBinding::Bound(id) = self.reference.journal() else {
            return Err(Status::Expired);
        };
        let marker = child(&root, &scope.marker, Access::Contents)?;
        let mut value = Vec::with_capacity(id.len() + 1);
        marker
            .take((id.len() + 1) as u64)
            .read_to_end(&mut value)
            .map_err(|_| Status::Restricted)?;
        if value != id.as_bytes() {
            return Err(Status::Expired);
        }
        let original = child(&root, &scope.original, Access::Directory)?;
        let staging = child(&root, &scope.staging, Access::Directory)?;
        let mut dirs = vec![
            Directory {
                file: original,
                area: scope.area,
                location: String::new(),
                depth: 0,
            },
            Directory {
                file: staging,
                area: HolderArea::Staging,
                location: String::new(),
                depth: 0,
            },
        ];
        let mut files = Vec::new();
        let mut old = Vec::new();
        let mut new = Vec::new();
        let mut remaining = MAX_PROOF_BYTES;
        let mut buffer = [0; 32 * 1024];
        let mut parent = 0;
        while parent < dirs.len() {
            self.check()?;
            while let Some((name, is_dir)) = next_child(&dirs[parent].file)? {
                self.check()?;
                let dir = &dirs[parent];
                if dirs.len() + files.len() >= MAX_NODES || dir.depth == MAX_DEPTH {
                    return Err(Status::Partial);
                }
                if is_dir {
                    if dirs.len() >= MAX_DIRECTORIES {
                        return Err(Status::Partial);
                    }
                    dirs.push(Directory {
                        file: child(&dir.file, &name, Access::Directory)?,
                        area: dir.area,
                        location: dir.relative(&name),
                        depth: dir.depth + 1,
                    });
                    continue;
                }
                // 与更新清单一致，空目录不参与指纹，但仍保留目录句柄供查询。
                let mut file = child(&dir.file, &name, Access::Contents)?;
                let mut hash = Sha256::new();
                loop {
                    self.check()?;
                    let limit = buffer.len().min(remaining + 1);
                    let n = file
                        .read(&mut buffer[..limit])
                        .map_err(|_| Status::Restricted)?;
                    if n == 0 {
                        break;
                    }
                    remaining = remaining.checked_sub(n).ok_or(Status::Partial)?;
                    hash.update(&buffer[..n]);
                }
                let entries = if dir.area == HolderArea::Staging {
                    &mut new
                } else {
                    &mut old
                };
                entries.push((
                    dir.relative(&name),
                    crate::hashing::encode_lower_hex(&hash.finalize()),
                ));
                files.push((parent, name, file));
            }
            parent += 1;
        }
        if content_digest_of(old) != self.reference.old_fingerprint().ok_or(Status::Expired)?
            || content_digest_of(new) != self.reference.new_fingerprint().ok_or(Status::Expired)?
        {
            return Err(Status::Expired);
        }
        Ok(VerifiedTrees { dirs, files })
    }

    fn query(
        &mut self,
        file: &File,
        area: HolderArea,
        location: impl Fn() -> String,
    ) -> Result<(), Status> {
        self.check()?;
        #[cfg(test)]
        if let Some(count) = &self.probes {
            count.fetch_add(1, Ordering::Relaxed);
        }
        holders(file, |pid, sampled| {
            if self.candidates.len() == MAX_ITEMS {
                return Err(Status::Partial);
            }
            self.candidates.push(Candidate {
                pid,
                sampled,
                area,
                location: location(),
            });
            Ok(())
        })
    }

    fn finish(self) -> Result<HolderObservation, Status> {
        // 遍历可能花费数秒；直到结束才用原采样时刻核验 PID，已退出或复用则不展示。
        let mut observation: HolderObservation = self.status.into();
        let mut restricted = false;
        for item in self.candidates {
            if self.stop.load(Ordering::Acquire) {
                return Err(Status::Cancelled);
            }
            match handles::program(item.pid, item.sampled) {
                Ok(Some(program)) => observation.entries.push(HolderEntry {
                    program,
                    pid: item.pid,
                    area: item.area,
                    location: item.location,
                }),
                Ok(None) => (),
                Err(Status::Restricted) => restricted = true,
                Err(status) => return Err(status),
            }
        }
        if restricted {
            observation.status = if observation.entries.is_empty() {
                Status::Restricted
            } else {
                Status::Partial
            };
        }
        Ok(observation)
    }
}
