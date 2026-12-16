//! Independently refreshed Dashboard panels.

use std::sync::Arc;

use gpui::{Context, Task};
use skillport_core::db::{
    CentralTopTag, DailyOperationCount, OperationLogFilter, OperationLogPage,
};
use skillport_core::operations::{bootstrap, central_metadata, logs, skills_cli};
use skillport_core::targets::{TargetKind, TargetSummary};

use super::central::library::check_target;
use super::core_future::{state_error, task_error, CoreFuture};
use crate::bridge::spawn_core;
use crate::core_state::CoreState;
use crate::views::dashboard::{Census, Overview};

pub trait DashboardSource: Send + Sync + 'static {
    fn summary(&self, target: String) -> CoreFuture<Overview>;
    fn tags(&self, target: String, limit: u32) -> CoreFuture<Vec<CentralTopTag>>;
    fn daily(&self, days: u32) -> CoreFuture<Vec<DailyOperationCount>>;
    fn logs(&self, filter: OperationLogFilter) -> CoreFuture<OperationLogPage>;
    fn census(&self) -> CoreFuture<Census>;
}

impl DashboardSource for CoreState {
    fn summary(&self, target: String) -> CoreFuture<Overview> {
        let core = self.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            let summary = bootstrap::get_dashboard_central_summary(&state).await?;
            check_target(&state, &target).await?;
            Ok(Overview::from(&summary))
        })
    }

    fn tags(&self, target: String, limit: u32) -> CoreFuture<Vec<CentralTopTag>> {
        let core = self.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            let tags = central_metadata::get_central_top_tags(&state, limit).await?;
            check_target(&state, &target).await?;
            Ok(tags)
        })
    }

    fn daily(&self, days: u32) -> CoreFuture<Vec<DailyOperationCount>> {
        let core = self.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            logs::get_daily_operation_counts(&state, days).await
        })
    }

    fn logs(&self, filter: OperationLogFilter) -> CoreFuture<OperationLogPage> {
        let core = self.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            logs::list_operation_logs(&state, filter).await
        })
    }

    fn census(&self) -> CoreFuture<Census> {
        let core = self.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            let inventory = skills_cli::skills_cli_list_global(&state).await?;
            check_target(&state, "local").await?;
            let targets = skills_cli::skills_cli_install_targets(&state).await?;
            check_target(&state, "local").await?;
            Ok(Census::new(
                inventory
                    .skills
                    .iter()
                    .map(|s| (s.source_type_bucket, s.agents.as_slice())),
                targets.into_iter().map(|t| t.display_name),
            ))
        })
    }
}

pub struct Panel<T> {
    data: Option<T>,
    failed: bool,
    task: Option<Task<()>>,
}

impl<T> Default for Panel<T> {
    fn default() -> Self {
        Self {
            data: None,
            failed: false,
            task: None,
        }
    }
}

impl<T> Panel<T> {
    pub fn data(&self) -> Option<&T> {
        self.data.as_ref()
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
}

#[derive(Clone, Copy)]
pub enum Section {
    Summary,
    Tags,
    Activity,
    Logs,
    Census,
}

pub struct DashboardModel {
    source: Arc<dyn DashboardSource>,
    visible: bool,
    target: Option<String>,
    pub summary: Panel<Overview>,
    pub tags: Panel<Vec<CentralTopTag>>,
    pub daily: Panel<Vec<DailyOperationCount>>,
    pub logs: Panel<OperationLogPage>,
    pub census: Option<Panel<Census>>,
}

impl DashboardModel {
    pub fn new(source: Arc<dyn DashboardSource>) -> Self {
        Self {
            source,
            visible: false,
            target: None,
            summary: Panel::default(),
            tags: Panel::default(),
            daily: Panel::default(),
            logs: Panel::default(),
            census: None,
        }
    }

    /// Never assume the placeholder target is Local. Only logs and daily
    /// counts belong to the whole installation and survive a target switch.
    pub fn sync(&mut self, visible: bool, target: Option<&TargetSummary>, cx: &mut Context<Self>) {
        let mounted = !self.visible && visible;
        self.visible = visible;
        if mounted {
            self.refresh(Section::Logs, cx);
            self.refresh(Section::Activity, cx);
        }
        let active = target.filter(|_| visible);
        if self.target.as_deref() == active.map(|t| t.id.as_str()) {
            return;
        }
        self.target = active.map(|t| t.id.clone());
        self.summary = Panel::default();
        self.tags = Panel::default();
        self.census = None;
        if let Some(target) = active {
            self.refresh(Section::Summary, cx);
            self.refresh(Section::Tags, cx);
            if target.kind == TargetKind::Local {
                self.census = Some(Panel::default());
                self.refresh(Section::Census, cx);
            }
        }
        cx.notify();
    }

    pub fn scanned(&mut self, cx: &mut Context<Self>) {
        for section in [Section::Summary, Section::Tags, Section::Activity] {
            self.refresh(section, cx);
        }
    }

    pub fn refresh(&mut self, section: Section, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        match section {
            Section::Summary => {
                if let Some(id) = self.target.clone() {
                    self.load(self.source.summary(id), |m| Some(&mut m.summary), cx);
                }
            }
            Section::Tags => {
                if let Some(id) = self.target.clone() {
                    self.load(self.source.tags(id, 6), |m| Some(&mut m.tags), cx);
                }
            }
            Section::Activity => self.load(self.source.daily(14), |m| Some(&mut m.daily), cx),
            Section::Logs => {
                let filter = OperationLogFilter {
                    limit: Some(5),
                    offset: Some(0),
                    ..Default::default()
                };
                self.load(self.source.logs(filter), |m| Some(&mut m.logs), cx);
            }
            Section::Census => {
                if self.census.is_some() {
                    self.load(self.source.census(), |m| m.census.as_mut(), cx);
                }
            }
        }
    }

    /// The GPUI task owns the bridged read. Replacing or dropping one
    /// panel cancels just that read, including its foreground continuation.
    fn load<T: Send + 'static>(
        &mut self,
        read: CoreFuture<T>,
        slot: fn(&mut Self) -> Option<&mut Panel<T>>,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = slot(self) else {
            return;
        };
        panel.failed = false;
        cx.notify();
        let task = spawn_core(cx, read);
        panel.task = Some(cx.spawn(async move |this, cx| {
            let result = task.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                let Some(panel) = slot(model) else {
                    return;
                };
                panel.failed = result.is_err();
                panel.data = result.ok();
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests;
