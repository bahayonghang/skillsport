use super::*;
use crate::{
    i18n::keys::{central, platform},
    ui::{with_tooltip, Badge},
};

pub(super) fn link_label(link_type: &str) -> SharedString {
    t(if link_type == "symlink" {
        platform::sourceSymlinkLabel
    } else {
        platform::sourceCopyLabel
    })
}

fn field(title: SharedString, text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(spacing::XS)
        .child(
            div()
                .text_role(TextRole::Meta)
                .text_color(theme::tokens(cx).muted)
                .child(title),
        )
        .child(div().text_role(TextRole::Body).child(text.into()))
}

impl SkillDetailView {
    pub(super) fn metadata(&self, detail: &Detail, cx: &mut Context<Self>) -> Div {
        let skill = &detail.skill;
        let mut card = section(t(strings::metadata), cx);
        if let Some(repo) = skill.repository.as_ref().filter(|r| !r.is_unknown) {
            let name = match (&repo.owner, &repo.repo) {
                (Some(owner), Some(repo)) => format!("{owner}/{repo}"),
                _ => repo.name.clone(),
            };
            card = card.child(field(t(strings::repository), name, cx));
        }
        if let Some(path) = &skill.source_path {
            card = card.child(field(t(strings::repositoryPath), path.clone(), cx));
        }
        if !skill.tags.is_empty() {
            card = card
                .child(
                    div()
                        .text_role(TextRole::Meta)
                        .child(t(central::topFilterTagsLabel)),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(spacing::XS)
                        .children(skill.tags.iter().map(|tag| Badge::new(tag.name.clone()))),
                );
        }
        let view = cx.entity();
        let technical = Button::new("technical", t(strings::technicalDetails))
            .ghost()
            .full_width()
            .expanded(self.technical_open)
            .icon(if self.technical_open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .on_click(move |_, _, cx| {
                view.update(cx, |this, cx| {
                    this.technical_open = !this.technical_open;
                    cx.notify();
                })
            });
        card = card.child(
            div()
                .debug_selector(|| "detail-technical".into())
                .child(technical),
        );
        if self.technical_open {
            let rows = [
                (strings::filePath, Some(&skill.file_path)),
                (strings::canonical, skill.canonical_path.as_ref()),
                (strings::sourceRoot, skill.source_root.as_ref()),
                (strings::source, skill.source.as_ref()),
                (strings::scannedAt, Some(&skill.scanned_at)),
            ];
            card = card.child(
                div()
                    .debug_selector(|| "detail-paths".into())
                    .flex()
                    .flex_col()
                    .gap(spacing::SM)
                    .children(
                        rows.into_iter()
                            .filter_map(|(label, value)| Some(field(t(label), value?.clone(), cx))),
                    ),
            );
        }
        card
    }

    pub(super) fn collections(&self, detail: &Detail, cx: &App) -> Div {
        let card =
            section(t(strings::collections), cx).debug_selector(|| "detail-collections".into());
        if detail.skill.collections.is_empty() {
            return card.child(t(strings::collectionsEmpty));
        }
        card.child(
            div().flex().flex_wrap().gap(spacing::XS).children(
                detail
                    .skill
                    .collections
                    .iter()
                    .map(|item| Badge::new(item.name.clone())),
            ),
        )
    }

    pub(super) fn projects(&self, detail: &Detail, cx: &App) -> Option<Div> {
        let card =
            section(t(strings::projectsUsingSkill), cx).debug_selector(|| "detail-projects".into());
        Some(match detail.projects.as_ref()? {
            Err(error) => card.child(format_backend_error(error)),
            Ok(rows) if rows.is_empty() => card.child(t(strings::projectsUsingSkillEmpty)),
            Ok(rows) => card.children(rows.iter().enumerate().map(|(i, row)| {
                with_tooltip(
                    ("project-path", i),
                    row.project_path.clone().into(),
                    div()
                        .flex()
                        .items_center()
                        .gap(spacing::SM)
                        .child(div().flex_1().child(field(
                            row.agent_display_name.clone().into(),
                            row.project_name.clone(),
                            cx,
                        )))
                        .child(Badge::new(link_label(&row.link_type))),
                )
            })),
        })
    }
}
