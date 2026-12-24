//! Real platform brand icons (`assets/platforms/*.{png,svg}`) and the
//! [`PlatformIcon`] component.
//!
//! Fourteen coding and lobster platforms ship real app PNGs extracted from
//! 1.x; the remaining built-in platforms, Universal Agents, Central and the
//! unknown-platform fallback ship monochrome SVGs rendered as alpha masks in
//! GPUI. Every asset is embedded via `include_bytes!` and served through
//! [`crate::ui::AppAssets`].

use std::borrow::Cow;

use gpui::{
    AnyElement, App, ImageSource, IntoElement, ObjectFit, ParentElement as _, Pixels, RenderOnce,
    Resource, SharedString, Styled as _, StyledImage as _, Window,
};

use super::progress::Spinner;
use crate::theme;
use crate::theme::tokens::{radius, size, Tint, Tokens};

/// Embedded asset path for unknown / custom platforms.
pub const FALLBACK_PATH: &str = "platforms/fallback.svg";

/// Encoding of a bundled platform icon asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformAssetKind {
    Png,
    Svg,
}

/// One embedded platform brand asset served by [`crate::ui::AppAssets`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformAsset {
    pub path: &'static str,
    pub kind: PlatformAssetKind,
    pub bytes: &'static [u8],
}

macro_rules! png_asset {
    ($name:literal) => {
        PlatformAsset {
            path: concat!("platforms/", $name, ".png"),
            kind: PlatformAssetKind::Png,
            bytes: include_bytes!(concat!("../../assets/platforms/", $name, ".png")),
        }
    };
}

macro_rules! svg_asset {
    ($name:literal) => {
        PlatformAsset {
            path: concat!("platforms/", $name, ".svg"),
            kind: PlatformAssetKind::Svg,
            bytes: include_bytes!(concat!("../../assets/platforms/", $name, ".svg")),
        }
    };
}

const FALLBACK_ASSET: PlatformAsset = svg_asset!("fallback");

/// Complete manifest of embedded platform brand PNGs and SVGs.
pub const PLATFORM_ASSETS: &[PlatformAsset] = &[
    // 14 real app PNGs (1.x src/assets/*.png).
    png_asset!("autoclaw"),
    png_asset!("codebuddy"),
    png_asset!("codex"),
    png_asset!("cursor"),
    png_asset!("easyclaw"),
    png_asset!("factory-droid"),
    png_asset!("hermes"),
    png_asset!("kiro"),
    png_asset!("openclaw"),
    png_asset!("qclaw"),
    png_asset!("qoder"),
    png_asset!("trae"),
    png_asset!("windsurf"),
    png_asset!("workbuddy"),
    // 23 monochrome brand SVGs (built-in platforms, Universal, Central, fallback).
    svg_asset!("aider"),
    svg_asset!("amp"),
    svg_asset!("antigravity"),
    svg_asset!("augment"),
    svg_asset!("central"),
    svg_asset!("claude-code"),
    svg_asset!("cline"),
    svg_asset!("copilot"),
    svg_asset!("deep-agents"),
    FALLBACK_ASSET,
    svg_asset!("firebender"),
    svg_asset!("gemini-cli"),
    svg_asset!("grok"),
    svg_asset!("junie"),
    svg_asset!("kilocode"),
    svg_asset!("kimi-code-cli"),
    svg_asset!("ob1"),
    svg_asset!("opencode"),
    svg_asset!("qwen"),
    svg_asset!("reasonix"),
    svg_asset!("universal-agents"),
    svg_asset!("warp"),
    svg_asset!("zed"),
];

/// Look up an embedded platform asset by its `AppAssets` path.
pub(crate) fn load_asset(path: &str) -> Option<Cow<'static, [u8]>> {
    PLATFORM_ASSETS
        .iter()
        .find(|asset| asset.path == path)
        .map(|asset| Cow::Borrowed(asset.bytes))
}

/// List embedded platform asset paths matching `prefix`.
pub(crate) fn list_assets(prefix: &str) -> Vec<SharedString> {
    PLATFORM_ASSETS
        .iter()
        .filter(|asset| prefix.is_empty() || asset.path.starts_with(prefix))
        .map(|asset| SharedString::from(asset.path))
        .collect()
}

fn canonical_path(agent_id: &str) -> &'static str {
    match agent_id {
        "autoclaw" => "platforms/autoclaw.png",
        "codebuddy" => "platforms/codebuddy.png",
        "codex" => "platforms/codex.png",
        "cursor" => "platforms/cursor.png",
        "easyclaw" => "platforms/easyclaw.png",
        "factory-droid" => "platforms/factory-droid.png",
        "hermes" => "platforms/hermes.png",
        "kiro" => "platforms/kiro.png",
        "openclaw" => "platforms/openclaw.png",
        "qclaw" => "platforms/qclaw.png",
        "qoder" => "platforms/qoder.png",
        "trae" | "trae-cn" => "platforms/trae.png",
        "windsurf" => "platforms/windsurf.png",
        "workbuddy" => "platforms/workbuddy.png",
        "aider" => "platforms/aider.svg",
        "amp" => "platforms/amp.svg",
        "antigravity" | "antigravity-cli" => "platforms/antigravity.svg",
        "augment" => "platforms/augment.svg",
        "central" => "platforms/central.svg",
        "claude-code" => "platforms/claude-code.svg",
        "cline" => "platforms/cline.svg",
        "copilot" => "platforms/copilot.svg",
        "deep-agents" => "platforms/deep-agents.svg",
        "firebender" => "platforms/firebender.svg",
        "gemini-cli" => "platforms/gemini-cli.svg",
        "grok" => "platforms/grok.svg",
        "junie" => "platforms/junie.svg",
        "kilocode" => "platforms/kilocode.svg",
        "kimi-code-cli" | "kimi-code" => "platforms/kimi-code-cli.svg",
        "ob1" => "platforms/ob1.svg",
        "opencode" => "platforms/opencode.svg",
        "qwen" => "platforms/qwen.svg",
        "reasonix" => "platforms/reasonix.svg",
        "universal-agents" => "platforms/universal-agents.svg",
        "warp" => "platforms/warp.svg",
        "zed" => "platforms/zed.svg",
        _ => FALLBACK_PATH,
    }
}

/// Resolve an agent ID to its embedded brand asset, falling back
/// deterministically to [`FALLBACK_PATH`] for unknown or custom IDs.
pub fn resolve_asset(agent_id: &str) -> &'static PlatformAsset {
    let path = canonical_path(agent_id);
    PLATFORM_ASSETS
        .iter()
        .find(|asset| asset.path == path)
        .unwrap_or(&FALLBACK_ASSET)
}

/// Visual state encoded by [`PlatformIconFrame::Circle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlatformIconState {
    #[default]
    Neutral,
    Installed,
    Uninstalled,
    Locked,
    Busy,
    /// Something else is where the skill would go.
    Occupied,
}

/// Presentation frame of a [`PlatformIcon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlatformIconFrame {
    /// Bare brand mark (sidebar rows, inline strips, headers).
    #[default]
    Plain,
    /// Circular status container around the mark (or spinner when `Busy`).
    Circle(PlatformIconState),
}

/// Renders a real platform brand icon (PNG or monochrome SVG) with optional
/// circular status framing.
#[derive(IntoElement)]
pub struct PlatformIcon {
    agent_id: SharedString,
    size: Pixels,
    circle_size: Option<Pixels>,
    frame: PlatformIconFrame,
    color: Option<Tint>,
}

impl PlatformIcon {
    pub fn new(agent_id: impl Into<SharedString>) -> Self {
        Self {
            agent_id: agent_id.into(),
            size: size::PLATFORM_ICON_MD,
            circle_size: None,
            frame: PlatformIconFrame::Plain,
            color: None,
        }
    }

    /// Size of the inner brand mark (defaults to `size::PLATFORM_ICON_MD`).
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Explicit diameter for [`PlatformIconFrame::Circle`].
    pub fn circle_size(mut self, size: Pixels) -> Self {
        self.circle_size = Some(size);
        self
    }

    pub fn frame(mut self, frame: PlatformIconFrame) -> Self {
        self.frame = frame;
        self
    }

    /// Shorthand for `.frame(PlatformIconFrame::Circle(state))`.
    pub fn circle(self, state: PlatformIconState) -> Self {
        self.frame(PlatformIconFrame::Circle(state))
    }

    /// Override tint for monochrome SVG marks.
    pub fn color(mut self, color: Tint) -> Self {
        self.color = Some(color);
        self
    }

    fn resolved_circle_size(&self) -> Pixels {
        if let Some(diameter) = self.circle_size {
            return diameter;
        }
        if self.size <= size::PLATFORM_ICON_SM {
            size::PLATFORM_CIRCLE_SM
        } else if self.size >= size::PLATFORM_ICON_LG {
            size::PLATFORM_CIRCLE_LG
        } else {
            size::PLATFORM_CIRCLE_MD
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CircleStyle {
    pub bg: Tint,
    pub border: Tint,
    pub dashed: bool,
    pub svg_fg: Tint,
    pub png_dim: f32,
}

pub(crate) fn circle_style(state: PlatformIconState, tokens: &Tokens) -> CircleStyle {
    match state {
        PlatformIconState::Neutral => CircleStyle {
            bg: tokens.tile_surface(tokens.tile_bg),
            border: tokens.border,
            dashed: false,
            svg_fg: tokens.ink,
            png_dim: 1.0,
        },
        PlatformIconState::Installed => CircleStyle {
            bg: tokens.tile_surface(tokens.accent_wash),
            border: tokens.accent,
            dashed: false,
            svg_fg: tokens.accent_text,
            png_dim: 1.0,
        },
        PlatformIconState::Uninstalled => CircleStyle {
            bg: tokens.tile_surface(tokens.hover),
            border: tokens.border,
            dashed: false,
            svg_fg: tokens.muted,
            png_dim: 0.45,
        },
        PlatformIconState::Locked => CircleStyle {
            bg: tokens.tile_surface(tokens.accent_wash),
            border: tokens.accent,
            dashed: true,
            svg_fg: tokens.accent_text,
            png_dim: 1.0,
        },
        PlatformIconState::Busy => CircleStyle {
            bg: tokens.tile_surface(tokens.accent_wash),
            border: tokens.accent,
            dashed: false,
            svg_fg: tokens.accent_text,
            png_dim: 1.0,
        },
        PlatformIconState::Occupied => CircleStyle {
            bg: tokens.tile_surface(tokens.hover),
            border: tokens.border,
            dashed: true,
            svg_fg: tokens.muted,
            png_dim: 0.45,
        },
    }
}

fn render_mark(
    asset: &'static PlatformAsset,
    mark_size: Pixels,
    fg: Tint,
    png_dim: f32,
) -> AnyElement {
    match asset.kind {
        PlatformAssetKind::Png => {
            let mut image = gpui::img(ImageSource::Resource(Resource::Embedded(
                SharedString::from(asset.path),
            )))
            .flex_shrink_0()
            .size(mark_size)
            .rounded(radius::CHECK)
            .object_fit(ObjectFit::Contain);
            if png_dim < 1.0 {
                image = image.opacity(png_dim);
            }
            image.into_any_element()
        }
        PlatformAssetKind::Svg => gpui::svg()
            .path(asset.path)
            .flex_shrink_0()
            .size(mark_size)
            .text_color(fg)
            .into_any_element(),
    }
}

impl RenderOnce for PlatformIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let asset = resolve_asset(&self.agent_id);

        match self.frame {
            PlatformIconFrame::Plain => {
                let fg = self.color.unwrap_or(tokens.ink);
                render_mark(asset, self.size, fg, 1.0)
            }
            PlatformIconFrame::Circle(state) => {
                let diameter = self.resolved_circle_size();
                let style = circle_style(state, &tokens);
                let fg = self.color.unwrap_or(style.svg_fg);
                let inner = if state == PlatformIconState::Busy {
                    Spinner::new().size(self.size).color(fg).into_any_element()
                } else {
                    render_mark(asset, self.size, fg, style.png_dim)
                };
                let mut circle = gpui::div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size(diameter)
                    .rounded(radius::PILL)
                    .bg(style.bg)
                    .border_1()
                    .border_color(style.border);
                if style.dashed {
                    circle = circle.border_dashed();
                }
                circle.child(inner).into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests;
