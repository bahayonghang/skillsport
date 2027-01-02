//! Two-layer Skill Archive: atomic manifest & payload archival, conflict-safe
//! restoration, and native OS Recycle Bin / Trash removal (TKR-01).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;

use crate::paths::{path_is_within, paths_equivalent};
use crate::services::installation::directory_link::{
    create_skills_cli_directory_link, inspect_link_kind_and_target, is_reparse_or_symlink,
};

use super::disk::{compute_directory_content_sha256, sha256_bytes_hex};
use super::optimize_types::{
    SkillArchiveManifest, SkillArchiveRecord, SkillArchiveRestoreResult, ARCHIVE_SCHEMA_VERSION,
};
use super::types::{AuditEnvironmentConfig, AuditLinkType, SkillAuditError, MAX_WALK_DEPTH};

const MANIFEST_FILE_NAME: &str = "manifest.json";
const PAYLOAD_DIR_NAME: &str = "payload";

#[derive(Debug, Clone)]
pub(crate) struct ArchiveCreateRequest {
    pub primary_agent_id: String,
    pub mount_key: String,
    pub affected_agents: Vec<String>,
    pub skill_id: String,
    pub skill_name: String,
    pub original_path: PathBuf,
    pub original_link_type: AuditLinkType,
    pub symlink_target: Option<String>,
    pub reason: String,
    pub expected_sha256: String,
    pub byte_size: u64,
    pub catalog_tokens: i64,
    pub body_tokens: i64,
}

fn sanitize_segment(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.') {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 36 {
            break;
        }
    }
    let trimmed = out.trim_matches(['-', '.']);
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn build_archive_id(agent_id: &str, skill_slug: &str, now: chrono::DateTime<Utc>) -> String {
    let ts = now.format("%Y%m%d-%H%M%S");
    let agent = sanitize_segment(agent_id, "agent");
    let slug = sanitize_segment(skill_slug, "skill");
    let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
    format!("{ts}-{agent}-{slug}-{short_id}")
}

fn validate_archive_id(archive_id: &str) -> Result<(), SkillAuditError> {
    if archive_id.is_empty()
        || archive_id.len() > 200
        || archive_id == "."
        || archive_id == ".."
        || archive_id.starts_with('.')
        || archive_id.contains('/')
        || archive_id.contains('\\')
        || archive_id.contains("..")
        || archive_id.contains('\0')
        || archive_id.chars().any(|c| c.is_control())
    {
        return Err(SkillAuditError::InvalidArchiveId(archive_id.to_string()));
    }
    Ok(())
}

/// Copy a directory tree faithfully without following directory symlinks,
/// so `compute_directory_content_sha256` on source and copy match bit-for-bit.
pub(crate) fn copy_tree_preserving_links(
    src: &Path,
    dst: &Path,
    depth: usize,
) -> std::io::Result<()> {
    if depth > MAX_WALK_DEPTH {
        return Err(std::io::Error::other(
            "directory nesting exceeds walk limit",
        ));
    }
    fs::create_dir_all(dst)?;
    for entry_res in fs::read_dir(src)? {
        let entry = entry_res?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&src_path)?;
        if is_reparse_or_symlink(&meta) {
            replicate_link(&src_path, &dst_path)?;
        } else if meta.is_dir() {
            copy_tree_preserving_links(&src_path, &dst_path, depth + 1)?;
        } else if meta.is_file() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn replicate_link(src_link: &Path, dst_link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let raw = fs::read_link(src_link)?;
        std::os::unix::fs::symlink(raw, dst_link)
    }
    #[cfg(windows)]
    {
        let (_, target) = inspect_link_kind_and_target(src_link)
            .map_err(|err| std::io::Error::other(err.to_string()))?;
        if target.is_dir() {
            create_skills_cli_directory_link(&target, dst_link)
                .map(|_| ())
                .map_err(|err| std::io::Error::other(err.to_string()))
        } else {
            let raw = fs::read_link(src_link)?;
            std::os::windows::fs::symlink_file(raw, dst_link)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (src_link, dst_link);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "symlinks unsupported",
        ))
    }
}

fn write_manifest_atomic(
    archive_dir: &Path,
    manifest: &SkillArchiveManifest,
) -> Result<(), SkillAuditError> {
    let bytes = serde_json::to_vec_pretty(manifest)?;
    let tmp_path = archive_dir.join(format!("{MANIFEST_FILE_NAME}.tmp"));
    let final_path = archive_dir.join(MANIFEST_FILE_NAME);
    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp_path, &final_path)?;
    Ok(())
}

pub(crate) fn create_archive_from_directory(
    env: &AuditEnvironmentConfig,
    req: &ArchiveCreateRequest,
) -> Result<SkillArchiveRecord, SkillAuditError> {
    let archive_root = env.archive_skills_dir();
    fs::create_dir_all(&archive_root)?;

    let now = Utc::now();
    let archive_id = build_archive_id(&req.primary_agent_id, &req.skill_id, now);
    let archive_dir = archive_root.join(&archive_id);
    let payload_dir = archive_dir.join(PAYLOAD_DIR_NAME);

    let result: Result<SkillArchiveRecord, SkillAuditError> = (|| {
        fs::create_dir_all(&archive_dir)?;
        copy_tree_preserving_links(&req.original_path, &payload_dir, 0)?;

        let archived_sha = compute_directory_content_sha256(&payload_dir)?;
        if archived_sha != req.expected_sha256 {
            return Err(SkillAuditError::Io(std::io::Error::other(
                "archived directory SHA-256 verification mismatch",
            )));
        }

        let manifest = SkillArchiveManifest {
            schema_version: ARCHIVE_SCHEMA_VERSION,
            archive_id: archive_id.clone(),
            archived_at_ms: now.timestamp_millis(),
            mount_key: req.mount_key.clone(),
            affected_agents: req.affected_agents.clone(),
            skill_id: req.skill_id.clone(),
            skill_name: req.skill_name.clone(),
            original_path: req.original_path.to_string_lossy().into_owned(),
            original_link_type: req.original_link_type,
            symlink_target: req.symlink_target.clone(),
            reason: req.reason.clone(),
            content_sha256: archived_sha,
            byte_size: req.byte_size,
            catalog_tokens: req.catalog_tokens,
            body_tokens: req.body_tokens,
        };
        write_manifest_atomic(&archive_dir, &manifest)?;

        Ok(SkillArchiveRecord {
            manifest,
            archive_dir: archive_dir.to_string_lossy().into_owned(),
            payload_exists: true,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&archive_dir);
    }
    result
}

pub(crate) fn create_archive_from_symlink(
    env: &AuditEnvironmentConfig,
    req: &ArchiveCreateRequest,
) -> Result<SkillArchiveRecord, SkillAuditError> {
    let archive_root = env.archive_skills_dir();
    fs::create_dir_all(&archive_root)?;

    let now = Utc::now();
    let archive_id = build_archive_id(&req.primary_agent_id, &req.skill_id, now);
    let archive_dir = archive_root.join(&archive_id);

    let result: Result<SkillArchiveRecord, SkillAuditError> = (|| {
        fs::create_dir_all(&archive_dir)?;
        let target_str = req.symlink_target.as_deref().unwrap_or("");
        let manifest = SkillArchiveManifest {
            schema_version: ARCHIVE_SCHEMA_VERSION,
            archive_id: archive_id.clone(),
            archived_at_ms: now.timestamp_millis(),
            mount_key: req.mount_key.clone(),
            affected_agents: req.affected_agents.clone(),
            skill_id: req.skill_id.clone(),
            skill_name: req.skill_name.clone(),
            original_path: req.original_path.to_string_lossy().into_owned(),
            original_link_type: AuditLinkType::Symlink,
            symlink_target: req.symlink_target.clone(),
            reason: req.reason.clone(),
            content_sha256: sha256_bytes_hex(target_str.as_bytes()),
            byte_size: 0,
            catalog_tokens: req.catalog_tokens,
            body_tokens: req.body_tokens,
        };
        write_manifest_atomic(&archive_dir, &manifest)?;
        Ok(SkillArchiveRecord {
            manifest,
            archive_dir: archive_dir.to_string_lossy().into_owned(),
            payload_exists: true,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&archive_dir);
    }
    result
}

fn resolve_verified_archive_dir(
    env: &AuditEnvironmentConfig,
    archive_id: &str,
) -> Result<PathBuf, SkillAuditError> {
    validate_archive_id(archive_id)?;
    let archive_root = env.archive_skills_dir();
    if !archive_root.is_dir() {
        return Err(SkillAuditError::ArchiveNotFound(archive_id.to_string()));
    }
    let candidate = archive_root.join(archive_id);
    let meta = match fs::symlink_metadata(&candidate) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(SkillAuditError::ArchiveNotFound(archive_id.to_string()));
        }
        Err(err) => return Err(SkillAuditError::Io(err)),
    };
    if is_reparse_or_symlink(&meta) || !meta.is_dir() {
        return Err(SkillAuditError::UnsafePath(
            candidate.to_string_lossy().into_owned(),
        ));
    }

    let canon_root = fs::canonicalize(&archive_root)?;
    let canon_target = fs::canonicalize(&candidate)?;
    if canon_target == canon_root
        || !path_is_within(&canon_root, &canon_target)
        || canon_target.parent() != Some(canon_root.as_path())
        || canon_target.parent().is_none()
        || paths_equivalent(&canon_target, &env.home_dir)
        || paths_equivalent(&canon_target, &env.app_data_dir)
    {
        return Err(SkillAuditError::UnsafePath(
            candidate.to_string_lossy().into_owned(),
        ));
    }
    if !canon_target.join(MANIFEST_FILE_NAME).is_file() {
        return Err(SkillAuditError::InvalidArchiveManifest(
            "archive directory is missing manifest.json".to_string(),
        ));
    }
    Ok(canon_target)
}

fn read_manifest(archive_dir: &Path) -> Result<SkillArchiveManifest, SkillAuditError> {
    let raw = fs::read_to_string(archive_dir.join(MANIFEST_FILE_NAME))?;
    let manifest: SkillArchiveManifest = serde_json::from_str(&raw)
        .map_err(|err| SkillAuditError::InvalidArchiveManifest(err.to_string()))?;
    if manifest.original_path.trim().is_empty() {
        return Err(SkillAuditError::InvalidArchiveManifest(
            "manifest missing original_path".to_string(),
        ));
    }
    Ok(manifest)
}

/// List all archived skills under `<app_data_dir>/archive/skills/` without
/// creating any directories on read.
pub fn list_archives(
    env: &AuditEnvironmentConfig,
) -> Result<Vec<SkillArchiveRecord>, SkillAuditError> {
    let archive_root = env.archive_skills_dir();
    if !archive_root.is_dir() {
        return Ok(Vec::new());
    }

    let mut records = Vec::new();
    for entry_res in fs::read_dir(&archive_root)? {
        let entry = entry_res?;
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_or_symlink(&meta) || !meta.is_dir() {
            continue;
        }
        let manifest_path = path.join(MANIFEST_FILE_NAME);
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(manifest) = read_manifest(&path) else {
            continue;
        };
        let payload_exists = manifest.original_link_type == AuditLinkType::Symlink
            || path.join(PAYLOAD_DIR_NAME).is_dir();
        records.push(SkillArchiveRecord {
            manifest,
            archive_dir: path.to_string_lossy().into_owned(),
            payload_exists,
        });
    }

    records.sort_by(|a, b| {
        b.manifest
            .archived_at_ms
            .cmp(&a.manifest.archived_at_ms)
            .then_with(|| b.manifest.archive_id.cmp(&a.manifest.archive_id))
    });
    Ok(records)
}

/// Restore an archived skill back to its `original_path`.
/// Refuses silent overwrite with `SkillAuditError::DestinationExists` if any
/// entry (including a dangling link) occupies the destination slot.
pub fn restore_archive(
    env: &AuditEnvironmentConfig,
    archive_id: &str,
) -> Result<SkillArchiveRestoreResult, SkillAuditError> {
    let archive_dir = resolve_verified_archive_dir(env, archive_id)?;
    let manifest = read_manifest(&archive_dir)?;
    let dest = PathBuf::from(&manifest.original_path);

    if fs::symlink_metadata(&dest).is_ok() {
        return Err(SkillAuditError::DestinationExists(
            manifest.original_path.clone(),
        ));
    }

    let parent = dest
        .parent()
        .ok_or_else(|| SkillAuditError::UnsafePath(manifest.original_path.clone()))?;
    fs::create_dir_all(parent)?;

    if manifest.original_link_type == AuditLinkType::Symlink {
        let target = manifest.symlink_target.as_deref().ok_or_else(|| {
            SkillAuditError::InvalidArchiveManifest(
                "symlink archive missing symlink_target".to_string(),
            )
        })?;
        create_skills_cli_directory_link(Path::new(target), &dest)
            .map_err(|err| SkillAuditError::Io(std::io::Error::other(err.to_string())))?;
    } else {
        let payload_dir = archive_dir.join(PAYLOAD_DIR_NAME);
        if !payload_dir.is_dir() {
            return Err(SkillAuditError::InvalidArchiveManifest(
                "archive payload directory is missing".to_string(),
            ));
        }
        let payload_sha = compute_directory_content_sha256(&payload_dir)?;
        if payload_sha != manifest.content_sha256 {
            return Err(SkillAuditError::InvalidArchiveManifest(
                "archive payload SHA-256 mismatch".to_string(),
            ));
        }

        let temp_dest = parent.join(format!(
            ".skillport-audit-restore-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let stage_res: Result<(), SkillAuditError> = (|| {
            copy_tree_preserving_links(&payload_dir, &temp_dest, 0)?;
            let restored_sha = compute_directory_content_sha256(&temp_dest)?;
            if restored_sha != manifest.content_sha256 {
                return Err(SkillAuditError::Io(std::io::Error::other(
                    "restored directory SHA-256 mismatch",
                )));
            }
            fs::rename(&temp_dest, &dest)?;
            Ok(())
        })();
        if let Err(err) = stage_res {
            let _ = fs::remove_dir_all(&temp_dest);
            return Err(err);
        }

        let final_sha = compute_directory_content_sha256(&dest)?;
        if final_sha != manifest.content_sha256 {
            return Err(SkillAuditError::Io(std::io::Error::other(
                "post-rename restored directory SHA-256 mismatch",
            )));
        }
    }

    fs::remove_dir_all(&archive_dir)?;

    Ok(SkillArchiveRestoreResult {
        archive_id: manifest.archive_id,
        restored_path: manifest.original_path,
        content_sha256: manifest.content_sha256,
        byte_size: manifest.byte_size,
    })
}

/// Move a verified archive directory under `<app_data_dir>/archive/skills/`
/// into the OS Recycle Bin / Trash without external Cargo crates.
pub fn trash_archive(
    env: &AuditEnvironmentConfig,
    archive_id: &str,
) -> Result<(), SkillAuditError> {
    let archive_dir = resolve_verified_archive_dir(env, archive_id)?;
    move_dir_to_os_trash(&archive_dir)
}

#[cfg(windows)]
fn move_dir_to_os_trash(path: &Path) -> Result<(), SkillAuditError> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const FO_DELETE: u32 = 0x0003;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    #[cfg(target_pointer_width = "64")]
    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut c_void,
        lpsz_progress_title: *const u16,
    }

    #[cfg(target_pointer_width = "32")]
    #[repr(C, packed(1))]
    struct ShFileOpStructW {
        hwnd: *mut c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut c_void,
        lpsz_progress_title: *const u16,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(lp_file_op: *mut ShFileOpStructW) -> i32;
    }

    // SHFileOperationW rejects `\\?\` extended prefixes; convert to standard Win32 path.
    let stripped = crate::paths::strip_windows_extended_path_prefix(&path.to_string_lossy());
    let win_path = stripped.replace('/', "\\");
    let win_path = win_path.trim_end_matches('\\');
    let mut wide: Vec<u16> = std::ffi::OsStr::new(win_path).encode_wide().collect();
    wide.push(0);
    wide.push(0);

    let mut op = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: wide.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };

    let code = unsafe { SHFileOperationW(&mut op) };
    let aborted = op.f_any_operations_aborted;
    if code != 0 || aborted != 0 {
        return Err(SkillAuditError::TrashFailed(format!(
            "SHFileOperationW failed with code {code} (aborted={aborted})"
        )));
    }
    if fs::symlink_metadata(path).is_ok() {
        return Err(SkillAuditError::TrashFailed(
            "archive directory still present after recycle bin operation".to_string(),
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn move_dir_to_os_trash(path: &Path) -> Result<(), SkillAuditError> {
    let status = std::process::Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Finder\" to delete POSIX file (item 1 of argv)",
            "-e",
            "end run",
            "--",
        ])
        .arg(path)
        .status();
    if status.is_ok_and(|s| s.success()) && fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    let trash_dir = crate::paths::resolve_home_dir().join(".Trash");
    fs::create_dir_all(&trash_dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".to_string());
    let dest = trash_dir.join(format!(
        "{name}-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    ));
    fs::rename(path, dest).map_err(|err| SkillAuditError::TrashFailed(err.to_string()))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn move_dir_to_os_trash(path: &Path) -> Result<(), SkillAuditError> {
    if let Ok(status) = std::process::Command::new("gio")
        .arg("trash")
        .arg(path)
        .status()
    {
        if status.success() && fs::symlink_metadata(path).is_err() {
            return Ok(());
        }
    }
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            crate::paths::resolve_home_dir()
                .join(".local")
                .join("share")
        });
    let trash_files = data_home.join("Trash").join("files");
    let trash_info = data_home.join("Trash").join("info");
    fs::create_dir_all(&trash_files)?;
    fs::create_dir_all(&trash_info)?;
    let base = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".to_string());
    let unique = format!("{base}-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
    let info_path = trash_info.join(format!("{unique}.trashinfo"));
    let deletion_date = Utc::now().format("%Y-%m-%dT%H:%M:%S");
    let info_body = format!(
        "[Trash Info]\nPath={}\nDeletionDate={deletion_date}\n",
        urlencoding::encode(&path.to_string_lossy())
    );
    fs::write(&info_path, info_body)?;
    fs::rename(path, trash_files.join(&unique))
        .map_err(|err| SkillAuditError::TrashFailed(err.to_string()))
}
