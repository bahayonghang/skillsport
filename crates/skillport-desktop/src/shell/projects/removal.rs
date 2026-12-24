//! The one question before anything but a plain link is removed.
use super::{locations::Subject, *};
use crate::ui::Dialog;
use crate::views::projects::Place;
use gpui::{Role, StatefulInteractiveElement as _};

const KEY: &str = "project-removal";

/// Ask once for all `places` and all reasons to ask.
pub(super) fn ask(
    subject: Subject,
    title: SharedString,
    places: Vec<Place>,
    closed: impl Fn(&mut Window, &mut App) + 'static,
    w: &mut Window,
    cx: &mut App,
) {
    let epoch = subject.model.read(cx).epoch;
    let body = cx.new(|cx| {
        cx.observe_in(&subject.model, w, move |_, model, w, cx| {
            if model.read(cx).epoch != epoch {
                ui::close_dialog(KEY, w, cx);
            }
            cx.notify();
        })
        .detach();
        Question { subject, places }
    });
    Dialog::new(KEY, title)
        .alert(true)
        .body(body)
        .on_close(closed)
        .open(w, cx);
}

impl Page {
    /// “Remove from project”: every location, whatever the filter shows.
    pub(super) fn remove_skill(
        &mut self,
        key: &SharedString,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(board) = self.board.clone() else {
            return;
        };
        let Some(skill) = board.installed(key) else {
            return;
        };
        let Some(subject) = self.subject(&skill.skill_id, &skill.name) else {
            return;
        };
        if subject.refuses(w, cx) {
            return;
        }
        self.hold(key, None, true, w, cx);
        let title = t_with(k::removal::titleAll, &[("name", &skill.name)]);
        let closed = Self::dialog_closed(cx);
        ask(subject, title, board.removal(skill), closed, w, cx);
    }
}

struct Question {
    subject: Subject,
    places: Vec<Place>,
}

impl Question {
    fn submit(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.subject.refuses(w, cx) {
            return;
        }
        let places = self.places.iter();
        let locations: Vec<_> = places.map(|place| place.location.clone()).collect();
        let Subject { project, skill, .. } = &self.subject;
        self.subject.model.update(cx, |m, cx| {
            m.remove_locations(project, skill, &locations, cx)
        });
        ui::close_dialog(KEY, w, cx);
    }

    fn place(&self, index: usize, cx: &App) -> Div {
        let place = &self.places[index];
        let muted = theme::tokens(cx).muted;
        let line = |part: usize, text: SharedString| {
            div()
                .id(("removal-line", index * 8 + part))
                .role(Role::Label)
                .aria_label(text.clone())
                .child(text)
        };
        let platforms = t_with(k::removal::platforms, &[("platforms", &place.members)]);
        let consequences = place.consequences.iter().enumerate();
        div()
            .flex()
            .flex_col()
            .gap(spacing::XS)
            .child(line(0, place.path.clone()).text_role(TextRole::Code))
            .child(
                line(1, platforms)
                    .text_role(TextRole::Meta)
                    .text_color(muted),
            )
            .children(consequences.map(|(at, text)| line(2 + at, text.clone())))
    }
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.subject.model.read(cx);
        let locked = !model.writable(&self.subject.project);
        div()
            .flex()
            .flex_col()
            .gap(spacing::MD)
            .children((0..self.places.len()).map(|index| self.place(index, cx)))
            .child(
                row()
                    .justify_end()
                    .child(
                        div().debug_selector(|| "project-cancel".into()).child(
                            Button::new("cancel", t(keys::common::cancel))
                                .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "project-confirm".into()).child(
                            Button::new("confirm", t(k::removeConfirm))
                                .destructive()
                                .disabled(locked)
                                .on_click(cx.listener(|view, _, w, cx| view.submit(w, cx))),
                        ),
                    ),
            )
    }
}
