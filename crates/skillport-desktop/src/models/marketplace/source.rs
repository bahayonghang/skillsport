use crate::{
    core_state::CoreState,
    models::core_future::{state_error, CoreFuture},
    views::marketplace::PreviewInput,
};
use skillport_core::{
    events::EventSink,
    operations::{github_import as git, marketplace as market, targets},
    AppState,
};
use std::sync::Arc;

type Cleanup = Box<dyn FnOnce(String) + Send>;
/// Sole owner of a preview token. Dropping a replaced, failed to deliver, or
/// closed preview releases the original target even after navigation.
pub struct Snapshot {
    pub(crate) data: git::GitHubRepoPreview,
    cleanup: Option<Cleanup>,
}
impl Snapshot {
    pub fn new(
        data: git::GitHubRepoPreview,
        cleanup: impl FnOnce(String) + Send + 'static,
    ) -> Self {
        Self {
            data,
            cleanup: Some(Box::new(cleanup)),
        }
    }
    pub(super) fn consumed(&mut self) {
        self.cleanup = None;
    }
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup(std::mem::take(&mut self.data.preview_id));
        }
    }
}

pub trait Source: Send + Sync + 'static {
    fn call(
        &self,
        target: String,
        request: Request,
        events: Arc<dyn EventSink>,
    ) -> CoreFuture<Reply>;
}
pub struct CoreSource(pub CoreState);

pub enum Request {
    Registries,
    Cached(String),
    Explain(String, String, String),
    Search(String),
    Files(String, String),
    Read(String, String),
    InstallCommunity(String, String),
    InstallRegistry(String, String),
    Preview(PreviewInput),
    Markdown(String, git::GitHubRepoRef, String),
    Confirm(String, PreviewInput, Vec<git::GitHubSkillImportSelection>),
    Password(String),
}
pub enum Reply {
    Registries(Vec<market::SkillRegistry>),
    Cached(Vec<market::MarketplaceSkill>),
    Search(Vec<market::SkillsShSkill>),
    Files(Vec<market::SkillsShFileEntry>),
    Explained,
    Added(String),
    Preview(Snapshot),
    Text(String),
    Imported(git::GitHubRepoImportResult),
    Password,
}

impl Source for CoreSource {
    fn call(
        &self,
        target: String,
        request: Request,
        events: Arc<dyn EventSink>,
    ) -> CoreFuture<Reply> {
        let core = self.0.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            AppState::for_target(&target, async {
                let owner = state.resolve_target_context().await.map_err(state_error)?;
                let s = state.as_ref();
                Ok(match request {
                    Request::Explain(key, content, lang) => {
                        // Never use the persistent cache as evidence for a new preview.
                        market::refresh_skill_explanation(s, events, key, content, lang).await?;
                        Reply::Explained
                    }
                    Request::Search(q) => {
                        Reply::Search(market::search_skills_sh(s, q, None).await?)
                    }
                    Request::Files(source, id) => {
                        Reply::Files(market::browse_skills_sh_directory(s, source, id).await?)
                    }
                    Request::Read(source, path) => {
                        Reply::Text(market::read_skills_sh_file(s, source, path).await?)
                    }
                    Request::InstallRegistry(id, skill) => {
                        market::install_marketplace_skill(s, id).await?;
                        Reply::Added(skill)
                    }
                    Request::InstallCommunity(source, id) => {
                        Reply::Added(market::install_from_skills_sh(s, source, id).await?)
                    }
                    Request::Cached(id) => {
                        Reply::Cached(market::search_marketplace_skills(s, Some(id), None).await?)
                    }
                    Request::Registries => Reply::Registries(market::list_registries(s).await?),
                    Request::Preview(input) => {
                        let data =
                            git::preview_github_repo_import(s, input.url, input.branch).await?;
                        let owner = owner.target().clone();
                        Reply::Preview(Snapshot::new(data, move |id| {
                            skillport_core::runtime::spawn(async move {
                                git::discard_owned_preview(&owner, &id).await
                            })
                            .detach();
                        }))
                    }
                    Request::Markdown(id, repo, path) => {
                        Reply::Text(git::fetch_github_skill_markdown(s, id, repo, path).await?)
                    }
                    Request::Confirm(id, input, choices) => Reply::Imported(
                        git::import_github_repo_skills(
                            events,
                            s,
                            id,
                            input.url,
                            input.branch,
                            choices,
                        )
                        .await?,
                    ),
                    Request::Password(password) => {
                        let saved =
                            targets::update_ssh_target_password(s, target.clone(), password)
                                .await?;
                        if !saved.ok {
                            return Err(skillport_core::ipc_error::IpcError::from_legacy_boundary(
                                "credential.ssh_password_unavailable:",
                            ));
                        }
                        Reply::Password
                    }
                })
            })
            .await
        })
    }
}
