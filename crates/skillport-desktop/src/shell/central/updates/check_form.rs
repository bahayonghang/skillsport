//! Check-mode step inside the centered Update Center dialog: left-aligned
//! structured Radio Cards, isolated default-mode preference row, and primary
//! footer action.

use super::*;
use crate::theme::tokens::{radius, Tint};
use gpui::{accesskit::Toggled, KeyDownEvent};

fn radio_indicator(
    id: &'static str,
    selected: bool,
    disabled: bool,
    tokens: &theme::tokens::Tokens,
) -> Div {
    let base = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(size::CHECK)
        .rounded(radius::PILL)
        .border_1();
    if selected {
        let fill = if disabled {
            tokens.muted
        } else {
            tokens.accent
        };
        let mut dot = div()
            .size(size::RADIO_DOT)
            .rounded(radius::PILL)
            .bg(tokens.on_accent);
        dot = dot.debug_selector(move || format!("{id}-selected"));
        base.bg(fill).border_color(fill).child(dot)
    } else {
        let edge = if disabled {
            tokens.border
        } else {
            tokens.control_edge
        };
        let indicator = base.border_color(edge).bg(Tint::TRANSPARENT);
        if disabled {
            indicator.debug_selector(move || format!("{id}-disabled"))
        } else {
            indicator
        }
    }
}

impl Center {
    pub(super) fn check_form(&self, window: &mut Window, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let sync = self.scope.mode == Some(SkillRefreshMode::Sync);
        let available = !self.opener.syncable.is_empty();
        let ready =
            self.preference.read(cx).load().is_ready() && !self.preference.read(cx).saving_mode();
        let selected_idx = usize::from(sync);

        let mut body = stack().gap(spacing::LG).child(
            stack()
                .gap(spacing::XS)
                .child(
                    div()
                        .text_role(TextRole::Title)
                        .text_color(tokens.ink)
                        .child(t(mode::title)),
                )
                .child(note(self.scope_label(), cx).debug_selector(|| "check-form-scope".into())),
        );

        let mut group = stack()
            .id("update-mode-group")
            .debug_selector(|| "update-mode-group".into())
            .role(Role::RadioGroup)
            .aria_label(t(mode::title))
            .gap(spacing::SM);

        if ready && available {
            group = group.on_key_down(cx.listener(move |m, event: &KeyDownEvent, w, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(next) = ui::key_target(&event.keystroke.key, selected_idx, 2) {
                    cx.stop_propagation();
                    let value = if next == 0 {
                        SkillRefreshMode::Regular
                    } else {
                        SkillRefreshMode::Sync
                    };
                    m.select_check_mode(value, true, w, cx);
                }
            }));
        }

        for (idx, (id, label, desc, value)) in [
            (
                "update-mode-regular",
                mode::regular::title,
                mode::regular::description,
                SkillRefreshMode::Regular,
            ),
            (
                "update-mode-sync",
                mode::sync::title,
                if available {
                    mode::sync::description
                } else {
                    mode::sync::disabledNoRepository
                },
                SkillRefreshMode::Sync,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self.scope.mode == Some(value);
            let disabled = !ready || (value == SkillRefreshMode::Sync && !available);
            let focus = self.check_mode_focus[idx].clone();
            let ring = !disabled && ui::focus_visible(&focus, window);
            let title = t(label);
            let description = t(desc);

            let (bg, border, title_fg) = if disabled {
                (Tint::TRANSPARENT, tokens.divider, tokens.muted)
            } else if selected {
                (tokens.accent_wash, tokens.accent, tokens.ink)
            } else {
                (Tint::TRANSPARENT, tokens.border, tokens.ink)
            };

            let mut card = div()
                .id(id)
                .debug_selector(move || id.into())
                .role(Role::RadioButton)
                .aria_label(title.clone())
                .aria_description(description.clone())
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .flex()
                .flex_row()
                .items_start()
                .gap(spacing::MD)
                .w_full()
                .min_w_0()
                .px(spacing::MD)
                .py(spacing::MD)
                .rounded(radius::WELL)
                .border_1()
                .border_color(border)
                .bg(bg)
                .child(
                    div()
                        .pt(spacing::XS)
                        .flex_shrink_0()
                        .child(radio_indicator(id, selected, disabled, &tokens)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(spacing::XS)
                        .child(
                            div()
                                .text_role(TextRole::Body)
                                .semibold()
                                .text_color(title_fg)
                                .child(title),
                        )
                        .child(note(description, cx)),
                );

            if !disabled {
                let tab_stop = selected || !available;
                card = card
                    .track_focus(&focus.tab_stop(tab_stop))
                    .on_click(cx.listener(move |m, _, w, cx| {
                        m.select_check_mode(value, true, w, cx);
                    }));
                if !selected {
                    let hover = tokens.hover;
                    let pressed = tokens.pressed;
                    card = card
                        .hover(move |style| style.bg(hover))
                        .active(move |style| style.bg(pressed));
                }
            }
            if ring {
                card = card.shadow(ui::ring(tokens.accent));
            }
            group = group.child(card);
        }

        body = body.child(group);

        if sync {
            body = body.child(note(t(mode::sync::scope), cx));
        }
        if sync && ready {
            let ids = self
                .scope
                .repository_ids
                .clone()
                .unwrap_or_else(|| self.opener.syncable.clone());
            body = body.child(
                stack()
                    .gap(spacing::XS)
                    .child(tagged(
                        "preview-repository",
                        Button::new("preview-repository", t(c::repositorySyncTitle)).on_click(
                            cx.listener(move |m, _, w, cx| {
                                m.run(Command::Repository(ids.clone()), w, cx)
                            }),
                        ),
                    ))
                    .child(note(t(c::repositorySyncLargeDialogDesc), cx)),
            );
        }
        if let Load::Failed(e) = self.preference.read(cx).load() {
            body = body.child(i18n::format_backend_error(e)).child(
                Button::new("retry-mode", t(keys::common::retry)).on_click(
                    cx.listener(|m, _, _, cx| m.preference.update(cx, |s, cx| s.reload(cx))),
                ),
            );
        }
        if let Some(err) = self.preference.read(cx).last_error() {
            body = body.child(
                div()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.danger)
                    .child(i18n::format_backend_error(err)),
            );
        }

        let preference_row = line()
            .debug_selector(|| "check-default-preference".into())
            .flex_wrap()
            .justify_between()
            .gap(spacing::MD)
            .w_full()
            .pt(spacing::MD)
            .border_t_1()
            .border_color(tokens.divider)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(spacing::XS)
                    .child(
                        div()
                            .text_role(TextRole::Meta)
                            .semibold()
                            .text_color(tokens.ink)
                            .child(t(mode::defaultPreferenceLabel)),
                    )
                    .child(note(t(mode::defaultPreferenceHint), cx)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .min_w(size::SELECT_MIN_W)
                    .debug_selector(|| "update-default".into())
                    .child(crate::shell::settings::update_mode_select(
                        "update-default",
                        &self.preference,
                        cx,
                    )),
            );

        let footer = line()
            .debug_selector(|| "check-form-footer".into())
            .flex_wrap()
            .justify_between()
            .gap(spacing::MD)
            .w_full()
            .pt(spacing::MD)
            .border_t_1()
            .border_color(tokens.divider)
            .child(div().flex_1().min_w_0().child(note(t(mode::note), cx)))
            .child(
                div()
                    .flex_shrink_0()
                    .debug_selector(|| "update-check".into())
                    .child(
                        Button::new("update-check", t(mode::confirm))
                            .primary()
                            .disabled(!ready)
                            .on_click(cx.listener(|m, _, w, cx| m.run(Command::Refresh, w, cx))),
                    ),
            );

        body.child(preference_row).child(footer)
    }
}
