//! Column specification, responsive collapsing, badge labels, and collapsed-cell
//! tooltip composition for the Skill Audit virtualized table (SA-04).

use gpui::{div, Div, Pixels, SharedString, Styled as _};
use skillport_core::services::skill_audit::{
    AuditLinkType, AuditSkillItem, BrokenLinkKind, SkillOwnership,
};

use super::{token_est_label, visibility_label};
use crate::{
    i18n::{keys::skillAudit as k, t, t_with, Key},
    theme::{
        tokens::{skill_audit as geo, spacing},
        typography::{fonts, FontScale},
    },
    ui::Tone,
    views::skill_audit::{
        format::{classify_unused, format_bytes, UnusedDisplay},
        layout, primary_mount_badge, AuditSort, MountBadge,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Col {
    Select,
    Name,
    Visibility,
    Mount,
    Catalog,
    Body,
    Disk,
    Unused,
    Issues,
}

pub(super) struct ColSpec {
    pub(super) id: Col,
    pub(super) tag: &'static str,
    pub(super) title: Key,
    pub(super) width: Pixels,
    pub(super) fills: bool,
    pub(super) end: bool,
    pub(super) sort: Option<AuditSort>,
}

pub(super) const COLUMNS: &[ColSpec] = &[
    ColSpec {
        id: Col::Select,
        tag: "select",
        title: k::staging::selectAll,
        width: geo::CHECK_W,
        fills: false,
        end: false,
        sort: None,
    },
    ColSpec {
        id: Col::Name,
        tag: "name",
        title: k::columns::skill,
        width: geo::SKILL_MIN_W,
        fills: true,
        end: false,
        sort: Some(AuditSort::Name),
    },
    ColSpec {
        id: Col::Visibility,
        tag: "visibility",
        title: k::columns::visibility,
        width: geo::VISIBILITY_W,
        fills: false,
        end: false,
        sort: None,
    },
    ColSpec {
        id: Col::Mount,
        tag: "mount",
        title: k::columns::mount,
        width: geo::MOUNT_W,
        fills: false,
        end: false,
        sort: None,
    },
    ColSpec {
        id: Col::Catalog,
        tag: "catalog",
        title: k::columns::catalog,
        width: geo::CATALOG_W,
        fills: false,
        end: true,
        sort: Some(AuditSort::Catalog),
    },
    ColSpec {
        id: Col::Body,
        tag: "body",
        title: k::columns::body,
        width: geo::BODY_W,
        fills: false,
        end: true,
        sort: Some(AuditSort::Body),
    },
    ColSpec {
        id: Col::Disk,
        tag: "disk",
        title: k::columns::disk,
        width: geo::DISK_W,
        fills: false,
        end: true,
        sort: Some(AuditSort::Disk),
    },
    ColSpec {
        id: Col::Unused,
        tag: "unused",
        title: k::columns::unused,
        width: geo::UNUSED_W,
        fills: false,
        end: true,
        sort: Some(AuditSort::Unused),
    },
    ColSpec {
        id: Col::Issues,
        tag: "issues",
        title: k::columns::issues,
        width: geo::ISSUES_W,
        fills: false,
        end: true,
        sort: None,
    },
];

/// Collapse priority when narrow: preserves `Name`, `Catalog`, and `Disk`.
const SPARE: &[Col] = &[
    Col::Visibility,
    Col::Mount,
    Col::Body,
    Col::Unused,
    Col::Issues,
];

pub(super) fn row_height() -> Pixels {
    layout::row_h(fonts().scale)
}

pub(super) fn fitted_columns(width: Pixels, scale: FontScale) -> Vec<Col> {
    let specs: Vec<(Col, Pixels)> = COLUMNS.iter().map(|c| (c.id, c.width)).collect();
    layout::fit_columns(width, &specs, SPARE, scale)
}

pub(super) fn mount_badge_label(badge: MountBadge) -> SharedString {
    match badge {
        MountBadge::Broken => t(k::mount::broken),
        MountBadge::Unreadable => t(k::mount::unreadable),
        MountBadge::Alias => t(k::mount::alias),
        MountBadge::Shadowed => t(k::mount::shadowed),
        MountBadge::Shared(n) => t_with(k::mount::shared, &[("count", &n.to_string())]),
        MountBadge::Project => t(k::mount::project),
        MountBadge::Symlink => t(k::mount::symlink),
        MountBadge::Copy => t(k::mount::copy),
    }
}

pub(super) fn mount_badge_tone(badge: MountBadge) -> Tone {
    match badge {
        MountBadge::Broken | MountBadge::Unreadable => Tone::Danger,
        MountBadge::Shadowed => Tone::Warning,
        MountBadge::Shared(_) => Tone::Info,
        MountBadge::Alias | MountBadge::Project => Tone::Secondary,
        MountBadge::Symlink | MountBadge::Copy => Tone::Neutral,
    }
}

pub(super) fn unused_label(item: &AuditSkillItem) -> SharedString {
    match classify_unused(item) {
        UnusedDisplay::Days(d) => t_with(k::unused::days, &[("count", &d.to_string())]),
        UnusedDisplay::NeverUsed => t(k::unused::never),
        UnusedDisplay::Unavailable => t(k::unused::unavailable),
        UnusedDisplay::Ambiguous => t(k::unused::ambiguous),
    }
}

pub(super) fn cell_frame(spec: &ColSpec, scale: FontScale) -> Div {
    let base = div()
        .flex()
        .flex_row()
        .items_center()
        .h_full()
        .px(spacing::SM)
        .overflow_hidden()
        .whitespace_nowrap();
    let base = if spec.fills {
        base.flex_1().min_w_0()
    } else {
        base.w(layout::cell_w(spec.width, scale)).flex_shrink_0()
    };
    if spec.end {
        base.justify_end()
    } else {
        base
    }
}

/// Localized non-writable reason for tooltips and accessible names.
pub(super) fn write_block_reason_label(item: &AuditSkillItem) -> SharedString {
    if item.link_type == AuditLinkType::UnreadableEntry
        || item.broken_link_kind == Some(BrokenLinkKind::UnreadableEntry)
    {
        return t(k::writeBlock::unreadableEntry);
    }
    if item.is_project {
        return t(k::writeBlock::projectReadonly);
    }
    if item.ownership == SkillOwnership::ReadOnlyPlugin {
        return t(k::writeBlock::readOnlyPlugin);
    }
    if item.ownership == SkillOwnership::ParentAlias || item.link_type == AuditLinkType::Alias {
        return t(k::writeBlock::parentAlias);
    }
    if item.ownership == SkillOwnership::SkillsCliManaged {
        return t(k::writeBlock::skillsCliManaged);
    }
    if item.has_pending_recovery {
        return t(k::writeBlock::pendingRecovery);
    }
    if let Some(reason) = item.write_block_reason.as_deref() {
        return match reason {
            "read_only_plugin" => t(k::writeBlock::readOnlyPlugin),
            "skills_cli_managed" => t(k::writeBlock::skillsCliManaged),
            "skills_cli_lock_unreadable" => t(k::writeBlock::skillsCliLockUnreadable),
            "parent_alias" => t(k::writeBlock::parentAlias),
            "pending_recovery" => t(k::writeBlock::pendingRecovery),
            "project_readonly" => t(k::writeBlock::projectReadonly),
            "unreadable_entry" => t(k::writeBlock::unreadableEntry),
            other => other.to_owned().into(),
        };
    }
    t(k::writeBlock::unknown)
}

pub(super) fn row_tooltip(item: &AuditSkillItem, shown: &[Col]) -> SharedString {
    let mut lines = vec![format!("{} ({})", item.name, item.agent_label)];
    let mut collapsed = Vec::new();
    for spec in COLUMNS {
        if matches!(spec.id, Col::Select | Col::Name) || shown.contains(&spec.id) {
            continue;
        }
        let title = t(spec.title);
        let val = match spec.id {
            Col::Visibility => visibility_label(item.visibility),
            Col::Mount => mount_badge_label(primary_mount_badge(item)),
            Col::Body => item
                .body_tokens
                .map(token_est_label)
                .unwrap_or_else(|| t(k::unused::unavailable)),
            Col::Unused => unused_label(item),
            Col::Issues => item.issues.len().to_string().into(),
            Col::Select | Col::Name | Col::Catalog | Col::Disk => continue,
        };
        collapsed.push(format!("{title}: {val}"));
    }
    if !collapsed.is_empty() {
        lines.push(collapsed.join(" · "));
    }
    lines.push(format!(
        "{}: {} · {}: {}",
        t(k::columns::catalog),
        token_est_label(item.effective_catalog_tokens),
        t(k::columns::disk),
        format_bytes(item.disk_bytes)
    ));
    lines.join("\n").into()
}
