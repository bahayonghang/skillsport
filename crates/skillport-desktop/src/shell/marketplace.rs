//! Shared Marketplace page and import surfaces.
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
    intents: Entity<ImportIntentModel>,
    target: Entity<TargetModel>,
    shell: WeakEntity<AppShell>,
}

pub(super) struct Slot {
    shared: Shared,
    wizard: Option<Entity<wizard::Wizard>>,
    target_id: Option<String>,
}
impl Slot {
    pub fn new(
        model: Entity<MarketplaceModel>,
        intents: Entity<ImportIntentModel>,
        target: Entity<TargetModel>,
        shell: WeakEntity<AppShell>,
    ) -> Self {
        Self {
            shared: Shared {
                model,
                intents,
                target,
                shell,
            },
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
                s.intents.update(cx, |m, cx| m.dismiss(cx));
            }
            self.target_id = Some(id.clone());
            s.model.update(cx, |m, cx| m.bind(&id, cx));
        }
        let session = s.intents.read(cx).session();
        if !session.wizard_open() {
            if self.wizard.take().is_some() {
                ui::close_dialog(wizard::KEY, w, cx);
                s.model.update(cx, |m, cx| m.reset(cx));
            }
        } else if self.wizard.is_none() {
            self.wizard = Some(wizard::open(s.clone(), w, cx));
        }
    }
    pub fn render(&mut self, w: &mut Window, cx: &mut App) -> AnyElement {
        self.sync(w, cx);
        let intents = self.shared.intents.clone();
        tagged(
            "market-import",
            Button::new("import", t(k::githubImportCta))
                .on_click(move |_, _, cx| intents.update(cx, |m, cx| m.open_launcher(cx))),
        )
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
