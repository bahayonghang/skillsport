//! Cycle-safe disk measurement, deterministic directory SHA-256 hashing,
//! mount/physical key normalization, and Central skill indexing.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::paths::is_skill_operation_dir;
use crate::services::installation::directory_link::{
    inspect_link_kind_and_target, is_reparse_or_symlink,
};

use super::host_config::{normalize_identity, normalize_path_key};
use super::parser::{parse_frontmatter, split_frontmatter_and_body};
use super::types::{AuditFileEntry, MAX_WALK_DEPTH, MAX_WALK_FILES};

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub(crate) fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_lower(digest.as_slice())
}

#[derive(Debug, Default)]
pub(crate) struct DiskMeasure {
    pub total_bytes: u64,
    pub file_count: u64,
    pub truncated: bool,
    pub top_files: Vec<AuditFileEntry>,
}

/// Cycle-safe, bounded recursive disk measurement (never follows directory symlinks).
pub(crate) fn measure_directory_disk(root: &Path) -> DiskMeasure {
    let mut total_bytes = 0u64;
    let mut file_count = 0u64;
    let mut truncated = false;
    let mut file_sizes: Vec<(u64, String)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let mut visited_dirs: HashSet<String> = HashSet::new();
    if let Ok(canon) = std::fs::canonicalize(root) {
        visited_dirs.insert(normalize_path_key(&canon));
    }

    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_WALK_DEPTH {
            truncated = true;
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry_res in entries {
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if is_reparse_or_symlink(&meta) {
                total_bytes = total_bytes.saturating_add(meta.len());
                file_count += 1;
            } else if meta.is_dir() {
                if let Ok(canon) = std::fs::canonicalize(&path) {
                    if !visited_dirs.insert(normalize_path_key(&canon)) {
                        continue;
                    }
                }
                stack.push((path, depth + 1));
            } else if meta.is_file() {
                let len = meta.len();
                total_bytes = total_bytes.saturating_add(len);
                file_count += 1;
                if let Ok(rel) = path.strip_prefix(root) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    file_sizes.push((len, rel_str));
                }
            }
            if file_count >= MAX_WALK_FILES {
                truncated = true;
                break;
            }
        }
        if truncated {
            break;
        }
    }

    file_sizes.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let top_files = file_sizes
        .into_iter()
        .take(5)
        .map(|(bytes, rel_path)| AuditFileEntry { rel_path, bytes })
        .collect();

    DiskMeasure {
        total_bytes,
        file_count,
        truncated,
        top_files,
    }
}

/// Deterministic full-directory content SHA-256 (used by Central copy matching
/// and SA-02 TOCTOU verification). Never follows directory symlinks.
pub fn compute_directory_content_sha256(dir: &Path) -> std::io::Result<String> {
    let mut entries: Vec<(String, PathBuf, bool, bool)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    let mut visited: HashSet<String> = HashSet::new();
    if let Ok(canon) = std::fs::canonicalize(dir) {
        visited.insert(normalize_path_key(&canon));
    }

    while let Some((current, depth)) = stack.pop() {
        if depth > MAX_WALK_DEPTH {
            continue;
        }
        for entry_res in std::fs::read_dir(&current)? {
            let entry = entry_res?;
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path)?;
            let rel = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let is_link = is_reparse_or_symlink(&meta);
            let is_dir = !is_link && meta.is_dir();
            entries.push((rel, path.clone(), is_link, is_dir));
            if is_dir {
                if let Ok(canon) = std::fs::canonicalize(&path) {
                    if !visited.insert(normalize_path_key(&canon)) {
                        continue;
                    }
                }
                stack.push((path, depth + 1));
            }
        }
    }

    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    for (rel, path, is_link, is_dir) in entries {
        if is_link {
            hasher.update(b"L\0");
            hasher.update(rel.as_bytes());
            hasher.update(b"\0");
            let target = inspect_link_kind_and_target(&path)
                .map(|(_, p)| normalize_path_key(&p))
                .unwrap_or_else(|_| {
                    std::fs::read_link(&path)
                        .map(|p| normalize_path_key(&p))
                        .unwrap_or_default()
                });
            hasher.update(target.as_bytes());
            hasher.update(b"\0");
        } else if is_dir {
            hasher.update(b"D\0");
            hasher.update(rel.as_bytes());
            hasher.update(b"\0");
        } else {
            let data = std::fs::read(&path)?;
            hasher.update(b"F\0");
            hasher.update(rel.as_bytes());
            hasher.update(b"\0");
            hasher.update((data.len() as u64).to_le_bytes());
            hasher.update(&data);
        }
    }
    Ok(hex_lower(hasher.finalize().as_slice()))
}

pub(crate) fn canonical_mount_key(entry_path: &Path) -> String {
    let name = entry_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = entry_path.parent() {
        let canon_parent = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        let parent_key = normalize_path_key(&canon_parent);
        let entry_seg = if cfg!(windows) {
            name.to_lowercase()
        } else {
            name
        };
        return format!("{parent_key}/{entry_seg}");
    }
    normalize_path_key(entry_path)
}

pub(crate) fn root_has_symlink_ancestor(root: &Path, stop_at: &Path) -> bool {
    let stop_key = normalize_path_key(stop_at);
    let mut cur = Some(root);
    while let Some(p) = cur {
        if normalize_path_key(p) == stop_key {
            break;
        }
        if let Ok(meta) = std::fs::symlink_metadata(p) {
            if is_reparse_or_symlink(&meta) {
                return true;
            }
        }
        cur = p.parent();
    }
    false
}

pub(crate) fn is_regular_skill_md(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file())
}

#[derive(Debug, Clone)]
pub(crate) struct CentralSkillEntry {
    pub uid: String,
    pub dir: PathBuf,
    pub physical_key: String,
}

pub(crate) struct CentralIndex {
    central_root_key: Option<String>,
    by_norm_key: HashMap<String, CentralSkillEntry>,
    by_uid: HashMap<String, CentralSkillEntry>,
    by_physical_key: HashMap<String, String>,
    hash_cache: HashMap<PathBuf, Option<String>>,
}

impl CentralIndex {
    pub(crate) fn build(central_root: &Path, db_central_ids: &HashMap<String, String>) -> Self {
        let central_root_key = std::fs::canonicalize(central_root)
            .ok()
            .map(|p| normalize_path_key(&p))
            .or_else(|| {
                central_root
                    .exists()
                    .then(|| normalize_path_key(central_root))
            });

        let mut candidates: HashMap<String, Vec<CentralSkillEntry>> = HashMap::new();
        let mut by_uid: HashMap<String, CentralSkillEntry> = HashMap::new();
        let mut by_physical_key = HashMap::new();

        if let Ok(entries) = std::fs::read_dir(central_root) {
            for entry_res in entries.flatten() {
                let name = entry_res.file_name().to_string_lossy().into_owned();
                let dir = entry_res.path();
                if name.starts_with('.') || is_skill_operation_dir(&dir) {
                    continue;
                }
                let skill_md = dir.join("SKILL.md");
                if !is_regular_skill_md(&skill_md) {
                    continue;
                }
                let canon = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
                let phys_key = normalize_path_key(&canon);
                let norm_slug = normalize_identity(&name);
                let uid = db_central_ids
                    .get(&norm_slug)
                    .cloned()
                    .unwrap_or_else(|| name.clone());
                by_physical_key.insert(phys_key.clone(), uid.clone());
                let entry = CentralSkillEntry {
                    uid: uid.clone(),
                    dir: canon,
                    physical_key: phys_key,
                };
                by_uid.insert(uid.clone(), entry.clone());
                candidates.entry(norm_slug).or_default().push(entry.clone());
                if let Ok(raw) = std::fs::read_to_string(&skill_md) {
                    let (fm, _) = split_frontmatter_and_body(&raw);
                    if let Some(fm_name) = fm
                        .and_then(|block| parse_frontmatter(block).ok())
                        .and_then(|p| p.name)
                    {
                        let norm_name = normalize_identity(&fm_name);
                        if norm_name != normalize_identity(&name) {
                            candidates.entry(norm_name).or_default().push(entry);
                        }
                    }
                }
            }
        }

        let by_norm_key = candidates
            .into_iter()
            .filter_map(|(k, mut list)| {
                list.dedup_by(|a, b| a.physical_key == b.physical_key);
                (list.len() == 1).then(|| (k, list.remove(0)))
            })
            .collect();

        Self {
            central_root_key,
            by_norm_key,
            by_uid,
            by_physical_key,
            hash_cache: HashMap::new(),
        }
    }

    pub(crate) fn is_inside_central(&self, physical_key: &str) -> bool {
        self.central_root_key
            .as_deref()
            .is_some_and(|root| physical_key.starts_with(&format!("{root}/")))
    }

    pub(crate) fn unique_match(&self, key: &str) -> Option<&CentralSkillEntry> {
        self.by_norm_key.get(&normalize_identity(key))
    }

    pub(crate) fn by_uid(&self, uid: &str) -> Option<&CentralSkillEntry> {
        self.by_uid.get(uid).or_else(|| self.unique_match(uid))
    }

    pub(crate) fn uid_by_physical(&self, physical_key: &str) -> Option<&str> {
        self.by_physical_key.get(physical_key).map(String::as_str)
    }

    pub(crate) fn content_hash(&mut self, dir: &Path) -> Option<String> {
        if let Some(cached) = self.hash_cache.get(dir) {
            return cached.clone();
        }
        let computed = compute_directory_content_sha256(dir).ok();
        self.hash_cache.insert(dir.to_path_buf(), computed.clone());
        computed
    }

    pub(crate) fn register_central_entry(&mut self, uid: String, dir: PathBuf) {
        let canon = std::fs::canonicalize(&dir).unwrap_or(dir);
        let phys_key = normalize_path_key(&canon);
        let slug_key = canon
            .file_name()
            .map(|n| normalize_identity(&n.to_string_lossy()))
            .unwrap_or_else(|| normalize_identity(&uid));
        self.by_physical_key.insert(phys_key.clone(), uid.clone());
        let entry = CentralSkillEntry {
            uid: uid.clone(),
            dir: canon,
            physical_key: phys_key,
        };
        self.by_uid.insert(uid, entry.clone());
        self.by_norm_key.insert(slug_key, entry);
    }
}
