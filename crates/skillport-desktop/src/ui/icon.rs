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

pub use gpui_component::{Icon, IconName};
pub use gpui_kit::assets::IconName as Glyph;

gpui_kit::assets::icon_assets!(
    ShellGlyphs,
    [
        AppWindow,
        Blocks,
        Cable,
        ChartColumn,
        ChevronsLeftRight,
        FolderSearch,
        Gem,
        GitBranch,
        House,
        Languages,
        Layers,
        PanelsTopLeft,
        Pin,
        ScrollText,
        Server,
        Store,
        SunMoon,
        Tag,
        Terminal,
        Type,
    ]
);

/// Glyphs served by [`AppAssets`] on top of the component defaults.
pub const SHELL_GLYPHS: &[Glyph] = &[
    Glyph::AppWindow,
    Glyph::Blocks,
    Glyph::Cable,
    Glyph::ChartColumn,
    Glyph::ChevronsLeftRight,
    Glyph::FolderSearch,
    Glyph::Gem,
    Glyph::GitBranch,
    Glyph::House,
    Glyph::Languages,
    Glyph::Layers,
    Glyph::PanelsTopLeft,
    Glyph::Pin,
    Glyph::ScrollText,
    Glyph::Server,
    Glyph::Store,
    Glyph::SunMoon,
    Glyph::Tag,
    Glyph::Terminal,
    Glyph::Type,
];

/// The application asset source: shell glyphs, then the component defaults.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        match ShellGlyphs.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = ShellGlyphs.list(path)?;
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
}
