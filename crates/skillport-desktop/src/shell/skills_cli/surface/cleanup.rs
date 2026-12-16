use super::*;
use k::cleanup as tr;

impl Panel {
    pub(super) fn cleanup_view(&mut self, cx: &Context<Self>) -> Div {
        let mut shell = column().child(t(tr::description));
        for (stale, label) in [(true, tr::staleGroup), (false, tr::platformGroup)] {
            let names = self
                .candidates
                .iter()
                .filter(|(_, is_stale)| *is_stale == stale)
                .map(|(i, _)| self.data.snapshot.skills[*i].name.clone())
                .collect::<Vec<_>>();
            if names.is_empty() {
                continue;
            }
            let checked = names.iter().all(|n| self.chosen.contains(n));
            let weak = cx.weak_entity();
            shell = shell.child(
                ui::Checkbox::new(("cleanup-group", usize::from(stale)), checked)
                    .label(format!("{} · {}", t(label), names.len()))
                    .on_change(move |on, _, cx| {
                        weak.update(cx, |p, cx| {
                            for name in &names {
                                if on {
                                    p.chosen.insert(name.clone());
                                } else {
                                    p.chosen.remove(name);
                                }
                            }
                            cx.notify();
                        })
                        .ok();
                    }),
            );
            if !stale {
                shell = shell.child(meta(t(tr::platformRisk), cx));
            }
        }
        shell
            .child(self.choices(self.candidates.len(), Self::candidate, cx))
            .child(tagged(
                "cli-cleanup-review",
                Button::new("cleanup-next", t(tr::reviewUninstall))
                    .primary()
                    .disabled(self.chosen.is_empty())
                    .on_click(cx.listener(|p, _, _, cx| {
                        let names = p
                            .data
                            .snapshot
                            .skills
                            .iter()
                            .filter(|s| p.chosen.contains(&s.name))
                            .map(|s| s.name.clone())
                            .collect();
                        p.plan(names, cx);
                    })),
            ))
    }

    fn candidate(&self, index: usize, cx: &Context<Self>) -> Div {
        let (i, stale) = self.candidates[index];
        let skill = &self.data.snapshot.skills[i];
        let name = skill.name.clone();
        let weak = cx.weak_entity();
        let reasons = skill
            .placements
            .iter()
            .map(|p| {
                let key = match p.reason_code.as_deref() {
                    Some("canonical_missing") => tr::reason::canonical_missing,
                    Some("platform_not_detected") => tr::reason::platform_not_detected,
                    Some("platform_unsupported") => tr::reason::platform_unsupported,
                    Some("platform_disabled") => tr::reason::platform_disabled,
                    _ => tr::reason::unknown,
                };
                t_with(
                    tr::reasonLine,
                    &[("platform", &p.display_name), ("reason", &t(key))],
                )
                .to_string()
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let label = format!(
            "{} · {}",
            name,
            t(if stale {
                tr::staleGroup
            } else {
                tr::platformGroup
            })
        );
        div()
            .flex()
            .flex_col()
            .child(
                ui::Checkbox::new(("cleanup-row", index), self.chosen.contains(&name))
                    .label(label)
                    .on_change(move |on, _, cx| {
                        weak.update(cx, |p, cx| {
                            if on {
                                p.chosen.insert(name.clone());
                            } else {
                                p.chosen.remove(&name);
                            }
                            cx.notify();
                        })
                        .ok();
                    }),
            )
            .child(meta(reasons, cx).truncate())
    }
}
