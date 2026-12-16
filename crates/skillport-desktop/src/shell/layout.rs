//! Sidebar geometry (`DESIGN.md` "Sidebar" 几何): 232 px by default, 200-320
//! px by drag or arrow keys, a 52 px icon rail when the user collapses it or
//! the window is narrower than 760 px.
//!
//! `Ctrl+B` toggles the persisted `collapsed` preference. In a narrow window
//! the rail is forced, so `Ctrl+B` there only expands it for the moment (a
//! transient override that is not stored and ends when the window widens).

use gpui::{px, Pixels};

use crate::models::settings::{clamp_sidebar_width, SidebarPrefs};
use crate::theme::tokens::size;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarMode {
    Expanded,
    Rail,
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

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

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
        assert_eq!(layout.mode(&expanded, px(759.)), SidebarMode::Rail);
        assert_eq!(layout.mode(&expanded, px(760.)), SidebarMode::Expanded);
        assert_eq!(layout.toggle(&expanded, px(700.)), ToggleOutcome::Transient);
        assert_eq!(layout.mode(&expanded, px(700.)), SidebarMode::Expanded);
        layout.sync_window(px(900.));
        assert_eq!(layout.mode(&expanded, px(700.)), SidebarMode::Rail);
        assert_eq!(
            layout.toggle(&expanded, px(900.)),
            ToggleOutcome::Persist(true)
        );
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
}
