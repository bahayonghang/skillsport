//! One detail reader shared by the standalone history route and the centered
//! glass skill detail modal, and the read-only modal for a project's own skill.
use gpui::StatefulInteractiveElement as _;

use crate::{
    i18n::{
        format_backend_error,
        keys::{common, detail as strings},
        t,
    },
    models::central::management::InstallBlockReason,
    models::detail::{Change, Detail, DetailServices, DetailState, SkillDetailModel, SkillKey},
    models::platforms::catalog::Catalog,
    shell::app_shell::NavigateBack,
    theme::{
        self,
        tokens::{radius, size, spacing, Tint},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        clamp_dialog_size, dialog_close_button, skeleton_rows, with_tooltip, Button, Dialog,
        DocumentReader, EmptyState, Icon, IconName, KubaiIcon, PageHeader, Segmented,
    },
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, Styled as _, Subscription, Window,
};

pub const DRAWER: &str = "skill-detail";

mod explanation;
mod files;
mod frame;
mod metadata;
pub(crate) use metadata::github_url;
mod observation;
mod platforms;
mod project;
pub(crate) use project::open_project_preview;

enum Origin<'a> {
    History,
    Drawer,
    Platform(&'a Entity<Catalog>),
}

pub fn open_drawer(key: SkillKey, window: &mut Window, cx: &mut App) {
    open_drawer_then(key, |_, _| {}, window, cx);
}
/// [`open_drawer`] for a page that has something to do once it is closed.
pub(crate) fn open_drawer_then(
    key: SkillKey,
    closed: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let view = SkillDetailView::create(key, Origin::Drawer, window, cx);
    show_drawer(view, closed, window, cx);
}
pub(crate) fn open_platform_drawer(
    key: SkillKey,
    catalog: &Entity<Catalog>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = SkillDetailView::create(key, Origin::Platform(catalog), window, cx);
    show_drawer(view, |_, _| {}, window, cx);
}

fn show_drawer<V: Render>(
    view: Entity<V>,
    closed: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    Dialog::new(DRAWER, t(strings::preview))
        .fixed_height()
        .merged_header()
        .dismiss_on_backdrop()
        .width(size::DETAIL_DIALOG_W)
        .max_height(size::DETAIL_DIALOG_H)
        .body(view)
        .on_close(closed)
        .open(window, cx);
}

pub struct SkillDetailView {
    model: Entity<SkillDetailModel>,
    drawer: bool,
    technical_open: bool,
    frontmatter_open: bool,
    tab: usize,
    reader: DocumentReader,
    files: files::FileTree,
    _subscriptions: Vec<Subscription>,
}

impl SkillDetailView {
    pub(crate) fn history(key: SkillKey, window: &mut Window, cx: &mut App) -> Entity<Self> {
        Self::create(key, Origin::History, window, cx)
    }

    fn create(
        key: SkillKey,
        origin: Origin<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let model = SkillDetailModel::create(key, cx);
        let drawer = !matches!(origin, Origin::History);
        cx.new(|cx| {
            let mut subscriptions = observation::watch(origin, window, cx);
            subscriptions.push(cx.observe(&model, |this, model, cx| {
                if let DetailState::Ready(detail) = model.read(cx).state() {
                    this.files.load(&detail.files);
                }
                cx.notify();
            }));
            Self {
                model,
                drawer,
                technical_open: false,
                frontmatter_open: false,
                tab: 0,
                reader: DocumentReader::default(),
                files: files::FileTree::default(),
                _subscriptions: subscriptions,
            }
        })
    }

    pub(super) fn card_border(&self, cx: &App) -> Tint {
        if self.drawer {
            frame::border(cx)
        } else {
            theme::tokens(cx).border
        }
    }

    pub(super) fn section(&self, title: SharedString, icon: KubaiIcon, cx: &App) -> Div {
        frame::section(title, icon, self.card_border(cx), cx)
    }

    fn header_install_action(&self, detail: &Detail, cx: &App) -> Option<AnyElement> {
        let skill = &detail.skill;
        if !skill.is_central || skill.is_read_only {
            return None;
        }
        let observed = self.model.read(cx).observed_target().to_owned();
        let readiness = match cx.try_global::<DetailServices>() {
            Some(services) => {
                let target_state = services.target.read(cx).state();
                services
                    .central
                    .read(cx)
                    .install_readiness(&skill.id, &observed, target_state)
            }
            None => Err(InstallBlockReason::NotReady),
        };
        let disabled_tooltip = readiness.err().map(|reason| {
            t(match reason {
                InstallBlockReason::TargetSwitching => strings::installUnavailableSwitching,
                InstallBlockReason::Mutating => strings::installUnavailableMutating,
                InstallBlockReason::NotReady => strings::installUnavailableNotReady,
                InstallBlockReason::Projecting => strings::installUnavailableProjecting,
                InstallBlockReason::MissingSkill => strings::installUnavailableMissingSkill,
            })
        });
        let skill_id = skill.id.clone();
        let button = Button::new("detail-modal-install-btn", t(common::installToPlatform))
            .primary()
            .leading(Icon::new(KubaiIcon::Download).size(size::ICON))
            .disabled(disabled_tooltip.is_some())
            .on_click(move |_, _, cx| {
                let Some(services) = cx.try_global::<DetailServices>().cloned() else {
                    return;
                };
                let target_state = services.target.read(cx).state().clone();
                let _ = services.central.update(cx, |central, cx| {
                    central.request_install(skill_id.clone(), observed.clone(), &target_state, cx)
                });
            });
        let control = match disabled_tooltip {
            Some(reason) => {
                with_tooltip("detail-modal-install-tip", reason, button).into_any_element()
            }
            None => button.into_any_element(),
        };
        Some(
            div()
                .debug_selector(|| "detail-modal-install".into())
                .flex_shrink_0()
                .child(control)
                .into_any_element(),
        )
    }

    fn ready(&mut self, detail: &Detail, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let split = if self.drawer {
            frame::split(window)
        } else {
            window.viewport_size().width - size::SIDEBAR_MAX_W >= size::DETAIL_SPLIT
        };
        let mut tabs = vec![
            t(strings::markdown),
            t(strings::rawSource),
            t(strings::aiExplanation),
        ];
        if !split {
            tabs.push(t(strings::metadata));
        }
        if self.tab >= tabs.len() {
            self.tab = 0;
        }
        let view = cx.entity();
        let controls = Segmented::tabs("detail-tabs", t(strings::preview))
            .items(tabs)
            .selected(self.tab)
            .on_change(move |tab, _, cx| {
                view.update(cx, |this, cx| {
                    this.tab = tab;
                    cx.notify();
                })
            });
        let document = &detail.document;
        let reader = match self.tab {
            1 => div()
                .debug_selector(|| "skill-source".into())
                .flex()
                .flex_col()
                .child(self.reader.source(&document.raw, window, cx)),
            2 => self.explanation(document.raw.is_empty(), cx),
            3 => div().flex().flex_col().child(self.inspector(detail, cx)),
            _ => div()
                .debug_selector(|| "skill-markdown".into())
                .flex()
                .flex_col()
                .child(if self.drawer {
                    self.reader
                        .preview(&document.markdown, cx)
                        .into_any_element()
                } else {
                    self.reader
                        .preview_inline(&document.markdown, cx)
                        .into_any_element()
                }),
        };
        let aside = split.then(|| self.inspector(detail, cx));
        frame::columns(
            controls,
            reader,
            aside,
            self.tab != METADATA_TAB,
            self.card_border(cx),
            cx,
        )
    }
}

const METADATA_TAB: usize = 3;

impl Render for SkillDetailView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.clone();
        let (title, subtitle, header_actions, body) = match model.read(cx).state() {
            DetailState::Loading => (
                t(strings::loading),
                None,
                Vec::new(),
                div()
                    .debug_selector(|| "skill-loading".into())
                    .w_full()
                    .child(skeleton_rows("skill-loading", 5, size::LIST_ROW))
                    .into_any_element(),
            ),
            DetailState::Failed(error) => {
                let retry = model.clone();
                (
                    t(strings::preview),
                    None,
                    Vec::new(),
                    div()
                        .debug_selector(|| "skill-failed".into())
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .justify_center()
                        .items_center()
                        .child(
                            EmptyState::new("skill-failed", format_backend_error(error))
                                .error(true)
                                .action(div().debug_selector(|| "detail-retry".into()).child(
                                    Button::new("detail-retry", t(common::retry)).on_click(
                                        move |_, _, cx| {
                                            retry.update(cx, |model, cx| model.reload(cx))
                                        },
                                    ),
                                )),
                        )
                        .into_any_element(),
                )
            }
            DetailState::Ready(detail) => {
                let detail = detail.clone();
                let title = SharedString::from(detail.skill.name.clone());
                let subtitle = detail.skill.description.clone().map(SharedString::from);
                let actions = if self.drawer {
                    self.header_install_action(&detail, cx)
                        .into_iter()
                        .collect()
                } else {
                    Vec::new()
                };
                (
                    title,
                    subtitle,
                    actions,
                    self.ready(&detail, window, cx).into_any_element(),
                )
            }
        };
        if self.drawer {
            return frame::modal(title, subtitle, header_actions, body, window, cx);
        }
        let mut header = PageHeader::new("detail-header", title);
        if let Some(description) = subtitle {
            header = header.subtitle(description);
        }
        header = header.action(
            Button::new("detail-back", t(strings::goBack))
                .ghost()
                .icon(IconName::ArrowLeft)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(NavigateBack), cx)),
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .items_center()
            .child(div().w_full().max_w(size::DETAIL_W).child(header))
            .child(
                div()
                    .debug_selector(|| "detail-standalone-content".into())
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(size::DETAIL_W)
                    .flex_1()
                    .min_h_0()
                    .px(spacing::PAGE)
                    .pb(spacing::PAGE)
                    .child(body),
            )
    }
}

impl SkillDetailView {
    fn inspector(&mut self, detail: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let border = self.card_border(cx);
        let shown_tags: Vec<String> = detail.skill.tags.iter().map(|t| t.name.clone()).collect();
        let dedup = frame::FrontmatterDedup {
            title: &detail.skill.name,
            subtitle: detail.skill.description.as_deref(),
            shown_tags: &shown_tags,
        };
        let view = cx.entity();
        let frontmatter = frame::frontmatter(
            &detail.document,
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
        );
        let mut aside = frame::aside()
            .child(self.platforms(detail, cx))
            .child(self.metadata(detail, cx))
            .child(self.file_tree(detail, cx))
            .child(self.collections(detail, cx));
        if let Some(projects) = self.projects(detail, cx) {
            aside = aside.child(projects);
        }
        if let Some(frontmatter) = frontmatter {
            aside = aside.child(frontmatter);
        }
        aside.into_any_element()
    }
}
