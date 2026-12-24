//! Installing into and removing from single locations: what a platform switch
//! does, on a card and in the dialog that lists every location.
use super::*;
use crate::ui::{Dialog, OverlayLayer, PlatformIcon, Switch as SwitchControl};
use crate::views::projects::{Op, Switch};
use skillport_core::services::projects::{LocationInstall, ProjectInstalledSkill, SkillLocationId};

const KEY: &str = "project-locations";

/// The skill of a project that a click or a dialog is about.
#[derive(Clone)]
pub(super) struct Subject {
    pub model: Entity<ProjectsModel>,
    pub project: SharedString,
    pub skill: String,
    pub name: SharedString,
}

impl Subject {
    /// Whether the project cannot be changed now, and if so tell the user. A
    /// card drawn before another change began still looks ready.
    pub fn refuses(&self, w: &mut Window, cx: &mut App) -> bool {
        let model = self.model.read(cx);
        if model.writable(&self.project) {
            return false;
        }
        let reason = t(if model.is_scanning(&self.project) {
            k::switches::waitScan
        } else {
            k::switches::waitWrite
        });
        let args = [("skill", self.name.as_ref()), ("reason", reason.as_ref())];
        Toast::info(t_with(k::switches::waitToast, &args)).push(w, cx);
        true
    }

    /// One click on a switch: install, remove, or ask first. `closed` runs
    /// when a question is answered either way.
    fn run(
        &self,
        switch: &Switch,
        closed: impl Fn(&mut Window, &mut App) + 'static,
        w: &mut Window,
        cx: &mut App,
    ) {
        if !switch.enabled() || self.refuses(w, cx) {
            return;
        }
        match &switch.op {
            Op::Install(dir) => self.model.update(cx, |m, cx| {
                m.install_at(&self.project, &self.skill, dir, cx)
            }),
            Op::Remove(place) if !place.ask => self.model.update(cx, |m, cx| {
                let location = std::slice::from_ref(&place.location);
                m.remove_locations(&self.project, &self.skill, location, cx)
            }),
            Op::Remove(place) => {
                let args = [
                    ("name", self.name.as_ref()),
                    ("platform", place.platform.as_ref()),
                ];
                let title = t_with(k::removal::titleOne, &args);
                removal::ask(self.clone(), title, vec![place.clone()], closed, w, cx)
            }
            Op::Blocked => {}
        }
    }
}

/// An install through a switch, until the cards show it.
pub(super) struct Arrival {
    skill: SharedString,
    location: SkillLocationId,
}

/// Where the keyboard was when a card was acted on. The write can take away
/// the switch or the whole card; the focus then goes back to the list, or to
/// the page once that is empty.
pub(super) struct Held {
    key: SharedString,
    index: usize,
    /// The platform whose switch was used; `None` for the card's actions.
    platform: Option<SharedString>,
    focus: Option<FocusHandle>,
    /// A dialog is open; it gives the focus back itself when it closes.
    dialog: bool,
}

impl Page {
    pub(super) fn subject(&self, skill: &str, name: &str) -> Option<Subject> {
        Some(Subject {
            model: self.deps.model.clone(),
            project: self.id.clone()?,
            skill: skill.to_owned(),
            name: name.to_owned().into(),
        })
    }

    /// The skill of the card keyed `key`, with its installs if it has any. The
    /// key of a Central skill is its id, installed or not.
    fn installed(&self, key: &str) -> Option<&ProjectInstalledSkill> {
        self.board.as_ref()?.installed(key)
    }

    fn card_subject(&self, key: &SharedString) -> Option<Subject> {
        if let Some(skill) = self.installed(key) {
            return self.subject(&skill.skill_id, &skill.name);
        }
        let name = self.catalog.as_ref()?.name(key)?;
        self.subject(key, name)
    }

    /// The switches of a card, as it was drawn.
    fn switches(&self, key: &SharedString) -> Vec<Switch> {
        let Some(board) = &self.board else {
            return vec![];
        };
        let installed = self.installed(key);
        let skill = installed.map_or(key.as_ref(), |skill| &skill.skill_id);
        board.switches(skill, installed)
    }

    pub(super) fn hold(
        &mut self,
        key: &SharedString,
        platform: Option<&SharedString>,
        dialog: bool,
        w: &Window,
        cx: &App,
    ) {
        let keys = self.list.read(cx).keys();
        self.held = Some(Held {
            key: key.clone(),
            index: keys.iter().position(|k| k == key).unwrap_or_default(),
            platform: platform.cloned(),
            focus: w.focused(cx),
            dialog,
        });
    }

    /// For [`Dialog::on_close`] of a dialog opened from a card.
    pub(super) fn dialog_closed(cx: &Context<Self>) -> impl Fn(&mut Window, &mut App) + 'static {
        let page = cx.weak_entity();
        move |_, cx| {
            page.update(cx, |page, cx| {
                if let Some(held) = &mut page.held {
                    held.dialog = false;
                    cx.notify();
                }
            })
            .ok();
        }
    }

    /// Once the write is read back, look after the focus it may have lost.
    pub(super) fn keep_focus(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = &self.id else {
            return;
        };
        let waiting = self.task.is_some() || self.deps.model.read(cx).writing(id);
        let Some(held) = self.held.take_if(|held| !held.dialog && !waiting) else {
            return;
        };
        // A card that moved, to the other group for example, was drawn anew.
        let there = self.list.read(cx).keys().get(held.index) == Some(&held.key)
            && held.platform.as_ref().is_none_or(|platform| {
                let mut switches = self.switches(&held.key).into_iter();
                switches.any(|switch| switch.platform.id == *platform)
            });
        let now = w.focused(cx);
        let elsewhere = now.is_some() && now != held.focus && now.as_ref() != Some(&self.focus);
        if there || elsewhere {
            return;
        }
        let (list, page) = (self.list.clone(), self.focus.clone());
        w.defer(cx, move |w, cx| {
            // Without cards the list is not drawn.
            if list.read(cx).is_empty() {
                return page.focus(w, cx);
            }
            list.update(cx, |list, cx| list.focus_card(&held.key, held.index, w, cx))
        });
    }

    /// The card, or the whole list, that had the keyboard is gone: without
    /// focus anywhere not even Tab would work.
    pub(super) fn take_focus(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let route = self.deps.shell.upgrade();
        let route = route.map(|shell| shell.read(cx).route().clone());
        let here = matches!(route, Some(Route::Projects | Route::Project(_)));
        let modal = OverlayLayer::of(w, cx).is_some_and(|l| !l.read(cx).modal_ids().is_empty());
        if here && !modal {
            self.focus.focus(w, cx);
            // GPUI does not redraw for focus moved by a focus-lost listener.
            w.defer(cx, |w, _| w.refresh());
        }
    }

    /// A platform switch on a card.
    pub(super) fn switch(
        &mut self,
        key: &SharedString,
        platform: &SharedString,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut switches = self.switches(key).into_iter();
        let Some(switch) = switches.find(|switch| switch.platform.id == *platform) else {
            return;
        };
        let Some(subject) = self.card_subject(key) else {
            return;
        };
        let asks = matches!(&switch.op, Op::Remove(place) if place.ask);
        self.hold(key, Some(platform), asks, w, cx);
        subject.run(&switch, Self::dialog_closed(cx), w, cx);
    }

    /// The dialog with every install location of a Central skill.
    pub(super) fn locations(&mut self, key: &SharedString, w: &mut Window, cx: &mut Context<Self>) {
        let Some(subject) = self.card_subject(key) else {
            return;
        };
        self.hold(key, None, true, w, cx);
        let title = t_with(k::locations::title, &[("name", &subject.name)]);
        let epoch = subject.model.read(cx).epoch;
        let body = cx.new(|cx| {
            cx.observe_in(&subject.model, w, move |_, model, w, cx| {
                if model.read(cx).epoch != epoch {
                    ui::close_dialog(KEY, w, cx);
                }
                cx.notify();
            })
            .detach();
            Locations {
                subject,
                focus: HashMap::new(),
            }
        });
        Dialog::new(KEY, title)
            .closable()
            .body(body)
            .on_close(Self::dialog_closed(cx))
            .open(w, cx);
    }

    /// Once the write is read back, say where a skill went if its card is in
    /// a folded group or filtered out.
    pub(super) fn tell_arrival(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = &self.id else {
            return;
        };
        let waiting = self.task.is_some() || self.deps.model.read(cx).writing(id);
        let Some(arrival) = self.arrival.take_if(|_| !waiting) else {
            return;
        };
        if self.list.read(cx).keys().contains(&arrival.skill) {
            return;
        }
        let place = self.switches(&arrival.skill).into_iter().find_map(|s| {
            let Op::Remove(place) = s.op else {
                return None;
            };
            (place.location == arrival.location).then_some(place)
        });
        if let (Some(place), Some(skill)) = (place, self.installed(&arrival.skill)) {
            let args = [
                ("skill", skill.name.as_str()),
                ("platform", &place.platform),
                ("path", &place.path),
            ];
            let text = t_with(k::groups::installedToast, &args);
            w.defer(cx, move |w, cx| Toast::success(text).push(w, cx));
        }
    }

    /// What a finished write has to say. Everything else shows on the cards.
    pub(super) fn report(&mut self, event: &Finished, w: &mut Window, cx: &mut Context<Self>) {
        match &event.0 {
            Ok(Changed::InstalledAt {
                id,
                skill,
                outcome:
                    LocationInstall::Installed { location, .. }
                    | LocationInstall::AlreadyInstalled { location },
            }) if self.id.as_deref() == Some(id) => {
                self.arrival = Some(Arrival {
                    skill: skill.clone().into(),
                    location: location.clone(),
                });
            }
            Ok(Changed::InstalledAt {
                skill,
                outcome: LocationInstall::Occupied { path },
                ..
            }) => {
                let args = [("skill", skill.as_str()), ("path", &native(path))];
                Toast::warning(t_with(k::switches::occupiedToast, &args)).push(w, cx);
            }
            // Its dialog says how it went.
            Ok(Changed::Batch(batch)) if self.id.as_deref() == Some(&batch.id) => {
                let failed = batch.failed.iter().map(|(step, _)| step.clone());
                self.failed = Some(failed.collect());
            }
            Ok(Changed::RemovedLocations { skill, failed, .. }) if !failed.is_empty() => {
                let layout = self.board.as_ref().map(|board| board.layout());
                let path = |id| {
                    let skills = layout.iter().flat_map(|layout| &layout.installed);
                    let mut locations = skills.flat_map(|skill| &skill.locations);
                    let found = locations.find(|location| location.id == id);
                    found.map_or_else(|| id.as_str().to_owned(), |l| native(&l.path))
                };
                let lines: Vec<_> = failed
                    .iter()
                    .map(|(id, e)| {
                        format!("{} · {}", path(id.clone()), i18n::format_backend_error(e))
                    })
                    .collect();
                let args = [("skill", skill.as_str()), ("failed", &lines.join("\n"))];
                Toast::error(t_with(k::removal::failed, &args)).push(w, cx);
            }
            _ => {}
        }
    }
}

/// The body of the dialog. It follows the model, so it stays open and in
/// step while single locations change, down to none.
struct Locations {
    subject: Subject,
    /// By platform, so that a switch keeps the keyboard over its own write.
    focus: HashMap<SharedString, FocusHandle>,
}

impl Locations {
    fn row(&mut self, switch: Switch, cx: &mut Context<Self>) -> AnyElement {
        let id = switch.platform.id.clone();
        let handles = &mut self.focus;
        let focus = handles
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle());
        let focus = focus.clone();
        let tokens = theme::tokens(cx);
        let tag = SharedString::from(format!("project-location-{id}"));
        let (icon, name) = (switch.icon.clone(), switch.platform.name.clone());
        let (members, path, status) = (
            switch.members.clone(),
            switch.path.clone(),
            switch.status.clone(),
        );
        let control = SwitchControl::new(tag.clone(), switch.installed())
            .accessible_name(switch.hint())
            .disabled(!switch.enabled())
            .keep_focusable()
            .track_focus(&focus)
            .on_change({
                let subject = self.subject.clone();
                move |_, w, cx| subject.run(&switch, |_, _| {}, w, cx)
            });
        let shared = (members != name).then(|| {
            let tip = SharedString::from(format!("{id}-members"));
            ui::with_tooltip(tip, members.clone(), meta(members, cx))
        });
        row()
            .py(spacing::XS)
            .border_b_1()
            .border_color(tokens.divider)
            .child(PlatformIcon::new(icon))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(name)
                    .children(shared)
                    .child(ui::with_tooltip(
                        SharedString::from(format!("{id}-path")),
                        path.clone(),
                        meta(path, cx),
                    ))
                    .child(
                        div()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.muted)
                            .child(status),
                    ),
            )
            .child(
                div()
                    .debug_selector(move || tag.to_string())
                    .flex_shrink_0()
                    .child(control),
            )
            .into_any_element()
    }
}

impl Render for Locations {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.subject.model.read(cx);
        let switches = board(model, &self.subject.project).map(|board| {
            let skill = &self.subject.skill;
            board.switches(skill, board.installed(skill))
        });
        let rows: Vec<_> = switches
            .unwrap_or_default()
            .into_iter()
            .map(|switch| self.row(switch, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).muted)
                    .pb(spacing::SM)
                    .child(t(k::locations::description)),
            )
            .children(rows)
    }
}
