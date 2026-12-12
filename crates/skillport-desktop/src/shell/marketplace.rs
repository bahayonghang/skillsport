//! Shared Marketplace page and import surfaces.
mod detail;
mod page;
mod wizard;
use super::{route::Route, AppShell};
use crate::{
    i18n::{
        self, format_backend_error,
        keys::{self, marketplace as k},
        t, t_with,
    },
    models::{
        import_intent::ImportIntentModel, marketplace::MarketplaceModel, target::TargetModel,
    },
    theme::{
        self,
        tokens::{size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{self, Button, InputEvent, InputState, TextInput},
    views::marketplace::{PreviewInput, Recovery},
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, WeakEntity, Window,
};

#[derive(Clone)]
struct Shared {
    model: Entity<MarketplaceModel>,
    central: Entity<crate::models::central::CentralModel>,
    intents: Entity<ImportIntentModel>,
    target: Entity<TargetModel>,
    shell: WeakEntity<AppShell>,
}

impl Shared {
    fn explain(&self, key: String, cx: &App) -> Div {
        let model = self.model.clone();
        let summary = &self.model.read(cx).summary;
        let b = Button::new(
            "generate",
            t(if summary.text().is_empty() {
                keys::detail::generateExplanation
            } else {
                keys::detail::regenerateExplanation
            }),
        )
        .loading(summary.busy())
        .disabled(summary.busy())
        .on_click(move |_, _, cx| {
            model.update(cx, |m, cx| {
                let doc = if m.wizard.preview.is_some() {
                    m.wizard.markdown.as_ref().and_then(|r| r.as_ref().ok())
                } else {
                    m.detail.body.as_ref().and_then(|r| r.as_deref().ok())
                };
                if let Some(doc) = doc {
                    m.explain(key.clone(), doc.raw.clone(), cx);
                }
            });
        });
        let mut area = column().child(tagged("market-ai", b));
        if let Some(e) = summary.error() {
            area = area.child(format_backend_error(e));
        }
        if !summary.text().is_empty() {
            area = area.child(
                tagged(
                    "market-ai-summary",
                    ui::explanation_markdown(summary.text(), summary.busy()),
                )
                .h(size::DETAIL_ASIDE),
            );
        }
        area
    }
    fn setup(&self, ids: Vec<String>, cx: &App) -> Div {
        let model = self.central.read(cx);
        let ready = model
            .skills()
            .is_some_and(|skills| skills.iter().any(|s| ids.contains(&s.id)))
            && !model.mutating();
        let shell = self.shell.clone();
        let central = self.central.clone();
        if !ready {
            return div().child(
                Button::new("readback", t(keys::common::refresh))
                    .on_click(move |_, _, cx| central.update(cx, |m, cx| m.reload(cx))),
            );
        }
        tagged(
            "market-platforms",
            Button::new("setup", t(k::githubImportInstallImportedSkill))
                .primary()
                .on_click(move |_, w, cx| {
                    let _ = shell.update(cx, |shell, cx| shell.setup_import(ids.clone(), w, cx));
                }),
        )
    }
}
pub(super) struct Slot {
    shared: Shared,
    page: Option<Entity<page::Page>>,
    wizard: Option<Entity<wizard::Wizard>>,
    target_id: Option<String>,
}
impl Slot {
    pub fn new(
        model: Entity<MarketplaceModel>,
        central: Entity<crate::models::central::CentralModel>,
        intents: Entity<ImportIntentModel>,
        target: Entity<TargetModel>,
        shell: WeakEntity<AppShell>,
    ) -> Self {
        Self {
            shared: Shared {
                model,
                central,
                intents,
                target,
                shell,
            },
            page: None,
            wizard: None,
            target_id: None,
        }
    }
    pub fn sync(&mut self, w: &mut Window, cx: &mut App) {
        let s = &self.shared;
        let state = s.target.read(cx).state();
        let id = state.active().id.clone();
        if !state.is_resolved() {
            return;
        }
        if self.target_id.as_ref() != Some(&id) {
            if self.target_id.is_some() {
                ui::close_dialog(detail::KEY, w, cx);
                s.intents.update(cx, |m, cx| m.dismiss(cx));
            }
            self.page = None;
            self.target_id = Some(id.clone());
            s.model.update(cx, |m, cx| m.bind(&id, cx));
        }
        let session = s.intents.read(cx).session();
        if !session.wizard_open() {
            if let Some(wizard) = self.wizard.take() {
                // The target changed or the controller ended the session. The write
                // stays bound to its original target while this surface unmounts.
                wizard.read(cx).locked.set(false);
                ui::close_dialog(wizard::KEY, w, cx);
                s.model.update(cx, |m, cx| m.reset(cx));
            }
        } else if self.wizard.is_none() {
            self.wizard = Some(wizard::open(s.clone(), w, cx));
        }
    }
    pub fn render(&mut self, w: &mut Window, cx: &mut App) -> AnyElement {
        self.sync(w, cx);
        if self.target_id.is_none() {
            return ui::Spinner::new().into_any_element();
        }
        self.page
            .get_or_insert_with(|| cx.new(|cx| page::Page::new(self.shared.clone(), w, cx)))
            .clone()
            .into_any_element()
    }
}
fn column() -> Div {
    div().flex().flex_col().min_w_0().min_h_0().gap(spacing::MD)
}
fn row() -> Div {
    div().flex().items_center().min_w_0().gap(spacing::SM)
}
fn tagged(tag: &'static str, item: impl IntoElement) -> Div {
    div().debug_selector(move || tag.into()).child(item)
}
fn note(value: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(value.into())
}
