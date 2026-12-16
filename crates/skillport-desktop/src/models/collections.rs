//! Target-bound collection reads, edits and membership changes.
use crate::{
    bridge::spawn_core,
    core_state::CoreState,
    i18n,
    models::target::TargetModel,
    ui::skill_card::{CardCore, CollectionCard},
    views::collections::{selection, Choice, Pane},
};
use gpui::{App, AppContext as _, Context, Entity, Task};
use skillport_core::fs_util::run_blocking_fs_with;
use skillport_core::{
    db::Collection,
    operations::{collections as ops, skills},
    services::collections::CollectionDetail,
    AppState,
};
use std::{collections::HashSet, path::PathBuf};

pub async fn list(core: &CoreState, target: &str) -> Result<Vec<Collection>, ()> {
    let state = core.get().await.map_err(|_| ())?;
    AppState::for_target(target, ops::get_collections(&state))
        .await
        .map_err(|_| ())
}

pub async fn detail(core: &CoreState, target: &str, id: String) -> Result<CollectionDetail, ()> {
    let state = core.get().await.map_err(|_| ())?;
    AppState::for_target(target, ops::get_collection_detail(&state, id))
        .await
        .map_err(|_| ())
}

pub enum Change {
    Save(Option<String>, String, String),
    Delete(String),
    Install(String, Vec<String>),
    Import(PathBuf),
    Export(String, PathBuf),
    Add(Vec<(String, String)>),
    Remove(String, String),
}

#[derive(Default)]
pub struct Outcome {
    pub succeeded: usize,
    pub failed: Vec<String>,
    pub created: Option<String>,
}

impl Change {
    pub async fn apply(self, core: &CoreState, target: &str) -> Result<Outcome, ()> {
        let state = core.get().await.map_err(|_| ())?;
        AppState::for_target(target, async {
            let mut outcome = Outcome::default();
            match self {
                Self::Install(id, agents) => {
                    if agents.is_empty() {
                        return Err(());
                    }
                    let result = ops::batch_install_collection(&state, id, agents)
                        .await
                        .map_err(|_| ())?;
                    outcome.succeeded = result.succeeded.len();
                    outcome.failed = result.failed.into_iter().map(|row| row.agent_id).collect();
                }
                Self::Import(path) => {
                    let json = run_blocking_fs_with(
                        "collection-import",
                        move || {
                            use std::io::Read;
                            const LIMIT: u64 = 16 * 1024 * 1024;
                            let file = std::fs::File::open(path).map_err(|_| ())?;
                            if !file.metadata().map_err(|_| ())?.is_file() {
                                return Err(());
                            }
                            let mut text = String::new();
                            file.take(LIMIT + 1)
                                .read_to_string(&mut text)
                                .map_err(|_| ())?;
                            (text.len() <= LIMIT as usize).then_some(text).ok_or(())
                        },
                        |_, _| (),
                    )
                    .await?;
                    outcome.created = Some(
                        ops::import_collection(&state, json)
                            .await
                            .map_err(|_| ())?
                            .id,
                    );
                }
                Self::Export(id, path) => {
                    let json = ops::export_collection(&state, id).await.map_err(|_| ())?;
                    run_blocking_fs_with(
                        "collection-export",
                        move || {
                            use std::io::Write;
                            let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or(())?)
                                .map_err(|_| ())?;
                            tmp.write_all(json.as_bytes()).map_err(|_| ())?;
                            tmp.persist(path).map_err(|_| ())?;
                            Ok(())
                        },
                        |_, _| (),
                    )
                    .await?;
                }
                Self::Add(pairs) => {
                    for (id, skill) in pairs {
                        match ops::add_skill_to_collection(&state, id.clone(), skill.clone()).await
                        {
                            Ok(()) => outcome.succeeded += 1,
                            Err(_) => outcome.failed.push(format!("{id} · {skill}")),
                        }
                    }
                }
                Self::Remove(id, skill) => ops::remove_skill_from_collection(&state, id, skill)
                    .await
                    .map_err(|_| ())?,
                Self::Save(id, name, description) => {
                    let name = name.trim().to_owned();
                    let description = description.trim();
                    let description = (!description.is_empty()).then(|| description.to_owned());
                    if let Some(id) = id {
                        ops::update_collection(&state, id, name, description)
                            .await
                            .map_err(|_| ())?;
                    } else {
                        outcome.created = Some(
                            ops::create_collection(&state, name, description)
                                .await
                                .map_err(|_| ())?
                                .id,
                        );
                    }
                }
                Self::Delete(id) => ops::delete_collection(&state, id).await.map_err(|_| ())?,
            }
            Ok(outcome)
        })
        .await
    }
}

pub(crate) struct Members {
    pub cards: Vec<CollectionCard>,
}

async fn members(core: CoreState, target: String, id: String) -> Result<Members, ()> {
    let selected = detail(&core, &target, id).await?;
    let state = core.get().await.map_err(|_| ())?;
    let ids = selected
        .skills
        .iter()
        .map(|skill| skill.id.clone())
        .collect();
    let mut summaries = AppState::for_target(
        &target,
        skillport_core::operations::marketplace::get_skill_explanation_summaries(
            &state,
            ids,
            i18n::language().code().into(),
        ),
    )
    .await
    .unwrap_or_default();
    let cards = selected
        .skills
        .into_iter()
        .map(|skill| {
            let summary = summaries.remove(&skill.id);
            let mut card = CardCore::new(skill.id, skill.name);
            card.description = skill.description.map(Into::into);
            card.ai_summary = summary.map(Into::into);
            CollectionCard::new(card)
        })
        .collect();
    Ok(Members { cards })
}

pub(crate) struct CollectionsModel {
    core: CoreState,
    pub target: Entity<TargetModel>,
    pub platforms: Entity<crate::models::platforms::PlatformModel>,
    central: Entity<crate::models::central::CentralModel>,
    pub busy: bool,
    epoch: u64,
    pub rows: Option<Vec<Collection>>,
    pub failed: bool,
    pub pane: Pane<Members>,
    pub revision: u64,
    active: String,
    generation: u64,
    visible: bool,
    listing: Option<Task<()>>,
    loading: Option<Task<()>>,
}

impl CollectionsModel {
    pub fn new(
        core: CoreState,
        target: Entity<TargetModel>,
        platforms: Entity<crate::models::platforms::PlatformModel>,
        central: Entity<crate::models::central::CentralModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&target, |this, _, cx| this.sync(cx)).detach();
        Self {
            core,
            target,
            platforms,
            central,
            busy: false,
            epoch: 0,
            rows: None,
            failed: false,
            pane: Pane::default(),
            revision: 0,
            active: String::new(),
            generation: 0,
            visible: false,
            listing: None,
            loading: None,
        }
    }

    pub fn show(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            self.reload(None, cx);
        }
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        if self.active != self.target.read(cx).state().active().id {
            self.clear(cx);
        }
        if self.visible && self.live(cx) && self.rows.is_none() && self.listing.is_none() {
            self.reload(None, cx);
        }
        cx.notify();
    }

    pub fn live(&self, cx: &App) -> bool {
        let state = self.target.read(cx).state();
        state.switching().is_none()
            && state.is_resolved()
            && (state.active().kind != skillport_core::targets::TargetKind::Ssh
                || matches!(state.reachability(),crate::models::target::Reachability::Reachable(id) if id == &state.active().id))
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.epoch += 1;
        self.busy = false;
        self.active = self.target.read(cx).state().active().id.clone();
        self.generation += 1;
        self.rows = None;
        self.failed = false;
        self.listing = None;
        self.loading = None;
        self.pane.select(None);
        cx.notify();
    }

    pub fn reload(&mut self, preferred: Option<String>, cx: &mut Context<Self>) {
        if self.active != self.target.read(cx).state().active().id {
            self.clear(cx);
        }
        if !self.live(cx) {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        let core = self.core.clone();
        let target = self.active.clone();
        let requested = self.pane.id().map(str::to_owned);
        let task = spawn_core(cx, async move { list(&core, &target).await });
        self.failed = false;
        self.listing = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                this.listing = None;
                let Ok(Ok(rows)) = result else {
                    this.failed = true;
                    cx.notify();
                    return;
                };
                let current = this.pane.id();
                let wanted = if current == requested.as_deref() {
                    preferred.as_deref().or(current)
                } else {
                    current
                };
                let id =
                    selection(rows.iter().map(|row| row.id.as_str()), wanted).map(str::to_owned);
                this.rows = Some(rows);
                this.select(id, cx);
            });
        }));
        cx.notify();
    }

    pub fn select(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let serial = self.pane.select(id.as_deref());
        self.loading = None;
        if let Some(id) = id {
            self.load_members(serial, id, cx);
        }
        cx.notify();
    }

    fn load_members(&mut self, serial: u64, id: String, cx: &mut Context<Self>) {
        let task = spawn_core(cx, members(self.core.clone(), self.active.clone(), id));
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = task.await.unwrap_or(Err(()));
            let _ = this.update(cx, |this, cx| {
                if this.pane.finish(serial, result) {
                    this.revision += 1;
                    cx.notify();
                }
            });
        }));
    }
}

impl CollectionsModel {
    pub fn binding(&self) -> (String, u64) {
        (self.active.clone(), self.epoch)
    }

    /// A detached owner awaits writes even after a dialog or route is gone.
    pub fn submit(
        &mut self,
        change: Change,
        binding: &(String, u64),
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<Outcome, ()>>> {
        if self.busy
            || !self.live(cx)
            || self.binding() != *binding
            || self.active != self.target.read(cx).state().active().id
        {
            return None;
        }
        self.busy = true;
        let core = self.core.clone();
        let target = self.active.clone();
        let epoch = self.epoch;
        let changed = match &change {
            Change::Add(pairs) => pairs.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
            Change::Remove(id, _) => vec![id.clone()],
            _ => vec![],
        };
        let edit = matches!(
            change,
            Change::Save(..) | Change::Delete(_) | Change::Import(_)
        );
        let install = matches!(change, Change::Install(..));
        let task = spawn_core(cx, async move { change.apply(&core, &target).await });
        cx.notify();
        Some(cx.spawn(async move |this, cx| {
            let result = task.await.unwrap_or(Err(()));
            this.update(cx, |this, cx| {
                if epoch != this.epoch {
                    return Err(());
                }
                this.busy = false;
                if result.as_ref().is_ok_and(|out| out.created.is_some()) {
                    cx.emit(Created);
                }
                if edit {
                    this.reload(result.as_ref().ok().and_then(|out| out.created.clone()), cx);
                } else if let Some(id) = changed
                    .iter()
                    .find(|id| Some(id.as_str()) == this.pane.id())
                {
                    if let Some(serial) = this.pane.refresh_member(id) {
                        this.load_members(serial, id.clone(), cx);
                    }
                }
                if install {
                    this.central.update(cx, |m, cx| m.reload(cx));
                }
                if edit || install {
                    this.platforms.update(cx, |m, cx| m.reload(cx));
                }
                cx.notify();
                result
            })
            .unwrap_or(Err(()))
        }))
    }
}

pub(crate) struct Created;
impl gpui::EventEmitter<Created> for CollectionsModel {}

#[derive(Clone)]
pub(crate) enum Picker {
    Skills(String),
    Collections(String),
}

impl CollectionsModel {
    pub fn prepare(&mut self, cx: &mut Context<Self>) {
        if self.active != self.target.read(cx).state().active().id {
            self.clear(cx);
        }
    }

    pub fn palette(&self, cx: &App) -> Task<Result<Vec<Collection>, ()>> {
        let core = self.core.clone();
        let target = self.active.clone();
        let result = spawn_core(cx, async move { list(&core, &target).await });
        cx.background_spawn(async move { result.await.unwrap_or(Err(())) })
    }

    pub fn choose_from_search(&mut self, id: String, cx: &mut Context<Self>) {
        if self.visible {
            self.reload(Some(id), cx);
        } else {
            self.pane.select(Some(&id));
            cx.notify();
        }
    }

    pub fn choices(&self, picker: Picker, cx: &App) -> Task<Result<Vec<Choice>, ()>> {
        let core = self.core.clone();
        let target = self.active.clone();
        let task = spawn_core(cx, async move {
            let state = core.get().await.map_err(|_| ())?;
            AppState::for_target(&target, async {
                match picker {
                    Picker::Skills(id) => {
                        let members = ops::get_collection_detail(&state, id)
                            .await
                            .map_err(|_| ())?
                            .skills
                            .into_iter()
                            .map(|s| s.id)
                            .collect::<HashSet<_>>();
                        Ok(skills::get_central_skills(&state)
                            .await
                            .map_err(|_| ())?
                            .into_iter()
                            .map(|s| {
                                Choice::new(
                                    &s.id,
                                    &s.name,
                                    s.description.as_deref().unwrap_or_default(),
                                    members.contains(&s.id),
                                )
                            })
                            .collect())
                    }
                    Picker::Collections(skill) => {
                        let members = skills::get_skill_detail(&state, skill, None, None)
                            .await
                            .map_err(|_| ())?
                            .collections
                            .into_iter()
                            .map(|c| c.id)
                            .collect::<HashSet<_>>();
                        Ok(ops::get_collections(&state)
                            .await
                            .map_err(|_| ())?
                            .into_iter()
                            .map(|c| {
                                Choice::new(
                                    &c.id,
                                    &c.name,
                                    c.description.as_deref().unwrap_or_default(),
                                    members.contains(&c.id),
                                )
                            })
                            .collect())
                    }
                }
            })
            .await
        });
        cx.background_spawn(async move { task.await.unwrap_or(Err(())) })
    }
}

#[cfg(test)]
mod tests;
