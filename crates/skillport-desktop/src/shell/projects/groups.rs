//! The two groups of a project: what is installed, and what Central has that
//! is not. Trouble with Central stays in the second one.
use super::*;
use crate::models::central::{library, CentralListState};
use crate::ui::skill_card::CardGroup;
use crate::views::projects::{Catalog, CentralSkills, Group, ALL};
use gpui::{Role, StatefulInteractiveElement as _};
use skillport_core::ipc_error::IpcError;

pub(super) const INSTALLED: &str = "installed";
pub(super) const AVAILABLE: &str = "available";

/// The resident Central library, as a snapshot for the background.
#[derive(Clone)]
pub(super) enum Library {
    Loading,
    Failed(IpcError),
    Ready(Arc<library::Library>),
}

/// The skills by name, and the library they were taken from.
#[derive(Clone)]
pub(super) struct Prepared(Arc<library::Library>, Arc<Catalog>);

impl Prepared {
    pub fn name(&self, skill: &str) -> Option<&SharedString> {
        self.1.name(skill)
    }

    pub fn catalog(&self) -> &Catalog {
        &self.1
    }
}

impl Library {
    pub fn of(model: &CentralModel) -> Self {
        // Projects are local; another target's library is on its way out.
        let library = model.library().filter(|library| library.target == "local");
        match (model.state(), library) {
            (CentralListState::Failed(error), _) => Self::Failed(error.clone()),
            (CentralListState::Loaded(_), Some(library)) => Self::Ready(library.clone()),
            _ => Self::Loading,
        }
    }

    pub fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Loading, Self::Loading) => true,
            (Self::Failed(a), Self::Failed(b)) => a == b,
            (Self::Ready(a), Self::Ready(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// `last` again unless the library changed. Sorts it: not on the UI thread.
    pub fn prepare(&self, last: Option<Prepared>) -> Option<Prepared> {
        let Self::Ready(library) = self else {
            return last;
        };
        let last = last.filter(|last| Arc::ptr_eq(&last.0, library));
        last.or_else(|| {
            let catalog = Arc::new(Catalog::new(&library.rows));
            Some(Prepared(library.clone(), catalog))
        })
    }

    pub fn central(&self, prepared: Option<&Prepared>) -> CentralSkills {
        match (self, prepared) {
            (Self::Failed(error), _) => CentralSkills::Failed(error.clone()),
            (Self::Ready(_), Some(prepared)) => CentralSkills::Ready(prepared.1.clone()),
            _ => CentralSkills::Loading,
        }
    }
}

impl Page {
    pub(super) fn groups(
        &self,
        installed: Option<Group>,
        available: Option<Group>,
        cx: &Context<Self>,
    ) -> Vec<CardGroup<ProjectCard>> {
        let group = |(key, label, group)| self.group(key, t(label), group, cx);
        let installed = installed.map(|group| (INSTALLED, k::groups::installed, group));
        let available = available.map(|group| (AVAILABLE, k::groups::available, group));
        installed.into_iter().chain(available).map(group).collect()
    }

    fn group(
        &self,
        key: &'static str,
        label: SharedString,
        group: Group,
        cx: &Context<Self>,
    ) -> CardGroup<ProjectCard> {
        let empty = CardGroup::new(key, label.clone(), vec![]);
        match group {
            Group::Cards(cards) => CardGroup::new(key, label, cards),
            Group::NoMatch => {
                let query = self.query.read(cx).value();
                let text = t_with(keys::platform::noMatch, &[("query", query.trim())]);
                empty.note(move |_, cx| {
                    note("project-group-no-match", text.clone(), None, cx).into_any_element()
                })
            }
            Group::NoneOn(platform) => {
                let page = cx.weak_entity();
                let text = t_with(k::noSkillsForCli, &[("cli", &platform)]);
                empty.note(move |_, cx| {
                    let page = page.clone();
                    let all = Button::new("clear-filter", t(k::clearFilter))
                        .ghost()
                        .on_click(move |_, _, cx| {
                            page.update(cx, |page, cx| page.filter(ALL.into(), cx)).ok();
                        });
                    note("project-empty", text.clone(), Some(all), cx).into_any_element()
                })
            }
            Group::Loading => empty.uncounted().note(|_, cx| {
                note("project-central-loading", t(k::groups::loading), None, cx).into_any_element()
            }),
            Group::Failed(error) => {
                let central = self.deps.central.clone();
                empty.uncounted().note(move |_, cx| {
                    let central = central.clone();
                    let error = i18n::format_backend_error(&error);
                    let text = t_with(k::loadCentralError, &[("error", &error)]);
                    let retry = Button::new("central-retry", t(keys::common::retry)).on_click(
                        move |_, _, cx| central.update(cx, |central, cx| central.reload(cx)),
                    );
                    let row = note("project-central-error", text, Some(retry), cx);
                    row.role(Role::Alert).into_any_element()
                })
            }
        }
    }
}

/// The row in place of a group's cards.
fn note(
    tag: &'static str,
    text: SharedString,
    action: Option<Button>,
    cx: &App,
) -> gpui::Stateful<Div> {
    let action = action.map(|action| {
        div()
            .debug_selector(move || format!("{tag}-action"))
            .flex_shrink_0()
            .child(action)
    });
    row()
        .id(tag)
        .debug_selector(move || tag.into())
        .role(Role::Status)
        .aria_label(text.clone())
        .size_full()
        .px(spacing::SM)
        .child(ui::with_tooltip(
            SharedString::from(format!("{tag}-text")),
            text.clone(),
            meta(text, cx),
        ))
        .children(action)
}
