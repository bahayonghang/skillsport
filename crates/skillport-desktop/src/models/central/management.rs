//! Central commands retain their 1.x operation boundary, audit and locks.
//! A target change retires the UI result without dropping an in-flight write.
use super::{spawn_core, state_error, task_error, CentralModel};
use crate::views::central::actions::{InstallRequest, Uninstall};
use crate::views::platform::Batch;
use crate::views::platform_targets::is_global_member;
use gpui::{App, AppContext as _, Context, EventEmitter, Task};
use skillport_core::ipc_error::{IpcError, IpcResult};
use skillport_core::operations::{linker, skills};
use skillport_core::services::central_skills::{
    BatchDeleteCentralSkillPreviewResult, BatchDeleteCentralSkillRequest,
};
use skillport_core::AppState;

pub enum Change {
    RemovePlatform,
    Install(Vec<String>, InstallRequest),
    Uninstall(Uninstall),
    Delete(Vec<BatchDeleteCentralSkillRequest>),
}

#[derive(Default, Clone)]
pub struct Report {
    pub succeeded: usize,
    pub skipped: usize,
    pub failed: Vec<(String, String, IpcError)>,
}

pub struct Finished {
    pub refresh: bool,
    pub projects: bool,
    pub result: IpcResult<Report>,
}

impl EventEmitter<Finished> for CentralModel {}

/// Published when an inline card platform toggle finishes and triggers Core read-back.
pub struct PlatformToggled {
    pub skill_id: String,
    pub platform_id: String,
    pub result: IpcResult<()>,
}

impl EventEmitter<PlatformToggled> for CentralModel {}

impl CentralModel {
    pub(crate) fn platform_settings(
        &self,
        target: &str,
    ) -> Option<std::sync::Arc<dyn crate::models::settings_data::SettingsDataSource>> {
        let source = crate::models::settings_data::CoreSettingsDataSource::for_target(
            self.core.clone()?,
            target.into(),
        );
        Some(std::sync::Arc::new(source))
    }

    pub fn preview_delete(
        &self,
        expected: &str,
        ids: Vec<String>,
        cx: &App,
    ) -> Task<IpcResult<BatchDeleteCentralSkillPreviewResult>> {
        let core = self.core.clone();
        let target = expected.to_owned();
        let work = spawn_core(cx, async move {
            let state = core
                .ok_or_else(task_error)?
                .get()
                .await
                .map_err(state_error)?;
            AppState::for_target(&target, skills::preview_delete_central_skills(&state, ids)).await
        });
        cx.background_spawn(async move { work.await.unwrap_or_else(|_| Err(task_error())) })
    }

    pub fn mutating(&self) -> bool {
        self.mutating
    }

    pub fn change(&mut self, change: Change, expected: &str, cx: &mut Context<Self>) -> bool {
        self.change_checked(change, expected, None, cx)
    }

    pub(crate) fn change_checked(
        &mut self,
        change: Change,
        expected: &str,
        source: Option<Batch>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.mutating
            || self
                .library
                .as_ref()
                .is_none_or(|lib| lib.target != expected)
        {
            return false;
        }
        let Some(core) = self.core.clone() else {
            return false;
        };
        let target = expected.to_owned();
        let epoch = self.target_epoch;
        let projects = matches!(&change, Change::Install(_,plan) if plan.project.is_some());
        self.mutating = true;
        cx.notify();
        let work = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            AppState::for_target(&target, async {
                if let Some(source) = &source {
                    let current =
                        skills::get_skills_by_agent(&state, source.agent().to_owned()).await?;
                    if !source.valid(&current) {
                        return Err(IpcError::from(
                            "platform skill observation changed".to_owned(),
                        ));
                    }
                }
                change.run(&state, source).await
            })
            .await
        });
        cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |model, cx| {
                if model.target_epoch != epoch {
                    return;
                }
                model.mutating = false;
                let refresh = result.is_ok();
                if refresh {
                    model.reload(cx);
                }
                cx.emit(Finished {
                    refresh,
                    projects,
                    result,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        true
    }

    /// Toggle a single Central skill on one platform through the core bridge,
    /// refusing locked/shared-root platforms and reconciling via Core read-back.
    pub fn toggle_platform(
        &mut self,
        skill_id: String,
        platform_id: String,
        expected: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = (skill_id.clone(), platform_id.clone());
        if self.mutating || self.toggling.contains(&key) || self.reconciling.contains(&key) {
            return false;
        }
        let Some(library) = self.library.as_ref().filter(|lib| lib.target == expected) else {
            return false;
        };
        let Some(row) = library.rows.iter().find(|r| r.skill.id == skill_id) else {
            return false;
        };
        let universal = is_global_member(&platform_id);
        let matches_slot = |id: &str| id == platform_id || (universal && is_global_member(id));
        if row
            .skill
            .shared_root_agents
            .iter()
            .any(|id| matches_slot(id))
        {
            return false;
        }
        let uninstall_agents: Vec<String> = row
            .skill
            .linked_agents
            .iter()
            .filter(|id| matches_slot(id) && !row.skill.shared_root_agents.contains(*id))
            .cloned()
            .collect();
        let Some(core) = self.core.clone() else {
            return false;
        };
        let target = expected.to_owned();
        let epoch = self.target_epoch;
        self.toggling.insert(key.clone());
        self.toggling_version += 1;
        cx.notify();

        let task_skill = skill_id.clone();
        let task_platform = platform_id.clone();
        let work = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            AppState::for_target(&target, async {
                if uninstall_agents.is_empty() {
                    linker::install_skill_to_agent(&state, task_skill, task_platform, None)
                        .await
                        .map(|_| ())
                } else {
                    for agent_id in uninstall_agents {
                        linker::uninstall_skill_from_agent(
                            &state,
                            task_skill.clone(),
                            agent_id,
                            None,
                        )
                        .await?;
                    }
                    Ok(())
                }
            })
            .await
        });
        cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |model, cx| {
                if model.target_epoch != epoch {
                    return;
                }
                model.toggling.remove(&key);
                if result.is_ok() {
                    model.reconciling.insert(key);
                }
                model.toggling_version += 1;
                model.reload(cx);
                cx.emit(PlatformToggled {
                    skill_id,
                    platform_id,
                    result,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        true
    }
}

impl Change {
    async fn run(self, state: &AppState, source: Option<Batch>) -> IpcResult<Report> {
        match self {
            Self::RemovePlatform => {
                let source = source.ok_or_else(task_error)?;
                let agent = source.agent().to_owned();
                let mut requests = source.requests();
                if requests.len() == 1 {
                    let request = requests.remove(0);
                    linker::uninstall_skill_from_agent(
                        state,
                        request.skill_id,
                        agent,
                        request.row_id,
                    )
                    .await?;
                    return Ok(Report {
                        succeeded: 1,
                        ..Default::default()
                    });
                }
                let result =
                    linker::batch_uninstall_skills_from_agent(state, agent.clone(), requests)
                        .await?;
                Ok(Report {
                    succeeded: result.succeeded.len(),
                    failed: result
                        .failed
                        .into_iter()
                        .map(|f| {
                            (
                                source.failure_key(&f.skill_id, f.row_id.as_deref()),
                                agent.clone(),
                                IpcError::from(f.error),
                            )
                        })
                        .collect(),
                    ..Default::default()
                })
            }
            Self::Delete(mut requests) => {
                if requests.len() == 1 {
                    let item = requests.remove(0);
                    skills::delete_central_skill(
                        state,
                        item.skill_id,
                        item.remove_agent_ids,
                        Some(item.force),
                    )
                    .await?;
                    return Ok(Report {
                        succeeded: 1,
                        ..Report::default()
                    });
                }
                let result = skills::delete_central_skills(state, requests).await?;
                Ok(Report {
                    succeeded: result.succeeded.len(),
                    skipped: 0,
                    failed: result
                        .failed
                        .into_iter()
                        .map(|item| {
                            (
                                item.skill_id,
                                String::new(),
                                IpcError::from(format!("{}:", item.error_code.unwrap_or_default())),
                            )
                        })
                        .collect(),
                })
            }
            Self::Uninstall(plan) => {
                let mut report = Report {
                    skipped: plan.only_shared.len() + plan.no_installs.len(),
                    ..Report::default()
                };
                for (agent, requests) in plan.groups {
                    let ids: Vec<_> = requests.iter().map(|r| r.skill_id.clone()).collect();
                    match linker::batch_uninstall_skills_from_agent(state, agent.clone(), requests)
                        .await
                    {
                        Ok(result) => {
                            report.succeeded += result.succeeded.len();
                            report
                                .failed
                                .extend(result.failed.into_iter().map(|failure| {
                                    (
                                        failure.skill_id,
                                        agent.clone(),
                                        IpcError::from(failure.error),
                                    )
                                }));
                        }
                        Err(error) => report
                            .failed
                            .extend(ids.into_iter().map(|id| (id, agent.clone(), error.clone()))),
                    }
                }
                Ok(report)
            }
            Self::Install(skills, plan) => {
                let method = Some(if plan.symlink { "symlink" } else { "copy" }.to_owned());
                if let [id] = skills.as_slice() {
                    if plan.project.is_none() {
                        let result =
                            linker::batch_install_to_agents(state, id.clone(), plan.agents, method)
                                .await?;
                        return Ok(Report {
                            succeeded: result.succeeded.len(),
                            skipped: result.skipped.len(),
                            failed: result
                                .failed
                                .into_iter()
                                .map(|item| (id.clone(), item.agent_id, IpcError::from(item.error)))
                                .collect(),
                        });
                    }
                }
                let result = linker::batch_install_central_skills(
                    state,
                    skills,
                    plan.agents,
                    method,
                    plan.project,
                )
                .await?;
                Ok(Report {
                    succeeded: result.succeeded.len(),
                    skipped: result.skipped.len(),
                    failed: result
                        .failed
                        .into_iter()
                        .map(|item| (item.skill_id, item.agent_id, IpcError::from(item.error)))
                        .collect(),
                })
            }
        }
    }
}
