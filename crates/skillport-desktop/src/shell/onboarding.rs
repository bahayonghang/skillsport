//! First-run onboarding: four short steps in a dialog. It opens by itself
//! once start-up is ready and the stored settings say it never finished
//! (`onboarding_completed_v2`), and again from Settings ([`ShowOnboarding`]).
//! Finishing, skipping, `Esc` and closing all store the flag; re-opening
//! does not clear it.

use gpui::{
    actions, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::startup_view::tagged;
use crate::i18n::{keys, t, t_with, Key};
use crate::models::settings::SettingsModel;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{close_dialog, Button, Dialog, Icon, IconName};

actions!(shell, [ShowOnboarding]);

/// The dialog key (for `close_dialog` and the overlay's modal ids).
pub const ONBOARDING_DIALOG: &str = "onboarding";

/// (title, body, glyph) per step.
const STEPS: [(Key, Key, IconName); 4] = [
    (
        keys::onboarding::steps::central::title,
        keys::onboarding::steps::central::body,
        IconName::LayoutDashboard,
    ),
    (
        keys::onboarding::steps::platforms::title,
        keys::onboarding::steps::platforms::body,
        IconName::Bot,
    ),
    (
        keys::onboarding::steps::projects::title,
        keys::onboarding::steps::projects::body,
        IconName::FolderOpen,
    ),
    (
        keys::onboarding::steps::targets::title,
        keys::onboarding::steps::targets::body,
        IconName::Network,
    ),
];

/// The step the dialog shows.
pub struct OnboardingView {
    step: usize,
}

impl OnboardingView {
    pub fn step(&self) -> usize {
        self.step
    }

    pub fn is_last(&self) -> bool {
        self.step + 1 == STEPS.len()
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        if !self.is_last() {
            self.step += 1;
            cx.notify();
        }
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.step > 0 {
            self.step -= 1;
            cx.notify();
        }
    }
}

/// Open the onboarding at its first step. Closing it by any path marks it
/// completed.
pub fn open(window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| OnboardingView { step: 0 });
    Dialog::new(ONBOARDING_DIALOG, t(keys::onboarding::title))
        .body(view)
        .on_close(|_, cx| {
            SettingsModel::global(cx)
                .update(cx, |settings, cx| settings.set_onboarding_completed(cx))
        })
        .open(window, cx);
}

impl Render for OnboardingView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let (title, body, glyph) = &STEPS[self.step];
        let (title, body, glyph) = (*title, *body, glyph.clone());
        let progress = t_with(
            keys::onboarding::progress,
            &[
                ("current", &(self.step + 1).to_string()),
                ("total", &STEPS.len().to_string()),
            ],
        );
        let view = cx.entity();
        let mut buttons = gpui::div().flex().flex_row().gap(spacing::SM);
        if self.step > 0 {
            let back = view.clone();
            buttons = buttons.child(tagged(
                "onboarding-back",
                Button::new("onboarding-back", t(keys::onboarding::back))
                    .on_click(move |_, _, cx| back.update(cx, |view, cx| view.back(cx))),
            ));
        }
        let forward = if self.is_last() {
            tagged(
                "onboarding-finish",
                Button::new("onboarding-finish", t(keys::onboarding::finish))
                    .primary()
                    .on_click(|_, window, cx| close_dialog(ONBOARDING_DIALOG, window, cx)),
            )
        } else {
            let next = view.clone();
            tagged(
                "onboarding-next",
                Button::new("onboarding-next", t(keys::onboarding::next))
                    .primary()
                    .on_click(move |_, _, cx| next.update(cx, |view, cx| view.next(cx))),
            )
        };

        gpui::div()
            .id("onboarding")
            .debug_selector(|| "onboarding".into())
            .flex()
            .flex_col()
            .gap(spacing::LG)
            .child(
                gpui::div()
                    .id("onboarding-step")
                    .role(Role::Group)
                    .aria_label(t(title))
                    .flex()
                    .flex_row()
                    .gap(spacing::MD)
                    .child(
                        gpui::div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .size(size::CONTROL_H + spacing::SM)
                            .rounded(radius::CARD)
                            .bg(tokens.accent_wash)
                            .text_color(tokens.accent_text)
                            .child(Icon::new(glyph).size(size::ICON)),
                    )
                    .child(
                        gpui::div()
                            .flex()
                            .flex_col()
                            .gap(spacing::XS)
                            .min_w_0()
                            .child(
                                gpui::div()
                                    .text_role(TextRole::Meta)
                                    .text_color(tokens.muted)
                                    .child(progress),
                            )
                            .child(
                                gpui::div()
                                    .text_role(TextRole::Body)
                                    .semibold()
                                    .text_color(tokens.ink)
                                    .child(t(title)),
                            )
                            .child(
                                gpui::div()
                                    .text_role(TextRole::Body)
                                    .text_color(tokens.muted)
                                    .child(t(body)),
                            ),
                    ),
            )
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(tagged(
                        "onboarding-skip",
                        Button::new("onboarding-skip", t(keys::onboarding::skip))
                            .ghost()
                            .on_click(|_, window, cx| close_dialog(ONBOARDING_DIALOG, window, cx)),
                    ))
                    .child(buttons.child(forward)),
            )
    }
}
