//! One detail reader shared by the standalone history route and the centered
//! glass skill detail modal.
use gpui::StatefulInteractiveElement as _;

use crate::{
    i18n::{
        format_backend_error,
        keys::{common, detail as strings},
        t,
    },
    models::central::management::InstallBlockReason,
    models::detail::{Change, Detail, DetailServices, DetailState, SkillDetailModel, SkillKey},
    models::platforms::catalog::{Catalog, Refreshed},
    shell::app_shell::NavigateBack,
    theme::{
        self,
        tokens::{radius, size, spacing, Tint},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        clamp_dialog_size, close_dialog, dialog_close_button, skeleton_rows, with_tooltip, Button,
        Dialog, DocumentReader, EmptyState, Glyph, Icon, IconName, PageHeader, Segmented,
    },
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, Styled as _, Subscription, Window,
};

pub const DRAWER: &str = "skill-detail";

mod explanation;
mod files;
mod metadata;
pub(crate) use metadata::github_url;
mod platforms;

pub fn open_drawer(key: SkillKey, window: &mut Window, cx: &mut App) {
    let view = SkillDetailView::create(key, true, cx);
    show_drawer(view, window, cx);
}

/// A rescan may replace a plugin with another source of the same name.
/// Follow only the observation the reader was opened for.
pub(crate) fn open_platform_drawer(
    key: SkillKey,
    catalog: &Entity<Catalog>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = SkillDetailView::create(key.clone(), true, cx);
    view.update(cx, |_, cx| {
        cx.subscribe_in(
            catalog,
            window,
            move |view, catalog, _: &Refreshed, window, cx| {
                let same_row = catalog.read(cx).rows.as_ref().is_some_and(|rows| {
                    rows.items.iter().any(|row| {
                        key.row_id.as_ref() == Some(&row.skill.row_id)
                            && key.skill_id == row.skill.id
                    })
                });
                if same_row {
                    view.model.update(cx, |model, cx| model.reload(cx));
                } else {
                    // Same-target Platform rescan observation loss closes only
                    // detail and its own confirmations without disturbing
                    // unrelated locked write dialogs.
                    close_detail_and_confirmations(window, cx);
                }
            },
        )
        .detach();
    });
    show_drawer(view, window, cx);
}

fn show_drawer(view: Entity<SkillDetailView>, window: &mut Window, cx: &mut App) {
    Dialog::new(DRAWER, t(strings::preview))
        .fixed_height()
        .merged_header()
        .step_back()
        .dismiss_on_backdrop()
        .width(size::DETAIL_DIALOG_W)
        .max_height(size::DETAIL_DIALOG_H)
        .body(view)
        .open(window, cx);
}

fn close_detail_and_confirmations(window: &mut Window, cx: &mut App) {
    for key in ["remove-install", "overwrite-agent-note", DRAWER] {
        close_dialog(key, window, cx);
    }
}

/// Drop detail and its own confirmations on target switch. Nested write dialogs
/// (`central-manage` + its platform drawer/editor, `collection-picker`) observe
/// `TargetModel` directly and own unlocking and closing themselves.
pub(crate) fn close_for_target_switch(window: &mut Window, cx: &mut App) {
    close_detail_and_confirmations(window, cx);
}

pub struct SkillDetailView {
    model: Entity<SkillDetailModel>,
    drawer: bool,
    technical_open: bool,
    tab: usize,
    reader: DocumentReader,
    files: files::FileTree,
    _subscriptions: Vec<Subscription>,
}

impl SkillDetailView {
    pub fn create(key: SkillKey, drawer: bool, cx: &mut App) -> Entity<Self> {
        let model = SkillDetailModel::create(key, cx);
        cx.new(|cx| {
            let mut subscriptions = vec![cx.observe(&model, |this: &mut Self, model, cx| {
                if let DetailState::Ready(detail) = model.read(cx).state() {
                    this.files.load(detail);
                }
                cx.notify();
            })];
            if let Some(services) = cx.try_global::<DetailServices>() {
                let platforms = services.platforms.clone();
                let central = services.central.clone();
                let target = services.target.clone();
                subscriptions.push(cx.observe(&platforms, |_, _, cx| cx.notify()));
                subscriptions.push(cx.observe(&central, |_, _, cx| cx.notify()));
                subscriptions.push(cx.observe(&target, |_, _, cx| cx.notify()));
                subscriptions.push(cx.subscribe(
                    &central,
                    |this, _, event: &crate::models::central::updates::Updated, cx| {
                        if event
                            .result
                            .as_ref()
                            .is_ok_and(|r| r.report.as_ref().is_some_and(|p| p.succeeded > 0))
                        {
                            this.model.update(cx, |m, cx| m.reload(cx));
                        }
                    },
                ));
                subscriptions.push(cx.subscribe(
                    &central,
                    |this, _, event: &crate::models::central::management::Finished, cx| {
                        let Some(services) = cx.try_global::<DetailServices>() else {
                            return;
                        };
                        let active = services.target.read(cx).state().active().id.as_str();
                        let observed = this.model.read(cx).observed_target();
                        if event
                            .result
                            .as_ref()
                            .is_ok_and(|report| report.succeeded > 0)
                            && event.target == observed
                            && observed == active
                        {
                            this.model.update(cx, |m, cx| m.reload(cx));
                        }
                    },
                ));
            }
            Self {
                model,
                drawer,
                technical_open: false,
                tab: 0,
                reader: DocumentReader::default(),
                files: files::FileTree::default(),
                _subscriptions: subscriptions,
            }
        })
    }

    pub(super) fn card_border(&self, cx: &App) -> Tint {
        let tokens = theme::tokens(cx);
        if self.drawer {
            tokens.surface_hairline(tokens.step_back_ground())
        } else {
            tokens.border
        }
    }

    pub(super) fn section(&self, title: SharedString, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        div()
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .p(spacing::LG)
            .bg(tokens.card_bg)
            .border_1()
            .border_color(self.card_border(cx))
            .rounded(radius::CARD)
            .flex_shrink_0()
            .child(div().text_role(TextRole::Title).child(title))
    }

    fn modal_header(
        &self,
        title: SharedString,
        subtitle: Option<SharedString>,
        actions: Vec<AnyElement>,
        window: &Window,
        cx: &App,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let title_el = with_tooltip(
            "detail-modal-title",
            title.clone(),
            div()
                .debug_selector(|| "detail-modal-title".into())
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_role(TextRole::Title)
                .text_color(tokens.ink)
                .child(title.clone()),
        )
        .w_full()
        .min_w_0()
        .overflow_hidden();

        let subtitle_el = subtitle.filter(|s| !s.trim().is_empty()).map(|subtitle| {
            with_tooltip(
                "detail-modal-subtitle",
                subtitle.clone(),
                div()
                    .debug_selector(|| "detail-modal-subtitle".into())
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(subtitle.clone()),
            )
            .w_full()
            .min_w_0()
            .overflow_hidden()
        });

        let heading = div()
            .id("detail-modal-heading")
            .role(Role::Heading)
            .aria_label(title)
            .flex()
            .flex_col()
            .justify_center()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .child(title_el)
            .children(subtitle_el);

        let right = div()
            .debug_selector(|| "detail-modal-actions".into())
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::SM)
            .children(actions)
            .child(dialog_close_button(DRAWER, window, cx));

        div()
            .debug_selector(|| "detail-modal-header".into())
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(spacing::MD)
            .min_h(size::DIALOG_HEADER_H)
            .flex_shrink_0()
            .pl(spacing::XL)
            .pr(spacing::MD)
            .py(spacing::XS)
            .border_b_1()
            .border_color(tokens.divider)
            .child(heading)
            .child(right)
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
            .leading(Icon::new(Glyph::Download).size(size::ICON))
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
        let tokens = theme::tokens(cx);
        let split = if self.drawer {
            clamp_dialog_size(
                window.viewport_size(),
                size::DETAIL_DIALOG_W,
                Some(size::DETAIL_DIALOG_H),
            )
            .width
                >= size::DETAIL_SPLIT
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
                .child(self.reader.preview(&document.markdown, cx)),
        };
        let left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .gap(spacing::SM)
            .child(
                div()
                    .flex_shrink_0()
                    .debug_selector(|| "skill-tabs".into())
                    .child(controls),
            )
            .child(
                reader
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(tokens.card_bg)
                    .border_1()
                    .border_color(self.card_border(cx))
                    .rounded(radius::CARD)
                    .p(spacing::LG)
                    .overflow_hidden(),
            );
        let mut body = div()
            .flex()
            .flex_row()
            .gap(spacing::LG)
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(left);
        if split {
            body = body.child(
                div()
                    .w(size::DETAIL_ASIDE)
                    .flex_shrink_0()
                    .h_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.inspector(detail, cx)),
            );
        }
        body
    }
}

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
            return div()
                .size_full()
                .flex()
                .flex_col()
                .min_h_0()
                .overflow_hidden()
                .child(self.modal_header(title, subtitle, header_actions, window, cx))
                .child(
                    div()
                        .debug_selector(|| "detail-modal-content".into())
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_hidden()
                        .px(spacing::XL)
                        .py(spacing::LG)
                        .child(body),
                );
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
        let document = &detail.document;
        let mut aside = div()
            .id("detail-inspector")
            .debug_selector(|| "detail-inspector".into())
            .flex()
            .flex_col()
            .gap(spacing::LG)
            .size_full()
            .min_h_0()
            .overflow_y_scroll();
        if !document.yaml.is_empty() {
            let mut frontmatter = self
                .section(t(strings::frontmatter), cx)
                .debug_selector(|| "skill-frontmatter".into());
            if document.malformed {
                frontmatter = frontmatter
                    .child(t(strings::frontmatterRawFallback))
                    .child(div().text_role(TextRole::Code).child(document.yaml.clone()));
            } else {
                for (name, value) in &document.fields {
                    let value = value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| serde_norway::to_string(value).unwrap_or_default());
                    frontmatter = frontmatter
                        .child(
                            div()
                                .text_role(TextRole::Meta)
                                .text_color(theme::tokens(cx).muted)
                                .child(name.clone()),
                        )
                        .child(div().text_role(TextRole::Body).child(value));
                }
            }
            aside = aside.child(frontmatter);
        }
        aside = aside
            .child(self.platforms(detail, cx))
            .child(self.file_tree(detail, cx))
            .child(self.metadata(detail, cx))
            .child(self.collections(detail, cx));
        if let Some(projects) = self.projects(detail, cx) {
            aside = aside.child(projects);
        }
        aside.into_any_element()
    }
}
