use super::*;
use crate::ui::{explanation_markdown, DialogAction};

impl SkillDetailView {
    pub(super) fn explanation(&self, empty: bool, cx: &App) -> Div {
        let explanation = self.model.read(cx).explanation();
        let mut pane = div().flex().flex_col().gap(spacing::MD);
        if explanation.busy() {
            pane = pane.child(t(if explanation.waiting() {
                strings::explanationLoading
            } else {
                strings::explanationStreaming
            }));
        } else {
            let model = self.model.clone();
            let refresh = !explanation.text().is_empty();
            let label = if explanation.error().is_some() {
                common::retry
            } else if refresh {
                strings::regenerateExplanation
            } else {
                strings::generateExplanation
            };
            if let Some(error) = explanation.error() {
                pane = pane.child(
                    div()
                        .text_color(theme::tokens(cx).danger)
                        .child(format_backend_error(error)),
                );
                if explanation.fallback_tried() {
                    pane = pane.child(t(strings::fallbackTried));
                }
                pane = pane.child(
                    div()
                        .text_role(TextRole::Code)
                        .child(error.safe_code().to_owned()),
                );
            } else if !refresh {
                pane = pane.child(t(if empty {
                    strings::noContent
                } else {
                    strings::noExplanationDesc
                }));
            }
            let generate = Button::new("explain-skill", t(label))
                .primary()
                .disabled(empty)
                .on_click(move |_, window, cx| {
                    if model.read(cx).explanation().agent_note() {
                        let model = model.downgrade();
                        Dialog::new(
                            "overwrite-agent-note",
                            t(strings::agentExplanationOverwriteTitle),
                        )
                        .text(t(strings::agentExplanationOverwriteDesc))
                        .action(DialogAction::cancel())
                        .action(
                            DialogAction::new(
                                "overwrite",
                                t(strings::agentExplanationOverwriteConfirm),
                                move |_, cx| {
                                    let _ = model.update(cx, |model, cx| model.generate(true, cx));
                                },
                            )
                            .destructive(),
                        )
                        .open(window, cx);
                    } else {
                        model.update(cx, |model, cx| model.generate(false, cx));
                    }
                });
            pane = pane.child(
                div().flex().child(
                    div()
                        .debug_selector(|| "skill-regenerate".into())
                        .child(generate),
                ),
            );
        }
        if !explanation.text().is_empty() {
            pane = pane.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .debug_selector(|| "skill-explanation-cached".into())
                    .child(explanation_markdown(explanation.text(), explanation.busy())),
            );
        }
        pane
    }
}
