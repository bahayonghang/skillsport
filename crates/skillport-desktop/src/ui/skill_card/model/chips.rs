//! Pure chip, badge and repository-color projection rules shared by [`CardModel`].

use gpui::SharedString;

use super::{CardGlyph, Chip, Dots, Stat, MAX_DOTS};
use crate::i18n::{catalog, keys, Language};
use crate::ui::skill_card::scenario::{
    InstallOrigin, LifetimeUsage, LinkType, LinkedProject, Placement, PlacementState, PlatformCard,
    SourceKind, UpdateState, UpdateStatus,
};
use crate::ui::Tone;

/// Deterministic repository color bucket (`0..4`: accent, secondary, info,
/// warning) from `name`; unknown/unassigned repositories use bucket `4` (muted).
pub fn repo_color_index(name: &str) -> usize {
    let mut hash: u32 = 2_166_136_261;
    for byte in name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash as usize) % 4
}

/// Reserved `Tokens::repo_dot_color` bucket for unknown / unassigned sources (`muted`).
pub const UNKNOWN_REPO_COLOR: usize = 4;

pub fn install_dots(count: usize) -> Dots {
    match count {
        0 => Dots::None,
        n if n <= MAX_DOTS => Dots::Dots(n),
        n => Dots::Count(n),
    }
}

/// Status chip for a Central update state (`DESIGN.md` "状态与徽章": updatable
/// and remote changes amber, failure rose). `None` when up to date or never
/// checked.
pub fn update_chip(update: &UpdateState, language: Language) -> Option<Chip> {
    let tr = |key| catalog().t(language, key);
    let (tone, key, icon) = match update.status {
        UpdateStatus::UpToDate | UpdateStatus::NotChecked => return None,
        UpdateStatus::UpdateAvailable => (
            Tone::Warning,
            keys::central::updateStatus::update_available,
            CardGlyph::ArrowDown,
        ),
        UpdateStatus::RemoteMissing => (
            Tone::Warning,
            keys::central::updateStatus::remote_missing,
            CardGlyph::TriangleAlert,
        ),
        UpdateStatus::Error => (
            Tone::Danger,
            keys::central::updateStatus::error,
            CardGlyph::CircleX,
        ),
        UpdateStatus::Checking => (
            Tone::Info,
            keys::central::updateStatus::checking,
            CardGlyph::Info,
        ),
        UpdateStatus::Unsupported => (
            Tone::Neutral,
            keys::central::updateStatus::unsupported,
            CardGlyph::Info,
        ),
        UpdateStatus::Cancelled => (
            Tone::Neutral,
            keys::central::updateStatus::cancelled,
            CardGlyph::Info,
        ),
    };
    let chip = Chip::new(tone, tr(key), Some(icon));
    Some(match &update.error {
        Some(error) => chip.tooltip(error.clone()),
        None => chip,
    })
}

/// The install origin of a platform row: the backend's `install_origin` when
/// present, else symlink -> Central, anything else -> standalone
/// (`platform-origin-classification.md`; a Skills CLI junction is not Central).
pub fn platform_origin(origin: Option<InstallOrigin>, link_type: LinkType) -> InstallOrigin {
    origin.unwrap_or(match link_type {
        LinkType::Symlink => InstallOrigin::Central,
        LinkType::Copy | LinkType::Native => InstallOrigin::Standalone,
    })
}

/// Source chip of a platform row. A plugin source replaces the origin and the
/// read-only chip (1.x merges them into one chip).
pub fn platform_source_chip(card: &PlatformCard, language: Language) -> Chip {
    let tr = |key| catalog().t(language, key);
    if card.source_kind == SourceKind::Plugin {
        let label = tr(keys::platform::originPlugin);
        let tooltip = format!("{label} · {}", tr(keys::platform::readOnly));
        return Chip::new(Tone::Info, label, Some(CardGlyph::Plugin)).tooltip(tooltip);
    }
    let link = match card.link_type {
        LinkType::Symlink => keys::platform::sourceSymlinkLabel,
        LinkType::Copy | LinkType::Native => keys::platform::sourceCopyLabel,
    };
    let (tone, key, icon) = match platform_origin(card.install_origin, card.link_type) {
        InstallOrigin::Central => (
            Tone::Info,
            keys::platform::sourceCentral,
            CardGlyph::Central,
        ),
        InstallOrigin::SkillsCli => (
            Tone::Secondary,
            keys::platform::sourceSkillsCli,
            CardGlyph::SkillsCli,
        ),
        InstallOrigin::Standalone => (
            Tone::Neutral,
            keys::platform::sourceStandalone,
            CardGlyph::FolderOpen,
        ),
    };
    let label = tr(key);
    let tooltip = format!("{label} · {}", tr(link));
    Chip::new(tone, label, Some(icon)).tooltip(tooltip)
}

/// "N× · 30d" and what it covers.
fn recent_calls(calls: u32, language: Language) -> (String, SharedString) {
    let count = calls.to_string();
    let c = catalog();
    let label = format!(
        "{} · {}",
        c.t_with(
            language,
            keys::skillUsage::badge::countShort,
            &[("count", &count)]
        ),
        recent_period(language),
    );
    let tooltip = c.t_with(
        language,
        keys::skillUsage::badge::tooltip,
        &[("count", &count), ("days", "30")],
    );
    (label, tooltip)
}

fn recent_period(language: Language) -> SharedString {
    catalog().t_with(
        language,
        keys::skillUsage::badge::periodShort,
        &[("days", "30")],
    )
}

/// "N× · 30d" usage chip; `None` for 0 or unknown.
pub fn usage_chip(calls: Option<u32>, language: Language) -> Option<Chip> {
    let calls = calls.filter(|calls| *calls > 0)?;
    let (label, tooltip) = recent_calls(calls, language);
    Some(Chip::new(Tone::Neutral, label, None).tooltip(tooltip))
}

/// Loaded calls of the last 30 days: "N× · 30d", or a dash without any.
pub fn recent_stat(calls: u32, language: Language) -> Stat {
    if calls > 0 {
        let (label, tooltip) = recent_calls(calls, language);
        return Stat {
            label: label.into(),
            tooltip,
            recorded: true,
        };
    }
    Stat {
        label: format!("— · {}", recent_period(language)).into(),
        tooltip: catalog().t_with(
            language,
            keys::skillUsage::badge::tooltipNone,
            &[("days", "30")],
        ),
        recorded: false,
    }
}

/// Loaded all-time rank: `#N · count`, or "No record" when the rank is
/// missing or below 1.
pub fn rank_stat(usage: LifetimeUsage, language: Language) -> Stat {
    let c = catalog();
    match usage.rank.filter(|rank| *rank >= 1) {
        Some(rank) => {
            let (rank, count) = (rank.to_string(), usage.count.to_string());
            let args = [("rank", rank.as_str()), ("count", count.as_str())];
            Stat {
                label: format!("#{rank} · {count}").into(),
                tooltip: c.t_with(language, keys::platform::usageRank::tooltip, &args),
                recorded: true,
            }
        }
        None => Stat {
            label: c.t(language, keys::platform::usageRank::noRecord),
            tooltip: c.t(language, keys::platform::usageRank::tooltipNoRecord),
            recorded: false,
        },
    }
}

/// Projects without duplicate ids, in order.
pub fn unique_projects(projects: &[LinkedProject]) -> Vec<&LinkedProject> {
    let mut seen = std::collections::HashSet::new();
    projects
        .iter()
        .filter(|project| seen.insert(project.project_id.clone()))
        .collect()
}

/// The last path segment (either separator), or `None` for a path of only
/// separators.
pub fn path_basename(path: &str) -> Option<&str> {
    path.split(['/', '\\']).rfind(|segment| !segment.is_empty())
}

/// Linked-project chips: the basename (generic "Project" when empty), the
/// full path as the tooltip.
pub fn project_chips(projects: &[LinkedProject], language: Language) -> Vec<Chip> {
    let fallback = catalog().t(language, keys::central::linkedProjectFallback);
    unique_projects(projects)
        .into_iter()
        .map(|project| {
            let name = path_basename(&project.path)
                .map(|name| SharedString::from(name.to_string()))
                .unwrap_or_else(|| fallback.clone());
            Chip::new(Tone::Neutral, name, Some(CardGlyph::Folder)).tooltip(project.path.clone())
        })
        .collect()
}

/// Skills CLI status when no placement is a managed link: the most severe
/// placement state (1.x `denseRowStatus`); "Not linked" when there are none.
pub fn placement_status(placements: &[Placement]) -> Option<PlacementState> {
    use PlacementState::*;
    if placements.iter().any(|p| p.state == ManagedLink) {
        return None;
    }
    if !placements.is_empty() && placements.iter().all(|p| p.state == Unavailable) {
        return Some(Unavailable);
    }
    let mut status = None;
    for placement in placements {
        match placement.state {
            Conflict => return Some(Conflict),
            DirectCopy => status = Some(DirectCopy),
            Missing if matches!(status, None | Some(Unavailable)) => status = Some(Missing),
            Unavailable if status.is_none() => status = Some(Unavailable),
            _ => {}
        }
    }
    Some(status.unwrap_or(Missing))
}

pub(super) fn placement_chip(state: PlacementState, language: Language) -> Chip {
    let (tone, key, icon) = match state {
        PlacementState::DirectCopy => (
            Tone::Warning,
            keys::skillsCli::placement::copy,
            CardGlyph::TriangleAlert,
        ),
        PlacementState::Conflict => (
            Tone::Danger,
            keys::skillsCli::placement::conflict,
            CardGlyph::CircleX,
        ),
        PlacementState::Unavailable => (
            Tone::Warning,
            keys::skillsCli::placement::unavailable,
            CardGlyph::TriangleAlert,
        ),
        PlacementState::Missing | PlacementState::ManagedLink => (
            Tone::Info,
            keys::skillsCli::placement::missing,
            CardGlyph::Info,
        ),
    };
    Chip::new(tone, catalog().t(language, key), Some(icon))
}
