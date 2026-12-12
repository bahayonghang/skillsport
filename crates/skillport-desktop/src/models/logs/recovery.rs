//! Recovery is scoped to the active target. Audit history always uses the
//! local database, even when the selected target cannot currently be opened.
use crate::{bridge::spawn_core, core_state::CoreState, models::target::TargetModel};
use gpui::{Context, Entity};
use skillport_core::{
    operations::logs,
    services::central_operation::{
        PendingOperationSummary as Pending, PreparedDeleteReconciliationPreview as Preview,
    },
    AppState,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    List,
    Retry,
    Preview,
    Reconcile,
}
enum Answer {
    Rows(Vec<Pending>),
    Preview(Preview),
}

pub struct Recovery {
    core: CoreState,
    target: Entity<TargetModel>,
    current: Option<String>,
    revision: u64,
    pub rows: Vec<Pending>,
    pub index: usize,
    pub preview: Option<Preview>,
    pub loading: bool,
    pub failed: bool,
    pub completed: bool,
}

impl Recovery {
    pub fn new(core: CoreState, target: Entity<TargetModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&target, |this, _, cx| this.sync(cx)).detach();
        Self {
            core,
            target,
            current: None,
            revision: 0,
            rows: vec![],
            index: 0,
            preview: None,
            loading: false,
            failed: false,
            completed: false,
        }
    }
    pub fn sync(&mut self, cx: &mut Context<Self>) {
        let state = self.target.read(cx).state();
        let target =
            (state.is_resolved() && state.switching().is_none()).then(|| state.active().id.clone());
        if target == self.current {
            return;
        }
        self.current = target;
        self.revision += 1;
        self.loading = false;
        self.failed = false;
        self.rows.clear();
        self.select(0, cx);
        if self.current.is_some() {
            self.run(Action::List, cx);
        }
    }
    pub fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.index = index;
        self.preview = None;
        self.completed = false;
        cx.notify();
    }
    pub fn run(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(target) = self.current.clone() else {
            return;
        };
        if self.loading {
            return;
        }
        let id = if action == Action::List {
            String::new()
        } else {
            let Some(item) = self.rows.get(self.index) else {
                return;
            };
            if item.target_id != target {
                return;
            }
            if action == Action::Reconcile
                && !self
                    .preview
                    .as_ref()
                    .is_some_and(|p| p.eligible && p.operation_id == item.operation_id)
            {
                return;
            }
            item.operation_id.clone()
        };
        self.loading = true;
        self.failed = false;
        self.completed = false;
        self.preview = None;
        let core = self.core.clone();
        let revision = self.revision;
        let task = spawn_core(cx, async move {
            let state = core.get().await.map_err(|_| ())?;
            AppState::for_target(&target, async {
                match action {
                    Action::List => logs::list_pending_fs_db_operations(&state)
                        .await
                        .map(Answer::Rows),
                    Action::Retry => logs::retry_fs_db_operation(&state, id)
                        .await
                        .map(Answer::Rows),
                    Action::Preview => logs::preview_fs_db_operation_reconciliation(&state, id)
                        .await
                        .map(Answer::Preview),
                    Action::Reconcile => logs::reconcile_fs_db_operation(&state, id)
                        .await
                        .map(Answer::Rows),
                }
                .map_err(|_| ())
            })
            .await
        });
        // Do not abort a durable retry if the user switches targets mid-write.
        cx.spawn(async move |this, cx| {
            let answer = task.await.unwrap_or(Err(()));
            let _ = this.update(cx, |this, cx| {
                if revision != this.revision {
                    return;
                }
                this.loading = false;
                match answer {
                    Ok(Answer::Rows(rows)) => {
                        this.rows = rows;
                        this.index = 0;
                        this.completed = action != Action::List;
                    }
                    Ok(Answer::Preview(p)) => this.preview = Some(p),
                    Err(()) => this.failed = true,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
