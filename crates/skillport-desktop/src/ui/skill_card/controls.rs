//! Card-local pointer targets. A child with its own click handler (including
//! a popover trigger) gets first refusal. Even when the child is disabled and
//! GPUI installs no click handler, neither edge of the gesture reaches the row.

use gpui::{
    accesskit::Toggled, div, AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_base::A11yDisabledExt as _;

use super::super::button::IconButton;
use super::super::icon::{Icon, IconName};
use super::super::menu::{Menu, MenuItem};
use super::super::platform_icon::{PlatformIcon, PlatformIconState};
use super::super::state;
use super::super::toggle::checkbox_box;
use super::super::tooltip::flat_tooltip;
use super::columns::actions_width;
use super::layout::Presentation;
use super::render::Parts;
use super::scenario::PlatformToggle;
use crate::i18n::{keys, t, t_with};
use crate::theme::tokens::{radius, size, skill_card as geo, spacing, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

fn hit_area() -> Div {
    div()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Stop the click before invoking the action, which may change focus or open a modal.
fn isolated(
    handler: impl Fn(&ClickEvent, &mut Window, &mut App),
) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        cx.stop_propagation();
        handler(event, window, cx);
    }
}

impl<A: Copy + 'static> Parts<A> {
    fn run(&self, action: A) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let handler = self.on_action.clone();
        move |_, window, cx| {
            if let Some(handler) = &handler {
                handler(action, window, cx);
            }
        }
    }
}

/// The list handles Space. Pointer selection still needs the original modifiers.
pub(super) fn checkbox<A: Copy + 'static>(parts: &Parts<A>, tokens: &Tokens) -> Option<AnyElement> {
    let checked = parts.checked?;
    let key = parts.model.key.clone();
    let on_toggle = parts.on_toggle.clone()?;
    Some(
        div()
            .id("select")
            .debug_selector(move || format!("skill-card-select-{key}"))
            .role(Role::CheckBox)
            .aria_label(t_with(
                keys::skillCard::selectLabel,
                &[("name", &parts.model.name)],
            ))
            .aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(spacing::XL)
            .child(checkbox_box(checked, false, parts.hovered(), tokens))
            .on_click(isolated(move |event, window, cx| {
                on_toggle(event, window, cx)
            }))
            .into_any_element(),
    )
}

/// List shows each action; Grid folds secondary actions into one More slot.
/// Reserve the same width before reveal, but only real controls own input.
pub(super) fn actions<A: Copy + 'static>(parts: &Parts<A>, layout: Presentation) -> Stateful<Div> {
    let key = parts.model.key.clone();
    let actions = &parts.model.actions;
    let slots = match layout {
        Presentation::List => actions.len(),
        Presentation::Grid => actions.len().min(2),
    };
    let reserved = match layout {
        Presentation::List => slots.max(parts.action_slots),
        Presentation::Grid => slots,
    };
    let visible = if parts.revealed() {
        slots
    } else {
        slots.min(1)
    };
    div()
        .id("actions")
        .debug_selector(move || format!("skill-card-actions-{key}"))
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_end()
        .gap(geo::ACTION_GAP)
        .w(actions_width(reserved))
        .children(actions.iter().take(visible).enumerate().map(|(i, spec)| {
            let key = parts.model.key.clone();
            let slot = hit_area()
                .debug_selector(move || format!("skill-card-action-{key}-{i}"))
                .flex_shrink_0();
            if layout == Presentation::Grid && i > 0 {
                return slot.child(more_menu(parts));
            }
            let label: SharedString = match &spec.tooltip {
                Some(why) => format!("{} — {why}", spec.label).into(),
                None => spec.label.clone(),
            };
            let button = IconButton::new(("action", i), spec.icon.icon(), label)
                .disabled(!spec.enabled && !spec.busy)
                .loading(spec.busy)
                .tab_stop(parts.focus_within);
            if spec.enabled && !spec.busy {
                slot.child(button.on_click(isolated(parts.run(spec.action))))
            } else {
                slot.cursor_default().child(button)
            }
        }))
        // Hidden secondary actions are one continuous part of the row, not
        // separate hit targets. Preserve the gaps and the primary's position.
        .children((visible < slots).then(|| {
            let key = parts.model.key.clone();
            div()
                .debug_selector(move || format!("skill-card-hidden-{key}-{visible}"))
                .w(actions_width(slots - visible))
                .h(geo::ACTION_SLOT)
                .flex_shrink_0()
        }))
}

fn more_menu<A: Copy + 'static>(parts: &Parts<A>) -> impl IntoElement {
    let name = &parts.model.name;
    let label = t_with(keys::skillCard::moreActionsLabel, &[("name", name)]);
    let items = parts.model.actions[1..]
        .iter()
        .enumerate()
        .map(|(i, spec)| {
            let handler = parts.on_action.clone();
            let action = spec.action;
            MenuItem::new(("more-item", i), spec.label.clone(), move |window, cx| {
                if let Some(handler) = &handler {
                    handler(action, window, cx);
                }
            })
            .icon(spec.icon.icon())
            .danger(spec.danger)
            .disabled(!spec.enabled)
        })
        .collect();
    Menu::new(
        "more",
        IconButton::new("more-trigger", IconName::Ellipsis, label.clone())
            .tab_stop(parts.focus_within),
        items,
    )
    .label(label)
}

/// Inline controls have no child widget to own focus or keyboard activation.
/// With no action the same constructor absorbs both pointer edges instead.
fn button(
    id: impl Into<ElementId>,
    selector: impl Fn() -> String + 'static,
    click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let target = if let Some(click) = click {
        let focus_id = ElementId::Name(selector().into());
        let focus = state::keyed_focus(&focus_id, None, window, cx);
        let mut button = div()
            .id(id)
            .role(Role::Button)
            .track_focus(&focus.clone().tab_stop(true))
            .cursor_pointer()
            .on_click(isolated(click));
        if state::focus_visible(&focus, window) {
            button = button.shadow(state::ring(tokens.accent));
        }
        button
    } else {
        hit_area().id(id).cursor_default()
    };
    target.debug_selector(selector)
}

pub(super) fn add_tag<A: Copy + 'static>(
    parts: &Parts<A>,
    action: A,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let key = parts.model.key.clone();
    let label = t(keys::central::cardTagAdd);
    let hover_bg = tokens.hover.over(tokens.tile_bg);
    button(
        "add-tag",
        move || format!("skill-card-add-tag-{key}"),
        Some(parts.run(action)),
        tokens,
        window,
        cx,
    )
    .aria_label(label.clone())
    .flex()
    .flex_shrink_0()
    .items_center()
    .justify_center()
    .min_h(size::BADGE_H)
    .px(spacing::SM)
    .rounded(radius::CHECK)
    .border_1()
    .border_color(tokens.border)
    .bg(tokens.tile_surface(tokens.tile_bg))
    .text_color(tokens.muted)
    .hover(move |style| style.bg(hover_bg))
    .tooltip(move |window, cx| flat_tooltip(label.clone(), window, cx))
    .child(Icon::new(IconName::Plus).size(size::CHECK_GLYPH))
}

pub(super) fn platform_toggle<A: Copy + 'static>(
    parts: &Parts<A>,
    index: usize,
    toggle: &PlatformToggle,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = parts.model.key.clone();
    let platform = toggle.platform.id.clone();
    let usable = matches!(
        toggle.state,
        PlatformIconState::Installed | PlatformIconState::Uninstalled
    );
    let interactive = usable && toggle.enabled;
    let click = interactive.then(|| {
        let handler = parts.on_platform_toggle.clone();
        let platform_id = platform.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            if let Some(handler) = &handler {
                handler(platform_id.clone(), window, cx);
            }
        }
    });
    let tip = toggle_tooltip(toggle, &parts.model.name);
    let icon_id = toggle.icon_id.clone().unwrap_or_else(|| platform.clone());
    let selector = format!("skill-card-platform-{key}-{platform}");
    let focus_id = ElementId::Name(selector.clone().into());
    let mut target = button(
        ("platform-toggle", index),
        move || selector.clone(),
        click,
        tokens,
        window,
        cx,
    )
    .aria_label(tip.clone())
    .flex()
    .flex_shrink_0()
    .items_center()
    .justify_center()
    .rounded(radius::PILL)
    .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
    .child(
        PlatformIcon::new(icon_id)
            .size(size::PLATFORM_ICON_SM)
            .circle(toggle.state),
    );
    if !toggle.enabled {
        let focus = state::keyed_focus(&focus_id, None, window, cx);
        target = target.track_focus(&focus.clone().tab_stop(true));
        if state::focus_visible(&focus, window) {
            target = target.shadow(state::ring(tokens.accent));
        }
        if usable {
            target = target.opacity(geo::WAITING_TOGGLE_OPACITY);
        }
    }
    if interactive {
        target
            .aria_toggled(if toggle.state == PlatformIconState::Installed {
                Toggled::True
            } else {
                Toggled::False
            })
            .into_any_element()
    } else {
        target
            .role(Role::Button)
            .a11y_disabled(true)
            .into_any_element()
    }
}

fn toggle_tooltip(toggle: &PlatformToggle, skill_name: &str) -> SharedString {
    if let Some(tip) = &toggle.tooltip {
        return tip.clone();
    }
    let state_label = match toggle.state {
        PlatformIconState::Installed => t(keys::central::linked),
        PlatformIconState::Uninstalled => t(keys::central::notLinked),
        PlatformIconState::Locked => t(keys::platformTargets::alwaysIncluded),
        PlatformIconState::Busy => t(keys::common::loading),
        PlatformIconState::Occupied => t(keys::projects::switches::occupiedDirectory),
        PlatformIconState::Neutral => {
            return t_with(
                keys::central::toggleInstallLabel,
                &[("platform", &toggle.platform.name), ("skill", skill_name)],
            )
        }
    };
    SharedString::from(format!("{} · {state_label}", toggle.platform.name))
}

/// Only a toggle strip with an enabled primary action has an actionable +N.
/// On a static strip the adjacent brand icons remain part of the card body.
pub(super) fn platform_overflow<A: Copy + 'static>(
    parts: &Parts<A>,
    more: usize,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let key = parts.model.key.clone();
    let toggles = &parts.model.platform_toggles;
    let primary = parts
        .model
        .actions
        .first()
        .filter(|a| !toggles.is_empty() && a.enabled);
    let mut badge = button(
        "platforms-more",
        move || format!("skill-card-platforms-more-{key}"),
        primary.map(|a| parts.run(a.action)),
        tokens,
        window,
        cx,
    );
    if !toggles.is_empty() {
        let rest = toggles[toggles.len() - more..]
            .iter()
            .map(|p| p.platform.name.as_ref())
            .collect::<Vec<_>>()
            .join(", ");
        let opens = parts.model.all_platforms.as_ref();
        let tip = match opens {
            Some(what) => SharedString::from(format!("{what} · {rest}")),
            None => rest.clone().into(),
        };
        if primary.is_some() {
            badge = badge.aria_label(match opens {
                Some(_) => tip.clone(),
                None => t_with(keys::skillCard::installedOn, &[("platforms", &rest)]),
            });
        }
        badge = badge
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(size::PLATFORM_CIRCLE_SM)
            .px(spacing::XS)
            .rounded(radius::PILL)
            .bg(tokens.tile_surface(tokens.tile_bg))
            .border_1()
            .border_color(tokens.border)
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx));
    }
    let count = more.to_string();
    badge
        .text_role(TextRole::Meta)
        .text_color(tokens.muted)
        .child(t_with(keys::skillCard::moreTags, &[("count", &count)]))
}
