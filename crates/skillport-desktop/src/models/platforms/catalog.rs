//! One live platform route. Dropping it cancels pending reads. Operations
//! use the observed target even if the active target changes in transit.
use super::{spawn_core, state_error, task_error, App, Context, CoreState, Entity, IpcError, Task};
use crate::views::platform::Rows;
use gpui::AppContext as _;
use skillport_core::{
    ipc_error::IpcResult,
    operations::{skills, targets, usage},
    AppState,
};
use std::sync::Arc;

pub struct Catalog {
    core: CoreState,
    pub target: String,
    pub agent: String,
    pub rows: Option<Arc<Rows>>,
    pub error: Option<IpcError>,
    load: Option<Task<()>>,
    generation: u64,
}

impl Catalog {
    pub fn create(core: CoreState, target: String, agent: String, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut model = Self {
                core,
                target,
                agent,
                rows: None,
                error: None,
                load: None,
                generation: 0,
            };
            model.reload(cx);
            model
        })
    }
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.error = None;
        let task = spawn_core(
            cx,
            read(self.core.clone(), self.target.clone(), self.agent.clone()),
        );
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = task.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(rows) => this.rows = Some(Arc::new(rows)),
                    Err(e) => {
                        this.rows = None;
                        this.error = Some(e);
                    }
                }
                this.load = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

async fn read(core: CoreState, target: String, agent: String) -> IpcResult<Rows> {
    let state = core.get().await.map_err(state_error)?;
    AppState::for_target(&target, async {
        let skills = skills::get_skills_by_agent(&state, agent).await?;
        let mut names: Vec<_> = skills.iter().map(|s| s.name.clone()).collect();
        names.sort_unstable();
        names.dedup();
        let recent = usage::usage_get_skill_counts(&state, names.clone(), 30)
            .await
            .unwrap_or_default();
        let history = usage::usage_get_skill_usage_stats(&state, names, None)
            .await
            .ok();
        if targets::get_active_target(&state).await?.id != target {
            return Err(task_error());
        }
        let mut rows = Rows::new(skills);
        rows.recent = recent;
        rows.history = history;
        Ok(rows)
    })
    .await
}
