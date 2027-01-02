//! Skill Audit workbench geometry (SkillPort 2.11, SA-04).
//!
//! All pixel dimensions, breakpoints, table column widths, and skeleton sizes
//! for the Skill Audit page live here so `src/views/skill_audit/` and
//! `src/shell/skill_audit/` contain zero `px(...)` literals (`tests/style_guard.rs`).

use gpui::{px, Pixels};

/// Content width at or above which the table and inspector sit side by side.
/// Reuses `Usage`'s responsive split threshold (`940 px`).
pub const SPLIT_MIN_W: Pixels = px(940.);
/// Inspector share of content width in wide split mode, clamped to `360..=520 px`.
pub const ASIDE_SHARE: f32 = 0.28;
pub const ASIDE_MIN_W: Pixels = px(360.);
pub const ASIDE_MAX_W: Pixels = px(520.);

/// Table header height and sort arrow glyph size.
pub const HEAD_H: Pixels = px(32.);
pub const ARROW: Pixels = px(12.);
/// Minimum rows kept visible in the list card before outer page scroll takes over.
pub const LIST_MIN_ROWS: f32 = 5.;

// Table column text widths at 100% scale (cell horizontal padding is added on top).
/// Leading selection checkbox column width.
pub const CHECK_W: Pixels = px(28.);
/// Minimum width of the filling Skill Name column before spare columns collapse.
pub const SKILL_MIN_W: Pixels = px(188.);
/// Five-state visibility badge/text column.
pub const VISIBILITY_W: Pixels = px(82.);
/// Link / mount / shared / shadowed badge column.
pub const MOUNT_W: Pixels = px(96.);
/// Effective always-on catalog static token estimate column.
pub const CATALOG_W: Pixels = px(92.);
/// Triggered body static token estimate column.
pub const BODY_W: Pixels = px(84.);
/// Directory disk footprint column.
pub const DISK_W: Pixels = px(72.);
/// Elapsed unused days / coverage status column.
pub const UNUSED_W: Pixels = px(72.);
/// Flagged issues count column.
pub const ISSUES_W: Pixels = px(68.);

/// Segmented KPI Strip minimum segment width and loading skeleton metrics.
pub const KPI_SEGMENT_MIN_W: Pixels = px(172.);
pub const KPI_VALUE_SKELETON_W: Pixels = px(96.);
pub const KPI_VALUE_SKELETON_H: Pixels = px(30.);
pub const KPI_SUB_SKELETON_W: Pixels = px(140.);
pub const KPI_SUB_SKELETON_H: Pixels = px(16.);

/// Filter toolbar controls and loading placeholders.
pub const SEARCH_MIN_W: Pixels = px(180.);
pub const SEARCH_MAX_W: Pixels = px(260.);
pub const FILTER_SKELETON_W: Pixels = px(120.);
pub const FILTER_SKELETON_H: Pixels = px(28.);

/// Inspector proportional file-size bars and loading placeholder.
pub const FILE_BAR_H: Pixels = px(6.);
pub const FILE_BAR_MIN_W: Pixels = px(2.);
pub const INSPECTOR_SKELETON_H: Pixels = px(180.);

/// Centered frosted Review & Execute and Archive History dialog dimensions (4px grid).
pub const REVIEW_DIALOG_W: Pixels = px(780.);
pub const REVIEW_DIALOG_H: Pixels = px(680.);
pub const ARCHIVE_DIALOG_W: Pixels = px(760.);
pub const ARCHIVE_DIALOG_H: Pixels = px(600.);
