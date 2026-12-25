use super::*;
use k::uninstallImpact as impact;

pub(super) fn title(names: &[String]) -> SharedString {
    if let [name] = names {
        t_with(k::uninstallTitle, &[("name", name)])
    } else {
        t_with(impact::titleMany, &[("count", &names.len().to_string())])
    }
}

impl Panel {
    pub(super) fn plan(&mut self, names: Vec<String>, cx: &mut Context<Self>) {
        if self.busy(cx) || names.is_empty() {
            return;
        }
        self.mode = Mode::Remove(names.clone());
        self.force = false;
        self.plans.clear();
        self.scroll = ui::VirtualListScrollHandle::new();
        self.submit(Request::Plan(names), cx);
    }

    pub(super) fn remove(&mut self, names: Vec<String>, cx: &Context<Self>) -> Div {
        let mut shell = column().child(t(k::uninstallDescription));
        let busy = self.busy(cx);
        if self.plans.is_empty() {
            return shell.child(
                Button::new("retry-plan", t(k::cleanup::reviewUninstall))
                    .loading(busy)
                    .disabled(busy)
                    .on_click(cx.listener(move |p, _, _, cx| p.plan(names.clone(), cx))),
            );
        }
        let owned = self.plans.iter().filter(|p| p.owned_canonical).count();
        let linked: usize = self.plans.iter().map(|p| p.managed_placements.len()).sum();
        let blocked = self
            .plans
            .iter()
            .any(|p| !p.confirmable || !p.conflicts.is_empty());
        let forceable = blocked
            && self.plans.iter().all(|p| {
                p.confirmable
                    || !p.conflicts.is_empty()
                        && p.conflicts.iter().all(|c| {
                            matches!(c.reason_code.as_str(), "wrong_link_target" | "broken_link")
                        })
            });
        shell = shell
            .child(title(&names))
            .child(t_with(
                impact::ownedContent,
                &[("count", &owned.to_string())],
            ))
            .child(t_with(
                impact::managedLinks,
                &[("count", &linked.to_string())],
            ));
        if owned == 0 {
            shell = shell.child(meta(t(impact::lockOnly), cx));
        }
        if self
            .plans
            .iter()
            .any(|p| !p.retained_direct_copies.is_empty())
        {
            shell = shell.child(t(impact::retainedCopies));
        }
        shell = shell.child(self.choices(self.plans.len(), Self::review_row, cx));
        if forceable {
            let weak = cx.weak_entity();
            shell = shell.child(t(impact::forceAvailable)).child(
                ui::Checkbox::new("force-uninstall", self.force)
                    .label(t(impact::forceAcknowledge))
                    .disabled(busy)
                    .on_change(move |checked, _, cx| {
                        weak.update(cx, |p, cx| {
                            p.force = checked;
                            cx.notify();
                        })
                        .ok();
                    }),
            );
        } else if blocked {
            shell = shell.child(t(impact::confirmBlocked));
        }
        let label = if self.force {
            k::uninstallForceConfirm
        } else {
            k::uninstallConfirm
        };
        let disabled = busy || blocked && (!forceable || !self.force);
        shell.child(tagged(
            "cli-remove-confirm",
            Button::new("remove-confirm", t(label))
                .destructive()
                .disabled(disabled)
                .on_click(cx.listener(move |p, _, _, cx| {
                    if disabled || p.busy(cx) {
                        return;
                    }
                    let requests = p
                        .plans
                        .iter()
                        .map(|plan| {
                            Request::Remove(
                                plan.skill_name.clone(),
                                !plan.conflicts.is_empty() && p.force,
                            )
                        })
                        .collect();
                    if p.model.update(cx, |m, cx| m.run_all(requests, cx)) {
                        p.locked.set(true);
                    }
                })),
        ))
    }

    fn review_row(&self, index: usize, cx: &Context<Self>) -> Div {
        let plan = &self.plans[index];
        let copies = plan
            .retained_direct_copies
            .iter()
            .map(|copy| format!("{} · {}", copy.display_name, t(k::placement::copy)));
        let conflicts = plan
            .conflicts
            .iter()
            .map(|c| format!("{} · {}", c.display_name, t(k::placement::conflict)));
        let kept: Vec<_> = copies.chain(conflicts).collect();
        let line = row()
            .flex_nowrap()
            .child(div().truncate().child(plan.skill_name.clone()));
        if kept.is_empty() {
            return line;
        }
        // All of it stays readable however many platforms share the row.
        line.child(
            ui::with_tooltip(
                ("kept", index),
                kept.join("\n").into(),
                row()
                    .flex_nowrap()
                    .children(kept.into_iter().enumerate().map(|(n, text)| {
                        meta(text, cx)
                            .debug_selector(move || format!("cli-kept-{index}-{n}"))
                            .truncate()
                    })),
            )
            .flex_1()
            .min_w_0(),
        )
    }
}
