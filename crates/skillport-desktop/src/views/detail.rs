//! One detail reader shared by the history route and the right-edge sheet.
use gpui::StatefulInteractiveElement as _;

use crate::{
    i18n::{
        format_backend_error,
        keys::{common, detail as strings},
        t,
    },
    models::detail::{Detail, DetailServices, DetailState, SkillDetailModel, SkillKey},
    shell::app_shell::NavigateBack,
    theme::{
        self,
        tokens::{radius, size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        close_dialog, skeleton_rows, Button, Dialog, DocumentReader, EmptyState, IconName,
        PageHeader, Segmented,
    },
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window,
};

pub const DRAWER: &str = "skill-detail";

mod explanation;
mod files;
mod platforms;

pub fn open_drawer(key: SkillKey, window: &mut Window, cx: &mut App) {
    let view = SkillDetailView::create(key, true, cx);
    view.update(cx, |this, cx| {
        if let Some(services) = cx.try_global::<DetailServices>() {
            let target = services.target.clone();
            this.subscriptions.push(cx.subscribe_in(
                &target,
                window,
                |_, _, _: &crate::models::target::TargetSwitched, window, cx| {
                    close_dialog(DRAWER, window, cx);
                },
            ));
        }
    });
    Dialog::sheet(DRAWER, t(strings::preview))
        .width(size::DETAIL_W.min(window.viewport_size().width))
        .body(view)
        .open(window, cx);
}

pub struct SkillDetailView {
    model: Entity<SkillDetailModel>,
    drawer: bool,
    tab: usize,
    reader: DocumentReader,
    files: files::FileTree,
    subscriptions: Vec<Subscription>,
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
                subscriptions.push(cx.observe(&platforms, |_, _, cx| cx.notify()));
            }
            Self {
                model,
                drawer,
                tab: 0,
                reader: DocumentReader::default(),
                files: files::FileTree::default(),
                subscriptions,
            }
        })
    }

    fn ready(&mut self, detail: &Detail, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let width = window.viewport_size().width;
        let split = if self.drawer {
            width
        } else {
            width - size::SIDEBAR_MAX_W
        } >= size::DETAIL_SPLIT;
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
                .child(self.reader.source(&document.raw, window, cx)),
            2 => self.explanation(document.raw.is_empty(), cx),
            3 => div().child(self.inspector(detail, cx)),
            _ => div()
                .debug_selector(|| "skill-markdown".into())
                .child(self.reader.preview(&document.markdown, cx)),
        };
        let left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(spacing::SM)
            .child(div().debug_selector(|| "skill-tabs".into()).child(controls))
            .child(
                reader
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(tokens.card_bg)
                    .border_1()
                    .border_color(tokens.border)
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
            .child(left);
        if split {
            body = body.child(
                div()
                    .w(size::DETAIL_ASIDE)
                    .h_full()
                    .child(self.inspector(detail, cx)),
            );
        }
        body
    }
}

impl Render for SkillDetailView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.clone();
        let (title, body) = match model.read(cx).state() {
            DetailState::Loading => (
                t(strings::loading),
                skeleton_rows("skill-loading", 5, size::LIST_ROW).into_any_element(),
            ),
            DetailState::Failed(error) => {
                let retry = model.clone();
                (
                    t(strings::preview),
                    EmptyState::new("skill-failed", format_backend_error(error))
                        .error(true)
                        .action(Button::new("detail-retry", t(common::retry)).on_click(
                            move |_, _, cx| retry.update(cx, |model, cx| model.reload(cx)),
                        ))
                        .into_any_element(),
                )
            }
            DetailState::Ready(detail) => {
                let detail = detail.clone();
                (
                    SharedString::from(detail.skill.name.clone()),
                    self.ready(&detail, window, cx).into_any_element(),
                )
            }
        };
        let mut header = PageHeader::new("detail-header", title);
        let mut content = div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(size::DETAIL_W)
            .h_full();
        if !self.drawer {
            header = header.action(
                Button::new("detail-back", t(strings::goBack))
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(NavigateBack), cx)),
            );
            content = content.px(spacing::PAGE).pb(spacing::PAGE);
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .items_center()
            .child(header)
            .child(content.flex_1().min_h_0().child(body))
    }
}

fn section(title: SharedString, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .flex()
        .flex_col()
        .gap(spacing::SM)
        .p(spacing::LG)
        .bg(tokens.card_bg)
        .border_1()
        .border_color(tokens.border)
        .rounded(radius::CARD)
        .flex_shrink_0()
        .child(div().text_role(TextRole::Title).child(title))
}

impl SkillDetailView {
    fn inspector(&mut self, detail: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let document = &detail.document;
        let mut aside = div()
            .id("detail-inspector")
            .flex()
            .flex_col()
            .gap(spacing::LG)
            .size_full()
            .overflow_y_scroll();
        if !document.yaml.is_empty() {
            let mut frontmatter =
                section(t(strings::frontmatter), cx).debug_selector(|| "skill-frontmatter".into());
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
        aside
            .child(self.platforms(detail, cx))
            .child(self.file_tree(detail, cx))
            .into_any_element()
    }
}
