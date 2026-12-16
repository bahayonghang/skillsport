use gpui::{
    div, AnyElement, App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _,
};
use skillport_core::services::dashboard::ScanState;

use super::cache::DashboardRenderCache;
use super::{muted, row, stack, title, Action, DashboardPage};
use crate::i18n::{
    keys::{self, dashboard as k},
    t,
};
use crate::models::platforms::PlatformPhase;
use crate::shell::route::Route;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{self, Button, ButtonVariant, Glyph, Icon, IconName, Spinner};

/// Only `Browse Central Skills` receives the single emerald primary CTA across
/// the entire Dashboard; all sibling top-bar actions stay secondary.
pub(super) fn top_action_variant(action: &Action) -> ButtonVariant {
    if matches!(action, Action::Navigate(Route::Central)) {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Secondary
    }
}

pub(super) fn panel_card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .gap_0()
        .bg(tokens.card_bg)
        .border_1()
        .border_color(tokens.border)
        .rounded(radius::CARD)
        .overflow_hidden()
}

pub(super) fn panel_header(
    heading: SharedString,
    subtitle: Option<SharedString>,
    right: Option<AnyElement>,
    cx: &App,
) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap(spacing::MD)
        .px(spacing::LG)
        .py(spacing::SM)
        .border_b_1()
        .border_color(tokens.divider)
        .child(
            stack()
                .flex_1()
                .min_w_0()
                .gap(spacing::XS)
                .child(title(heading))
                .children(subtitle.map(|desc| muted(desc, cx))),
        )
        .children(right.map(|el| div().flex_shrink_0().child(el)))
}

pub(super) fn panel_body() -> Div {
    stack().px(spacing::LG).py(spacing::MD).gap(spacing::SM)
}

pub(super) fn panel_well(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .rounded(radius::WELL)
        .bg(tokens.tile_surface(tokens.tile_bg))
        .border_1()
        .border_color(tokens.border)
        .p(spacing::MD)
}

fn top_action(
    id: &'static str,
    label: SharedString,
    icon: Glyph,
    action: Action,
    cx: &Context<DashboardPage>,
) -> Div {
    let page = cx.entity();
    let variant = top_action_variant(&action);
    let button = Button::new(id, label)
        .variant(variant)
        .leading(Icon::new(icon).size(size::ICON))
        .on_click(move |_, _, cx| {
            page.update(cx, |_, cx| cx.emit(action.clone()));
        });
    div().debug_selector(move || id.into()).child(button)
}

pub(super) fn header_link(
    id: &'static str,
    label: SharedString,
    action: Action,
    cx: &Context<DashboardPage>,
) -> AnyElement {
    let page = cx.entity();
    let button = Button::new(id, label)
        .ghost()
        .trailing_icon(IconName::ChevronRight)
        .on_click(move |_, _, cx| {
            page.update(cx, |_, cx| cx.emit(action.clone()));
        });
    div()
        .debug_selector(move || id.into())
        .child(button)
        .into_any_element()
}

impl DashboardPage {
    pub(super) fn top_bar(&self, cache: &DashboardRenderCache, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let model = self.platforms.read(cx);
        let target = self.target.read(cx).state();
        let pending = !target.is_resolved() || target.switching().is_some();
        let scan_indicator: AnyElement =
            if pending || model.phase() == &PlatformPhase::Loading || model.is_refreshing() {
                row()
                    .gap(spacing::XS)
                    .flex_shrink_0()
                    .text_role(TextRole::Meta)
                    .semibold()
                    .text_color(tokens.info_text)
                    .child(
                        Spinner::new()
                            .size(size::CHECK_GLYPH)
                            .color(tokens.info_text),
                    )
                    .child(t(k::scanState::loading))
                    .into_any_element()
            } else {
                match model.scan_state() {
                    ScanState::Idle => row()
                        .gap(spacing::XS)
                        .flex_shrink_0()
                        .text_role(TextRole::Meta)
                        .semibold()
                        .text_color(tokens.accent_text)
                        .child(Icon::new(Glyph::CircleCheck).size(size::CHECK_GLYPH))
                        .child(t(k::scanState::idle))
                        .into_any_element(),
                    ScanState::Refreshing => row()
                        .gap(spacing::XS)
                        .flex_shrink_0()
                        .text_role(TextRole::Meta)
                        .semibold()
                        .text_color(tokens.info_text)
                        .child(
                            Spinner::new()
                                .size(size::CHECK_GLYPH)
                                .color(tokens.info_text),
                        )
                        .child(t(k::scanState::refreshing))
                        .into_any_element(),
                    ScanState::Error => row()
                        .gap(spacing::XS)
                        .flex_shrink_0()
                        .text_role(TextRole::Meta)
                        .semibold()
                        .text_color(tokens.danger)
                        .child(Icon::new(Glyph::CircleAlert).size(size::CHECK_GLYPH))
                        .child(t(k::scanState::error))
                        .into_any_element(),
                }
            };

        let status_line = row()
            .flex_wrap()
            .gap(spacing::SM)
            .child(scan_indicator)
            .child(muted(cache.last_scan_text.clone(), cx));

        let totals_line = cache.totals_text.clone().unwrap_or_else(|| t(k::loading));

        let mut heading_block = stack().flex_1().min_w_0().gap(spacing::XS).child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_baseline()
                .gap(spacing::MD)
                .child(
                    div()
                        .id("dashboard-header")
                        .role(Role::Heading)
                        .text_role(TextRole::Section)
                        .text_color(tokens.ink)
                        .child(t(keys::sidebar::dashboard)),
                )
                .child(status_line),
        );
        if self.wide {
            heading_block = heading_block.child(
                muted(totals_line, cx)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis(),
            );
        }

        let actions = row()
            .flex_wrap()
            .flex_shrink_0()
            .gap(spacing::SM)
            .child(top_action(
                "dashboard-central",
                t(k::hero::ctaBrowse),
                Glyph::ArrowUpRight,
                Action::Navigate(Route::Central),
                cx,
            ))
            .child(top_action(
                "dashboard-marketplace",
                t(k::hero::ctaMarketplace),
                Glyph::Store,
                Action::Navigate(Route::Marketplace),
                cx,
            ))
            .child(ui::with_tooltip(
                "dashboard-migration-hint",
                cache.migration_hint.clone(),
                top_action(
                    "dashboard-migrate",
                    t(k::hero::ctaQuickMigrate),
                    Glyph::CloudUpload,
                    Action::Migrate,
                    cx,
                ),
            ));

        if self.wide {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(spacing::MD)
                .child(heading_block)
                .child(actions)
        } else {
            let mut stacked = stack().gap(spacing::MD).child(heading_block);
            if let Some(totals) = cache.totals_text.clone() {
                stacked = stacked
                    .child(muted(totals, cx).debug_selector(|| "dashboard-compact-totals".into()));
            }
            stacked.child(actions)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::dashboard::Queue;

    #[test]
    fn only_browse_central_skills_uses_primary_emerald_cta_variant() {
        assert_eq!(
            top_action_variant(&Action::Navigate(Route::Central)),
            ButtonVariant::Primary
        );
        assert_eq!(
            top_action_variant(&Action::Navigate(Route::Marketplace)),
            ButtonVariant::Secondary
        );
        assert_eq!(
            top_action_variant(&Action::Migrate),
            ButtonVariant::Secondary
        );
        assert_eq!(
            top_action_variant(&Action::Platforms),
            ButtonVariant::Secondary
        );
        assert_eq!(
            top_action_variant(&Action::Queue(Queue::Updates)),
            ButtonVariant::Secondary
        );
    }
}
