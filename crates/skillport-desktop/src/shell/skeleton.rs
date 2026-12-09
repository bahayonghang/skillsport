//! W0 walking-skeleton window: title bar, page header, Central names in a
//! virtual list. No styling requirements beyond the material contract.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    px, size, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Render, SharedString, Size, Styled as _, Subscription, Window,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{v_virtual_list, Theme};

use super::title_bar::TitleBar;
use crate::i18n::{t, t_with};
use crate::models::central::{CentralListState, CentralModel};
use crate::models::import_intent::ImportIntentModel;
use crate::theme::{self, typography, Appearance};
use crate::ui::{flat_menu, with_tooltip, MenuItem};

const ROW_HEIGHT: Pixels = px(40.);

/// Virtual-list row sizes, keyed by the name list they were built for.
type RowSizes = (Arc<[String]>, Rc<Vec<Size<Pixels>>>);

pub struct SkeletonView {
    central: Entity<CentralModel>,
    import_intents: Entity<ImportIntentModel>,
    /// Row sizes for the virtual list, rebuilt only when the name list changes.
    rows: Option<RowSizes>,
    _subscriptions: Vec<Subscription>,
}

impl SkeletonView {
    pub fn new(
        central: Entity<CentralModel>,
        import_intents: Entity<ImportIntentModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&central, |_, _, cx| cx.notify()),
            cx.observe(&import_intents, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, window, cx| {
                let mode = theme::mode_for(window.appearance());
                cx.global_mut::<Appearance>().mode = mode;
                Theme::change(window.appearance(), Some(window), cx);
                window.refresh();
            }),
        ];
        Self {
            central,
            import_intents,
            rows: None,
            _subscriptions: subscriptions,
        }
    }

    fn row_sizes(&mut self, names: &Arc<[String]>) -> Rc<Vec<Size<Pixels>>> {
        match &self.rows {
            Some((cached, sizes)) if Arc::ptr_eq(cached, names) => sizes.clone(),
            _ => {
                let sizes = Rc::new(vec![size(px(0.), ROW_HEIGHT); names.len()]);
                self.rows = Some((names.clone(), sizes.clone()));
                sizes
            }
        }
    }

    fn render_header(&self) -> impl IntoElement {
        let central = self.central.clone();
        let menu = flat_menu(
            "header-more-menu",
            Button::new("header-more")
                .ghost()
                .label(t("central.toolbarMore")),
            vec![
                MenuItem {
                    id: "menu-retry".into(),
                    label: t("common.retry"),
                    on_click: Rc::new(move |_, cx| {
                        central.update(cx, |model, cx| model.reload(cx))
                    }),
                },
                MenuItem {
                    id: "menu-close".into(),
                    label: t("common.close"),
                    on_click: Rc::new(|_, _| {}),
                },
            ],
        );
        gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(56.))
            .px(px(24.))
            .flex_shrink_0()
            .child(
                gpui::div()
                    .font_family(typography::display_family())
                    .text_size(typography::SECTION)
                    .font_weight(typography::SEMIBOLD)
                    .child(t("central.title")),
            )
            .child(with_tooltip(
                "header-more-tooltip",
                t("central.toolbarMore"),
                menu,
            ))
    }

    fn render_body(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let tokens = theme::tokens(cx);
        let message = |text: SharedString| {
            gpui::div()
                .p(px(24.))
                .text_size(typography::BODY)
                .text_color(tokens.muted)
                .child(text)
                .into_any_element()
        };
        match self.central.read(cx).state().clone() {
            CentralListState::Loading => message(t("common.loading")),
            CentralListState::Failed(error) => {
                message(t_with("central.refreshError", &[("error", error.as_str())]))
            }
            CentralListState::Loaded(names) if names.is_empty() => message(t("empty.welcomeTitle")),
            CentralListState::Loaded(names) => {
                let sizes = self.row_sizes(&names);
                v_virtual_list(
                    cx.entity(),
                    "central-names",
                    sizes,
                    move |_, range, _, cx| {
                        let tokens = theme::tokens(cx);
                        range
                            .map(|index| {
                                gpui::div()
                                    .id(("central-row", index))
                                    .w_full()
                                    .h(ROW_HEIGHT)
                                    .px(px(24.))
                                    .flex()
                                    .items_center()
                                    .border_b_1()
                                    .border_color(tokens.divider)
                                    .text_size(typography::BODY)
                                    .font_weight(typography::REGULAR)
                                    .child(names[index].clone())
                            })
                            .collect()
                    },
                )
                .size_full()
                .into_any_element()
            }
        }
    }
}

impl Render for SkeletonView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        gpui::div()
            .id("skeleton")
            .flex()
            .flex_col()
            .size_full()
            // Title bar is deliberately not `.cached(..)`; see title_bar.rs.
            .child(TitleBar)
            .child(
                gpui::div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .bg(tokens.content_bg)
                    .border_t_1()
                    .border_color(tokens.divider)
                    .child(self.render_header())
                    .children(super::import_notice::render(&self.import_intents, cx))
                    .child(gpui::div().flex_1().min_h_0().child(self.render_body(cx))),
            )
    }
}
