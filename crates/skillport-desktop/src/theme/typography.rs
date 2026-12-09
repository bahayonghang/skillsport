//! The only module that sets text sizes, weights and font families
//! (DESIGN.md "Typography"; spec D12). Two weights only: 400 and 600.

use gpui::{px, FontWeight, Pixels, SharedString};

pub const UI_FONT_FAMILY: &str = "Segoe UI Variable Text";
pub const DISPLAY_FONT_FAMILY: &str = "Segoe UI Variable Display";
/// The CJK UI face that must win over `Yu Gothic UI` on zh / en-US hosts.
pub const CJK_FONT_FAMILY: &str = "Microsoft YaHei UI";

pub const META: Pixels = px(12.);
pub const BODY: Pixels = px(13.);
pub const TITLE: Pixels = px(15.);
pub const SECTION: Pixels = px(20.);

pub const REGULAR: FontWeight = FontWeight::NORMAL;
pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;

pub fn ui_family() -> SharedString {
    SharedString::new_static(UI_FONT_FAMILY)
}

pub fn display_family() -> SharedString {
    SharedString::new_static(DISPLAY_FONT_FAMILY)
}

#[cfg(test)]
mod tests {
    use super::{REGULAR, SEMIBOLD};
    use gpui::FontWeight;

    #[test]
    fn only_the_two_desktop_weights_are_exposed() {
        assert_eq!(REGULAR, FontWeight(400.0));
        assert_eq!(SEMIBOLD, FontWeight(600.0));
    }
}
