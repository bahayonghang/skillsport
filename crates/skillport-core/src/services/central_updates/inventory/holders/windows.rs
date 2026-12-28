use super::{HolderArea, HolderEntry, HolderObservation, HolderStatus as Status};
use crate::db::{self, DbPool};
use crate::services::central_operation::{OperationManifest, MANIFEST_VERSION};
use crate::services::central_updates::{
    inventory::{JournalBinding, WriteReference},
    sha256_hex,
    types::normalized_github_source_path,
};
use crate::targets::ActiveTarget;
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
    let skill = db::get_skill_by_id(pool, reference.skill()).await.ok()??;
    if !skill.is_central
        || skill.uid.is_empty()
        || skill.uid != reference.uid()
        || !handles::component(&skill.id)
    {
        return None;
    }
    let mut assignments =
        db::get_skill_repository_assignments_for_skills(pool, std::slice::from_ref(&skill.id))
            .await
            .ok()?;
    let assignment = assignments.remove(&skill.id)?;
    let repo = &assignment.repository;
    if assignment.is_source_unknown
        || repo.is_unknown
        || repo.source_type != "github"
        || repo.id != reference.repository()
        || normalized_github_source_path(&assignment)?.as_str() != reference.source_path()?
        || format!(
            "{}/{}/{}",
            repo.owner.as_ref()?,
            repo.repo.as_ref()?,
            repo.branch.as_ref()?
        ) != reference.repository_key()?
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
    if actual != target {
        return None;
    }
    // idx_fs_db_operations_one_active_skill 保证目标内同一技能最多一笔在途操作。
    let row = db::get_fs_db_operation(pool, id).await.ok()??;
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
}

struct Candidate {
    pid: u32,
    sampled: u64,
    area: HolderArea,
    location: String,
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
        self.check()?;
        let root = directory(&scope.root)?;
        let JournalBinding::Bound(id) = self.reference.journal() else {
            return Err(Status::Expired);
        };
        let marker = child(&root, &scope.marker, Access::Marker)?;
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
        // 文件数远多于目录数。先广度扫描目录，不能让同级大量文件耗尽子目录的时间。
        let mut dirs = std::collections::VecDeque::from([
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
        ]);
        let mut deferred = Vec::new();
        let mut nodes = 2;
        while let Some(dir) = dirs.pop_front() {
            self.check()?;
            self.query(&dir.file, dir.area, || {
                if dir.location.is_empty() {
                    ".".into()
                } else {
                    dir.location.clone()
                }
            })?;
            let mut files = Vec::new();
            while let Some((name, is_dir)) = next_child(&dir.file)? {
                self.check()?;
                nodes += 1;
                if nodes > MAX_NODES || dir.depth == MAX_DEPTH {
                    return Err(Status::Partial);
                }
                if !is_dir {
                    files.push(name);
                    continue;
                }
                if dirs.len() + deferred.len() >= MAX_DIRECTORIES {
                    return Err(Status::Partial);
                }
                if let Some(file) = self.open(&dir.file, &name, Access::Directory)? {
                    dirs.push_back(Directory {
                        file,
                        area: dir.area,
                        location: dir.relative(&name),
                        depth: dir.depth + 1,
                    });
                }
            }
            if !files.is_empty() {
                deferred.push((dir, files));
            }
        }
        for (dir, files) in deferred {
            for name in files {
                self.check()?;
                if let Some(file) = self.open(&dir.file, &name, Access::File)? {
                    self.query(&file, dir.area, || dir.relative(&name))?;
                }
            }
        }
        self.check()
    }

    fn open(&mut self, parent: &File, name: &str, access: Access) -> Result<Option<File>, Status> {
        match child(parent, name, access) {
            Err(Status::Restricted) => {
                self.status = Status::Partial;
                Ok(None)
            }
            result => result.map(Some),
        }
    }

    fn query(
        &mut self,
        file: &File,
        area: HolderArea,
        location: impl Fn() -> String,
    ) -> Result<(), Status> {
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
