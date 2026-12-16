use super::*;
use crate::models::central::library::check_target;
use skillport_core::operations::projects as api;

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
    Uninstall(String, String, String),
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
    Uninstalled(String, String, String),
}

pub trait ProjectsSource: Send + Sync + 'static {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>>;
    fn set_pinned(&self, id: String, pinned: bool) -> CoreFuture<()>;
    fn rescan(&self, id: String) -> CoreFuture<u32>;
    fn details(&self, id: String) -> CoreFuture<Details>;
    fn change(&self, change: Change) -> CoreFuture<Changed>;
}

pub struct Details {
    pub summaries: HashMap<String, String>,
    pub skills: Vec<ProjectSkillDto>,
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
            let skills = api::get_project_skills(&state, id.clone()).await?;
            let last_scanned_at = api::list_projects(&state)
                .await?
                .into_iter()
                .find(|p| p.id == id)
                .and_then(|p| p.last_scanned_at);
            let ids = skills
                .iter()
                .filter(|s| s.source_origin == "central")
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
                skills,
                last_scanned_at,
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
                Change::Uninstall(id, skill, agent) => {
                    api::uninstall_skill_from_project(
                        &state,
                        id.clone(),
                        skill.clone(),
                        agent.clone(),
                    )
                    .await?;
                    Ok(Changed::Uninstalled(id, skill, agent))
                }
                Change::Remove(id, uninstall) => {
                    api::remove_project(&state, id.clone(), uninstall).await?;
                    Ok(Changed::Removed(id))
                }
            }
        })
    }
}
