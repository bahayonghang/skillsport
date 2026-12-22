//! Central commands retain their 1.x operation boundary, audit and locks.
//! A target change retires the UI result without dropping an in-flight write.
use super::{spawn_core, state_error, task_error, CentralModel};
use crate::views::central::actions::{InstallRequest, Uninstall};
use crate::views::platform::Batch;
use crate::views::platform_targets::matches_platform_slot;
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
    pub target: String,
    pub refresh: bool,
    pub projects: bool,
    pub result: IpcResult<Report>,
}

impl EventEmitter<Finished> for CentralModel {}

/// Cross-page request to open the standard single-skill Install dialog
/// (`central-manage`) for `skill_id` on `target`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenInstall {
    pub skill_id: String,
    pub target: String,
}

impl EventEmitter<OpenInstall> for CentralModel {}

/// Why the quick "Install to Platform" entry is temporarily disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallBlockReason {
    TargetSwitching,
    Mutating,
    NotReady,
    Projecting,
    MissingSkill,
}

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

    /// Strict precondition gate shared by the Skill Detail quick-install button
    /// and [`CentralModel::request_install`] so clicks never silently no-op.
    pub fn install_readiness(
        &self,
        skill_id: &str,
        observed_target: &str,
        target: &crate::models::target::TargetState,
    ) -> Result<(), InstallBlockReason> {
        let active = target.active();
        if target.switching().is_some() || active.id != observed_target {
            return Err(InstallBlockReason::TargetSwitching);
        }
        if self.mutating {
            return Err(InstallBlockReason::Mutating);
        }
        let live = target.is_resolved()
            && (active.kind != skillport_core::targets::TargetKind::Ssh
                || target.reachability()
                    == &crate::models::target::Reachability::Reachable(active.id.clone()));
        let library = if live && matches!(self.state(), super::CentralListState::Loaded(_)) {
            self.library().filter(|lib| lib.target == observed_target)
        } else {
            None
        };
        let Some(library) = library else {
            return Err(InstallBlockReason::NotReady);
        };
        if self.projecting {
            return Err(InstallBlockReason::Projecting);
        }
        if !library.rows.iter().any(|row| row.skill.id == skill_id) {
            return Err(InstallBlockReason::MissingSkill);
        }
        Ok(())
    }

    /// Emit a target-scoped single-skill install dialog request when all
    /// preconditions pass.
    pub fn request_install(
        &self,
        skill_id: String,
        observed_target: String,
        target: &crate::models::target::TargetState,
        cx: &mut Context<Self>,
    ) -> Result<(), InstallBlockReason> {
        self.install_readiness(&skill_id, &observed_target, target)?;
        cx.emit(OpenInstall {
            skill_id,
            target: observed_target,
        });
        Ok(())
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
        let finished_target = target.clone();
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
                    target: finished_target,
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
        if row
            .skill
            .shared_root_agents
            .iter()
            .any(|id| matches_platform_slot(&platform_id, id))
        {
            return false;
        }
        let uninstall_agents: Vec<String> = row
            .skill
            .linked_agents
            .iter()
            .filter(|id| {
                matches_platform_slot(&platform_id, id)
                    && !row.skill.shared_root_agents.contains(*id)
            })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::central::library::Library;
    use crate::models::target::{local_target, TargetState};
    use crate::views::central::Row;
    use gpui::TestAppContext;
    use skillport_core::targets::{TargetKind, TargetSummary};
    use std::sync::Arc;

    fn skill_row(id: &str) -> Row {
        let skill = serde_json::from_value(serde_json::json!({
            "id": id,
            "uid": format!("uid-{id}"),
            "name": id,
            "file_path": format!("/{id}/SKILL.md"),
            "is_central": true,
            "scanned_at": "",
            "created_at": "",
            "updated_at": "",
            "linked_agents": [],
            "shared_root_agents": [],
            "tags": [],
            "is_source_unknown": true
        }))
        .unwrap();
        Row::new(skill, None, false)
    }

    fn wait_loaded(model: &gpui::Entity<CentralModel>, cx: &mut TestAppContext) {
        for _ in 0..300 {
            cx.run_until_parked();
            if model.read_with(cx, |m, _| m.library().is_some()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("central model did not load");
    }

    #[gpui::test]
    fn install_readiness_enforces_every_precondition(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source = Arc::new(|| {
            Box::pin(async {
                Ok(Library {
                    target: "local".into(),
                    rows: vec![skill_row("alpha")],
                    ..Default::default()
                })
            }) as crate::models::core_future::CoreFuture<Library>
        });
        let model = cx.new(|cx| CentralModel::new(source, cx));
        wait_loaded(&model, cx);

        let mut target = TargetState::default();
        // Unresolved target -> NotReady.
        assert_eq!(
            model.read_with(cx, |m, _| m.install_readiness("alpha", "local", &target)),
            Err(InstallBlockReason::NotReady)
        );

        let mut wsl = local_target();
        wsl.id = "wsl-ubuntu".into();
        wsl.kind = TargetKind::Wsl;
        wsl.is_active = false;
        target.apply_list(vec![local_target(), wsl]);
        assert_eq!(
            model.read_with(cx, |m, _| m.install_readiness("alpha", "local", &target)),
            Ok(())
        );
        // Missing row -> MissingSkill.
        assert_eq!(
            model.read_with(cx, |m, _| m.install_readiness("missing", "local", &target)),
            Err(InstallBlockReason::MissingSkill)
        );
        // Projecting -> Projecting.
        model.update(cx, |m, cx| m.set_projecting(true, cx));
        assert_eq!(
            model.read_with(cx, |m, _| m.install_readiness("alpha", "local", &target)),
            Err(InstallBlockReason::Projecting)
        );
        model.update(cx, |m, cx| m.set_projecting(false, cx));
        // Mutating -> Mutating.
        model.update(cx, |m, _| m.mutating = true);
        assert_eq!(
            model.read_with(cx, |m, _| m.install_readiness("alpha", "local", &target)),
            Err(InstallBlockReason::Mutating)
        );
        model.update(cx, |m, _| m.mutating = false);
        // Target mismatch -> TargetSwitching.
        assert_eq!(
            model.read_with(cx, |m, _| m.install_readiness(
                "alpha",
                "wsl-ubuntu",
                &target
            )),
            Err(InstallBlockReason::TargetSwitching)
        );
        // Switching in progress -> TargetSwitching.
        target.begin_switch("wsl-ubuntu");
        assert_eq!(
            model.read_with(cx, |m, _| m.install_readiness("alpha", "local", &target)),
            Err(InstallBlockReason::TargetSwitching)
        );
        // SSH target must be Reachable to be live; Checking/Unreachable -> NotReady.
        let ssh = TargetSummary {
            id: "ssh-lab".into(),
            kind: TargetKind::Ssh,
            label: "Lab".into(),
            is_active: true,
            ..local_target()
        };
        let mut ssh_target = TargetState::default();
        let (_, serial) = ssh_target.apply_list(vec![ssh]).unwrap();
        let ssh_model = cx.new(|cx| {
            CentralModel::new(
                Arc::new(|| {
                    Box::pin(async {
                        Ok(Library {
                            target: "ssh-lab".into(),
                            rows: vec![skill_row("alpha")],
                            ..Default::default()
                        })
                    })
                }),
                cx,
            )
        });
        wait_loaded(&ssh_model, cx);
        assert_eq!(
            ssh_model.read_with(cx, |m, _| m.install_readiness(
                "alpha",
                "ssh-lab",
                &ssh_target
            )),
            Err(InstallBlockReason::NotReady)
        );
        ssh_target.finish_probe("ssh-lab", serial, false);
        assert_eq!(
            ssh_model.read_with(cx, |m, _| m.install_readiness(
                "alpha",
                "ssh-lab",
                &ssh_target
            )),
            Err(InstallBlockReason::NotReady)
        );
        let ssh2 = TargetSummary {
            id: "ssh-lab".into(),
            kind: TargetKind::Ssh,
            label: "Lab".into(),
            is_active: true,
            ..local_target()
        };
        let (_, serial2) = ssh_target.apply_list(vec![ssh2]).unwrap();
        ssh_target.finish_probe("ssh-lab", serial2, true);
        assert_eq!(
            ssh_model.read_with(cx, |m, _| m.install_readiness(
                "alpha",
                "ssh-lab",
                &ssh_target
            )),
            Ok(())
        );
    }
}
