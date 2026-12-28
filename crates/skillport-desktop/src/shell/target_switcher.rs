//! The title-bar target switcher (Local / SSH / WSL): a status dot plus the
//! active target's label; the menu lists every target and switches through
//! [`TargetModel::switch`]. State is never colour-only: the dot's meaning is
//! in the accessible name and the tooltip-free label text of the menu.

use gpui::{
    App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window,
};
use skillport_core::targets::{TargetKind, TargetSummary};

use crate::i18n::{keys, t, t_with};
use crate::models::target::{Reachability, TargetModel};
use crate::theme;
use crate::theme::tokens::{radius, size, Tint, Tokens};
use crate::ui::{Button, IconName, Menu, MenuItem};

#[derive(IntoElement)]
pub struct TargetSwitcher {
    model: Entity<TargetModel>,
}

impl TargetSwitcher {
    pub fn new(model: Entity<TargetModel>) -> Self {
        Self { model }
    }
}

/// The visible name of a target; Local is localised.
pub fn target_label(target: &TargetSummary) -> SharedString {
    match target.kind {
        TargetKind::Local => t(keys::targets::local),
        _ => SharedString::from(target.label.clone()),
    }
}

fn kind_icon(kind: &TargetKind) -> IconName {
    match kind {
        TargetKind::Local => IconName::HardDrive,
        TargetKind::Ssh => IconName::Globe,
        TargetKind::Wsl => IconName::SquareTerminal,
    }
}

/// The status text and dot colour of the active target.
pub fn status(reachability: &Reachability, active: &str, tokens: &Tokens) -> (SharedString, Tint) {
    match reachability {
        Reachability::Checking(id) if id == active => (
            t(keys::targets::reachability::checking),
            tokens.warning_text,
        ),
        Reachability::Unreachable(id) if id == active => {
            (t(keys::targets::reachability::unreachable), tokens.danger)
        }
        _ => (t(keys::shell::targetReachable), tokens.accent),
    }
}

impl RenderOnce for TargetSwitcher {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let state = self.model.read(cx).state();
        let active = state.active().clone();
        let label = target_label(&active);
        let (status_text, dot) = status(state.reachability(), &active.id, &tokens);
        let switching = state.switching().is_some();
        let unreachable = matches!(
            state.reachability(),
            Reachability::Unreachable(id) if *id == active.id
        );

        let items = || {
            state
                .targets()
                .iter()
                .map(|target| {
                    let model = self.model.clone();
                    let id = target.id.clone();
                    let is_active = target.id == active.id;
                    let mut item = MenuItem::new(
                        SharedString::from(format!("target-{}", target.id)),
                        target_label(target),
                        move |_, cx| model.update(cx, |model, cx| model.switch(&id, cx)),
                    )
                    .icon(kind_icon(&target.kind))
                    .checked(is_active);
                    if is_active && unreachable {
                        item = item.detail(t(keys::targets::reachability::unreachable));
                    } else {
                        match target.kind {
                            TargetKind::Ssh => item = item.detail(t(keys::targets::kind::ssh)),
                            TargetKind::Wsl => item = item.detail(t(keys::targets::kind::wsl)),
                            TargetKind::Local => {}
                        }
                    }
                    item
                })
                .collect()
        };

        let name = t_with(
            keys::shell::targetStatus,
            &[("target", label.as_ref()), ("status", status_text.as_ref())],
        );
        let trigger = Button::new("target-switcher", label)
            .ghost()
            .leading(
                gpui::div()
                    .flex_shrink_0()
                    .size(size::STATUS_DOT)
                    .rounded(radius::PILL)
                    .bg(dot),
            )
            .trailing_icon(IconName::ChevronDown)
            .loading(switching)
            .accessible_name(name);
        let frame = gpui::div()
            .debug_selector(|| "title-target".into())
            .max_w(size::TARGET_SWITCHER_MAX_W)
            .min_w_0();
        if crate::ui::OverlayLayer::blocking(window, cx) {
            return frame.child(trigger.disabled(true));
        }
        frame.child(
            Menu::new("target-switcher-menu", trigger, items())
                .label(t(keys::targets::quickSwitch::trigger)),
        )
    }
}
