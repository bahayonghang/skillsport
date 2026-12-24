use super::*;
use crate::models::central::library::check_target;
use crate::views::skill_document::SkillDocument;
use skillport_core::operations::projects as api;
use skillport_core::services::projects::{LocationInstall, ProjectSkillOrigin};

pub enum Change {
    Add(std::path::PathBuf),
    Rename(String, String),
    Remove(String, bool),
    Install {
        id: String,
        skill: String,
        agents: Vec<String>,
        symlink: bool,
    },
    /// Link or copy one skill into one directory; nothing there is replaced.
    InstallAt {
        id: String,
        skill: String,
        target: SkillsDirId,
        symlink: bool,
    },
    RemoveLocations {
        id: String,
        skill: String,
        seen: Vec<Seen>,
    },
}

#[derive(Debug)]
pub enum Changed {
    Added(ProjectDto),
    Renamed(String, String),
    Removed(String),
    Installed {
        id: String,
        skill: String,
        installed: usize,
        failed: Vec<(String, IpcError)>,
    },
    InstalledAt {
        id: String,
        skill: String,
        outcome: LocationInstall,
    },
    RemovedLocations {
        id: String,
        skill: String,
        failed: Vec<(SkillLocationId, IpcError)>,
    },
    Batch(Batch),
}

pub trait ProjectsSource: Send + Sync + 'static {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>>;
    fn set_pinned(&self, id: String, pinned: bool) -> CoreFuture<()>;
    fn rescan(&self, id: String) -> CoreFuture<u32>;
    fn details(&self, id: String) -> CoreFuture<Details>;
    /// Read the skill of the project at `location`; nothing is written.
    fn preview(&self, id: String, location: SkillLocationId) -> CoreFuture<Preview>;
    fn change(&self, change: Change) -> CoreFuture<Changed>;
}

pub struct Details {
    pub summaries: HashMap<String, String>,
    pub layout: ProjectSkillLayout,
    pub last_scanned_at: Option<String>,
}

pub struct CoreProjectsSource {
    core: CoreState,
    events: Arc<dyn EventSink>,
}

impl CoreProjectsSource {
    pub fn new(core: CoreState, events: Arc<dyn EventSink>) -> Self {
        Self { core, events }
    }

    fn local(&self) -> CoreFuture<Arc<skillport_core::AppState>> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            Ok(state)
        })
    }
}

impl ProjectsSource for CoreProjectsSource {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        let local = self.local();
        Box::pin(async move { api::list_projects(local.await?.as_ref()).await })
    }
    fn set_pinned(&self, id: String, pinned: bool) -> CoreFuture<()> {
        let local = self.local();
        Box::pin(async move { api::set_project_pinned(local.await?.as_ref(), id, pinned).await })
    }
    fn rescan(&self, id: String) -> CoreFuture<u32> {
        let local = self.local();
        let events = self.events.clone();
        Box::pin(async move { api::rescan_project(local.await?.as_ref(), events, id).await })
    }
    fn details(&self, id: String) -> CoreFuture<Details> {
        let local = self.local();
        Box::pin(async move {
            let state = local.await?;
            let layout = api::get_project_skill_layout(&state, id.clone()).await?;
            let last_scanned_at = api::list_projects(&state)
                .await?
                .into_iter()
                .find(|p| p.id == id)
                .and_then(|p| p.last_scanned_at);
            let ids = layout
                .installed
                .iter()
                .filter(|s| s.origin == ProjectSkillOrigin::Central)
                .map(|s| s.skill_id.clone())
                .collect::<Vec<_>>();
            // Like the 1.x card, read only cached Chinese summaries. Failure must not hide a project.
            let summaries = if ids.is_empty() {
                HashMap::new()
            } else {
                skillport_core::operations::marketplace::get_skill_explanation_summaries(
                    &state,
                    ids,
                    "zh".into(),
                )
                .await
                .unwrap_or_else(|_| {
                    tracing::warn!(
                        code = "project_summary_read_failed",
                        "Cached summaries unavailable"
                    );
                    HashMap::new()
                })
            };
            Ok(Details {
                summaries,
                layout,
                last_scanned_at,
            })
        })
    }
    fn preview(&self, id: String, location: SkillLocationId) -> CoreFuture<Preview> {
        let local = self.local();
        Box::pin(async move {
            let state = local.await?;
            let document = "SKILL.md".to_owned();
            let (document, files) = tokio::join!(
                api::read_project_skill_file(&state, id.clone(), location.clone(), document),
                api::list_project_skill_files(&state, id.clone(), location.clone())
            );
            Ok(Preview {
                document: document.map(SkillDocument::parse),
                files: files.map(Arc::new),
            })
        })
    }
    fn change(&self, change: Change) -> CoreFuture<Changed> {
        let local = self.local();
        let events = self.events.clone();
        Box::pin(async move {
            let state = local.await?;
            match change {
                Change::Add(path) => {
                    let path = api::pick_project_folder(&state, async { Ok(Some(path)) })
                        .await?
                        .ok_or_else(task_error)?;
                    api::add_project(&state, events, path)
                        .await
                        .map(Changed::Added)
                }
                Change::Rename(id, name) => {
                    api::rename_project(&state, id.clone(), name.clone()).await?;
                    Ok(Changed::Renamed(id, name))
                }
                Change::Install {
                    id,
                    skill,
                    agents,
                    symlink,
                } => {
                    let method = if symlink { "symlink" } else { "copy" };
                    let mut failed = Vec::new();
                    let mut installed = 0;
                    for agent in agents {
                        let result = async {
                            check_target(&state, "local").await?;
                            api::install_skill_to_project(
                                &state,
                                id.clone(),
                                skill.clone(),
                                agent.clone(),
                                method.into(),
                            )
                            .await
                        }
                        .await;
                        match result {
                            Ok(_) => installed += 1,
                            Err(e) => failed.push((agent, e)),
                        }
                    }
                    Ok(Changed::Installed {
                        id,
                        skill,
                        installed,
                        failed,
                    })
                }
                Change::InstallAt {
                    id,
                    skill,
                    target,
                    symlink,
                } => {
                    let method = if symlink { "symlink" } else { "copy" };
                    let outcome = api::install_project_skill_at(
                        &state,
                        id.clone(),
                        skill.clone(),
                        target,
                        method.into(),
                    )
                    .await?;
                    Ok(Changed::InstalledAt { id, skill, outcome })
                }
                Change::RemoveLocations { id, skill, seen } => {
                    let mut failed = Vec::new();
                    for Seen {
                        location,
                        link_type,
                    } in seen
                    {
                        let result = async {
                            check_target(&state, "local").await?;
                            let (id, location) = (id.clone(), location.clone());
                            api::remove_project_skill_location(&state, id, location, link_type)
                                .await
                        }
                        .await;
                        if let Err(e) = result {
                            failed.push((location, e));
                        }
                    }
                    Ok(Changed::RemovedLocations { id, skill, failed })
                }
                Change::Remove(id, uninstall) => {
                    api::remove_project(&state, id.clone(), uninstall).await?;
                    Ok(Changed::Removed(id))
                }
            }
        })
    }
}
