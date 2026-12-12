use super::*;
use crate::{
    core_state::CoreState,
    models::{central::library::check_target, core_future::state_error},
};
use skillport_core::{
    events::EventSink,
    operations::{linker, usage},
    AppState,
};

pub struct CoreSource(pub CoreState, pub Arc<dyn EventSink>);

impl Source for CoreSource {
    fn call(&self, target: String, request: Request) -> CoreFuture<Reply> {
        let core = self.0.clone();
        let events = self.1.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            // The read operations resolve the active usage scope directly. Bracket
            // them with target checks. Mutations additionally require the bound
            // target inside resolve_target_context before entering the linker.
            check_target(&state, &target).await?;
            let reply = match request {
                Request::Refresh(force, source) => Reply::Refresh(Box::new(
                    usage::usage_refresh(events, &state, force, source).await?,
                )),
                Request::Page(source) => Reply::Page(usage::usage_get_page(&state, source).await?),
                Request::Detail(skill, source) => {
                    Reply::Detail(usage::usage_get_skill_detail(&state, skill, source).await?)
                }
                Request::Unused(source) => {
                    Reply::Unused(usage::usage_get_unused_skills(&state, source, Some(30)).await?)
                }
                Request::Unlink(id) => {
                    AppState::for_target(
                        &target,
                        linker::uninstall_skill_from_agent(&state, id.skill, id.agent, id.row),
                    )
                    .await?;
                    return Ok(Reply::Removed);
                }
            };
            check_target(&state, &target).await?;
            Ok(reply)
        })
    }
}
