//! Sidebar geometry (`DESIGN.md` "Sidebar" 几何): 232 px by default, 200-320
//! px by drag or arrow keys, a 52 px icon rail when the user collapses it or
//! the window is narrower than 760 px.
//!
//! `Ctrl+B` toggles the persisted `collapsed` preference. In a narrow window
//! the rail is forced, so `Ctrl+B` there only expands it for the moment (a
//! transient override that is not stored and ends when the window widens).

use gpui::{px, Pixels};

use super::route::NavGroup;
use crate::models::settings::{clamp_sidebar_width, SidebarPrefs};
use crate::theme::tokens::{size, spacing};
use crate::theme::typography::TextRole;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarMode {
    Expanded,
    Rail,
}

/// How Zone 2 (fixed primary nav: Library / Sources / Insights) and Zone 3
/// (dynamic workspace context: Platforms / Projects) share vertical space above
/// the anchored Zone 4 (Settings) footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarScrollLayout {
    /// Normal desktop viewports (`>= 720 px` and comfortable intermediate
    /// heights): Zone 2 stays fixed while Zone 3 scrolls independently inside
    /// `flex_1 min_h_0 overflow_y_scroll`.
    SplitZones,
    /// Ultra-short viewports (e.g. `< 600 px`) or high font scales where fixed
    /// Zone 2 leaves insufficient room for Zone 3: Zone 2 and Zone 3 combine
    /// into one scrollable container above the pinned Zone 4 divider so every
    /// entry stays reachable and Settings never clips.
    CombinedScroll,
}

/// Sidebar state the shell owns on top of the stored preferences.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SidebarLayout {
    /// The width while a resize drag is running (stored when it ends).
    pub dragging: Option<u16>,
    /// `Ctrl+B` in a narrow window: show the full sidebar anyway.
    pub narrow_expand: bool,
}

/// What `Ctrl+B` should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleOutcome {
    /// Store this `collapsed` value.
    Persist(bool),
    /// Narrow window: only the transient override changed.
    Transient,
}

pub fn is_narrow(window_width: Pixels) -> bool {
    window_width < size::SIDEBAR_NARROW_WINDOW
}

impl SidebarLayout {
    pub fn mode(&self, prefs: &SidebarPrefs, window_width: Pixels) -> SidebarMode {
        let rail = if is_narrow(window_width) {
            !self.narrow_expand
        } else {
            prefs.collapsed
        };
        if rail {
            SidebarMode::Rail
        } else {
            SidebarMode::Expanded
        }
    }

    /// The sidebar's width in px for this frame.
    pub fn width(&self, prefs: &SidebarPrefs, window_width: Pixels) -> Pixels {
        match self.mode(prefs, window_width) {
            SidebarMode::Rail => size::SIDEBAR_RAIL_W,
            SidebarMode::Expanded => px(f32::from(self.dragging.unwrap_or(prefs.width))),
        }
    }

    pub fn toggle(&mut self, prefs: &SidebarPrefs, window_width: Pixels) -> ToggleOutcome {
        if is_narrow(window_width) {
            self.narrow_expand = !self.narrow_expand;
            ToggleOutcome::Transient
        } else {
            ToggleOutcome::Persist(!prefs.collapsed)
        }
    }

    /// Forget the narrow override once the window is wide again.
    pub fn sync_window(&mut self, window_width: Pixels) {
        if !is_narrow(window_width) {
            self.narrow_expand = false;
        }
    }

    /// A drag moved the right edge to `edge_x` (window coordinates; the
    /// sidebar starts at x = 0).
    pub fn drag_to(&mut self, edge_x: Pixels) {
        self.dragging = Some(clamp_sidebar_width(f32::from(edge_x)));
    }

    /// The drag ended: the width to store, if it changed anything.
    pub fn end_drag(&mut self) -> Option<u16> {
        self.dragging.take()
    }
}

/// One arrow-key step on the resize handle (`-1` narrower, `1` wider).
pub fn stepped_width(current: u16, direction: i8) -> u16 {
    let step = f32::from(size::SIDEBAR_RESIZE_STEP);
    clamp_sidebar_width(f32::from(current) + step * f32::from(direction))
}

/// Decide whether Zone 2 (fixed primary navigation) and Zone 3 (dynamic
/// Platforms / Projects) can split cleanly above the anchored Zone 4 footer,
/// or must fall back to one combined scroll container above Zone 4 so primary
/// destinations stay reachable and `Settings` never clips.
pub fn scroll_layout(
    window_height: Pixels,
    mode: SidebarMode,
    meta_font_size: Pixels,
) -> SidebarScrollLayout {
    let sidebar_h = (window_height - size::TITLE_BAR).max(Pixels::ZERO);
    let zone4_h = size::HAIRLINE + spacing::SM * 2.0 + size::NAV_ROW;
    let available = (sidebar_h - zone4_h).max(Pixels::ZERO);

    let label_h = match mode {
        SidebarMode::Expanded => meta_font_size * TextRole::Meta.line_height() + spacing::XS,
        SidebarMode::Rail => Pixels::ZERO,
    };
    let groups_h = NavGroup::ALL.iter().fold(Pixels::ZERO, |acc, group| {
        let rows = group.routes().len() as f32;
        acc + label_h + size::NAV_ROW * rows + spacing::XS * (rows - 1.0).max(0.0)
    }) + spacing::GROUP_GAP * (NavGroup::ALL.len().saturating_sub(1) as f32);
    let zone2_h = spacing::SM * 2.0 + groups_h;
    // Reserve at least one section header + two rows plus top/bottom padding
    // for Zone 3 before staying split; below that, collapse into combined
    // scrolling so Zone 3 is never squished and Zone 2 never pushes Settings.
    let min_zone3_h = spacing::SM * 2.0 + size::NAV_ROW * 3.0;

    if available >= zone2_h + min_zone3_h {
        SidebarScrollLayout::SplitZones
    } else {
        SidebarScrollLayout::CombinedScroll
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;
    use crate::theme::typography::FontScale;

    fn prefs(collapsed: bool, width: u16) -> SidebarPrefs {
        SidebarPrefs {
            collapsed,
            width,
            ..SidebarPrefs::default()
        }
    }

    #[test]
    fn wide_windows_follow_the_preference() {
        let layout = SidebarLayout::default();
        assert_eq!(
            layout.mode(&prefs(false, 232), px(1200.)),
            SidebarMode::Expanded
        );
        assert_eq!(layout.width(&prefs(false, 300), px(1200.)), px(300.));
        assert_eq!(layout.mode(&prefs(true, 232), px(1200.)), SidebarMode::Rail);
        assert_eq!(layout.width(&prefs(true, 300), px(1200.)), px(52.));
    }

    #[test]
    fn narrow_windows_force_the_rail_until_ctrl_b() {
        let mut layout = SidebarLayout::default();
        let expanded = prefs(false, 232);
        assert!(is_narrow(px(759.)));
        assert!(!is_narrow(px(760.)));
        assert!(!is_narrow(px(761.)));
        assert_eq!(layout.mode(&expanded, px(759.)), SidebarMode::Rail);
        assert_eq!(layout.mode(&expanded, px(760.)), SidebarMode::Expanded);
        assert_eq!(layout.mode(&expanded, px(761.)), SidebarMode::Expanded);
        assert_eq!(layout.toggle(&expanded, px(759.)), ToggleOutcome::Transient);
        assert_eq!(layout.mode(&expanded, px(759.)), SidebarMode::Expanded);
        layout.sync_window(px(760.));
        assert_eq!(layout.mode(&expanded, px(759.)), SidebarMode::Rail);
        assert_eq!(
            layout.toggle(&expanded, px(760.)),
            ToggleOutcome::Persist(true)
        );
    }

    #[test]
    fn transient_narrow_expand_does_not_pollute_persisted_collapsed_preference() {
        let mut layout = SidebarLayout::default();
        let collapsed = prefs(true, 232);
        assert_eq!(layout.mode(&collapsed, px(759.)), SidebarMode::Rail);
        assert_eq!(
            layout.toggle(&collapsed, px(759.)),
            ToggleOutcome::Transient
        );
        assert_eq!(layout.mode(&collapsed, px(759.)), SidebarMode::Expanded);
        layout.sync_window(px(760.));
        assert_eq!(layout.mode(&collapsed, px(760.)), SidebarMode::Rail);
        assert_eq!(layout.mode(&collapsed, px(761.)), SidebarMode::Rail);
        assert_eq!(layout.mode(&collapsed, px(759.)), SidebarMode::Rail);
    }

    #[test]
    fn drags_and_keys_clamp_to_200_320() {
        let mut layout = SidebarLayout::default();
        layout.drag_to(px(150.));
        assert_eq!(layout.width(&prefs(false, 232), px(1200.)), px(200.));
        layout.drag_to(px(277.4));
        assert_eq!(layout.end_drag(), Some(277));
        assert_eq!(layout.end_drag(), None);
        assert_eq!(stepped_width(232, 1), 240);
        assert_eq!(stepped_width(316, 1), 320);
        assert_eq!(stepped_width(204, -1), 200);
    }

    #[test]
    fn scroll_layout_splits_on_desktop_and_falls_back_on_short_or_scaled_viewports() {
        let meta_100 = TextRole::Meta.size_at(FontScale::DEFAULT);
        let meta_150 = TextRole::Meta.size_at(FontScale::MAX);
        assert_eq!(
            scroll_layout(px(720.), SidebarMode::Expanded, meta_100),
            SidebarScrollLayout::SplitZones
        );
        assert_eq!(
            scroll_layout(px(720.), SidebarMode::Expanded, meta_150),
            SidebarScrollLayout::SplitZones
        );
        assert_eq!(
            scroll_layout(px(720.), SidebarMode::Rail, meta_150),
            SidebarScrollLayout::SplitZones
        );
        // 1280x800 @ 125% DPI (640 logical px): split at 100%, combined at 150%.
        assert_eq!(
            scroll_layout(px(640.), SidebarMode::Expanded, meta_100),
            SidebarScrollLayout::SplitZones
        );
        assert_eq!(
            scroll_layout(px(640.), SidebarMode::Expanded, meta_150),
            SidebarScrollLayout::CombinedScroll
        );
        // Ultra-short viewports (< 600 px and minimum 480 px) fall back cleanly.
        assert_eq!(
            scroll_layout(px(599.), SidebarMode::Expanded, meta_100),
            SidebarScrollLayout::CombinedScroll
        );
        assert_eq!(
            scroll_layout(size::WINDOW_MIN_H, SidebarMode::Expanded, meta_100),
            SidebarScrollLayout::CombinedScroll
        );
        assert_eq!(
            scroll_layout(size::WINDOW_MIN_H, SidebarMode::Rail, meta_100),
            SidebarScrollLayout::CombinedScroll
        );
    }
}
