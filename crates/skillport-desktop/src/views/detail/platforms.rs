use super::*;
use crate::{
    i18n::t_with,
    ui::{with_tooltip, DialogAction, IconButton, Select},
    views::{
        platform_targets::install_destinations,
        skill_installations::{installed_platforms, shared_root},
    },
};

struct RemoveStatus {
    model: Entity<SkillDetailModel>,
    _subscription: Subscription,
}

impl Render for RemoveStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let feedback = &self.model.read(cx).feedback;
        div()
            .text_color(theme::tokens(cx).danger)
            .children(feedback.error().cloned())
    }
}

impl SkillDetailView {
    pub(super) fn platforms(&self, detail: &Detail, cx: &App) -> Div {
        let skill = &detail.skill;
        let platforms = cx.global::<DetailServices>().platforms.read(cx);
        let agents = platforms.agents();
        let feedback = &self.model.read(cx).feedback;
        let mut section = self
            .section(t(strings::installedPlatforms), KubaiIcon::LayoutGrid, cx)
            .debug_selector(|| "detail-platforms".into());
        let rows = installed_platforms(
            agents,
            &skill.installations,
            skill.is_central,
            skill.is_read_only,
        );
        for (i, row) in rows.iter().enumerate() {
            let record = row.installation;
            let agent_tag = format!("detail-installed-platform-{}", record.agent_id);
            let mut line = div()
                .debug_selector(move || agent_tag.clone())
                .flex()
                .items_center()
                .gap(spacing::SM)
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_ellipsis()
                        .overflow_hidden()
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .text_role(TextRole::Meta)
                        .text_color(theme::tokens(cx).muted)
                        .child(super::metadata::link_label(&record.link_type)),
                );
            if row.removable {
                let args = [
                    ("skill", skill.name.as_str()),
                    ("platform", row.name.as_str()),
                ];
                let label = t_with(strings::removeInstalledPlatformAriaLabel, &args);
                let description = t_with(strings::uninstallPlatformDesc, &args);
                let agent = record.agent_id.clone();
                let model = self.model.clone();
                let remove = IconButton::new(("remove-platform", i), IconName::Minus, label)
                    .disabled(feedback.is_submitting())
                    .on_click(move |_, window, cx| {
                        let model = model.clone();
                        let agent = agent.clone();
                        let status = cx.new(|cx| RemoveStatus {
                            model: model.clone(),
                            _subscription: cx.observe(&model, |_, _, cx| cx.notify()),
                        });
                        Dialog::new("remove-install", t(strings::uninstallPlatformTitle))
                            .text(description.clone())
                            .body(status)
                            .alert(true)
                            .action(DialogAction::cancel())
                            .action(
                                DialogAction::new(
                                    "confirm-remove",
                                    t(strings::uninstallPlatformConfirm),
                                    move |window, cx| {
                                        model.update(cx, |model, cx| {
                                            model.change(Change::Remove(agent.clone()), window, cx)
                                        });
                                    },
                                )
                                .destructive()
                                .keep_open(),
                            )
                            .open(window, cx);
                    });
                line = line.child(
                    div()
                        .debug_selector(|| "remove-installed-platform".into())
                        .child(remove),
                );
            }
            section = section.child(with_tooltip(
                ("install-path", i),
                record.installed_path.clone().into(),
                line,
            ));
        }
        if skill.is_read_only {
            return section.child(t(strings::readOnlyDesc));
        }
        let blocked = rows
            .iter()
            .map(|row| row.installation.agent_id.as_str())
            .chain(
                agents
                    .iter()
                    .filter(|agent| skill.is_central && shared_root(agents, agent))
                    .map(|agent| agent.id.as_str()),
            )
            .collect::<Vec<_>>();
        let choices = install_destinations(agents, platforms.visibility(), &blocked);
        if !choices.is_empty() {
            let ids: Vec<_> = choices.iter().map(|(id, _)| id.to_string()).collect();
            let model = self.model.clone();
            section = section.child(
                Select::new("install-skill", t(common::installToPlatform))
                    .placeholder(t(common::installToPlatform))
                    .options(choices.iter().map(|(_, name)| {
                        name.map(|label| SharedString::from(label.to_owned()))
                            .unwrap_or_else(|| {
                                t(crate::i18n::keys::platformTargets::universalShortLabel)
                            })
                    }))
                    .disabled(feedback.is_submitting())
                    .on_change(move |index, window, cx| {
                        model.update(cx, |model, cx| {
                            model.change(Change::Install(ids[index].clone()), window, cx)
                        })
                    }),
            );
        } else if rows.is_empty() {
            section = section.child(t(strings::noPlatforms));
        }
        if let Some(error) = feedback.error() {
            section = section.child(
                div()
                    .text_color(theme::tokens(cx).danger)
                    .child(error.clone()),
            );
        }
        section
    }
}
