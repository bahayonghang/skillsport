//! Shared visual helpers for Update Center: platform display-name resolution,
//! brand-icon pills, modal inset cards, and `DA11`-compliant segmented metric cells.

use gpui::{div, App, Div, Entity, ParentElement as _, SharedString, Styled as _};

use crate::models::central::library::Library;
use crate::models::platforms::PlatformModel;
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{self, Icon, KubaiIcon, PlatformIcon};

/// Resolve an `agent_id` to its human-readable platform display name from the
/// active `PlatformModel`, falling back cleanly to formatted title case if the
/// platform is absent or still loading.
pub(super) fn agent_display_name(
    platforms: &Entity<PlatformModel>,
    agent_id: &str,
    cx: &App,
) -> SharedString {
    if let Some(name) = platforms
        .read(cx)
        .agents()
        .iter()
        .find(|agent| agent.id == agent_id)
        .map(|agent| agent.display_name.trim())
        .filter(|name| !name.is_empty())
    {
        return name.to_owned().into();
    }
    fallback_agent_name(agent_id).into()
}

pub(super) fn fallback_agent_name(agent_id: &str) -> String {
    let trimmed = agent_id.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Preserve already human-formatted names containing spaces or uppercase.
    if trimmed.contains(' ') || trimmed.chars().any(|c| c.is_ascii_uppercase()) {
        return trimmed.to_owned();
    }
    trimmed
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| match part {
            "cli" => "CLI".to_owned(),
            "ai" => "AI".to_owned(),
            "ide" => "IDE".to_owned(),
            "cn" => "CN".to_owned(),
            "ob1" => "OB1".to_owned(),
            _ => {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Resolve a `skill_id` to its display name from the active Central library
/// snapshot, falling back to `skill_id`.
pub(super) fn skill_display_name(library: &Library, skill_id: &str) -> SharedString {
    library
        .rows
        .iter()
        .find(|row| row.skill.id == skill_id)
        .map(|row| row.skill.name.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or(skill_id)
        .to_owned()
        .into()
}

/// Compact brand-icon + display-name platform badge resting on dialog surfaces.
/// Uses `min_h(BADGE_H)` so 150% scaled text never clips vertically.
pub(super) fn platform_pill(agent_id: &str, display_name: SharedString, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::XS)
        .min_h(size::BADGE_H)
        .px(spacing::SM)
        .rounded(radius::CHECK)
        .bg(tokens.tile_surface(tokens.tile_bg))
        .border_1()
        .border_color(tokens.surface_hairline(tokens.dialog_ground()))
        .child(PlatformIcon::new(agent_id.to_owned()).size(size::PLATFORM_ICON_SM))
        .child(
            div()
                .text_role(TextRole::Meta)
                .text_color(tokens.ink)
                .whitespace_nowrap()
                .child(display_name),
        )
}

/// Shared inset card surface inside Update Center (`modal_card_surface` +
/// `surface_hairline(dialog_ground())`, `radius::WELL`, zero outer shadow).
pub(super) fn modal_card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .p(spacing::MD)
        .gap(spacing::SM)
        .rounded(radius::WELL)
        .border_1()
        .border_color(tokens.surface_hairline(tokens.dialog_ground()))
        .bg(tokens.modal_card_surface())
        .shadow_none()
}

/// One cell of a horizontal segmented metric strip.
/// Follows `DA11` + Windows DirectWrite two-weight discipline: headline count
/// uses `TextRole::Section` (20 px) at `NORMAL (400)` weight with tabular figures.
pub(super) fn metric_cell(
    label: SharedString,
    value: usize,
    icon: KubaiIcon,
    accent_color: Tint,
    divider_left: bool,
    cx: &App,
) -> Div {
    let tokens = theme::tokens(cx);
    let value_fg = if value > 0 {
        accent_color
    } else {
        tokens.muted
    };
    let icon_fg = if value > 0 {
        accent_color
    } else {
        tokens.muted
    };
    let mut cell = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(size::UPDATE_METRIC_CELL_MIN_W)
        .gap(spacing::XS)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(spacing::XS)
                .child(Icon::new(icon).size(size::CHECK_GLYPH).text_color(icon_fg))
                .child(
                    div()
                        .text_role(TextRole::Meta)
                        .text_color(tokens.muted)
                        .truncate()
                        .child(label),
                ),
        )
        .child(
            div()
                .text_role(TextRole::Section)
                .regular()
                .text_color(value_fg)
                .child(value.to_string()),
        );
    if divider_left {
        cell = cell
            .pl(spacing::MD)
            .border_l_1()
            .border_color(tokens.divider);
    }
    cell
}

/// Helper that pairs an inline `ui::StatusChip`-like compact tone badge for
/// decision kinds inside the approval list.
pub(super) fn action_badge(label: SharedString, tone: ui::Tone) -> ui::Badge {
    ui::Badge::new(label).tone(tone)
}

#[cfg(test)]
mod tests {
    use super::fallback_agent_name;

    #[test]
    fn fallback_agent_name_formats_slugs_and_preserves_acronyms_and_display_names() {
        assert_eq!(fallback_agent_name("amp"), "Amp");
        assert_eq!(fallback_agent_name("antigravity"), "Antigravity");
        assert_eq!(fallback_agent_name("claude-code"), "Claude Code");
        assert_eq!(fallback_agent_name("kimi-code-cli"), "Kimi Code CLI");
        assert_eq!(fallback_agent_name("trae-cn"), "Trae CN");
        assert_eq!(fallback_agent_name("ob1"), "OB1");
        assert_eq!(fallback_agent_name("Claude Code"), "Claude Code");
        assert_eq!(fallback_agent_name("  "), "");
    }
}
