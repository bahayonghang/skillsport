//! Lazily mounted Skills CLI inventory. The page and its surfaces share one model.
use super::palette::PaletteAction;
use crate::{
    i18n::{self, keys::skillsCli as k, t, t_with},
    models::{
        settings::{ListPage, SettingsModel},
        skills_cli::{Inventory, Job, Outcome, Reply, Request, SkillsCliModel},
        target::TargetModel,
    },
    theme::{
        self,
        tokens::spacing,
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self,
        skill_card::{
            presentation_toggle, CardCore, CardGroup, CardList, CardListEvent, Placement,
            PlacementState, PlatformRef, SkillsCliAction, SkillsCliCard,
        },
        Button, EmptyState, IconButton, IconName, InputEvent, InputState, Menu, MenuItem,
        PageHeader, Toast,
    },
    views::skills_cli::{self as view, Filter, Group, Heading, Projection},
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Task, Window,
};
use skillport_core::{
    services::skills_cli::{SkillsCliGlobalSkill, SkillsCliPlacementState as State},
    targets::TargetKind,
};
use std::collections::HashSet;
use std::sync::Arc;
mod surface;
mod toolbar;
use surface::Mode;

pub(super) struct Slot {
    model: Entity<SkillsCliModel>,
    target: Entity<TargetModel>,
    page: Option<Entity<Page>>,
}
fn local(target: &Entity<TargetModel>, cx: &App) -> bool {
    let state = target.read(cx).state();
    state.is_resolved()
        && state.switching().is_none()
        && state.active().kind == TargetKind::Local
        && state.active().id == "local"
}
impl Slot {
    pub fn new(model: Entity<SkillsCliModel>, target: Entity<TargetModel>) -> Self {
        Self {
            model,
            target,
            page: None,
        }
    }
    pub fn render(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.page
            .get_or_insert_with(|| {
                cx.new(|cx| Page::new(self.model.clone(), self.target.clone(), window, cx))
            })
            .clone()
            .into_any_element()
    }
    pub fn actions(&self, cx: &App) -> Vec<PaletteAction> {
        if !local(&self.target, cx) || self.model.read(cx).job().is_some() {
            return vec![];
        }
        let model = self.model.clone();
        vec![PaletteAction::new(
            "refresh-skills-cli",
            t(k::refresh),
            IconName::RefreshCw,
            move |_, cx| {
                model.update(cx, |m, cx| m.run(Request::Load, cx));
            },
        )]
    }
}

struct Page {
    model: Entity<SkillsCliModel>,
    target: Entity<TargetModel>,
    input: Entity<InputState>,
    list: Entity<CardList<SkillsCliCard>>,
    filter: Filter,
    inventory: Option<Arc<Inventory>>,
    updates: Option<Arc<skillport_core::services::skills_cli::SkillsCliUpdateInventory>>,
    result: Option<Projection>,
    work: Option<Task<()>>,
    saving: Option<Task<()>>,
}

impl Page {
    fn new(
        model: Entity<SkillsCliModel>,
        target: Entity<TargetModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = SettingsModel::global(cx);
        let presentation = settings.read(cx).presentation(ListPage::SkillsCli);
        let input = ui::input_state(t(k::searchPlaceholder), window, cx);
        let page = cx.weak_entity();
        let list = cx.new(|cx| {
            CardList::new("skills-cli-list", presentation, cx)
                .selectable()
                .group_actions(move |index, selected, cx| {
                    let page = page.clone();
                    let list = cx.weak_entity();
                    let select = Button::new(
                        ("group-toggle", index),
                        t(if selected {
                            k::deselectAll
                        } else {
                            k::selectAll
                        }),
                    )
                    .ghost()
                    .on_click(cx.listener(move |list, _, _, cx| list.toggle_group(index, cx)));
                    let review = Button::new(("group-update", index), t(k::updateAll))
                        .ghost()
                        .on_click(move |_, w, cx| {
                            let Some(list) = list.upgrade() else { return };
                            let names = list
                                .read(cx)
                                .group_keys(index)
                                .into_iter()
                                .map(|s| s.to_string())
                                .collect();
                            page.update(cx, |p, cx| p.open(Mode::Updates(names), w, cx))
                                .ok();
                        });
                    div()
                        .flex()
                        .child(
                            div()
                                .debug_selector(move || format!("skill-group-select-{index}"))
                                .child(select),
                        )
                        .child(
                            div()
                                .debug_selector(move || format!("skill-group-update-{index}"))
                                .child(review),
                        )
                        .into_any_element()
                })
        });
        cx.subscribe(&input, |page, field, event, cx| {
            if matches!(event, InputEvent::Change) {
                page.filter.query = field.read(cx).value().to_string();
                page.project(true, cx);
            }
        })
        .detach();
        cx.observe_in(&settings, window, |page, settings, w, cx| {
            let view = settings.read(cx).presentation(ListPage::SkillsCli);
            page.list
                .update(cx, |list, cx| list.show_presentation(view, cx));
            page.input.update(cx, |i, cx| {
                i.set_placeholder(t(k::searchPlaceholder), w, cx)
            });
            page.project(false, cx);
        })
        .detach();
        cx.subscribe_in(
            &list,
            window,
            |page, _, event: &CardListEvent<SkillsCliAction>, w, cx| {
                match event {
                    CardListEvent::PresentationChanged(mode) => SettingsModel::global(cx)
                        .update(cx, |s, cx| {
                            s.set_presentation(ListPage::SkillsCli, *mode, cx)
                        }),
                    CardListEvent::Action { key, action } => page.card(key, *action, w, cx),
                    CardListEvent::PlatformToggle { .. } | CardListEvent::SelectionChanged => {}
                }
                cx.notify();
            },
        )
        .detach();
        cx.observe_in(&target, window, |page, _, w, cx| page.sync_target(w, cx))
            .detach();
        cx.observe(&model, |page, model, cx| {
            let m = model.read(cx);
            let data = m.data.clone();
            let updates = m.updates.clone();
            if let Some(data) = data {
                let changed = page
                    .inventory
                    .as_ref()
                    .is_none_or(|old| !Arc::ptr_eq(old, &data))
                    || page.updates.as_ref().map(Arc::as_ptr) != updates.as_ref().map(Arc::as_ptr);
                if changed {
                    page.inventory = Some(data);
                    page.updates = updates;
                    page.project(false, cx);
                }
            }
            cx.notify();
        })
        .detach();
        cx.subscribe_in(
            &model,
            window,
            |page, _, outcome: &Outcome, w, cx| match outcome {
                Outcome::Done(Reply::Exported(selected)) => Toast::success(t(if *selected {
                    k::export::successSelected
                } else {
                    k::export::successAll
                }))
                .push(w, cx),
                Outcome::Failed(Job::Export, err) => {
                    Toast::error(i18n::format_backend_error(err)).push(w, cx)
                }
                Outcome::Batch { failed, .. } => {
                    let keys: Vec<_> = failed
                        .iter()
                        .map(|(s, _)| SharedString::from(s.clone()))
                        .collect();
                    page.list
                        .update(cx, |list, cx| list.retain_selection(&keys, cx));
                }
                _ => {}
            },
        )
        .detach();
        let mut page = Self {
            model,
            target,
            list,
            input,
            filter: Filter::default(),
            inventory: None,
            updates: None,
            result: None,
            work: None,
            saving: None,
        };
        page.sync_target(window, cx);
        page
    }
    fn sync_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = local(&self.target, cx);
        if self.model.read(cx).local == enabled {
            return;
        }
        self.model.update(cx, |m, cx| {
            m.set_local(enabled, cx);
            if enabled {
                m.run(Request::Load, cx);
            }
        });
        self.inventory = None;
        self.updates = None;
        self.result = None;
        self.work = None;
        self.saving = None;
        self.filter = Filter::default();
        self.input.update(cx, |i, cx| i.set_value("", window, cx));
        self.list.update(cx, |l, cx| {
            l.set_cards(vec![], cx);
            l.set_loading(enabled, cx);
        });
        cx.notify();
    }
    fn busy(&self, cx: &App) -> bool {
        !local(&self.target, cx) || self.model.read(cx).job().is_some() || self.saving.is_some()
    }
    fn selected(&self, cx: &App) -> HashSet<String> {
        self.list
            .read(cx)
            .selected_keys()
            .iter()
            .map(ToString::to_string)
            .collect()
    }
    fn card(&self, key: &str, action: SkillsCliAction, w: &mut Window, cx: &mut Context<Self>) {
        let mode = match action {
            SkillsCliAction::Detail => Mode::Detail(key.to_owned(), false),
            SkillsCliAction::ManageLinks => Mode::Detail(key.to_owned(), true),
            SkillsCliAction::Uninstall => Mode::Remove(vec![key.to_owned()]),
        };
        self.open(mode, w, cx);
    }
    fn project(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let Some(data) = self.inventory.clone() else {
            return;
        };
        let filter = self.filter.clone();
        let updates = self.updates.clone();
        let timer = debounce.then(|| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(25))
        });
        let prepare = cx.background_spawn(async move {
            if let Some(timer) = timer {
                timer.await;
            }
            let skills = &data.snapshot.skills;
            let result = view::project(skills, &data.targets, &filter);
            let pending = updates
                .iter()
                .flat_map(|u| &u.skills)
                .filter(|s| s.pending_revision_sha.is_some())
                .map(|s| s.skill_name.as_str())
                .collect::<HashSet<_>>();
            let card =
                |i: &usize| make_card(&skills[*i], pending.contains(skills[*i].name.as_str()));
            let mut cards = vec![];
            let mut groups = vec![];
            if filter.group == Group::None {
                cards = result.visible.iter().map(card).collect();
            } else {
                for group in &result.groups {
                    let label = group_label(&group.title);
                    let title = format!(
                        "{} · {}",
                        label,
                        t_with(
                            k::groupCount,
                            &[
                                ("skills", &group.rows.len().to_string()),
                                ("links", &group.links.to_string())
                            ]
                        )
                    );
                    groups.push(CardGroup::new(
                        format!("{:?}:{:?}", filter.group, group.title),
                        title,
                        group.rows.iter().map(card).collect(),
                    ));
                }
            }
            (result, cards, groups)
        });
        self.work = Some(cx.spawn(async move |page, cx| {
            let (result, cards, groups) = prepare.await;
            page.update(cx, |p, cx| {
                p.list.update(cx, |list, cx| {
                    if groups.is_empty() {
                        list.set_cards(cards, cx)
                    } else {
                        list.set_groups(groups, cx)
                    }
                });
                p.result = Some(result);
                p.work = None;
                cx.notify();
            })
            .ok();
        }));
    }
}

fn make_card(s: &SkillsCliGlobalSkill, update_available: bool) -> SkillsCliCard {
    let mut card = SkillsCliCard::new(CardCore::new(s.name.clone(), s.name.clone()));
    card.core.description = s.source.clone().map(Into::into);
    card.path = s
        .canonical_path
        .clone()
        .or_else(|| s.path.clone())
        .map(Into::into);
    card.update_available = update_available;
    card.placements = s
        .placements
        .iter()
        .map(|p| Placement {
            platform: PlatformRef::new(p.agent_id.clone(), p.display_name.clone()),
            state: match p.state {
                State::ManagedLink => PlacementState::ManagedLink,
                State::DirectCopy => PlacementState::DirectCopy,
                State::Missing => PlacementState::Missing,
                State::Unavailable => PlacementState::Unavailable,
                State::Conflict => PlacementState::Conflict,
            },
        })
        .collect();
    card
}

fn group_label(heading: &Heading) -> SharedString {
    use k::buckets::*;
    match heading {
        Heading::Named(value) => value.clone().into(),
        Heading::Unknown => t(unknown),
        Heading::Linked => t(linked),
        Heading::Missing => t(unlinked),
        Heading::CopyOrConflict => t(copyOrConflict),
    }
}

impl Render for Page {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = div().flex().size_full().flex_col();
        let header = PageHeader::new("skills-cli-header", t(k::title));
        if !local(&self.target, cx) {
            return shell
                .child(header)
                .child(EmptyState::new("cli-local-only", t(k::localOnly)));
        }
        let model = self.model.read(cx);
        let mut shell = shell.child(self.header(header, cx));
        if let Some(err) = &model.load_error {
            let message = i18n::format_backend_error(err);
            if self.inventory.is_none() {
                return shell.child(
                    EmptyState::new("cli-load-error", message)
                        .error(true)
                        .action(self.refresh(cx)),
                );
            }
            shell = shell.child(div().px(spacing::MD).child(message));
        }
        if let (Some(data), Some(result)) = (&self.inventory, &self.result) {
            shell = shell.child(self.toolbar(data, result, cx));
            if result.visible.is_empty()
                || self.list.read(cx).is_empty() && result.groups.is_empty()
            {
                let reason = if data.snapshot.skills.is_empty() {
                    t(k::empty)
                } else {
                    t_with(k::filteredEmpty, &[("query", self.filter.query.as_str())])
                };
                return shell.child(EmptyState::new("cli-empty", reason).action(self.refresh(cx)));
            }
        }
        shell.child(div().flex_1().min_h_0().child(self.list.clone()))
    }
}
