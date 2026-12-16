//! Gallery page 2: spinner, progress, skeletons, empty / error states, the
//! virtual list and the flat tooltip.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    Window,
};

use super::{card, row, Gallery};
use crate::i18n::{keys, t, t_with};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{
    flat_tooltip, skeleton_rows, virtual_list, Button, EmptyState, IconButton, IconName,
    ProgressBar, Skeleton, Spinner,
};

/// Rows in the virtual-list sample.
const LIST_ROWS: usize = 500;

pub(super) fn render(
    gallery: &mut Gallery,
    window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    gpui::div()
        .flex()
        .flex_col()
        .gap(spacing::LG)
        .child(progress(cx))
        .child(
            gpui::div()
                .flex()
                .flex_row()
                .items_start()
                .gap(spacing::LG)
                .child(gpui::div().flex_1().min_w_0().child(empty_states(cx)))
                .child(
                    gpui::div()
                        .flex_1()
                        .min_w_0()
                        .child(list(gallery, window, cx)),
                ),
        )
        .into_any_element()
}

fn progress(cx: &mut Context<Gallery>) -> impl IntoElement {
    let tokens = theme::tokens(cx);
    card("gallery-progress", t(keys::gallery::progressSection), cx)
        .child(row(
            t(keys::gallery::stateLoading),
            [
                Spinner::new().into_any_element(),
                Spinner::new().color(tokens.muted).into_any_element(),
                Button::new("progress-busy", t(keys::common::install))
                    .primary()
                    .loading(true)
                    .into_any_element(),
            ],
        ))
        .child(row(
            t(keys::gallery::progress),
            [0.0_f32, 0.4, 1.0]
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    gpui::div()
                        .w(size::GALLERY_CELL * 2.)
                        .child(ProgressBar::new(
                            ("progress", index),
                            value,
                            t(keys::gallery::progress),
                        ))
                        .into_any_element()
                }),
        ))
        .child(row(
            t(keys::common::loading),
            [
                gpui::div()
                    .w(size::GALLERY_CELL * 4.)
                    .flex()
                    .flex_col()
                    .gap(spacing::SM)
                    .child(Skeleton::new(size::CONTROL_H).w(size::GALLERY_CELL * 2.))
                    .child(Skeleton::new(size::ICON))
                    .child(Skeleton::new(size::ICON).w(size::GALLERY_CELL * 3.))
                    .into_any_element(),
                gpui::div()
                    .w(size::GALLERY_CELL * 3.)
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(radius::CARD)
                    .overflow_hidden()
                    .child(skeleton_rows("skeleton-list", 3, size::LIST_ROW))
                    .into_any_element(),
            ],
        ))
}

fn empty_states(cx: &mut Context<Gallery>) -> impl IntoElement {
    card("gallery-empty", t(keys::gallery::emptySection), cx).child(
        gpui::div()
            .flex()
            .flex_row()
            .gap(spacing::LG)
            .child(
                gpui::div().flex_1().min_w_0().child(
                    EmptyState::new("empty-sample", t(keys::gallery::emptyTitle))
                        .description(t(keys::gallery::emptyBody))
                        .action(Button::new("empty-install", t(keys::common::install)).primary()),
                ),
            )
            .child(
                gpui::div().flex_1().min_w_0().child(
                    EmptyState::new("error-sample", t(keys::gallery::errorTitle))
                        .description(t(keys::gallery::errorBody))
                        .error(true)
                        .action(Button::new("error-retry", t(keys::common::retry))),
                ),
            ),
    )
}

fn list(gallery: &mut Gallery, window: &mut Window, cx: &mut Context<Gallery>) -> impl IntoElement {
    let tokens = theme::tokens(cx);
    let sizes = gallery.samples.rows.sizes(LIST_ROWS);
    let tooltip = t(keys::gallery::tooltip);
    card("gallery-list", t(keys::gallery::list), cx)
        .child(
            gpui::div()
                .h(size::GALLERY_LIST_H)
                .border_1()
                .border_color(tokens.border)
                .rounded(radius::CARD)
                .overflow_hidden()
                .child(
                    virtual_list(cx.entity(), "gallery-rows", sizes, |_, range, _, cx| {
                        let tokens = theme::tokens(cx);
                        range
                            .map(|index| {
                                let number = (index + 1).to_string();
                                gpui::div()
                                    .id(("gallery-row", index))
                                    .w_full()
                                    .h(size::LIST_ROW)
                                    .px(spacing::LG)
                                    .flex()
                                    .items_center()
                                    .border_b_1()
                                    .border_color(tokens.divider)
                                    .text_role(TextRole::Body)
                                    .child(t_with(
                                        keys::gallery::listRow,
                                        &[("index", number.as_str())],
                                    ))
                            })
                            .collect()
                    })
                    .size_full(),
                ),
        )
        .child(row(
            t(keys::gallery::tooltip),
            [
                IconButton::new("tooltip-trigger", IconName::RefreshCw, tooltip.clone())
                    .into_any_element(),
                // The flyout drawn in place, so a capture shows it without a
                // pointer hovering the trigger.
                flat_tooltip(tooltip, window, cx).into_any_element(),
            ],
        ))
}
