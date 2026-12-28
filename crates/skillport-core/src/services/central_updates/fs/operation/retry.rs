//! 重试的只读预检：在恢复有机会修改任何一个目录之前核对整组证据。
use super::*;
use crate::services::central_operation::OperationPhase::*;
use crate::services::central_updates::error::CentralUpdatesError::InventoryRefreshRequired as Changed;

impl CentralFs {
    pub(super) fn operation_paths(
        &self,
        parent: &str,
        target: &str,
        operation_id: &str,
    ) -> [String; 3] {
        let token = short_digest(target);
        let separator = if matches!(self, Self::Local) {
            std::path::MAIN_SEPARATOR
        } else {
            '/'
        };
        ["update-staging", "update-backup", "operation-marker"]
            .map(|role| format!("{parent}{separator}.skillport-{role}-{operation_id}-{token}"))
    }

    pub(crate) async fn preflight_retry(
        &self,
        target: &Path,
        old: &str,
        new: &str,
        copies: &[String],
        journal: Option<(&UpdateManifest, OperationPhase)>,
    ) -> Result<(), CentralUpdatesError> {
        let mut paths = vec![target.to_path_buf()];
        let mut marker = None;
        let mut phase = RolledBack;
        if let Some((m, p)) = journal {
            phase = p;
            let expected = match self {
                Self::Local => target.to_string_lossy().into_owned(),
                Self::Remote(_) => posix_path(target),
            };
            let parent = match self {
                Self::Local => target.parent().and_then(Path::to_str),
                Self::Remote(_) => expected.rsplit_once('/').map(|(parent, _)| parent),
            }
            .ok_or(Changed)?;
            let [staging, backup, mark] = self.operation_paths(parent, &expected, &m.operation_id);
            if m.target != expected
                || m.backup != backup
                || m.staging != staging
                || m.marker != mark
                || !m.had_target
                || m.old_fingerprint.as_deref() != Some(old)
                || m.new_fingerprint != new
                || m.copies.len() != copies.len()
                || m.copies
                    .iter()
                    .zip(copies)
                    .any(|(c, path)| c.target != *path)
            {
                return Err(Changed);
            }
            paths.extend([PathBuf::from(backup), PathBuf::from(staging)]);
            marker = Some((mark, m.operation_id.clone()));
        }
        let copy_start = paths.len();
        paths.extend(copies.iter().map(PathBuf::from));
        let (hashes, marked) = self.retry_evidence(paths, marker).await?;
        let committed = matches!(phase, DbCommitted | CopiesPending | Completed);
        let target = hashes[0].as_deref();
        let backup = journal.and_then(|_| hashes[1].as_deref());
        let staged = journal.and_then(|_| hashes[2].as_deref());
        if (phase.is_terminal() && (marked || backup.is_some() || staged.is_some()))
            || (!marked
                && (backup.is_some() || staged.is_some() || matches!(phase, FsStaged | FsSwapped)))
            || (phase == FsStaged && staged.is_none() && (backup.is_none() || target.is_none()))
            || (phase == FsSwapped && (backup.is_none() || target != Some(new) || staged.is_some()))
            || backup.is_some_and(|b| b != old)
            || staged.is_some_and(|s| s != new)
        {
            return Err(Changed);
        }
        if committed {
            if target != Some(new) || staged.is_some() {
                return Err(Changed);
            }
        } else if backup.is_some() {
            if phase == Prepared
                || target.is_some_and(|t| t != new)
                || (target.is_some() && staged.is_some())
            {
                return Err(Changed);
            }
        } else if target != Some(old) {
            return Err(Changed);
        }
        for (i, hash) in hashes[copy_start..].iter().enumerate() {
            let done = journal.is_some_and(|(m, _)| m.copies[i].completed);
            if done {
                if !committed || hash.as_deref() != Some(new) {
                    return Err(Changed);
                }
            } else if phase == Completed
                || (committed && (!marked || backup.is_none()))
                || hash.as_deref().is_some_and(|h| h != old)
            {
                return Err(Changed);
            }
        }
        Ok(())
    }

    pub(in crate::services::central_updates) async fn refresh_retry_copy(
        &self,
        manifest: &UpdateManifest,
        request: super::super::CopyRefreshRequest,
    ) -> Result<(), CentralUpdatesError> {
        match self {
            Self::Local => {
                let old = manifest.old_fingerprint.clone().ok_or(Changed)?;
                let new = manifest.new_fingerprint.clone();
                let marker = PathBuf::from(&manifest.marker);
                let id = manifest.operation_id.clone();
                run_blocking_fs_with(
                    "Refresh Central retry copy",
                    move || {
                        // 阻塞线程排队期间文件也可能变化；在删除副本的线程内最后核对源和目标。
                        if !plain_path(&marker, false)? {
                            return Err(Changed);
                        }
                        helpers::verify_marker(&marker, &id)?;
                        if local_hash(&request.source_dir)?.as_ref() != Some(&new)
                            || local_hash(Path::new(&request.target))?
                                .is_some_and(|hash| hash != old)
                        {
                            return Err(Changed);
                        }
                        super::super::refresh_copy_install_local(
                            &request.skill_id,
                            &request.source_dir,
                            &request.target,
                        )
                    },
                    CentralUpdatesError::task_join,
                )
                .await
            }
            Self::Remote(_) => {
                self.refresh_copy_installs_cancellable(vec![request], None)
                    .await
                    .pop()
                    .ok_or(Changed)?
                    .result
            }
        }
    }

    async fn retry_evidence(
        &self,
        paths: Vec<PathBuf>,
        marker: Option<(String, String)>,
    ) -> Result<(Vec<Option<String>>, bool), CentralUpdatesError> {
        match self {
            Self::Local => {
                run_blocking_fs_with(
                    "Check Central retry evidence",
                    move || {
                        let marked = if let Some((path, id)) = marker {
                            if plain_path(Path::new(&path), false)? {
                                helpers::verify_marker(Path::new(&path), &id)?;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        let hashes = paths
                            .iter()
                            .map(|path| local_hash(path))
                            .collect::<Result<_, _>>()?;
                        Ok((hashes, marked))
                    },
                    CentralUpdatesError::task_join,
                )
                .await
            }
            Self::Remote(connection) => {
                let (mark, id) = marker.unwrap_or_default();
                let names = paths.iter().map(|p| posix_path(p)).collect::<Vec<_>>();
                let mut args = vec![mark.as_str(), id.as_str()];
                args.extend(names.iter().map(String::as_str));
                let output = connection
                    .run_script(REMOTE_EVIDENCE, &args)
                    .await
                    .map_err(|_| Changed)?;
                let bits = output.trim().as_bytes();
                if bits.len() != paths.len() + 1 || bits.iter().any(|b| !matches!(b, b'0' | b'1')) {
                    return Err(Changed);
                }
                let existing = paths
                    .iter()
                    .zip(&bits[1..])
                    .filter(|(_, b)| **b == b'1')
                    .map(|(p, _)| p.clone())
                    .collect::<Vec<_>>();
                let mut hashes = self.hash_directories(&existing).await?;
                if hashes.len() != existing.len() {
                    return Err(Changed);
                }
                Ok((
                    paths.iter().map(|p| hashes.remove(p)).collect(),
                    bits[0] == b'1',
                ))
            }
        }
    }
}

fn local_hash(path: &Path) -> Result<Option<String>, CentralUpdatesError> {
    if !plain_path(path, true)? {
        return Ok(None);
    }
    check_tree(path)?;
    hash_local_directory(path).map(Some)
}

fn plain_path(path: &Path, directory: bool) -> Result<bool, CentralUpdatesError> {
    let mut exists = true;
    for ancestor in path.ancestors() {
        match std::fs::symlink_metadata(ancestor) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => exists = false,
            Ok(meta)
                if !linked(&meta)
                    && (if ancestor == path && !directory {
                        meta.is_file()
                    } else {
                        meta.is_dir()
                    }) =>
            {
                continue;
            }
            _ => return Err(Changed),
        }
    }
    Ok(exists)
}

fn linked(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

fn check_tree(path: &Path) -> Result<(), CentralUpdatesError> {
    for entry in std::fs::read_dir(path).map_err(|_| Changed)? {
        let entry = entry.map_err(|_| Changed)?;
        let meta = entry.metadata().map_err(|_| Changed)?;
        if linked(&meta) {
            return Err(Changed);
        }
        if meta.is_dir() {
            check_tree(&entry.path())?;
        } else if !meta.is_file() {
            return Err(Changed);
        }
    }
    Ok(())
}

const REMOTE_EVIDENCE: &str = r#"
set -eu
plain() {
    p=$1
    case "$p" in /*) ;; *) exit 1 ;; esac
    while [ -n "$p" ]; do
        [ ! -L "$p" ] || exit 1
        p=${p%/*}
    done
}
if [ -n "$1" ] && [ -e "$1" ]; then
    plain "$1"
    [ -f "$1" ] && [ "$(cat "$1")" = "$2" ] && [ "$(wc -c < "$1")" -eq "${#2}" ] || exit 1
    printf 1
else
    [ ! -L "$1" ] || exit 1
    printf 0
fi
shift 2
for path do
    plain "$path"
    if [ -e "$path" ]; then
        [ -d "$path" ] || exit 1
        bad=$(find "$path" ! -type d ! -type f -print -quit)
        [ -z "$bad" ] || exit 1
        printf 1
    else
        printf 0
    fi
done
"#;
