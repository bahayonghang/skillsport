//! A read-only look at a skill that belongs to a project: its document, its
//! files, where it is and which platforms read it there. Nothing of it can be
//! changed from here, and it is not a skill of the library, so there is no
//! installation, update, tag or AI explanation either.
use super::*;
use crate::{
    i18n::keys::projects::{preview as own, switches},
    models::projects::{Preview, PreviewModel, ProjectsModel},
    ui::{close_dialog, Badge},
    views::projects::native,
};
use gpui::Stateful;
use skillport_core::services::projects::{
    ProjectInstalledSkill, ProjectLinkType, ProjectSkillLayout, ProjectSkillLocation,
    ProjectSkillOrigin, SkillLocationId,
};
use std::sync::Arc;

/// `closed` runs when the dialog goes away, by the user or by itself.
pub(crate) fn open_project_preview(
    projects: &Entity<ProjectsModel>,
    project: &str,
    location: SkillLocationId,
    closed: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let model = projects.read(cx);
    let layout = model.layout(project).cloned();
    let skill = layout
        .as_deref()
        .and_then(|layout| find(layout, &location))
        .cloned();
    let (Some(layout), Some(skill)) = (layout, skill) else {
        // The card is about to go as well; the page that asks is in use.
        window.defer(cx, closed);
        return;
    };
    let epoch = model.epoch;
    let preview = projects.update(cx, |model, cx| model.preview(project, location, cx));
    let view = cx.new(|cx| {
        let subscriptions = vec![
            cx.observe(&preview, |this: &mut ProjectPreview, preview, cx| {
                if let Some(read) = preview.read(cx).read() {
                    this.files.load(&read.files);
                }
                cx.notify();
            }),
            cx.observe_in(projects, window, move |this, projects, window, cx| {
                if !this.follow(&projects, epoch, cx) {
                    close_dialog(DRAWER, window, cx);
                }
            }),
        ];
        ProjectPreview {
            preview,
            layout,
            skill,
            frontmatter_open: false,
            tab: 0,
            reader: DocumentReader::default(),
            files: files::FileTree::default(),
            _subscriptions: subscriptions,
        }
    });
    show_drawer(view, closed, window, cx);
}

/// The project's own skill at `location`.
fn find<'a>(
    layout: &'a ProjectSkillLayout,
    location: &SkillLocationId,
) -> Option<&'a ProjectInstalledSkill> {
    let mut skills = layout.installed.iter();
    skills.find(|skill| {
        skill.origin == ProjectSkillOrigin::Project
            && skill.locations.iter().any(|l| l.id == *location)
    })
}

struct ProjectPreview {
    preview: Entity<PreviewModel>,
    /// The reading of the project that `skill` is from.
    layout: Arc<ProjectSkillLayout>,
    skill: ProjectInstalledSkill,
    frontmatter_open: bool,
    tab: usize,
    reader: DocumentReader,
    files: files::FileTree,
    _subscriptions: Vec<Subscription>,
}

/// One line of text that a screen reader finds as well.
fn line(tag: &'static str, text: SharedString) -> Stateful<Div> {
    div()
        .id(tag)
        .role(Role::Label)
        .aria_value(text.clone())
        .min_w_0()
        .child(text)
}

const METADATA_TAB: usize = 2;

impl ProjectPreview {
    /// Keep up with the project. `false` once it does not have this skill at
    /// this place any more, or is not the one on screen.
    fn follow(
        &mut self,
        projects: &Entity<ProjectsModel>,
        epoch: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        let (projects, preview) = (projects.read(cx), self.preview.read(cx));
        let project = preview.project();
        if projects.epoch != epoch || !projects.projects().iter().any(|p| p.id == project) {
            return false;
        }
        let Some(layout) = projects.layout(project).cloned() else {
            return false;
        };
        if Arc::ptr_eq(&layout, &self.layout) {
            return true;
        }
        let Some(skill) = find(&layout, preview.location()).cloned() else {
            return false;
        };
        self.skill = skill;
        self.layout = layout;
        self.preview.update(cx, |preview, cx| preview.reload(cx));
        cx.notify();
        true
    }

    fn location(&self, cx: &App) -> &ProjectSkillLocation {
        let id = self.preview.read(cx).location();
        let mut locations = self.skill.locations.iter();
        locations
            .find(|location| location.id == *id)
            .expect("the skill was found by this location")
    }

    fn failed(&self, reason: SharedString) -> Stateful<Div> {
        let preview = self.preview.clone();
        let retry = Button::new("detail-retry", t(common::retry))
            .on_click(move |_, _, cx| preview.update(cx, |preview, cx| preview.retry(cx)));
        div()
            .id("project-preview-failure")
            .debug_selector(|| "project-preview-error".into())
            .role(Role::Label)
            .aria_value(reason.clone())
            .child(
                EmptyState::new("project-preview-error", t(own::unreadable))
                    .description(reason)
                    .error(true)
                    .action(div().debug_selector(|| "detail-retry".into()).child(retry)),
            )
    }

    fn document(&mut self, read: &Preview, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let document = match &read.document {
            Ok(document) => document,
            Err(error) => {
                let reason = self.failed(format_backend_error(error));
                return div().flex().flex_col().justify_center().child(reason);
            }
        };
        let source = self.tab == 1;
        let text = if source {
            &document.raw
        } else {
            &document.markdown
        };
        if text.trim().is_empty() {
            return div()
                .debug_selector(|| "project-preview-empty".into())
                .child(line("project-preview-empty", t(strings::noContent)));
        }
        if source {
            div()
                .debug_selector(|| "skill-source".into())
                .flex()
                .flex_col()
                .child(self.reader.source(text, window, cx))
        } else {
            div()
                .debug_selector(|| "skill-markdown".into())
                .flex()
                .flex_col()
                .child(self.reader.preview(text, cx))
        }
    }

    fn place(&self, cx: &App) -> Div {
        let muted = theme::tokens(cx).muted;
        let location = self.location(cx);
        let kind = t(match location.link_type {
            ProjectLinkType::Symlink => switches::ownLink,
            ProjectLinkType::Copy => switches::own,
        });
        frame::section(t(own::location), KubaiIcon::Pin, frame::border(cx), cx)
            .debug_selector(|| "project-preview-path".into())
            .child(
                line("project-preview-path", native(&location.path).into())
                    .text_role(TextRole::Code),
            )
            .child(
                line("project-preview-kind", kind)
                    .text_role(TextRole::Meta)
                    .text_color(muted),
            )
    }

    fn platforms(&self, cx: &App) -> Div {
        let members = &self.location(cx).members;
        let names: Vec<_> = members.iter().map(|m| m.display_name.as_str()).collect();
        frame::section(
            t(own::platforms),
            KubaiIcon::LayoutGrid,
            frame::border(cx),
            cx,
        )
        .debug_selector(|| "project-preview-platforms".into())
        .child(
            div()
                .id("project-preview-platforms")
                .role(Role::Label)
                .aria_value(SharedString::from(names.join(", ")))
                .flex()
                .flex_wrap()
                .gap(spacing::XS)
                .children(names.into_iter().map(|name| Badge::new(name.to_owned()))),
        )
    }

    fn inspector(&mut self, read: &Preview, cx: &mut Context<Self>) -> AnyElement {
        let border = frame::border(cx);
        let dedup = frame::FrontmatterDedup {
            title: &self.skill.name,
            subtitle: self.skill.description.as_deref(),
            // ProjectPreview has no Metadata card, so keep all YAML tags.
            shown_tags: &[],
        };
        let view = cx.entity();
        let header = read.document.as_ref().ok().and_then(|document| {
            frame::frontmatter(
                document,
                &dedup,
                self.frontmatter_open,
                move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.frontmatter_open = !this.frontmatter_open;
                        cx.notify();
                    });
                },
                border,
                cx,
            )
        });
        let row = |view: &mut Self, index: usize, cx: &mut Context<Self>| {
            let file = |row: &files::Row| {
                line("project-preview-file", row.name.clone().into())
                    .id(SharedString::from(row.path.clone()))
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(spacing::SM)
                    .px(spacing::MD)
                    .into_any_element()
            };
            view.files.row(index, |view| &mut view.files, file, cx)
        };
        let card = frame::section(t(strings::fileTreeTitle), KubaiIcon::FolderOpen, border, cx);
        let tree = self.files.list(card, &read.files, row, cx);
        frame::aside()
            .child(self.place(cx))
            .child(self.platforms(cx))
            .child(tree.debug_selector(|| "project-preview-files".into()))
            .children(header)
            .into_any_element()
    }

    fn content(&mut self, read: &Preview, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let split = frame::split(window);
        let mut tabs = vec![t(strings::markdown), t(strings::rawSource)];
        if !split {
            tabs.push(t(strings::metadata));
        }
        if self.tab >= tabs.len() {
            self.tab = 0;
        }
        let view = cx.entity();
        let tabs = Segmented::tabs("detail-tabs", t(strings::preview))
            .items(tabs)
            .selected(self.tab)
            .on_change(move |tab, _, cx| {
                view.update(cx, |this, cx| {
                    this.tab = tab;
                    cx.notify();
                })
            });
        let reader = if self.tab == METADATA_TAB {
            div().flex().flex_col().child(self.inspector(read, cx))
        } else {
            self.document(read, window, cx)
        };
        let aside = split.then(|| self.inspector(read, cx));
        frame::columns(
            tabs,
            reader,
            aside,
            self.tab != METADATA_TAB,
            frame::border(cx),
            cx,
        )
    }
}

impl Render for ProjectPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let read = self.preview.read(cx).read().cloned();
        let body = match read {
            Some(read) => self.content(&read, window, cx),
            None => div()
                .debug_selector(|| "skill-loading".into())
                .w_full()
                .child(skeleton_rows("skill-loading", 5, size::LIST_ROW)),
        };
        let title = SharedString::from(self.skill.name.clone());
        let about = self.skill.description.clone().map(SharedString::from);
        frame::modal(title, about, Vec::new(), body, window, cx)
    }
}
