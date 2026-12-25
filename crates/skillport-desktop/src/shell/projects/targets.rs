//! Where an install goes and how: the part the two install dialogs share.
//! What goes there, and how it went, is up to each of them.
use super::*;
use crate::views::projects::Slot;
use gpui::{Role, StatefulInteractiveElement as _};
use keys::{installDialog as method, projectInstall as i};
use std::collections::HashSet;
use ui::{Checkbox, Radio};

/// Only one of the two dialogs is open at a time.
pub(super) const KEY: &str = "project-install";

pub(super) struct Targets {
    model: Entity<ProjectsModel>,
    pub project: SharedString,
    pub board: Switchboard,
    /// The platforms an install is recorded for, one per location.
    pub checked: HashSet<String>,
    pub symlink: bool,
    pub locked: Rc<Cell<bool>>,
    rows: Rows,
}

/// A dialog that installs into [`Targets`].
pub(super) trait Installs: Render {
    fn targets(&self) -> &Targets;
    fn targets_mut(&mut self) -> &mut Targets;
    /// What happens at a location that is not free.
    fn hint(&self, index: usize) -> Option<SharedString>;
}

fn writers(board: &Switchboard) -> HashSet<String> {
    let slots = board.slots().iter();
    slots.map(|slot| slot.writer.clone()).collect()
}

impl Targets {
    /// Every location is checked at first.
    pub fn new(
        model: Entity<ProjectsModel>,
        project: SharedString,
        locked: Rc<Cell<bool>>,
        cx: &App,
    ) -> Option<Self> {
        let board = board(model.read(cx), &project)?;
        Some(Self {
            model,
            project,
            checked: writers(&board),
            board,
            symlink: true,
            locked,
            rows: Rows::new(),
        })
    }

    /// Take over a new layout; another set of targets starts all checked.
    pub fn follow(&mut self, cx: &App) {
        let Some(board) = board(self.model.read(cx), &self.project) else {
            return;
        };
        let targets = writers(&board);
        if targets != writers(&self.board) {
            self.checked = targets;
        }
        self.board = board;
    }

    pub fn chosen(&self) -> impl Iterator<Item = &Slot> {
        let slots = self.board.slots().iter();
        slots.filter(|slot| self.checked.contains(&slot.writer))
    }

    /// Whether nothing can be installed now, whatever it is.
    fn blocked(&self, cx: &App) -> bool {
        !self.model.read(cx).writable(&self.project) || self.checked.is_empty()
    }

    fn row<V: Installs>(view: &V, index: usize, cx: &Context<V>) -> Div {
        let this = view.targets();
        let slot = &this.board.slots()[index];
        let agent = slot.writer.clone();
        let handle = cx.entity();
        let hint = view.hint(index).unwrap_or_else(|| t(i::willCreate));
        let tag = format!("project-target-{}", slot.id);
        row()
            .h(size::LIST_ROW)
            .child(
                div()
                    .debug_selector(move || tag.clone())
                    .flex_shrink_0()
                    .child(
                        Checkbox::new(("target", index), this.checked.contains(&agent))
                            .label(slot.name.clone())
                            .disabled(this.locked.get())
                            .on_change(move |yes, _, cx| {
                                handle.update(cx, |view, cx| {
                                    let checked = &mut view.targets_mut().checked;
                                    if yes {
                                        checked.insert(agent.clone());
                                    } else {
                                        checked.remove(&agent);
                                    }
                                    cx.notify();
                                })
                            }),
                    ),
            )
            .child(
                meta(hint.clone(), cx)
                    .truncate()
                    .id(("target-hint", index))
                    .role(Role::Label)
                    .aria_value(hint),
            )
    }

    fn method<V: Installs>(&self, link: bool, cx: &Context<V>) -> Div {
        let id = if link { "project-link" } else { "project-copy" };
        let handle = cx.entity();
        div().debug_selector(move || id.into()).child(
            Radio::new(id, self.symlink == link)
                .label(t(if link { method::symlink } else { method::copy }))
                .disabled(self.locked.get())
                .on_change(move |_, _, cx| {
                    handle.update(cx, |view, cx| {
                        view.targets_mut().symlink = link;
                        cx.notify();
                    })
                }),
        )
    }

    pub fn methods<V: Installs>(&self, cx: &Context<V>) -> Div {
        let methods = row()
            .child(self.method(true, cx))
            .child(self.method(false, cx));
        column().child(t(method::installMethod)).child(methods)
    }

    /// The locations, the method and the button that installs.
    pub fn form<V: Installs>(
        &mut self,
        ready: bool,
        error: Option<SharedString>,
        submit: fn(&mut V, &mut Context<V>),
        cx: &Context<V>,
    ) -> Div {
        let count = self.board.slots().len();
        let list = if count == 0 {
            t(i::noEligibleAgents).into_any_element()
        } else {
            let list = self.rows.draw("targets", count, 5, Self::row, cx);
            list.into_any_element()
        };
        let label = t_with(i::confirm, &[("count", &self.checked.len().to_string())]);
        let confirm = Button::new("install-confirm", label)
            .primary()
            .disabled(!ready || self.blocked(cx))
            .loading(self.locked.get())
            .on_click(cx.listener(move |view, _, _, cx| submit(view, cx)));
        column()
            .child(t(i::pickAgents))
            .child(list)
            .child(self.methods(cx))
            .children(error)
            .child(crate::shell::tagged("project-install-confirm", confirm))
    }
}

/// The scroll state of a list with a few rows in view.
pub(super) struct Rows {
    sizes: ui::FixedRows,
    pub scroll: ui::VirtualListScrollHandle,
}

impl Rows {
    pub fn new() -> Self {
        Self {
            sizes: ui::FixedRows::new(size::LIST_ROW),
            scroll: ui::VirtualListScrollHandle::new(),
        }
    }

    /// `visible`: the rows shown at most without scrolling.
    pub fn draw<V: Render>(
        &mut self,
        id: &'static str,
        count: usize,
        visible: usize,
        draw: impl Fn(&V, usize, &Context<V>) -> Div + 'static,
        cx: &Context<V>,
    ) -> Div {
        div().h(size::LIST_ROW * count.min(visible) as f32).child(
            ui::virtual_list(
                cx.entity(),
                id,
                self.sizes.sizes(count),
                move |view, range, _, cx| range.map(|index| draw(view, index, cx)).collect(),
            )
            .track_scroll(&self.scroll)
            .size_full(),
        )
    }
}

pub(super) fn column() -> Div {
    div().flex().flex_col().gap(spacing::SM)
}
