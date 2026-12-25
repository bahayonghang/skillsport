//! Retain the active collection, virtual list and focus when leaving the route.
use crate::{
    i18n::{keys, t, t_with},
    models::{
        collections::CollectionsModel,
        detail::SkillKey,
        settings::{ListPage, SettingsModel},
    },
    theme::{
        self,
        tokens::{size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self,
        skill_card::{
            presentation_toggle, CardList, CardListEvent, CollectionAction, CollectionCard,
        },
        Button, EmptyState, FixedRows, Glyph, NavIcon, NavRow, PageHeader, VirtualListScrollHandle,
    },
};
use gpui::{
    div, AnyElement, AppContext as _, Context, Div, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window,
};

mod batch;
mod editor;
mod files;
mod picker;
use crate::models::collections::Picker;
pub(crate) struct Shared(pub Entity<CollectionsModel>);
impl gpui::Global for Shared {}
pub(crate) fn add_to_collections(
    detail: Entity<crate::models::detail::SkillDetailModel>,
    skill: String,
    w: &mut Window,
    cx: &mut gpui::App,
) {
    let model = cx.global::<Shared>().0.clone();
    model.update(cx, |m, cx| m.prepare(cx));
    if detail.read(cx).observed_target() != model.read(cx).binding().0 {
        return;
    }
    picker::open(model, Picker::Collections(skill), Some(detail), w, cx);
}
use editor::Form;
pub(super) struct Page {
    pub model: Entity<CollectionsModel>,
    list: Entity<CardList<CollectionCard>>,
    rows: FixedRows,
    scroll: VirtualListScrollHandle,
    displayed: Option<String>,
    revision: u64,
    choosing: bool,
}

impl Page {
    pub fn new(
        model: Entity<CollectionsModel>,
        central: Entity<super::central::CentralPage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = SettingsModel::global(cx);
        let presentation = settings.read(cx).presentation(ListPage::Collection);
        let list = cx.new(|cx| {
            CardList::<CollectionCard>::new("collection-cards", presentation, cx).perf_hooks(true)
        });
        cx.observe(&model, |this, _, cx| this.sync(cx)).detach();
        cx.observe(&settings, |this, settings, cx| {
            let p = settings.read(cx).presentation(ListPage::Collection);
            this.list
                .update(cx, |list, cx| list.show_presentation(p, cx));
            cx.notify();
        })
        .detach();
        cx.subscribe_in(
            &list,
            window,
            move |this, _, event: &CardListEvent<CollectionAction>, window, cx| match event {
                CardListEvent::PresentationChanged(p) => SettingsModel::global(cx)
                    .update(cx, |settings, cx| {
                        settings.set_presentation(ListPage::Collection, *p, cx)
                    }),
                CardListEvent::Action { key, action }
                    if this.model.read(cx).live(cx)
                        && this.model.read(cx).pane.data().is_some() =>
                {
                    window.focus(&this.list.read(cx).focus_handle(cx), cx);
                    match action {
                        CollectionAction::Detail => crate::views::detail::open_drawer(
                            SkillKey::central(key.to_string()),
                            window,
                            cx,
                        ),
                        CollectionAction::InstallTo => central
                            .update(cx, |page, cx| page.install_member(key.clone(), window, cx)),
                        CollectionAction::Remove => {
                            let m = this.model.read(cx);
                            if let (Some(id), Some(card)) = (
                                m.pane.id(),
                                m.pane
                                    .data()
                                    .and_then(|d| d.cards.iter().find(|c| c.core.key == *key)),
                            ) {
                                Form::Remove(
                                    id.into(),
                                    key.to_string(),
                                    card.core.name.to_string(),
                                )
                                .open(
                                    this.model.clone(),
                                    window,
                                    cx,
                                );
                            }
                        }
                    }
                }
                _ => {}
            },
        )
        .detach();
        Self {
            model,
            list,
            rows: FixedRows::new(size::NAV_ROW),
            scroll: VirtualListScrollHandle::new(),
            choosing: false,
            displayed: None,
            revision: 0,
        }
    }

    pub fn show(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.show(visible, cx));
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let changed = self.displayed.as_deref() != m.pane.id();
        if changed {
            self.displayed = m.pane.id().map(str::to_owned);
            self.list
                .read(cx)
                .scroll_handle()
                .set_offset(Default::default());
        }
        let loading = m.pane.loading() || m.rows.is_none();
        let cards = if self.revision != m.revision {
            self.revision = m.revision;
            m.pane.data().map(|data| data.cards.clone())
        } else {
            None
        };
        self.list.update(cx, |list, cx| {
            if let Some(cards) = cards {
                list.set_cards(cards, cx);
            } else if changed {
                list.set_cards(Vec::new(), cx);
            }
            list.set_loading(loading, cx);
        });
        cx.notify();
    }

    fn row(&self, i: usize, cx: &Context<Self>) -> Div {
        let m = self.model.read(cx);
        let Some(row) = m.rows.as_ref().and_then(|rows| rows.get(i)) else {
            return div();
        };
        let id = row.id.clone();
        div().child(
            NavRow::new(
                ("collection", i),
                row.name.clone(),
                NavIcon::Glyph(Glyph::Layers),
            )
            .automation_id(format!("collection-row-{i}"))
            .selected(m.pane.id() == Some(&id))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model
                    .update(cx, |m, cx| m.select(Some(id.clone()), cx))
            })),
        )
    }

    fn add(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.model.read(cx).pane.id().map(str::to_owned) {
            picker::open(self.model.clone(), Picker::Skills(id), None, w, cx);
        }
    }

    fn add_button(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .debug_selector(|| "collection-empty-add".into())
            .child(
                Button::new("first", t(keys::collection::addFirstSkill))
                    .icon(ui::IconName::Plus)
                    .disabled(self.model.read(cx).busy)
                    .on_click(cx.listener(|this, _, w, cx| this.add(w, cx))),
            )
    }

    fn content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        if m.failed || m.pane.failed() || !m.live(cx) {
            return EmptyState::new("collection-error", t(keys::shell::operationFailed))
                .error(true)
                .action(
                    Button::new("collection-retry", t(keys::common::retry)).on_click(cx.listener(
                        |this, _, _, cx| this.model.update(cx, |m, cx| m.reload(None, cx)),
                    )),
                )
                .into_any_element();
        }
        let Some(rows) = &m.rows else {
            return self.list.clone().into_any_element();
        };
        if rows.is_empty() {
            return EmptyState::new("collection-empty", t(keys::collectionPicker::noCollections))
                .into_any_element();
        }
        let sizes = self.rows.sizes(rows.len());
        let nav = div()
            .w(size::SIDEBAR_MIN_W)
            .h_full()
            .flex_shrink_0()
            .px(spacing::SM)
            .py(spacing::XS)
            .border_r_1()
            .border_color(theme::tokens(cx).divider)
            .child(
                ui::virtual_list(
                    cx.entity(),
                    "collection-list",
                    sizes,
                    |page, range, _, cx| range.map(|i| page.row(i, cx)).collect(),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            );
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(spacing::LG);
        if let Some(row) = rows.iter().find(|row| Some(row.id.as_str()) == m.pane.id()) {
            let mut header = div()
                .flex()
                .items_center()
                .gap(spacing::SM)
                .h(size::LIST_ROW)
                .flex_shrink_0()
                .child(
                    div()
                        .text_role(TextRole::Title)
                        .truncate()
                        .child(row.name.clone()),
                );
            if let Some(data) = m.pane.data() {
                header = header.child(
                    div()
                        .text_role(TextRole::Meta)
                        .text_color(theme::tokens(cx).muted)
                        .child(t_with(
                            keys::collection::skills,
                            &[("count", &data.cards.len().to_string())],
                        )),
                );
            }
            let edit = row.clone();
            let delete = row.clone();
            header = header
                .child(div().flex_1())
                .child(
                    div().debug_selector(|| "collection-edit".into()).child(
                        Button::new("edit", t(keys::collection::edit))
                            .ghost()
                            .disabled(m.busy)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                Form::Edit(Some(edit.clone())).open(this.model.clone(), w, cx)
                            })),
                    ),
                )
                .child(
                    div().debug_selector(|| "collection-delete".into()).child(
                        ui::IconButton::new(
                            "delete",
                            ui::IconName::Delete,
                            t(keys::collection::deleteLabel),
                        )
                        .disabled(m.busy)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            Form::Delete(delete.clone()).open(this.model.clone(), w, cx)
                        })),
                    ),
                );
            panel = panel.child(header);
            if let Some(description) = &row.description {
                panel = panel.child(
                    div()
                        .text_role(TextRole::Body)
                        .text_color(theme::tokens(cx).muted)
                        .truncate()
                        .pb(spacing::SM)
                        .child(description.clone()),
                );
            }
        }
        if m.pane.data().is_some_and(|data| data.cards.is_empty()) {
            panel = panel.child(
                div().flex_1().child(
                    EmptyState::new("collection-no-skills", t(keys::collection::noSkillsTitle))
                        .description(t(keys::collection::noSkillsDesc))
                        .action(self.add_button(cx)),
                ),
            );
        } else {
            let mut body = div().flex_1().min_h_0().child(self.list.clone());
            if m.pane.data().is_some() {
                body = body.debug_selector(|| "collection-members".into());
            }
            panel = panel.child(body);
        }
        div()
            .size_full()
            .flex()
            .child(nav)
            .child(panel)
            .into_any_element()
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = presentation_toggle(
            "collection-layout",
            self.list.read(cx).presentation(),
            |p, _, cx| {
                SettingsModel::global(cx).update(cx, |settings, cx| {
                    settings.set_presentation(ListPage::Collection, p, cx)
                })
            },
        );
        let m = self.model.read(cx);
        let batch = Button::new("batch", t(keys::collection::batchInstall))
            .icon(ui::IconName::ArrowDown)
            .ghost()
            .disabled(
                !m.live(cx) || m.busy || m.pane.data().is_none_or(|data| data.cards.is_empty()),
            )
            .on_click(cx.listener(|this, _, w, cx| batch::open(this.model.clone(), w, cx)));
        let bar = self.commands(cx).leading(
            div()
                .debug_selector(|| "collection-batch".into())
                .child(batch),
        );
        let create = Button::new("new", t(keys::collectionEditor::createTitle))
            .primary()
            .icon(ui::IconName::Plus)
            .disabled(!m.live(cx) || m.busy)
            .on_click(
                cx.listener(|this, _, w, cx| Form::Edit(None).open(this.model.clone(), w, cx)),
            );
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                PageHeader::new("collection-page", t(keys::sidebar::collections))
                    .action(toggle)
                    .action(
                        div()
                            .debug_selector(|| "collection-create".into())
                            .child(create),
                    ),
            )
            .child(bar)
            .child(div().flex_1().min_h_0().child(self.content(cx)))
    }
}
