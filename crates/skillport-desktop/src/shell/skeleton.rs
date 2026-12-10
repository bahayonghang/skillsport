//! W0 walking-skeleton window: title bar, page header, Central names in a
//! virtual list. No styling requirements beyond the material contract.

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    Styled as _, Subscription, Window,
};

use super::title_bar::TitleBar;
use crate::i18n::{keys, t, t_with};
use crate::models::central::{CentralListState, CentralModel};
use crate::models::import_intent::ImportIntentModel;
use crate::perf;
use crate::theme;
use crate::theme::tokens::{size as metrics, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{
    skeleton_rows, virtual_list, Button, EmptyState, FixedRows, IconButton, IconName, Menu,
    MenuItem, VirtualListScrollHandle,
};

const ROW_HEIGHT: Pixels = metrics::LIST_ROW;
/// Skeleton rows shown while the first load runs.
const SKELETON_ROWS: usize = 6;

pub struct SkeletonView {
    central: Entity<CentralModel>,
    import_intents: Entity<ImportIntentModel>,
    rows: FixedRows,
    scroll: VirtualListScrollHandle,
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
                theme::set_mode(theme::mode_for(window.appearance()), cx);
            }),
        ];
        Self {
            central,
            import_intents,
            rows: FixedRows::new(ROW_HEIGHT),
            scroll: VirtualListScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn render_header(&self) -> impl IntoElement {
        let central = self.central.clone();
        let menu = Menu::new(
            "header-more-menu",
            IconButton::new(
                "header-more",
                IconName::Ellipsis,
                t(keys::central::toolbarMore),
            ),
            vec![
                MenuItem::new("menu-retry", t(keys::common::retry), move |_, cx| {
                    central.update(cx, |model, cx| model.reload(cx))
                })
                .icon(IconName::RefreshCw),
                MenuItem::new("menu-close", t(keys::common::close), |_, _| {}),
            ],
        )
        .label(t(keys::central::toolbarMore));
        gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(metrics::PAGE_HEADER)
            .px(spacing::PAGE)
            .flex_shrink_0()
            .child(
                gpui::div()
                    .text_role(TextRole::Section)
                    .child(t(keys::central::title)),
            )
            .child(menu)
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.central.read(cx).state().clone() {
            CentralListState::Loading => {
                skeleton_rows("central-loading", SKELETON_ROWS, ROW_HEIGHT).into_any_element()
            }
            CentralListState::Failed(error) => {
                let central = self.central.clone();
                EmptyState::new(
                    "central-error",
                    t_with(keys::central::refreshError, &[("error", error.as_str())]),
                )
                .error(true)
                .action(
                    Button::new("central-retry", t(keys::common::retry))
                        .on_click(move |_, _, cx| central.update(cx, |model, cx| model.reload(cx))),
                )
                .into_any_element()
            }
            CentralListState::Loaded(names) if names.is_empty() => {
                EmptyState::new("central-empty", t(keys::empty::welcomeTitle)).into_any_element()
            }
            CentralListState::Loaded(names) => {
                let sizes = self.rows.sizes(names.len());
                perf::list_rendered(names.len(), window, cx);
                perf::drive_autoscroll(&self.scroll, ROW_HEIGHT * 3.0, window);
                virtual_list(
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
                                    .px(spacing::PAGE)
                                    .flex()
                                    .items_center()
                                    .border_b_1()
                                    .border_color(tokens.divider)
                                    .text_role(TextRole::Body)
                                    .child(names[index].clone())
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.scroll)
                .size_full()
                .into_any_element()
            }
        }
    }
}

impl Render for SkeletonView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        perf::frame_begin();
        let tokens = theme::tokens(cx);
        let mut body = gpui::div().id("central-body").flex_1().min_h_0();
        if let Some(listener) = perf::wheel_listener() {
            body = body.on_scroll(listener);
        }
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
                    .child(body.child(self.render_body(window, cx))),
            )
            .children(perf::frame_probe())
    }
}
