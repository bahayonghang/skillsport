use super::*;
use crate::{
    core_state::CoreState,
    models::{central::library::check_target, core_future::state_error},
};
use skillport_core::{
    operations::{marketplace, obsidian as op},
    AppState,
};

pub struct CoreSource(pub CoreState);

impl Source for CoreSource {
    fn run(&self, request: Request) -> CoreFuture<Reply> {
        let core = self.0.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            match request {
                Request::Vaults => op::get_obsidian_vaults(&state).await.map(Reply::Vaults),
                Request::Skills(id) => {
                    let rows = op::get_obsidian_vault_skills(&state, id).await?;
                    let ids = rows
                        .iter()
                        .filter_map(view::central_id)
                        .map(String::from)
                        .collect::<Vec<_>>();
                    let summaries = if ids.is_empty() {
                        HashMap::new()
                    } else {
                        marketplace::get_skill_explanation_summaries(&state, ids, "zh".into())
                            .await
                            .unwrap_or_else(|_| {
                                tracing::warn!(
                                    code = "vault_summary_read_failed",
                                    "Cached summaries unavailable"
                                );
                                HashMap::new()
                            })
                    };
                    Ok(Reply::Skills(Skills { rows, summaries }))
                }
                Request::Reveal(path) => op::open_obsidian_path(&state, path)
                    .await
                    .map(|_| Reply::Revealed),
                Request::Read(key) => op::read_source(&state, &key).await.map(Reply::Document),
                Request::Import(key, destination) => {
                    if let Destination::Platform { agent, .. } = &destination {
                        use crate::{
                            models::platforms::CATEGORY_VISIBILITY_KEY,
                            views::platform_targets::{install_destinations, CategoryVisibility},
                        };
                        use skillport_core::operations::{agents, settings};
                        let targets = agents::get_agents(&state).await?;
                        let raw =
                            settings::get_setting(&state, CATEGORY_VISIBILITY_KEY.into()).await?;
                        let visibility = CategoryVisibility::resolve(raw.as_deref(), &targets);
                        if !install_destinations(&targets, visibility, &[])
                            .iter()
                            .any(|(id, _)| *id == agent)
                        {
                            return Err(IpcError::new(
                                "internal.unexpected",
                                "Platform unavailable.",
                                true,
                            ));
                        }
                    }
                    op::import_source(&state, &key, destination)
                        .await
                        .map(|_| Reply::Imported)
                }
            }
        }))
    }
}
