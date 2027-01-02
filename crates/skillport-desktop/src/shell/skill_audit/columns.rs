//! Column specification, responsive collapsing, badge labels, and collapsed-cell
//! tooltip composition for the Skill Audit virtualized table (SA-04).

use gpui::{div, Div, Pixels, SharedString, Styled as _};
use skillport_core::services::skill_audit::AuditSkillItem;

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

pub(super) fn row_tooltip(item: &AuditSkillItem, shown: &[Col]) -> SharedString {
    let mut lines = vec![format!("{} ({})", item.name, item.agent_label)];
    let mut collapsed = Vec::new();
    for spec in COLUMNS {
        if spec.id == Col::Name || shown.contains(&spec.id) {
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
            Col::Name | Col::Catalog | Col::Disk => continue,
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
