use super::*;

pub(super) fn tool_label(tool: RuleTool) -> SharedString {
    t(match tool {
        RuleTool::ClaudeCode => k::tools::claude_code,
        RuleTool::Omp => k::tools::omp,
    })
}
pub(super) fn target_label(status: &RuleTargetStatus) -> SharedString {
    use RuleTargetState::*;
    let state = t(match status.state {
        Linked => k::states::linked,
        Absent => k::states::absent,
        NativeEquivalent => k::states::native_equivalent,
        Conflict => k::states::conflict,
        Broken => k::states::broken,
        Unreadable => k::states::unreadable,
        Unsupported => k::states::unsupported,
        RecoveryRequired => k::states::recovery_required,
    });
    format!("{} · {}", tool_label(status.tool), state).into()
}
impl Page {
    pub(super) fn links(&self, cx: &Context<Self>) -> Div {
        let s = &self.model.read(cx).state;
        let mut group = column()
            .gap(spacing::XS)
            .border_t_1()
            .border_color(theme::tokens(cx).divider)
            .pt(spacing::SM);
        let Some(d) = &s.detail else {
            return group;
        };
        for (i, status) in d.targets.iter().enumerate() {
            let tool = status.tool;
            let mut line =
                row().child(column().gap_0().flex_1().child(target_label(status)).child(
                    ui::with_tooltip(
                        ("path", i),
                        status.path.clone().into(),
                        meta(status.path.clone(), cx).truncate(),
                    ),
                ));
            if let Some(code) = &status.error_code {
                line = line.child(meta(message(code), cx).text_color(theme::tokens(cx).danger));
            }
            let action = match status.state {
                RuleTargetState::Linked => Some(k::disable),
                RuleTargetState::Absent => Some(k::enable),
                RuleTargetState::NativeEquivalent if status.fingerprint.is_some() => {
                    Some(k::takeOver)
                }
                _ => None,
            };
            if let Some(action) = action {
                let status = status.clone();
                let pending = s.pending.has(State::tool_job(tool));
                let tag = match tool {
                    RuleTool::ClaudeCode => "rules-claude",
                    RuleTool::Omp => "rules-omp",
                };
                let label = t(if pending { k::applying } else { action });
                line = line.child(tagged(
                    tag,
                    Button::new(("toggle", i), label.clone())
                        .accessible_name(format!("{} {}", tool_label(tool), label))
                        .disabled(
                            !s.editable()
                                || s.reload_required
                                || pending
                                || s.pending.has(Job::Write)
                                || s.pending.has(Job::List),
                        )
                        .on_click(cx.listener(move |p, _, w, cx| {
                            if status.state == RuleTargetState::NativeEquivalent {
                                p.open(Mode::Takeover(status.clone()), w, cx);
                            } else {
                                p.run(cx, |s| s.toggle(tool, None));
                            }
                        })),
                ));
            }
            group = group.child(line);
        }
        group.child(meta(t(k::reloadHint), cx))
    }
}
