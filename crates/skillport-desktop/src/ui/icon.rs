//! Icons. Pages name glyphs through `ui::IconName` (the gpui-component set
//! the controls take) or `ui::Glyph` (the full Lucide catalog) and draw them
//! with `ui::Icon`.
//!
//! The app's asset source is [`AppAssets`]: the gpui-component default icons
//! plus the explicit [`SHELL_GLYPHS`] manifest. A `Glyph` outside the manifest
//! renders blank, so every glyph a view uses must be listed there (the test
//! below loads each one).

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use super::platform_icon;

pub use gpui_component::{Icon, IconName};
pub use gpui_kit::assets::IconName as Glyph;

gpui_kit::assets::icon_assets!(
    ShellGlyphs,
    [
        AppWindow,
        ArrowUpRight,
        Blocks,
        Cable,
        ChartColumn,
        ChevronsLeftRight,
        CircleAlert,
        CircleCheck,
        CircleQuestionMark,
        CloudUpload,
        Download,
        FolderSearch,
        Gauge,
        Gem,
        GitBranch,
        House,
        Languages,
        Layers,
        Library,
        PanelsTopLeft,
        Pin,
        ScrollText,
        Server,
        Sparkles,
        Store,
        SunMoon,
        Tag,
        Tags,
        Terminal,
        Type,
    ]
);

/// Glyphs served by [`AppAssets`] on top of the component defaults.
pub const SHELL_GLYPHS: &[Glyph] = &[
    Glyph::AppWindow,
    Glyph::ArrowUpRight,
    Glyph::Blocks,
    Glyph::Cable,
    Glyph::ChartColumn,
    Glyph::ChevronsLeftRight,
    Glyph::CircleAlert,
    Glyph::CircleCheck,
    Glyph::CircleQuestionMark,
    Glyph::CloudUpload,
    Glyph::Download,
    Glyph::FolderSearch,
    Glyph::Gauge,
    Glyph::Gem,
    Glyph::GitBranch,
    Glyph::House,
    Glyph::Languages,
    Glyph::Layers,
    Glyph::Library,
    Glyph::PanelsTopLeft,
    Glyph::Pin,
    Glyph::ScrollText,
    Glyph::Server,
    Glyph::Sparkles,
    Glyph::Store,
    Glyph::SunMoon,
    Glyph::Tag,
    Glyph::Tags,
    Glyph::Terminal,
    Glyph::Type,
];

/// The application asset source: shell glyphs, platform brand icons, then
/// the component defaults.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = ShellGlyphs.load(path)? {
            return Ok(Some(bytes));
        }
        if let Some(bytes) = platform_icon::load_asset(path) {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = ShellGlyphs.list(path)?;
        paths.extend(platform_icon::list_assets(path));
        paths.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use gpui::AssetSource as _;

    use super::{AppAssets, Glyph, IconName, SHELL_GLYPHS};
    use gpui_component::IconNamed as _;

    #[test]
    fn every_manifest_glyph_and_component_icon_loads() {
        for glyph in SHELL_GLYPHS {
            let path = glyph.path();
            assert!(
                matches!(AppAssets.load(&path), Ok(Some(_))),
                "{path} is not served"
            );
        }
        let component = IconName::LayoutDashboard.path();
        assert!(matches!(AppAssets.load(&component), Ok(Some(_))));
        // Outside the manifest and the default bundle: not served.
        assert!(!matches!(
            AppAssets.load(Glyph::Anchor.path().as_ref()),
            Ok(Some(_))
        ));
    }

    #[test]
    fn platform_brand_assets_are_served_by_app_assets() {
        let png = AppAssets
            .load("platforms/cursor.png")
            .expect("load cursor png")
            .expect("cursor png present");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

        let svg = AppAssets
            .load("platforms/claude-code.svg")
            .expect("load claude-code svg")
            .expect("claude-code svg present");
        assert!(std::str::from_utf8(&svg).unwrap().contains("<svg"));

        let listed = AppAssets.list("platforms/").expect("list platforms");
        assert!(listed.iter().any(|p| p.as_ref() == "platforms/cursor.png"));
        assert!(listed
            .iter()
            .any(|p| p.as_ref() == "platforms/claude-code.svg"));
    }
}
