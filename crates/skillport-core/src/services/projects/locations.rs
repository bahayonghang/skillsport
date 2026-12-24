//! Install locations: the directories a project's skills really live in.
//!
//! `project_skill_installations` has one row per platform, and several
//! platforms can share one directory. Everything that counts, shows or
//! changes a project's skills groups those rows here, by path.
//!
//! A path is compared with its parent directories resolved and without
//! following the skill directory itself. The same Central skill linked into
//! two platform directories is therefore two locations, while two platform
//! directories that link to each other are one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::db::repos::{agents_repo, projects_repo, settings_repo, skills_repo};
use crate::db::{Agent, DbPool, Project, ProjectSkillInstallation};
use crate::services::agents::agent_to_cached_status;
use crate::services::agents::visibility::{
    visible_agents, CategoryVisibility, CATEGORY_VISIBILITY_KEY,
};
use crate::services::installation::project::project_relative_skills_dir;

use super::error::ProjectsError;
use super::scan::select_universal_representative;

pub(super) const ORIGIN_CENTRAL: &str = "central";

/// Identity of a platform skills directory in a project, such as
/// `<project>/.agents/skills`. Skills are installed *into* one of these.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct SkillsDirId(String);

impl SkillsDirId {
    /// Reads the filesystem to resolve links.
    pub fn of(dir: &Path) -> Self {
        Self(crate::paths::resolved_path_key(dir))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Identity of one installed skill directory (or link), such as
/// `<project>/.agents/skills/review`. Removal and reading act on one of these.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct SkillLocationId(String);

impl SkillLocationId {
    /// Reads the filesystem to resolve links above the skill directory.
    pub fn of(skill_dir: &Path) -> Self {
        LocationKeys::default().locate(skill_dir).1
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectSkillOrigin {
    Central,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectLinkType {
    Symlink,
    /// A real directory; removing it deletes its files.
    Copy,
}

impl ProjectLinkType {
    pub(super) fn from_stored(value: &str) -> Self {
        if value == "symlink" {
            Self::Symlink
        } else {
            Self::Copy
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Symlink => "symlink",
            Self::Copy => "copy",
        }
    }
}

/// A platform that uses a directory, whether or not it has a record there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLocationMember {
    pub agent_id: String,
    pub display_name: String,
    /// Enabled, and in a platform category the user shows.
    pub visible: bool,
}

/// One place a skill is installed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSkillLocation {
    pub id: SkillLocationId,
    /// Matches [`ProjectInstallTarget::id`], except in a legacy directory.
    pub skills_dir: SkillsDirId,
    pub path: String,
    pub file_path: String,
    pub link_type: ProjectLinkType,
    pub symlink_target: Option<String>,
    pub members: Vec<ProjectLocationMember>,
}

/// One card: a Central skill with all its locations, or one directory of a
/// skill that belongs to the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInstalledSkill {
    pub skill_id: String,
    pub name: String,
    pub description: Option<String>,
    pub origin: ProjectSkillOrigin,
    /// Never empty; exactly one when `origin` is `Project`.
    pub locations: Vec<ProjectSkillLocation>,
}

/// What keeps an install out of a directory's slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectOccupant {
    /// A recorded skill that belongs to the project, a directory or a link.
    ProjectSkill,
    Directory,
    Link,
    File,
}

/// A directory of the project that skills can be installed into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInstallTarget {
    pub id: SkillsDirId,
    pub path: String,
    /// The enabled platform an install is recorded for.
    pub writer_agent_id: String,
    pub members: Vec<ProjectLocationMember>,
    /// What the directory holds, by [`slot_name`].
    #[serde(skip)]
    entries: HashMap<String, ProjectOccupant>,
}

impl ProjectInstallTarget {
    /// A target whose directory holds nothing yet.
    pub fn new(
        id: SkillsDirId,
        path: String,
        writer_agent_id: String,
        members: Vec<ProjectLocationMember>,
    ) -> Self {
        Self {
            id,
            path,
            writer_agent_id,
            members,
            entries: HashMap::new(),
        }
    }

    /// Record what the directory holds under `name`.
    pub fn occupy(&mut self, name: &str, occupant: ProjectOccupant) {
        self.entries.insert(slot_name(name), occupant);
    }

    /// Whether any platform using this directory is shown to the user.
    pub fn visible(&self) -> bool {
        self.members.iter().any(|member| member.visible)
    }

    /// What installing `skill_id` here would find in the way. Ask only for a
    /// skill without a location in this directory: its own files count too.
    pub fn occupant(&self, skill_id: &str) -> Option<ProjectOccupant> {
        // Asked for every skill of Central; most directories are empty.
        if self.entries.is_empty() {
            return None;
        }
        self.entries.get(&slot_name(skill_id)).copied()
    }
}

/// How an entry of a skills directory is compared: Windows ignores case.
fn slot_name(name: &str) -> String {
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.to_string()
    }
}

/// The entries of a skills directory, listed once for all skills. A directory
/// that cannot be read reports none; an install then gives the reason.
fn entries_blocking(dir: &Path) -> HashMap<String, ProjectOccupant> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            let occupant = if kind.is_symlink() {
                ProjectOccupant::Link
            } else if kind.is_dir() {
                ProjectOccupant::Directory
            } else {
                ProjectOccupant::File
            };
            Some((slot_name(&entry.file_name().to_string_lossy()), occupant))
        })
        .collect()
}

/// Everything installed in a project, and everywhere it can be installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSkillLayout {
    pub installed: Vec<ProjectInstalledSkill>,
    pub targets: Vec<ProjectInstallTarget>,
}

/// Location ids for many paths; each directory is resolved once.
#[derive(Default)]
struct LocationKeys {
    dirs: HashMap<PathBuf, SkillsDirId>,
}

impl LocationKeys {
    fn dir(&mut self, dir: &Path) -> SkillsDirId {
        if let Some(id) = self.dirs.get(dir) {
            return id.clone();
        }
        let id = SkillsDirId::of(dir);
        self.dirs.insert(dir.to_path_buf(), id.clone());
        id
    }

    fn locate(&mut self, skill_dir: &Path) -> (SkillsDirId, SkillLocationId) {
        let dir = self.dir(skill_dir.parent().unwrap_or(skill_dir));
        let name = skill_dir
            .file_name()
            .map(|name| slot_name(&name.to_string_lossy()))
            .unwrap_or_default();
        let id = SkillLocationId(format!("{}/{name}", dir.0));
        (dir, id)
    }
}

/// A stored row and the location its path names.
#[derive(Debug, Clone)]
pub(crate) struct LocatedRow {
    pub(super) id: SkillLocationId,
    skills_dir: SkillsDirId,
    pub(crate) row: ProjectSkillInstallation,
}

impl LocatedRow {
    fn slot(&self) -> String {
        let name = Path::new(&self.row.installed_path).file_name();
        name.map(|name| slot_name(&name.to_string_lossy()))
            .unwrap_or_default()
    }
}

pub(super) fn locate_rows_blocking(rows: Vec<ProjectSkillInstallation>) -> Vec<LocatedRow> {
    let mut keys = LocationKeys::default();
    rows.into_iter()
        .map(|row| {
            let (skills_dir, id) = keys.locate(Path::new(&row.installed_path));
            LocatedRow {
                id,
                skills_dir,
                row,
            }
        })
        .collect()
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ProjectsError> {
    crate::fs_util::run_blocking_fs_with(
        "project location lookup",
        move || Ok(task()),
        ProjectsError::task_join,
    )
    .await
}

pub(super) async fn locate_rows(
    rows: Vec<ProjectSkillInstallation>,
) -> Result<Vec<LocatedRow>, ProjectsError> {
    blocking(move || locate_rows_blocking(rows)).await
}

/// The rows of one location, Central ones first: they describe it.
struct LocationRows<'a>(Vec<&'a LocatedRow>);

impl<'a> LocationRows<'a> {
    fn first(&self) -> &'a LocatedRow {
        self.0[0]
    }

    /// A directory registered as Central for any platform is Central.
    fn origin(&self) -> ProjectSkillOrigin {
        if self.first().row.source_origin == ORIGIN_CENTRAL {
            ProjectSkillOrigin::Central
        } else {
            ProjectSkillOrigin::Project
        }
    }
}

/// The one grouping rule: rows, to locations, to cards. The number of cards
/// is a project's skill count.
fn group(rows: &[LocatedRow]) -> Vec<Vec<LocationRows<'_>>> {
    let mut order: Vec<&LocatedRow> = rows.iter().collect();
    order.sort_by(|a, b| {
        (a.row.source_origin != ORIGIN_CENTRAL)
            .cmp(&(b.row.source_origin != ORIGIN_CENTRAL))
            .then_with(|| a.row.agent_id.cmp(&b.row.agent_id))
    });
    let mut by_location: HashMap<&SkillLocationId, Vec<&LocatedRow>> = HashMap::new();
    for row in order {
        by_location.entry(&row.id).or_default().push(row);
    }
    let mut locations: Vec<_> = by_location.into_values().map(LocationRows).collect();
    locations.sort_by(|a, b| a.first().id.cmp(&b.first().id));

    let mut cards: Vec<Vec<LocationRows>> = Vec::new();
    let mut central: HashMap<&str, usize> = HashMap::new();
    for location in locations {
        if location.origin() == ProjectSkillOrigin::Central {
            let index = *central
                .entry(&location.first().row.skill_id)
                .or_insert(cards.len());
            if let Some(card) = cards.get_mut(index) {
                card.push(location);
                continue;
            }
        }
        cards.push(vec![location]);
    }
    cards
}

/// Skills installed in one project.
pub(super) async fn installed_skill_count(
    pool: &DbPool,
    project_id: &str,
) -> Result<usize, ProjectsError> {
    let rows = projects_repo::list_project_skill_installations(pool, project_id).await?;
    blocking(move || group(&locate_rows_blocking(rows)).len()).await
}

/// Skills installed in every project, by project id. A project without any is
/// absent.
pub(super) async fn installed_skill_counts(
    pool: &DbPool,
) -> Result<HashMap<String, usize>, ProjectsError> {
    let rows = projects_repo::list_all_project_skill_installations(pool).await?;
    blocking(move || {
        let mut projects: HashMap<String, Vec<LocatedRow>> = HashMap::new();
        for row in locate_rows_blocking(rows) {
            projects
                .entry(row.row.project_id.clone())
                .or_default()
                .push(row);
        }
        projects
            .into_iter()
            .map(|(id, rows)| (id, group(&rows).len()))
            .collect()
    })
    .await
}

/// Rows written before names were stored fall back to the Central skill.
pub(super) async fn fill_missing_names(
    pool: &DbPool,
    rows: &mut [ProjectSkillInstallation],
) -> Result<(), ProjectsError> {
    let ids: Vec<String> = rows
        .iter()
        .filter(|row| row.name.trim().is_empty())
        .map(|row| row.skill_id.clone())
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let skills = skills_repo::get_skills_by_ids(pool, &ids).await?;
    for row in rows.iter_mut().filter(|row| row.name.trim().is_empty()) {
        match skills.get(&row.skill_id) {
            Some(skill) => {
                row.name = skill.name.clone();
                row.description = skill.description.clone();
            }
            None => {
                row.name = row.skill_id.clone();
                row.description = None;
            }
        }
    }
    Ok(())
}

/// A directory some platforms write project skills to. Not always a target:
/// all of them may be disabled.
struct WriteDir {
    id: SkillsDirId,
    path: PathBuf,
    /// Registry order.
    agents: Vec<Agent>,
}

fn write_dirs_blocking(root: &Path, agents: &[Agent]) -> Vec<WriteDir> {
    let mut keys = LocationKeys::default();
    let mut dirs: Vec<WriteDir> = Vec::new();
    for agent in agents {
        // Central, and platforms without a project directory, are refused here.
        let Ok(relative) = project_relative_skills_dir(agent) else {
            continue;
        };
        let path = root.join(relative);
        let id = keys.dir(&path);
        match dirs.iter_mut().find(|dir| dir.id == id) {
            Some(dir) => dir.agents.push(agent.clone()),
            None => dirs.push(WriteDir {
                id,
                path,
                agents: vec![agent.clone()],
            }),
        }
    }
    dirs
}

impl WriteDir {
    /// The platform an install is recorded for: an enabled one, preferably
    /// shown, preferably the one a scan would report.
    fn writer(&self, visible: &HashSet<String>) -> Option<&Agent> {
        let enabled: Vec<&Agent> = self.agents.iter().filter(|a| a.is_enabled).collect();
        let shown: Vec<&Agent> = enabled
            .iter()
            .copied()
            .filter(|a| visible.contains(&a.id))
            .collect();
        let candidates = if shown.is_empty() { enabled } else { shown };
        select_universal_representative(candidates.iter().copied())
            .or_else(|| candidates.first().copied())
    }
}

/// The platforms as the user configured them.
struct Platforms {
    agents: Vec<Agent>,
    visible: HashSet<String>,
}

impl Platforms {
    async fn load(pool: &DbPool) -> Result<Self, ProjectsError> {
        let agents = agents_repo::get_all_agents(pool).await?;
        let raw = settings_repo::get_setting(pool, CATEGORY_VISIBILITY_KEY).await?;
        let statuses: Vec<_> = agents.iter().cloned().map(agent_to_cached_status).collect();
        let visibility = CategoryVisibility::resolve(raw.as_deref(), &statuses);
        let visible = visible_agents(&statuses, visibility)
            .into_iter()
            .map(|agent| agent.id.clone())
            .collect();
        Ok(Self { agents, visible })
    }

    /// `ids` in registry order, then platforms that no longer exist.
    fn members(&self, ids: &HashSet<&str>) -> Vec<ProjectLocationMember> {
        let known = self.agents.iter().filter(|a| ids.contains(a.id.as_str()));
        let mut members: Vec<_> = known
            .map(|agent| ProjectLocationMember {
                agent_id: agent.id.clone(),
                display_name: agent.display_name.clone(),
                visible: self.visible.contains(&agent.id),
            })
            .collect();
        let mut gone: Vec<&str> = ids
            .iter()
            .copied()
            .filter(|id| !self.agents.iter().any(|agent| agent.id == *id))
            .collect();
        gone.sort_unstable();
        members.extend(gone.into_iter().map(|id| ProjectLocationMember {
            agent_id: id.to_string(),
            display_name: id.to_string(),
            visible: false,
        }));
        members
    }

    fn location(&self, rows: &LocationRows<'_>, dirs: &[WriteDir]) -> ProjectSkillLocation {
        let first = rows.first();
        // A legacy directory belongs to the platforms recorded in it; any
        // other directory also to those that would write to it.
        let mut ids: HashSet<&str> = rows.0.iter().map(|r| r.row.agent_id.as_str()).collect();
        if let Some(dir) = dirs.iter().find(|dir| dir.id == first.skills_dir) {
            ids.extend(dir.agents.iter().map(|agent| agent.id.as_str()));
        }
        ProjectSkillLocation {
            id: first.id.clone(),
            skills_dir: first.skills_dir.clone(),
            path: first.row.installed_path.clone(),
            file_path: first.row.file_path.clone(),
            link_type: link_type(rows.0.iter().map(|row| &row.row)),
            symlink_target: first.row.symlink_target.clone(),
            members: self.members(&ids),
        }
    }

    fn target(&self, dir: &WriteDir) -> Option<ProjectInstallTarget> {
        let writer = dir.writer(&self.visible)?;
        let ids = dir.agents.iter().map(|agent| agent.id.as_str()).collect();
        Some(ProjectInstallTarget::new(
            dir.id.clone(),
            crate::paths::normalize_stored_path(&dir.path.to_string_lossy()),
            writer.id.clone(),
            self.members(&ids),
        ))
    }
}

/// Rows of one directory can disagree after a reinstall with another method.
/// Only call it a link when none of them says otherwise: a link is removed
/// without asking.
pub(super) fn link_type<'a>(
    mut rows: impl Iterator<Item = &'a ProjectSkillInstallation>,
) -> ProjectLinkType {
    if rows.all(|row| ProjectLinkType::from_stored(&row.link_type) == ProjectLinkType::Symlink) {
        ProjectLinkType::Symlink
    } else {
        ProjectLinkType::Copy
    }
}

pub(super) async fn require_project(pool: &DbPool, id: &str) -> Result<Project, ProjectsError> {
    projects_repo::get_project_by_id(pool, id)
        .await?
        .ok_or_else(|| ProjectsError::ProjectNotFound(id.to_string()))
}

/// The installed skills of a project as cards, and its install targets.
pub async fn get_project_skill_layout_impl(
    pool: &DbPool,
    project_id: &str,
) -> Result<ProjectSkillLayout, ProjectsError> {
    let project = require_project(pool, project_id).await?;
    let platforms = Platforms::load(pool).await?;
    let mut rows = projects_repo::list_project_skill_installations(pool, project_id).await?;
    fill_missing_names(pool, &mut rows).await?;
    blocking(move || {
        let dirs = write_dirs_blocking(Path::new(&project.path), &platforms.agents);
        let rows = locate_rows_blocking(rows);
        let mut installed: Vec<_> = group(&rows)
            .into_iter()
            .map(|locations| {
                let card = &locations[0].first().row;
                ProjectInstalledSkill {
                    skill_id: card.skill_id.clone(),
                    name: card.name.clone(),
                    description: card.description.clone(),
                    origin: locations[0].origin(),
                    locations: locations
                        .iter()
                        .map(|rows| platforms.location(rows, &dirs))
                        .collect(),
                }
            })
            .collect();
        installed.sort_by_cached_key(|card| {
            (card.name.to_lowercase(), card.skill_id.clone(), card.origin)
        });
        let targets = dirs
            .iter()
            .filter_map(|dir| {
                let mut target = platforms.target(dir)?;
                target.entries = entries_blocking(&dir.path);
                for row in rows.iter().filter(|row| row.skills_dir == dir.id) {
                    if row.row.source_origin != ORIGIN_CENTRAL {
                        target
                            .entries
                            .insert(row.slot(), ProjectOccupant::ProjectSkill);
                    }
                }
                Some(target)
            })
            .collect();
        ProjectSkillLayout { installed, targets }
    })
    .await
}

/// The install target `id` of a project; an unknown or legacy one is refused.
pub(super) async fn require_target(
    pool: &DbPool,
    project: &Project,
    id: &SkillsDirId,
) -> Result<ProjectInstallTarget, ProjectsError> {
    let platforms = Platforms::load(pool).await?;
    let root = PathBuf::from(&project.path);
    let wanted = id.clone();
    blocking(move || {
        write_dirs_blocking(&root, &platforms.agents)
            .iter()
            .find(|dir| dir.id == wanted)
            .and_then(|dir| platforms.target(dir))
    })
    .await?
    .ok_or_else(|| ProjectsError::LocationNotInstallable(id.as_str().to_string()))
}

/// Every stored row of a project with its location.
pub(crate) struct ProjectLocations {
    root: PathBuf,
    rows: Vec<LocatedRow>,
}

impl ProjectLocations {
    pub(crate) async fn load(pool: &DbPool, project: &Project) -> Result<Self, ProjectsError> {
        let mut rows = projects_repo::list_project_skill_installations(pool, &project.id).await?;
        rows.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));
        Ok(Self {
            root: PathBuf::from(&project.path),
            rows: locate_rows(rows).await?,
        })
    }

    pub(super) fn at(&self, id: &SkillLocationId) -> Vec<&ProjectSkillInstallation> {
        self.rows
            .iter()
            .filter(|row| row.id == *id)
            .map(|row| &row.row)
            .collect()
    }

    /// The rows of the directory a platform has `skill_id` in, its own first.
    /// A platform without a record of its own still shares the directory it
    /// writes to. Empty when the skill is not installed for it.
    pub(crate) async fn for_agent(
        &self,
        skill_id: &str,
        agent_id: &str,
        agent: Option<&Agent>,
    ) -> Result<Vec<&ProjectSkillInstallation>, ProjectsError> {
        let own = self
            .rows
            .iter()
            .find(|row| row.row.skill_id == skill_id && row.row.agent_id == agent_id);
        let id = match own {
            Some(own) => own.id.clone(),
            None => {
                let Some(relative) = agent.and_then(|a| project_relative_skills_dir(a).ok()) else {
                    return Ok(Vec::new());
                };
                let path = self.root.join(relative).join(skill_id);
                blocking(move || SkillLocationId::of(&path)).await?
            }
        };
        let mut rows = self.at(&id);
        rows.sort_by_key(|row| row.agent_id != agent_id);
        Ok(rows)
    }
}
