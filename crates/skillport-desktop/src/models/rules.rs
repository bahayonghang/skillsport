//! App-owned local Rules session. The retained model receives target changes
//! even when the shell is displaying another page.
mod drafts;
mod pending;
mod state;
#[cfg(test)]
mod tests;

use crate::{
    bridge::spawn_core,
    core_state::CoreState,
    models::core_future::{state_error, task_error, CoreFuture},
};
use gpui::{Context, EventEmitter};
pub(crate) use pending::Job;
use skillport_core::operations::rules as ops;
pub use state::{Command, Reply};
pub(crate) use state::{Request, State};
use std::sync::Arc;

pub trait Source: Send + Sync + 'static {
    fn call(&self, target: String, command: Command) -> CoreFuture<Reply>;
}
impl Source for CoreState {
    fn call(&self, target: String, command: Command) -> CoreFuture<Reply> {
        let core = self.clone();
        Box::pin(async move {
            let s = core.get().await.map_err(state_error)?;
            match command {
                Command::List => ops::list_rules(&s, target).await.map(Reply::List),
                Command::Read(name) => ops::read_rule(&s, target, name).await.map(Reply::Read),
                Command::Save {
                    name,
                    body,
                    revision,
                } => ops::save_rule(&s, target, name, body, revision)
                    .await
                    .map(Reply::Saved),
                Command::Toggle {
                    name,
                    tool,
                    enabled,
                    fingerprint,
                } => ops::set_rule_target_enabled(&s, target, name, tool, enabled, fingerprint)
                    .await
                    .map(Reply::Toggled),
                Command::Create {
                    name,
                    description,
                    body,
                } => ops::create_rule(&s, target, name, description, body)
                    .await
                    .map(Reply::Created),
                Command::Preview => ops::preview_rules_import(&s, target)
                    .await
                    .map(Reply::Preview),
                Command::Import(rows) => ops::import_existing_rules(&s, target, rows)
                    .await
                    .map(Reply::Imported),
                Command::Delete { name, revision } => ops::delete_rule(&s, target, name, revision)
                    .await
                    .map(|_| Reply::Deleted),
                Command::Recover(id) => ops::recover_rule_operation(&s, target, id)
                    .await
                    .map(|_| Reply::Recovered),
            }
        })
    }
}

pub struct RulesModel {
    source: Arc<dyn Source>,
    pub(crate) state: State,
}

pub(crate) enum Outcome {
    Failed,
    Committed,
    Reviewed,
}
impl EventEmitter<Outcome> for RulesModel {}

impl RulesModel {
    pub fn new(source: Arc<dyn Source>) -> Self {
        Self {
            source,
            state: State::default(),
        }
    }
    pub(crate) fn run(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut State) -> Option<Request>,
    ) -> bool {
        let req = action(&mut self.state);
        cx.notify();
        let Some(req) = req else {
            return false;
        };
        self.send(req, cx);
        true
    }

    fn send(&mut self, req: Request, cx: &mut Context<Self>) {
        let Some(target) = self.state.pending.target.clone() else {
            return;
        };
        let future = spawn_core(cx, self.source.call(target, req.command.clone()));
        // Let writes finish on the core even after navigation. Switching targets
        // revokes all tickets, including pending cleanup and error notifications.
        cx.spawn(async move |model, cx| {
            let reply = future
                .await
                .unwrap_or_else(|_| Err(task_error()))
                .map_err(|e| e.code);
            model
                .update(cx, |m, cx| {
                    if !m.state.pending.owns(req.ticket) {
                        return;
                    }
                    let event = match &reply {
                        Ok(Reply::List(_) | Reply::Read(_)) => None,
                        Ok(Reply::Preview(_) | Reply::Imported(_)) => Some(Outcome::Reviewed),
                        Ok(_) => Some(Outcome::Committed),
                        Err(_) => Some(Outcome::Failed),
                    };
                    if let Some(next) = m.state.finish(req, reply) {
                        m.send(next, cx);
                    }
                    if let Some(event) = event {
                        cx.emit(event);
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }
}
