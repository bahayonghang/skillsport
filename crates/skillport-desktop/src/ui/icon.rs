//! Icons. Pages name glyphs through `ui::KubaiIcon` (the primary Kubai Icons
//! `line` family), `ui::IconName` (the gpui-component set controls take), or
//! transitional `ui::Glyph` (Lucide entries still used by not-yet-migrated
//! pages) and draw them with `ui::Icon`.
//!
//! The app's asset source is [`AppAssets`]: Kubai `line` SVGs, explicit
//! [`SHELL_GLYPHS`] manifest, platform brand assets, and gpui-component
//! defaults. A glyph outside the served sets renders blank.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use super::{kubai_icon, platform_icon};

pub use gpui_component::{Icon, IconName};
pub use gpui_kit::assets::IconName as Glyph;
pub use kubai_icon::{
    kubai_mask_paint, settings_icon, KubaiAsset, KubaiIcon, KubaiVariant, UiGlyph,
    KUBAI_STROKE_WIDTH, SETTINGS_ICONS,
};

macro_rules! define_shell_glyphs {
    ([$($name:ident),+ $(,)?]) => {
        gpui_kit::assets::icon_assets!(ShellGlyphs, [$($name),+]);

        /// Glyphs served by [`AppAssets`] on top of Kubai icons and component defaults.
        pub const SHELL_GLYPHS: &[Glyph] = &[$(Glyph::$name),+];
    };
}

define_shell_glyphs!([
    ArrowUpRight,
    Blocks,
    BrushCleaning,
    CircleAlert,
    CircleArrowUp,
    CircleCheck,
    CircleQuestionMark,
    CloudUpload,
    Download,
    FolderSearch,
    Gauge,
    GitBranch,
    Layers,
    Library,
    Sparkles,
    Store,
    Tags,
    Terminal,
]);

impl From<IconName> for UiGlyph {
    fn from(icon: IconName) -> Self {
        Self::Lucide(Glyph::from(icon))
    }
}

/// Locked semantic Kubai `line` icon map shared across the global sidebar,
/// Central header, and Central Smart views (spec 2.9 / v2.1.0, SK-02).
pub mod semantic_icons {
    use super::KubaiIcon;

    // Central Smart views: strictly unique against fixed global sidebar routes.
    pub const SMART_ALL_SKILLS: KubaiIcon = KubaiIcon::Library;
    pub const SMART_UNCATEGORIZED: KubaiIcon = KubaiIcon::FolderSearch;
    pub const SMART_UPDATES: KubaiIcon = KubaiIcon::CircleArrowUp;
    pub const SMART_AI_REVIEW: KubaiIcon = KubaiIcon::Sparkles;

    /// Fixed Central Smart view icons in display order.
    pub const CENTRAL_SMART_ICONS: [KubaiIcon; 4] = [
        SMART_ALL_SKILLS,
        SMART_UNCATEGORIZED,
        SMART_UPDATES,
        SMART_AI_REVIEW,
    ];

    // Central header and sidebar controls.
    pub const UPDATE_CENTER: KubaiIcon = KubaiIcon::Package;
    pub const CHECK_UPDATES: KubaiIcon = KubaiIcon::CloudDownload;
    pub const PROJECTS_SORT: KubaiIcon = KubaiIcon::ArrowUpDown;
    pub const COLLAPSE_ALL_GROUPS: KubaiIcon = KubaiIcon::ChevronsDownUp;
    pub const EXPAND_ALL_GROUPS: KubaiIcon = KubaiIcon::ChevronsUpDown;
    pub const PIN: KubaiIcon = KubaiIcon::Pin;
    pub const UNPIN: KubaiIcon = KubaiIcon::PinOff;

    /// Every control icon declared in this semantic map.
    pub const CONTROL_ICONS: [KubaiIcon; 7] = [
        UPDATE_CENTER,
        CHECK_UPDATES,
        PROJECTS_SORT,
        COLLAPSE_ALL_GROUPS,
        EXPAND_ALL_GROUPS,
        PIN,
        UNPIN,
    ];
}

/// The application asset source: shell glyphs, platform brand icons, then
/// the component defaults.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = kubai_icon::load_asset(path) {
            return Ok(Some(bytes));
        }
        if path.starts_with("kubai/") {
            return Ok(None);
        }
        if let Some(bytes) = ShellGlyphs.load(path)? {
            return Ok(Some(bytes));
        }
        if let Some(bytes) = platform_icon::load_asset(path) {
            return Ok(Some(bytes));
        }
        match gpui_kit::assets::Assets.load(path) {
            Ok(bytes) => Ok(bytes),
            Err(err) if err.to_string().starts_with("could not find asset at path ") => Ok(None),
            Err(err) => Err(err),
        }
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = kubai_icon::list_assets(path);
        paths.extend(ShellGlyphs.list(path)?);
        paths.extend(platform_icon::list_assets(path));
        paths.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use gpui::{size, AssetSource as _, DevicePixels, SvgRenderer, SvgSize};
    use gpui_component::IconNamed as _;

    use super::{
        semantic_icons, AppAssets, Glyph, IconName, KubaiIcon, KubaiVariant, SETTINGS_ICONS,
        SHELL_GLYPHS,
    };
    use crate::theme::tokens::KUBAI_MASK_LIGHT;

    #[test]
    fn every_manifest_glyph_and_component_icon_loads() {
        for glyph in SHELL_GLYPHS {
            let path = glyph.path();
            assert!(
                matches!(AppAssets.load(&path), Ok(Some(_))),
                "{path} is not served"
            );
        }
        for icon in semantic_icons::CENTRAL_SMART_ICONS
            .into_iter()
            .chain(semantic_icons::CONTROL_ICONS)
        {
            let path = icon.path(KubaiVariant::Outline);
            assert!(
                matches!(AppAssets.load(path), Ok(Some(_))),
                "semantic kubai icon {path} is not served"
            );
        }
        let component = IconName::LayoutDashboard.path();
        assert!(matches!(AppAssets.load(&component), Ok(Some(_))));
        let external_link = IconName::ExternalLink.path();
        assert!(matches!(AppAssets.load(&external_link), Ok(Some(_))));
        // Outside the manifest and the default bundle: not served.
        assert!(!matches!(
            AppAssets.load(Glyph::Anchor.path().as_ref()),
            Ok(Some(_))
        ));
    }

    #[test]
    fn retired_shell_glyphs_are_removed_from_manifest_and_unserved_when_not_default() {
        let retired = [
            Glyph::AppWindow,
            Glyph::ArrowUpDown,
            Glyph::Cable,
            Glyph::ChartColumn,
            Glyph::ChevronsDownUp,
            Glyph::ChevronsLeftRight,
            Glyph::ChevronsUpDown,
            Glyph::CloudDownload,
            Glyph::Gem,
            Glyph::House,
            Glyph::Languages,
            Glyph::PackageCheck,
            Glyph::PanelsTopLeft,
            Glyph::Pin,
            Glyph::PinOff,
            Glyph::ScrollText,
            Glyph::Server,
            Glyph::SunMoon,
            Glyph::Tag,
            Glyph::Type,
        ];
        for glyph in retired {
            assert!(
                !SHELL_GLYPHS.contains(&glyph),
                "retired glyph {glyph:?} must be removed from SHELL_GLYPHS"
            );
            let path = glyph.path();
            let in_defaults = matches!(gpui_kit::assets::Assets.load(path.as_ref()), Ok(Some(_)));
            if !in_defaults {
                assert!(
                    matches!(AppAssets.load(path.as_ref()), Ok(None)),
                    "retired non-default glyph {path} must return Ok(None)"
                );
            }
        }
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

    #[test]
    fn kubai_outline_and_line_duo_paths_load_and_stay_distinct() {
        let mut seen = HashSet::new();
        for &icon in KubaiIcon::ALL {
            for variant in [KubaiVariant::Outline, KubaiVariant::LineDuo] {
                let path = icon.path(variant);
                assert!(seen.insert(path), "duplicate kubai path {path}");
                let bytes = AppAssets
                    .load(path)
                    .expect("load kubai svg")
                    .unwrap_or_else(|| panic!("{path} is not served"));
                let text = std::str::from_utf8(&bytes).expect("utf-8 svg");
                assert!(text.contains("<svg"), "{path} missing <svg>");
            }
        }
        assert!(matches!(
            AppAssets.load("kubai/line/outline/does-not-exist.svg"),
            Ok(None)
        ));
        let listed = AppAssets.list("kubai/line/").expect("list kubai assets");
        assert_eq!(listed.len(), KubaiIcon::ALL.len() * 2);
    }

    #[test]
    fn kubai_icons_rasterize_cleanly_and_line_duo_preserves_alpha_hierarchy() {
        let renderer = SvgRenderer::new(Arc::new(AppAssets));
        let global_sidebar = [
            KubaiIcon::LayoutDashboard,
            KubaiIcon::Blocks,
            KubaiIcon::Layers,
            KubaiIcon::Store,
            KubaiIcon::Terminal,
            KubaiIcon::Gem,
            KubaiIcon::FileText,
            KubaiIcon::ChartColumn,
            KubaiIcon::Stethoscope,
            KubaiIcon::Scroll,
            KubaiIcon::Settings,
        ];

        let mut failures = Vec::new();
        for &icon in KubaiIcon::ALL {
            for variant in [KubaiVariant::Outline, KubaiVariant::LineDuo] {
                let bytes = AppAssets
                    .load(icon.path(variant))
                    .expect("load")
                    .expect("served");
                let parsed = renderer
                    .parse_svg(&bytes)
                    .unwrap_or_else(|e| panic!("parse failed for {icon:?}/{variant:?}: {e}"));
                let svg_text = std::str::from_utf8(&bytes).unwrap();
                let has_light = svg_text.contains(KUBAI_MASK_LIGHT);
                let has_fill = svg_text.contains(crate::theme::tokens::KUBAI_MASK_FILL);
                for dim in [16, 18, 20, 24] {
                    let img = renderer
                        .render_parsed(
                            &parsed,
                            SvgSize::ExactSize(size(DevicePixels(dim), DevicePixels(dim))),
                        )
                        .unwrap_or_else(|e| {
                            panic!("render failed for {icon:?}/{variant:?}@{dim}: {e}")
                        });
                    assert_eq!(img.size(0), size(DevicePixels(dim), DevicePixels(dim)));
                    let pixels = img.as_bytes(0).expect("frame bytes");
                    let max_alpha = pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|bgra| bgra[3])
                        .max()
                        .unwrap_or(0);
                    // At 16-20 px a 1.5/24 optical stroke is 1.0-1.25 px wide, so
                    // centered sub-pixel lines can peak near 128 alpha after AA.
                    let stroke_floor = if dim >= 24 { 235 } else { 120 };
                    if max_alpha < stroke_floor {
                        failures.push(format!(
                            "{icon:?}/{variant:?}@{dim} max_alpha={max_alpha} (<{stroke_floor})"
                        ));
                    }
                    if dim == 24 && variant == KubaiVariant::LineDuo {
                        let outline_bytes = AppAssets
                            .load(icon.path(KubaiVariant::Outline))
                            .expect("load outline")
                            .expect("outline served");
                        let outline_parsed =
                            renderer.parse_svg(&outline_bytes).expect("parse outline");
                        let outline_img = renderer
                            .render_parsed(
                                &outline_parsed,
                                SvgSize::ExactSize(size(DevicePixels(dim), DevicePixels(dim))),
                            )
                            .expect("render outline");
                        let outline_pixels = outline_img.as_bytes(0).expect("outline frame bytes");
                        let soft_light = pixels
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .filter(|bgra| (80..=135).contains(&bgra[3]))
                            .count();
                        let soft_fill = pixels
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .filter(|bgra| (35..=70).contains(&bgra[3]))
                            .count();
                        if has_light || global_sidebar.contains(&icon) {
                            if soft_light == 0 && !(has_fill && soft_fill > 0) {
                                failures.push(format!(
                                    "{icon:?}/LineDuo@24 no soft fill (light={has_light}, fill={has_fill}, soft_light={soft_light}, soft_fill={soft_fill}, max_alpha={max_alpha})"
                                ));
                            }
                            if pixels == outline_pixels {
                                failures.push(format!(
                                    "{icon:?}/LineDuo@24 rasterized identically to Outline"
                                ));
                            }
                        }
                        if has_fill && soft_fill == 0 && soft_light == 0 {
                            failures.push(format!(
                                "{icon:?}/LineDuo@24 missing fill alpha (soft_fill={soft_fill}, soft_light={soft_light})"
                            ));
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "kubai rasterization anomalies:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn settings_and_cross_region_kubai_icons_are_unique() {
        let mut settings_seen = HashSet::new();
        assert_eq!(SETTINGS_ICONS.len(), 14);
        for &(id, icon) in SETTINGS_ICONS {
            assert!(
                settings_seen.insert(icon),
                "duplicate Settings Kubai icon {icon:?} on {id}"
            );
            assert!(matches!(
                AppAssets.load(icon.path(KubaiVariant::Outline)),
                Ok(Some(_))
            ));
        }

        let sidebar_and_smart = [
            KubaiIcon::LayoutDashboard,
            KubaiIcon::Blocks,
            KubaiIcon::Layers,
            KubaiIcon::Store,
            KubaiIcon::Terminal,
            KubaiIcon::Gem,
            KubaiIcon::FileText,
            KubaiIcon::ChartColumn,
            KubaiIcon::Stethoscope,
            KubaiIcon::Scroll,
            KubaiIcon::Settings,
            KubaiIcon::Library,
            KubaiIcon::FolderSearch,
            KubaiIcon::CircleArrowUp,
            KubaiIcon::Sparkles,
        ];
        let unique: HashSet<_> = sidebar_and_smart.into_iter().collect();
        assert_eq!(unique.len(), sidebar_and_smart.len());
    }

    #[test]
    fn detail_and_markdown_kubai_icons_roundtrip_and_load() {
        for icon in [
            KubaiIcon::Download,
            KubaiIcon::LayoutGrid,
            KubaiIcon::Info,
            KubaiIcon::FolderOpen,
            KubaiIcon::Layers,
            KubaiIcon::FolderSearch,
            KubaiIcon::FileText,
            KubaiIcon::Pin,
            KubaiIcon::Copy,
            KubaiIcon::Check,
            KubaiIcon::Lightbulb,
            KubaiIcon::TriangleAlert,
            KubaiIcon::OctagonAlert,
            KubaiIcon::CircleAlert,
        ] {
            for variant in [KubaiVariant::Outline, KubaiVariant::LineDuo] {
                let path = icon.path(variant);
                assert_eq!(KubaiIcon::from_asset_path(path), Some((icon, variant)));
                let bytes = AppAssets
                    .load(path)
                    .expect("load kubai icon")
                    .unwrap_or_else(|| panic!("{path} is not served"));
                let text = std::str::from_utf8(&bytes).expect("utf-8 svg");
                assert!(text.contains("<svg"), "{path} missing <svg>");
            }
        }
    }
}
