//! Check-mode step inside the centered Update Center dialog: left-aligned
//! structured Radio Cards (`ui::RadioCardGroup`), isolated default-mode
//! preference row, and primary footer action.

use super::*;
use crate::ui::{RadioCardGroup, RadioCardOption};

impl Center {
    pub(super) fn check_form(&self, _window: &mut Window, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let sync = self.scope.mode == Some(SkillRefreshMode::Sync);
        let available = !self.opener.syncable.is_empty();
        let ready =
            self.preference.read(cx).load().is_ready() && !self.preference.read(cx).saving_mode();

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

        let choices = [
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
        ];
        let options = choices
            .into_iter()
            .enumerate()
            .map(|(idx, (id, label, desc, value))| {
                let selected = self.scope.mode == Some(value);
                let disabled = !ready || (value == SkillRefreshMode::Sync && !available);
                RadioCardOption {
                    id: id.into(),
                    title: t(label),
                    description: t(desc),
                    selected,
                    disabled,
                    focus: self.check_mode_focus[idx].clone(),
                    tab_stop: selected || !available,
                }
            })
            .collect();

        let entity = cx.weak_entity();
        body = body.child(
            RadioCardGroup::new("update-mode-group", t(mode::title), options).on_select(
                move |idx, move_focus, w, cx| {
                    let value = if idx == 0 {
                        SkillRefreshMode::Regular
                    } else {
                        SkillRefreshMode::Sync
                    };
                    entity
                        .update(cx, |m, cx| m.select_check_mode(value, move_focus, w, cx))
                        .ok();
                },
            ),
        );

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
