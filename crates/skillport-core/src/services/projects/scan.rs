//! 单点扫描：遍历已启用 agent，对每个项目内 skill 目录扫盘并落 psi。
//!
//! 与旧 Discover 的 `services::discovery::scan` 的区别：
//! - 不再做全盘递归遍历，只在「项目根 / agent.project_skills_dir」下做一级扫描
//! - 不再走 `discovered_skills` 表，直接 UPSERT 到 `project_skill_installations`
//! - reconcile 范围限制在当前 project_id，不影响其它项目；停用平台已有的记录在
//!   目录仍存在时保留

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::Utc;

use crate::db::repos::{agents_repo, projects_repo};
use crate::db::{self, DbPool, ProjectSkillInstallation};
use crate::services::installation::project::project_relative_skills_dir;
use crate::services::scanner::scan_directory;

use super::error::ProjectsError;
use super::locations::{installed_skill_count, locate_rows_blocking, ORIGIN_CENTRAL};

const UNIVERSAL_LEGACY_PROJECT_SKILLS_DIRS: [&str; 2] = [".codex/skills", ".opencode/skills"];

#[derive(Clone)]
struct ProjectScanTarget {
    agent: db::Agent,
    rel: PathBuf,
    priority: usize,
}

/// 检测目录项的 link_type。
///
/// 与 `services::scanner::detect_link_type` 不同：项目场景下永远不可能是 `native`
/// （native 是中央目录专属），因此只区分 `symlink` 和 `copy`。
fn detect_project_link_type(path: &Path) -> (String, Option<String>) {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            let target = std::fs::read_link(path)
                .ok()
                .and_then(|p| p.to_str().map(|s| s.to_string()));
            ("symlink".to_string(), target)
        }
        _ => ("copy".to_string(), None),
    }
}

/// The member a Universal directory is recorded for.
pub(super) fn select_universal_representative<'a>(
    agents: impl Iterator<Item = &'a db::Agent> + Clone,
) -> Option<&'a db::Agent> {
    db::UNIVERSAL_PROJECT_REPRESENTATIVE_AGENT_IDS
        .iter()
        .find_map(|id| agents.clone().find(|agent| agent.id == *id))
        .or_else(|| {
            agents
                .clone()
                .find(|agent| db::is_universal_project_agent(&agent.id))
        })
}

/// `.agents/skills`, then the legacy directories it hides.
fn universal_scan_targets(agent: &db::Agent) -> Vec<ProjectScanTarget> {
    std::iter::once(db::UNIVERSAL_PROJECT_SKILLS_DIR)
        .chain(UNIVERSAL_LEGACY_PROJECT_SKILLS_DIRS)
        .enumerate()
        .map(|(priority, rel)| ProjectScanTarget {
            agent: agent.clone(),
            rel: PathBuf::from(rel),
            priority,
        })
        .collect()
}

fn build_project_scan_targets(enabled_agents: &[db::Agent]) -> Vec<ProjectScanTarget> {
    let mut targets = Vec::new();
    let mut seen = HashSet::<(String, PathBuf)>::new();
    let universal_representative = select_universal_representative(enabled_agents.iter());

    for agent in enabled_agents {
        if agent.id == "central" {
            continue;
        }

        if db::is_universal_project_agent(&agent.id) {
            continue;
        }

        let rel = match project_relative_skills_dir(agent) {
            Ok(rel) => rel,
            Err(_) => continue,
        };
        let key = (agent.id.clone(), rel.clone());
        if seen.insert(key) {
            targets.push(ProjectScanTarget {
                agent: agent.clone(),
                rel,
                priority: 0,
            });
        }
    }

    targets.extend(
        universal_representative
            .into_iter()
            .flat_map(universal_scan_targets),
    );
    targets
}

fn scan_project_target(
    project_id: &str,
    project_root: &Path,
    target: &ProjectScanTarget,
    now: &str,
) -> Vec<ProjectSkillInstallation> {
    let skill_dir = project_root.join(&target.rel);
    if !skill_dir.exists() {
        return Vec::new();
    }

    // is_central=false：项目级目录下永远不是中央存储。
    let skills = scan_directory(&skill_dir, false);
    skills
        .into_iter()
        .map(|s| {
            // 用 symlink_metadata 重新核一遍 link_type，scan_directory 也做了但拿不到
            // 我们想要的精确字段；这里就近读一次保证 psi 字段权威。
            let entry_path = Path::new(&s.dir_path);
            let (link_type, symlink_target) = detect_project_link_type(entry_path);

            ProjectSkillInstallation {
                project_id: project_id.to_string(),
                skill_id: s.id,
                name: s.name,
                description: s.description,
                file_path: crate::paths::normalize_stored_path(&s.file_path),
                source_origin: "project".to_string(),
                agent_id: target.agent.id.clone(),
                installed_path: crate::paths::normalize_stored_path(&s.dir_path),
                link_type,
                symlink_target,
                created_at: now.to_string(),
            }
        })
        .collect()
}

/// 阻塞地扫一个项目根下的 `targets`；同一平台的同名技能只留优先级最高的一份。
fn scan_targets_blocking(
    project_id: &str,
    project_root: &Path,
    targets: &[ProjectScanTarget],
    now: &str,
) -> Vec<ProjectSkillInstallation> {
    let mut found_by_key = HashMap::<(String, String), (usize, ProjectSkillInstallation)>::new();

    for target in targets {
        for psi in scan_project_target(project_id, project_root, target, now) {
            let key = (psi.skill_id.clone(), psi.agent_id.clone());
            let should_replace = match found_by_key.get(&key) {
                Some((existing_priority, _existing)) => target.priority < *existing_priority,
                None => true,
            };
            if should_replace {
                found_by_key.insert(key, (target.priority, psi));
            }
        }
    }

    found_by_key.into_values().map(|(_, psi)| psi).collect()
}

/// The copy of `skill_id` a scan would now report from the Universal
/// directories, recorded for an enabled member or else for `fallback_agent`.
pub(super) async fn find_universal_copy(
    pool: &DbPool,
    project: &db::Project,
    skill_id: &str,
    fallback_agent: &str,
) -> Result<Option<ProjectSkillInstallation>, ProjectsError> {
    let agents = agents_repo::get_all_agents(pool).await?;
    let enabled = agents.iter().filter(|agent| agent.is_enabled);
    let Some(agent) = select_universal_representative(enabled)
        .or_else(|| agents.iter().find(|agent| agent.id == fallback_agent))
    else {
        return Ok(None);
    };
    let targets = universal_scan_targets(agent);
    let project_id = project.id.clone();
    let root = PathBuf::from(&project.path);
    let skill_id = skill_id.to_string();
    let mut found = crate::fs_util::run_blocking_fs_with(
        "project legacy skill lookup",
        move || {
            let mut found =
                scan_targets_blocking(&project_id, &root, &targets, &Utc::now().to_rfc3339());
            found.retain(|psi| psi.skill_id == skill_id);
            Ok(found)
        },
        ProjectsError::task_join,
    )
    .await?;
    mark_central_links(pool, &mut found).await?;
    Ok(found.pop())
}

/// What a project scan learned from the disk.
struct ScanResult {
    found: Vec<ProjectSkillInstallation>,
    /// `(skill_id, agent_id)` of disabled platforms' rows that stay.
    kept: Vec<(String, String)>,
    /// Those of them where a link or a directory took the other's place.
    changed: Vec<ProjectSkillInstallation>,
}

/// `row` as it is on disk now, if a link or a directory took the other's
/// place or the link leads elsewhere. What cannot be inspected is as recorded.
fn relinked(row: &ProjectSkillInstallation) -> Option<ProjectSkillInstallation> {
    let path = Path::new(&row.installed_path);
    std::fs::symlink_metadata(path).ok()?;
    let (link_type, symlink_target) = detect_project_link_type(path);
    let same = row.link_type == link_type && row.symlink_target == symlink_target;
    (!same).then(|| ProjectSkillInstallation {
        link_type,
        symlink_target,
        ..row.clone()
    })
}

/// 扫描已启用平台的目录。停用平台的目录不扫描，但它已有的记录只要目录还在就保留，
/// 并按磁盘现状更新链接方式：移除时靠它判断要不要先确认。
/// 来源以位置为准：位置已登记为中央来源时，换到另一个共用平台名下仍是中央来源。
fn scan_project_blocking(
    project: &db::Project,
    agents: &[db::Agent],
    existing: Vec<ProjectSkillInstallation>,
    now: &str,
) -> ScanResult {
    let (enabled, disabled): (Vec<_>, Vec<_>) = agents
        .iter()
        .filter(|agent| agent.id != "central")
        .cloned()
        .partition(|agent| agent.is_enabled);
    let disabled: HashSet<&str> = disabled.iter().map(|agent| agent.id.as_str()).collect();

    let staying: Vec<_> = existing
        .iter()
        .filter(|row| disabled.contains(row.agent_id.as_str()))
        .filter(|row| skill_dir_may_exist(Path::new(&row.installed_path)))
        .collect();
    let kept = staying
        .iter()
        .map(|row| (row.skill_id.clone(), row.agent_id.clone()))
        .collect();
    let changed = staying.into_iter().filter_map(relinked).collect();

    let central: HashSet<_> = locate_rows_blocking(existing)
        .into_iter()
        .filter(|located| located.row.source_origin == ORIGIN_CENTRAL)
        .map(|located| (located.id, located.row.skill_id))
        .collect();
    let targets = build_project_scan_targets(&enabled);
    let found = scan_targets_blocking(&project.id, Path::new(&project.path), &targets, now);
    let found = locate_rows_blocking(found)
        .into_iter()
        .map(|located| {
            let mut row = located.row;
            if central.contains(&(located.id, row.skill_id.clone())) {
                row.source_origin = ORIGIN_CENTRAL.to_string();
            }
            row
        })
        .collect();
    ScanResult {
        found,
        kept,
        changed,
    }
}

/// Like the scan itself, a link counts only while it leads somewhere. A path
/// that cannot be inspected is not proof that the skill is gone.
fn skill_dir_may_exist(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(metadata) => metadata.is_dir(),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// 扫描指定项目并落 psi，返回扫描后的技能数（分组后的卡片数）。
pub async fn rescan_project(pool: &DbPool, project_id: &str) -> Result<usize, ProjectsError> {
    let project = db::get_project_by_id(pool, project_id)
        .await?
        .ok_or_else(|| ProjectsError::ProjectNotFound(project_id.to_string()))?;

    let agents = db::get_all_agents(pool).await?;

    if !Path::new(&project.path).exists() {
        // 项目根盘已不存在：清空 psi 并仍然刷 last_scanned_at，让前端能感知。
        db::delete_stale_project_skill_installations(pool, project_id, &[]).await?;
        let now = Utc::now().to_rfc3339();
        db::update_project_last_scanned(pool, project_id, &now).await?;
        return Ok(0);
    }

    let now = Utc::now().to_rfc3339();
    let existing = projects_repo::list_project_skill_installations(pool, project_id).await?;
    let scanned_at = now.clone();
    let ScanResult {
        mut found,
        kept,
        changed,
    } = crate::fs_util::run_blocking_fs_with(
        "project scan",
        move || {
            Ok(scan_project_blocking(
                &project,
                &agents,
                existing,
                &scanned_at,
            ))
        },
        ProjectsError::task_join,
    )
    .await?;
    mark_central_links(pool, &mut found).await?;
    found.extend(changed);

    projects_repo::persist_project_skill_scan(pool, project_id, &found, &kept, &now).await?;

    installed_skill_count(pool, project_id).await
}

/// A link to a Central skill directory is a Central install.
async fn mark_central_links(
    pool: &DbPool,
    rows: &mut [ProjectSkillInstallation],
) -> Result<(), ProjectsError> {
    let central_skills = central_skill_map_for_project_scan(pool, rows).await?;
    for psi in rows {
        if has_central_match(&central_skills, psi) {
            psi.source_origin = ORIGIN_CENTRAL.to_string();
        }
    }
    Ok(())
}

async fn central_skill_map_for_project_scan(
    pool: &DbPool,
    rows: &[ProjectSkillInstallation],
) -> Result<HashMap<String, db::Skill>, ProjectsError> {
    let skill_ids = rows
        .iter()
        .filter(|psi| psi.link_type == "symlink")
        .filter_map(|psi| {
            psi.symlink_target
                .as_deref()
                .filter(|target| !target.trim().is_empty())
                .map(|_| psi.skill_id.clone())
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();

    Ok(db::get_skills_by_ids(pool, &skill_ids)
        .await?
        .into_iter()
        .filter(|(_, skill)| skill.is_central)
        .collect())
}

fn has_central_match(
    central_skills: &HashMap<String, db::Skill>,
    psi: &ProjectSkillInstallation,
) -> bool {
    if psi.link_type != "symlink" {
        return false;
    }

    let target = match psi.symlink_target.as_deref() {
        Some(target) if !target.trim().is_empty() => target,
        _ => return false,
    };
    let central_skill = match central_skills.get(&psi.skill_id) {
        Some(skill) => skill,
        None => return false,
    };
    let Some(canonical_path) = central_skill.canonical_path.as_deref() else {
        return false;
    };

    let installed_parent = Path::new(&psi.installed_path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let target_path = PathBuf::from(target);
    let target_path = if target_path.is_absolute() {
        target_path
    } else {
        installed_parent.join(target_path)
    };

    crate::paths::paths_equivalent(&target_path, Path::new(&canonical_path))
}
