use std::collections::BTreeSet;
use std::sync::Arc;

use gpui::{
    AppContext as _, AssetSource as _, Context, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, SvgRenderer, TestAppContext, Window,
};

use super::{
    circle_style, resolve_asset, PlatformAssetKind, PlatformIcon, PlatformIconFrame,
    PlatformIconState, FALLBACK_PATH, PLATFORM_ASSETS,
};
use crate::platform::material::Backdrop;
use crate::theme::{
    self,
    tokens::{size, Mode, Tokens},
};
use crate::ui::AppAssets;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[test]
fn every_bundled_platform_asset_loads_and_decodes_cleanly() {
    let mut seen = BTreeSet::new();
    let svg_renderer = SvgRenderer::new(Arc::new(AppAssets));
    let listed = AppAssets.list("platforms/").expect("list platform assets");

    for asset in PLATFORM_ASSETS {
        assert!(seen.insert(asset.path), "duplicate asset {}", asset.path);
        assert!(
            listed.iter().any(|p| p.as_ref() == asset.path),
            "{} missing from AppAssets::list",
            asset.path
        );

        let loaded = AppAssets
            .load(asset.path)
            .unwrap_or_else(|e| panic!("load {}: {e}", asset.path))
            .unwrap_or_else(|| panic!("{} returned None", asset.path));
        assert_eq!(loaded.as_ref(), asset.bytes);

        match asset.kind {
            PlatformAssetKind::Png => {
                assert!(
                    loaded.len() >= 24 && &loaded[..8] == PNG_MAGIC,
                    "{} has invalid PNG magic",
                    asset.path
                );
                let decoded = Image::from_bytes(ImageFormat::Png, loaded.into_owned())
                    .to_image_data(svg_renderer.clone())
                    .unwrap_or_else(|e| panic!("decode PNG {}: {e}", asset.path));
                let dims = decoded.size(0);
                assert!(
                    dims.width.0 > 0 && dims.height.0 > 0,
                    "{} decoded to zero size",
                    asset.path
                );
            }
            PlatformAssetKind::Svg => {
                let text = std::str::from_utf8(&loaded)
                    .unwrap_or_else(|e| panic!("{} invalid UTF-8: {e}", asset.path));
                assert!(text.contains("<svg"), "{} missing <svg", asset.path);
                assert!(text.contains("</svg>"), "{} missing </svg>", asset.path);
                assert!(text.contains("viewBox="), "{} missing viewBox", asset.path);
                assert!(
                    !text.contains("<style") && !text.contains("<filter"),
                    "{} contains unsupported style/filter markup",
                    asset.path
                );
                let rendered = Image::from_bytes(ImageFormat::Svg, loaded.into_owned())
                    .to_image_data(svg_renderer.clone())
                    .unwrap_or_else(|e| panic!("render SVG {}: {e}", asset.path));
                let dims = rendered.size(0);
                assert!(
                    dims.width.0 > 0 && dims.height.0 > 0,
                    "{} rasterized to zero size",
                    asset.path
                );
            }
        }
    }
}

#[test]
fn every_builtin_agent_and_universal_resolves_to_a_real_brand_asset() {
    let agents = skillport_core::db::builtin_agents();
    assert!(!agents.is_empty());

    for agent in &agents {
        let asset = resolve_asset(&agent.id);
        assert_ne!(
            asset.path, FALLBACK_PATH,
            "builtin agent '{}' fell back to fallback.svg",
            agent.id
        );
        assert!(
            matches!(AppAssets.load(asset.path), Ok(Some(_))),
            "resolved asset {} for '{}' not served by AppAssets",
            asset.path,
            agent.id
        );
    }

    // trae-cn shares the trae PNG.
    assert_eq!(resolve_asset("trae-cn").path, "platforms/trae.png");
    assert_eq!(resolve_asset("trae-cn").kind, PlatformAssetKind::Png);

    // universal-agents resolves to its dedicated monochrome globe SVG.
    let universal = resolve_asset("universal-agents");
    assert_eq!(universal.path, "platforms/universal-agents.svg");
    assert_eq!(universal.kind, PlatformAssetKind::Svg);
}

#[test]
fn unknown_or_custom_platform_ids_use_deterministic_fallback_svg() {
    for unknown in ["", "custom-agent", "my-company-ide", "unknown-123"] {
        let asset = resolve_asset(unknown);
        assert_eq!(asset.path, FALLBACK_PATH, "{unknown}");
        assert_eq!(asset.kind, PlatformAssetKind::Svg);
        assert!(matches!(AppAssets.load(asset.path), Ok(Some(_))));
    }
}

#[test]
fn locked_circle_uses_dashed_accent_border_and_opaque_chain_stays_solid() {
    for tokens in [
        Tokens::light(),
        Tokens::dark(),
        Tokens::light().opaque(),
        Tokens::dark().opaque(),
    ] {
        let locked = circle_style(PlatformIconState::Locked, &tokens);
        assert!(locked.dashed, "Locked state must render a dashed border");
        assert_eq!(locked.border, tokens.accent);
        assert_eq!(locked.bg, tokens.tile_surface(tokens.accent_wash));
        assert_eq!(locked.svg_fg, tokens.accent_text);
        assert_eq!(locked.png_dim, 1.0);

        let occupied = circle_style(PlatformIconState::Occupied, &tokens);
        assert!(occupied.dashed, "Occupied is no plain uninstalled circle");
        assert_eq!(occupied.border, tokens.border);

        for state in [
            PlatformIconState::Neutral,
            PlatformIconState::Installed,
            PlatformIconState::Uninstalled,
            PlatformIconState::Busy,
        ] {
            assert!(
                !circle_style(state, &tokens).dashed,
                "{state:?} must not use a dashed border"
            );
        }

        if tokens.card_bg.is_opaque() {
            for state in [
                PlatformIconState::Neutral,
                PlatformIconState::Installed,
                PlatformIconState::Uninstalled,
                PlatformIconState::Locked,
                PlatformIconState::Busy,
                PlatformIconState::Occupied,
            ] {
                let style = circle_style(state, &tokens);
                assert!(style.bg.is_opaque(), "{state:?} bg must be opaque");
                assert!(style.border.is_opaque(), "{state:?} border must be opaque");
                assert!(style.svg_fg.is_opaque(), "{state:?} svg_fg must be opaque");
            }
        }
    }
}

struct IconShowcase;

impl Render for IconShowcase {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .flex()
            .flex_row()
            .child(
                gpui::div()
                    .debug_selector(|| "icon-png-plain".into())
                    .child(PlatformIcon::new("cursor").size(size::NAV_ICON)),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "icon-svg-plain".into())
                    .child(PlatformIcon::new("claude-code").size(size::NAV_ICON)),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "icon-fallback-plain".into())
                    .child(PlatformIcon::new("custom-unknown").size(size::NAV_ICON)),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "icon-circle-installed".into())
                    .child(PlatformIcon::new("trae-cn").circle(PlatformIconState::Installed)),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "icon-circle-uninstalled".into())
                    .child(PlatformIcon::new("opencode").circle(PlatformIconState::Uninstalled)),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "icon-circle-locked".into())
                    .child(
                        PlatformIcon::new("universal-agents")
                            .frame(PlatformIconFrame::Circle(PlatformIconState::Locked)),
                    ),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "icon-circle-busy".into())
                    .child(PlatformIcon::new("kiro").circle(PlatformIconState::Busy)),
            )
    }
}

#[gpui::test]
fn platform_icon_renders_png_svg_fallback_and_circle_states(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Opaque, Mode::Light, cx);
    });
    let (_, vcx) = cx.add_window_view(|window, cx| {
        let inner = cx.new(|_| IconShowcase);
        gpui_base::Root::new(inner, window, cx)
    });
    vcx.update(|window, cx| window.draw(cx).clear(cx));

    for selector in [
        "icon-png-plain",
        "icon-svg-plain",
        "icon-fallback-plain",
        "icon-circle-installed",
        "icon-circle-uninstalled",
        "icon-circle-locked",
        "icon-circle-busy",
    ] {
        let bounds = vcx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} was not rendered"));
        assert!(
            f32::from(bounds.size.width) > 0.0 && f32::from(bounds.size.height) > 0.0,
            "{selector} rendered empty bounds: {:?}",
            bounds.size
        );
    }
}
