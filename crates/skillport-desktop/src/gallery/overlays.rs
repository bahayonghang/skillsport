//! Gallery page 3: menu, select, dialog, details and toasts. `--gallery-open`
//! opens one of them on start for a capture.

use gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window};

use super::{card, row, sample_details, sample_dialog, Gallery, OpenOnStart};
use crate::i18n::{keys, t};
use crate::theme::tokens::spacing;
use crate::ui::{Button, IconName, Menu, MenuItem, Select, Toast};

pub(super) fn render(
    gallery: &mut Gallery,
    _: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let view = cx.entity();
    let menu = Menu::new(
        "gallery-menu",
        Button::new("gallery-menu-trigger", t(keys::gallery::menu))
            .trailing_icon(IconName::ChevronDown),
        vec![
            MenuItem::new("menu-refresh", t(keys::common::refresh), |_, _| {})
                .icon(IconName::RefreshCw),
            MenuItem::new("menu-edit", t(keys::common::edit), |_, _| {}).checked(true),
            MenuItem::new("menu-export", t(keys::common::export), |_, _| {}).disabled(true),
            MenuItem::new("menu-delete", t(keys::common::delete), |_, _| {})
                .icon(IconName::Delete)
                .danger(true),
        ],
    )
    .label(t(keys::gallery::menu))
    .default_open(gallery.opens(OpenOnStart::Menu));

    let select = Select::new("gallery-select", t(keys::gallery::sortBy))
        .options([
            t(keys::gallery::sortName),
            t(keys::gallery::sortUpdated),
            t(keys::gallery::sortSource),
        ])
        .selected(Some(gallery.samples.sort))
        .default_open(gallery.opens(OpenOnStart::Select))
        .on_change(move |index, _, cx| {
            view.update(cx, |gallery, cx| {
                gallery.samples.sort = index;
                cx.notify();
            })
        });

    let launchers: Vec<AnyElement> = vec![
        Button::new("open-dialog", t(keys::gallery::openDialog))
            .on_click(|_, window, cx| sample_dialog().open(window, cx))
            .into_any_element(),
        Button::new("open-details", t(keys::gallery::openDetails))
            .on_click(|_, window, cx| sample_details().open(window, cx))
            .into_any_element(),
        Button::new("toast-success", t(keys::gallery::showSuccess))
            .on_click(|_, window, cx| {
                Toast::success(t(keys::gallery::toastSuccess)).push(window, cx)
            })
            .into_any_element(),
        Button::new("toast-error", t(keys::gallery::showError))
            .on_click(|_, window, cx| Toast::error(t(keys::gallery::toastError)).push(window, cx))
            .into_any_element(),
    ];

    card("gallery-overlays", t(keys::gallery::overlays), cx)
        .child(row(
            t(keys::gallery::menu),
            [menu.into_any_element(), select.into_any_element()],
        ))
        .child(
            gpui::div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(spacing::SM)
                .children(launchers),
        )
        .into_any_element()
}
