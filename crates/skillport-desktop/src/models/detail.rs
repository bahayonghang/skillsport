//! Resolve the same observation when a detail view is reopened or retried.
pub mod explanation;

use skillport_core::{
    ipc_error::IpcResult,
    operations::{projects, skills, targets},
    services::central_skills::{DirectoryTreeEntry, SkillDetail},
    services::projects::ProjectUsingSkillDto,
    targets::TargetKind,
};

use super::{
    central::CentralModel,
    core_future::{state_error, task_error, CoreFuture},
    platforms::PlatformModel,
    target::TargetModel,
};
use crate::bridge::spawn_core;
use crate::{core_state::CoreState, views::skill_document::SkillDocument};
use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use skillport_core::ipc_error::IpcError;
use std::sync::Arc;

pub struct Detail {
    pub key: SkillKey,
    pub skill: SkillDetail,
    pub document: SkillDocument,
    pub files: IpcResult<Arc<Vec<DirectoryTreeEntry>>>,
    pub projects: Option<IpcResult<Vec<ProjectUsingSkillDto>>>,
}

/// Transport seam for reading a skill's `SKILL.md` content and directory tree.
/// The default implementation delegates to `skillport_core::operations::skills`.
pub trait DetailFileSource: Send + Sync + 'static {
    fn read_file(
        &self,
        state: Arc<skillport_core::AppState>,
        path: String,
        key: SkillKey,
    ) -> CoreFuture<String>;

    fn list_tree(
        &self,
        state: Arc<skillport_core::AppState>,
        path: String,
        key: SkillKey,
    ) -> CoreFuture<Vec<DirectoryTreeEntry>>;
}

struct CoreDetailFiles;

impl DetailFileSource for CoreDetailFiles {
    fn read_file(
        &self,
        state: Arc<skillport_core::AppState>,
        path: String,
        key: SkillKey,
    ) -> CoreFuture<String> {
        Box::pin(async move {
            skills::read_file_by_path(&state, path, Some(key.skill_id), key.agent_id, key.row_id)
                .await
        })
    }

    fn list_tree(
        &self,
        state: Arc<skillport_core::AppState>,
        path: String,
        key: SkillKey,
    ) -> CoreFuture<Vec<DirectoryTreeEntry>> {
        Box::pin(async move {
            skills::list_directory_tree(&state, path, Some(key.skill_id), key.agent_id, key.row_id)
                .await
        })
    }
}

/// Shared operation dependencies. Each page or sheet owns its own cancellable model.
#[derive(Clone)]
pub struct DetailServices {
    core: CoreState,
    files: Arc<dyn DetailFileSource>,
    pub platforms: Entity<PlatformModel>,
    pub central: Entity<CentralModel>,
    pub target: Entity<TargetModel>,
}

impl Global for DetailServices {}

impl DetailServices {
    pub fn install(
        core: CoreState,
        platforms: Entity<PlatformModel>,
        central: Entity<CentralModel>,
        target: Entity<TargetModel>,
        cx: &mut App,
    ) {
        Self::install_with_file_source(
            core,
            platforms,
            central,
            target,
            Arc::new(CoreDetailFiles),
            cx,
        );
    }

    pub fn install_with_file_source(
        core: CoreState,
        platforms: Entity<PlatformModel>,
        central: Entity<CentralModel>,
        target: Entity<TargetModel>,
        files: Arc<dyn DetailFileSource>,
        cx: &mut App,
    ) {
        cx.set_global(Self {
            core,
            files,
            platforms,
            central,
            target,
        });
    }
}

pub enum DetailState {
    Loading,
    Ready(Arc<Detail>),
    Failed(IpcError),
}

#[derive(Clone)]
pub(crate) enum Change {
    Install(String),
    Remove(String),
    Repository(String),
    Tag(String),
}

impl Change {
    async fn apply(
        self,
        state: &skillport_core::AppState,
        target: &str,
        id: String,
        row: Option<String>,
    ) -> IpcResult<()> {
        use skillport_core::operations::{central_metadata, linker};
        skillport_core::AppState::for_target(target, async {
            match self {
                Change::Install(agent) => linker::install_skill_to_agent(state, id, agent, None)
                    .await
                    .map(|_| ()),
                Change::Remove(agent) => {
                    linker::uninstall_skill_from_agent(state, id, agent, row).await
                }
                Change::Tag(tag) => {
                    central_metadata::assign_skill_tags(state, vec![id], vec![tag]).await
                }
                Change::Repository(repo) => {
                    central_metadata::assign_skills_to_repository(state, repo, vec![id]).await
                }
            }
        })
        .await
    }
}

pub struct SkillDetailModel {
    observed_target: String,
    key: SkillKey,
    state: DetailState,
    load: Option<Task<()>>,
    file_action: Option<Task<()>>,
    change: Option<Task<()>>,
    pub feedback: crate::ui::ActionFeedback,
    explanation: explanation::Explanation,
    explanation_task: Option<Task<()>>,
    _language: gpui::Subscription,
}

impl SkillDetailModel {
    pub fn create(key: SkillKey, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut model = Self {
                observed_target: String::new(),
                key,
                state: DetailState::Loading,
                load: None,
                file_action: None,
                change: None,
                feedback: Default::default(),
                explanation: Default::default(),
                explanation_task: None,
                _language: cx.observe_global::<crate::i18n::CurrentLanguage>(
                    |model: &mut Self, cx| model.load_explanation(cx),
                ),
            };
            model.reload(cx);
            model
        })
    }

    pub(crate) fn observed_target(&self) -> &str {
        &self.observed_target
    }

    pub(crate) fn key(&self) -> &SkillKey {
        &self.key
    }

    pub fn state(&self) -> &DetailState {
        &self.state
    }

    pub(crate) fn change(
        &mut self,
        change: Change,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let DetailState::Ready(detail) = &self.state else {
            return;
        };
        let services = cx.global::<DetailServices>().clone();
        let agents = services.platforms.read(cx).agents();
        let allowed = match &change {
            Change::Install(agent) | Change::Remove(agent) => {
                agent != "central"
                    && !(detail.skill.is_central
                        && agents
                            .iter()
                            .find(|item| item.id == *agent)
                            .is_some_and(|item| {
                                crate::views::skill_installations::shared_root(agents, item)
                            }))
            }
            Change::Repository(_) | Change::Tag(_) => detail.skill.is_central,
        };
        if services.target.read(cx).state().active().id != self.observed_target
            || !allowed
            || detail.skill.is_read_only
            || !self.feedback.begin()
        {
            return;
        }
        let remove = matches!(change, Change::Remove(_));
        let platforms_changed = remove || matches!(change, Change::Install(_));
        let id = detail.skill.id.clone();
        let row = (matches!(&change, Change::Remove(agent) if agent == "claude-code")
            && detail.skill.source_kind.as_deref() == Some("user"))
        .then(|| detail.skill.row_id.clone());
        let target = self.observed_target.clone();
        let core = services.core.clone();
        let operation = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            change.apply(&state, &target, id, row).await
        });
        self.change = Some(cx.spawn_in(window, async move |this, cx| {
            let result = operation.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update_in(cx, |model, window, cx| {
                match result {
                    Ok(()) => {
                        model.feedback.succeed();
                        if remove {
                            crate::ui::close_dialog("remove-install", window, cx);
                        }
                        services
                            .central
                            .update(cx, |central, cx| central.reload(cx));
                        if platforms_changed {
                            services
                                .platforms
                                .update(cx, |platforms, cx| platforms.reload(cx));
                        }
                        model.reload(cx);
                    }
                    Err(error) => crate::ui::report_failure(
                        &mut model.feedback,
                        crate::i18n::format_backend_error(&error),
                        window,
                        cx,
                    ),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn open_path(&mut self, path: String, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let DetailState::Ready(detail) = &self.state else {
            return;
        };
        let services = cx.global::<DetailServices>();
        if services.target.read(cx).state().active().kind
            != skillport_core::targets::TargetKind::Local
        {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(path));
            return;
        }
        let core = services.core.clone();
        let key = detail.key.clone();
        let open = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            skills::open_in_file_manager(&state, path, Some(key.skill_id), key.agent_id, key.row_id)
                .await
        });
        self.file_action = Some(cx.spawn_in(window, async move |this, cx| {
            if let Err(error) = open.await.unwrap_or_else(|_| Err(task_error())) {
                let _ = this.update_in(cx, |_, window, cx| {
                    crate::ui::Toast::error(crate::i18n::format_backend_error(&error))
                        .push(window, cx);
                });
            }
        }));
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.explanation_task = None;
        self.state = DetailState::Loading;
        cx.notify();
        let Some(services) = cx.try_global::<DetailServices>() else {
            self.state = DetailState::Failed(task_error());
            return;
        };
        let core = services.core.clone();
        let files = services.files.clone();
        let key = self.key.clone();
        self.observed_target = services.target.read(cx).state().active().id.clone();
        let target = self.observed_target.clone();
        let load = spawn_core(cx, async move {
            skillport_core::AppState::for_target(
                &target,
                load_detail_with(&core, &key, files.as_ref()),
            )
            .await
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = load.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                model.state = match result {
                    Ok(detail) => DetailState::Ready(Arc::new(detail)),
                    Err(error) => DetailState::Failed(error),
                };
                model.load_explanation(cx);
                cx.notify();
            });
        }));
    }
}

/// All reads pass the same skill / agent / row to the bounded core path
/// operations. A failed tree listing need not hide a readable SKILL.md.
pub async fn load_detail(core: &CoreState, key: &SkillKey) -> IpcResult<Detail> {
    load_detail_with(core, key, &CoreDetailFiles).await
}

async fn load_detail_with(
    core: &CoreState,
    key: &SkillKey,
    file_source: &dyn DetailFileSource,
) -> IpcResult<Detail> {
    let state = core.get().await.map_err(state_error)?;
    let skill = skills::get_skill_detail(
        &state,
        key.skill_id.clone(),
        key.agent_id.clone(),
        key.row_id.clone(),
    )
    .await?;
    let key = SkillKey {
        row_id: Some(skill.row_id.clone())
            .filter(|id| !id.is_empty())
            .or_else(|| key.row_id.clone()),
        ..key.clone()
    };
    let (content, files, projects) = tokio::join!(
        file_source.read_file(state.clone(), skill.file_path.clone(), key.clone()),
        file_source.list_tree(state.clone(), skill.dir_path.clone(), key.clone()),
        load_projects_if_local(&state, &skill)
    );
    Ok(Detail {
        skill,
        document: SkillDocument::parse(content?),
        key,
        files: files.map(Arc::new),
        projects,
    })
}

/// The reverse project index is local. Never join it to a similarly named
/// skill in an SSH or WSL library.
async fn load_projects_if_local(
    state: &skillport_core::AppState,
    skill: &SkillDetail,
) -> Option<IpcResult<Vec<ProjectUsingSkillDto>>> {
    if !skill.is_read_only
        && skill.is_central
        && targets::get_active_target(state).await.ok()?.kind == TargetKind::Local
    {
        Some(projects::list_projects_using_skill(state, skill.id.clone()).await)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SkillKey {
    pub skill_id: String,
    pub agent_id: Option<String>,
    pub row_id: Option<String>,
}

impl SkillKey {
    pub fn central(skill_id: impl Into<String>) -> Self {
        Self {
            skill_id: skill_id.into(),
            agent_id: None,
            row_id: None,
        }
    }

    pub fn platform(
        skill_id: impl Into<String>,
        agent_id: impl Into<String>,
        row_id: impl Into<String>,
    ) -> Self {
        Self {
            skill_id: skill_id.into(),
            agent_id: Some(agent_id.into()),
            row_id: Some(row_id.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skillport_core::{operations::central_metadata, test_support};

    #[tokio::test]
    async fn detail_changes_reject_a_stale_observation_before_install_or_metadata_writes() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_support::app_state(test_support::mem_pool().await);
        let root = temp.path().join("central");
        let agent = temp.path().join("platform");
        test_support::set_agent_dir(&state.db, "central", &root).await;
        test_support::set_agent_dir(&state.db, "claude-code", &agent).await;
        test_support::seed_central_skill(&state.db, &root.join("alpha"), "alpha", "fixture").await;
        let tag = central_metadata::create_skill_tag(&state, "fixture".into(), None, None)
            .await
            .unwrap();
        for change in [
            Change::Install("claude-code".into()),
            Change::Tag(tag.id.clone()),
        ] {
            assert!(change
                .apply(&state, "wsl-old", "alpha".into(), None)
                .await
                .is_err());
        }
        assert!(!agent.join("alpha").exists());
        let load = || crate::models::central::library::Library::load(&state);
        assert!(load().await.unwrap().rows[0].skill.tags.is_empty());
        Change::Tag(tag.id)
            .apply(&state, "local", "alpha".into(), None)
            .await
            .unwrap();
        assert_eq!(load().await.unwrap().rows[0].skill.tags.len(), 1);
    }
}
