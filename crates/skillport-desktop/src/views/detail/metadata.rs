use super::*;
use crate::{
    i18n::keys::{central, platform},
    ui::{with_tooltip, Badge, ExternalLink, Select},
};

/// A repository name should never turn into a file or application link.
pub(crate) fn github_url(
    explicit: Option<&str>,
    owner: Option<&str>,
    repo: Option<&str>,
) -> Option<String> {
    let (owner, repo) = match explicit.map(str::trim).filter(|url| !url.is_empty()) {
        Some(url) => url
            .strip_prefix("https://github.com/")?
            .trim_end_matches('/')
            .split_once('/')?,
        None => (owner?.trim(), repo?.trim()),
    };
    for part in [owner, repo] {
        if matches!(part, "" | "." | "..")
            || !part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        {
            return None;
        }
    }
    Some(format!("https://github.com/{owner}/{repo}"))
}

#[test]
fn repository_link_prefers_a_verified_https_repository_or_builds_it_from_parts() {
    assert_eq!(
        github_url(None, Some(" sample "), Some("view-tools")).as_deref(),
        Some("https://github.com/sample/view-tools")
    );
    assert_eq!(
        github_url(Some("https://github.com/team/rust/"), None, None).as_deref(),
        Some("https://github.com/team/rust")
    );
    for url in [
        "file:///app",
        "https://github.com.example/team/repo",
        "https://github.com/team/../../outside",
    ] {
        assert!(github_url(Some(url), None, None).is_none());
    }
    assert!(github_url(None, Some("team"), Some("..")).is_none());
}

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
        let mut card = self
            .section(t(strings::metadata), KubaiIcon::Info, cx)
            .debug_selector(|| "detail-metadata".into());
        if let Some(services) = cx.try_global::<DetailServices>() {
            let model = services.central.clone();
            let target = services.target.read(cx).state().active().id.clone();
            if skill.is_central
                && model.read(cx).library().is_some_and(|lib| {
                    lib.target == target
                        && lib
                            .rows
                            .iter()
                            .any(|r| r.skill.id == skill.id && r.has_update())
                })
            {
                let id = skill.id.clone();
                card = card.child(
                    div().debug_selector(|| "detail-update".into()).child(
                        Button::new("detail-update", t(central::updateSkill))
                            .disabled(model.read(cx).mutating())
                            .on_click(move |_, _, cx| {
                                model.update(cx, |m, cx| {
                                    m.confirm_update(
                                        crate::models::central::updates::Confirm {
                                            id: id.clone(),
                                            target: target.clone(),
                                        },
                                        cx,
                                    )
                                })
                            }),
                    ),
                );
            }
        }
        if let Some(repo) = skill.repository.as_ref().filter(|r| !r.is_unknown) {
            let name = match (&repo.owner, &repo.repo) {
                (Some(owner), Some(repo)) => format!("{owner}/{repo}"),
                _ => repo.name.clone(),
            };
            card = card.child(
                field(t(strings::repository), name, cx)
                    .debug_selector(|| "detail-repository".into()),
            );
            if let Some(url) = github_url(
                repo.url.as_deref(),
                repo.owner.as_deref(),
                repo.repo.as_deref(),
            ) {
                card = card.child(ExternalLink::new(
                    "detail-github",
                    t(strings::openGithubRepo),
                    url,
                ));
            }
        }
        if let Some(path) = &skill.source_path {
            card = card.child(field(t(strings::repositoryPath), path.clone(), cx));
        }
        if !skill.tags.is_empty() {
            card = card
                .child(
                    div()
                        .debug_selector(|| "detail-tags".into())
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
        if !skill.is_central || skill.is_read_only {
            return card;
        }
        let services = cx.global::<DetailServices>();
        let Some(library) = services
            .central
            .read(cx)
            .library()
            .filter(|lib| lib.target == services.target.read(cx).state().active().id)
        else {
            return card;
        };
        let repositories = library
            .repositories
            .iter()
            .map(|entry| &entry.repository)
            .filter(|repo| {
                !repo.is_unknown
                    && skill
                        .repository
                        .as_ref()
                        .is_none_or(|current| current.id != repo.id)
            })
            .map(|repo| (repo.name.clone(), Change::Repository(repo.id.clone())));
        let tags = library
            .tags
            .iter()
            .filter(|tag| !skill.tags.iter().any(|current| current.id == tag.id))
            .map(|tag| (tag.name.clone(), Change::Tag(tag.id.clone())));
        for (id, label, options) in [
            (
                "detail-assign-repo",
                central::assignRepository,
                repositories.collect::<Vec<_>>(),
            ),
            (
                "detail-assign-tag",
                central::assignTag,
                tags.collect::<Vec<_>>(),
            ),
        ] {
            if options.is_empty() {
                continue;
            }
            let model = self.model.clone();
            let select = Select::new(id, t(label))
                .placeholder(t(label))
                .options(options.iter().map(|(name, _)| name.clone().into()))
                .disabled(model.read(cx).feedback.is_submitting())
                .on_change(move |index, window, cx| {
                    model.update(cx, |model, cx| {
                        model.change(options[index].1.clone(), window, cx)
                    })
                });
            card = card.child(div().debug_selector(move || id.into()).child(select));
        }
        card
    }

    pub(super) fn collections(&self, detail: &Detail, cx: &App) -> Div {
        let mut card = self
            .section(t(strings::collections), KubaiIcon::Layers, cx)
            .debug_selector(|| "detail-collections".into());
        if detail.skill.is_central
            && cx
                .try_global::<crate::shell::collections::Shared>()
                .is_some()
        {
            let model = self.model.clone();
            let skill = detail.skill.id.clone();
            card = card.child(
                div()
                    .debug_selector(|| "detail-add-collection".into())
                    .child(
                        Button::new(
                            "detail-add-collection",
                            t(crate::i18n::keys::collectionPicker::title),
                        )
                        .full_width()
                        .ghost()
                        .icon(IconName::Plus)
                        .on_click(move |_, w, cx| {
                            crate::shell::collections::add_to_collections(
                                model.clone(),
                                skill.clone(),
                                w,
                                cx,
                            )
                        }),
                    ),
            );
        }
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
        let card = self
            .section(t(strings::projectsUsingSkill), KubaiIcon::FolderSearch, cx)
            .debug_selector(|| "detail-projects".into());
        Some(match detail.projects.as_ref()? {
            Err(error) => card.child(format_backend_error(error)),
            Ok(rows) if rows.is_empty() => card.child(t(strings::projectsUsingSkillEmpty)),
            Ok(rows) => card.children(rows.iter().enumerate().map(|(i, row)| {
                let tag = format!("detail-project-{}", row.project_name);
                with_tooltip(
                    ("project-path", i),
                    row.project_path.clone().into(),
                    div()
                        .debug_selector(move || tag.clone())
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
