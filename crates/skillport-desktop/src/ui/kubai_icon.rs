//! Kubai Icons (`kubai-icons = "=0.39.0"`, MIT) `line` family adapter.
//!
//! Renders only the explicitly registered icon functions at the `1.5` optical
//! stroke width (never references `kubai_icons::line::ALL` so dead code stays
//! pruned). Colour encodings come exclusively from `theme::tokens::KUBAI_MASK_*`
//! so GPUI's `svg()` alpha-mask pipeline keeps both the 100% alpha primary
//! stroke (WCAG 2.2 AA foreground) and the 42% alpha decorative `LineDuo` fill
//! without leaking hex literals into `src/ui/` (`style_guard` `color-literal`).

use std::borrow::Cow;
use std::sync::OnceLock;

use gpui::SharedString;
use gpui_component::IconNamed;
use kubai_icons::line::{self, Variant};
use kubai_icons::Paint;

use super::icon::Glyph;
use crate::theme::tokens::{KUBAI_MASK_BADGE, KUBAI_MASK_FILL, KUBAI_MASK_INK, KUBAI_MASK_LIGHT};

/// Optical stroke width locked across the desktop shell and Settings.
pub const KUBAI_STROKE_WIDTH: f64 = 1.5;

/// Supported static Kubai `line` variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KubaiVariant {
    Outline,
    LineDuo,
}

impl KubaiVariant {
    fn to_kubai(self) -> Variant {
        match self {
            Self::Outline => Variant::Outline,
            Self::LineDuo => Variant::LineDuo,
        }
    }
}

/// Alpha-mask `Paint` referencing centralized `theme::tokens` constants.
/// `ids` stays empty because GPUI rasterizes each SVG path standalone.
pub fn kubai_mask_paint() -> Paint {
    Paint {
        ink: KUBAI_MASK_INK.to_string(),
        light: KUBAI_MASK_LIGHT.to_string(),
        fill: KUBAI_MASK_FILL.to_string(),
        badge: KUBAI_MASK_BADGE.to_string(),
        ids: String::new(),
    }
}

macro_rules! define_kubai_icons {
    ($( $variant:ident => ($slug:literal, $func:path) ),+ $(,)?) => {
        /// Explicitly registered Kubai `line` icons used by SkillPort (spec 2.9 / v2.1.0+).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum KubaiIcon {
            $( $variant, )+
        }

        impl KubaiIcon {
            /// Every registered Kubai icon in deterministic declaration order.
            pub const ALL: &'static [Self] = &[
                $( Self::$variant, )+
            ];

            /// Stable kebab-case slug used inside `AppAssets` paths.
            pub const fn slug(self) -> &'static str {
                match self {
                    $( Self::$variant => $slug, )+
                }
            }

            /// Deterministic `AppAssets` path for `variant`.
            pub const fn path(self, variant: KubaiVariant) -> &'static str {
                match (self, variant) {
                    $(
                        (Self::$variant, KubaiVariant::Outline) => concat!("kubai/line/outline/", $slug, ".svg"),
                        (Self::$variant, KubaiVariant::LineDuo) => concat!("kubai/line/line-duo/", $slug, ".svg"),
                    )+
                }
            }

            /// Render the icon's standalone SVG markup for `variant`.
            pub fn render_svg(self, variant: KubaiVariant) -> String {
                let icon = match self {
                    $( Self::$variant => $func(), )+
                };
                let paint = kubai_mask_paint();
                let svg = icon.look(variant.to_kubai(), KUBAI_STROKE_WIDTH).svg(&paint);
                if variant == KubaiVariant::LineDuo
                    && !svg.contains(KUBAI_MASK_LIGHT)
                    && !svg.contains(KUBAI_MASK_FILL)
                {
                    let tint = icon
                        .look(Variant::SolidTint, KUBAI_STROKE_WIDTH)
                        .svg(&paint);
                    if tint.contains(KUBAI_MASK_FILL) || tint.contains(KUBAI_MASK_LIGHT) {
                        return tint;
                    }
                }
                svg
            }

            /// Pair this icon with an explicit variant for `Icon::new(...)`.
            pub const fn asset(self, variant: KubaiVariant) -> KubaiAsset {
                KubaiAsset { icon: self, variant }
            }

            /// Shorthand for the `LineDuo` variant (selected global nav rows).
            pub const fn duo(self) -> KubaiAsset {
                self.asset(KubaiVariant::LineDuo)
            }

            /// Resolve an `AppAssets` path back to `(icon, variant)`.
            pub fn from_asset_path(path: &str) -> Option<(Self, KubaiVariant)> {
                let (variant, rest) = if let Some(r) = path.strip_prefix("kubai/line/outline/") {
                    (KubaiVariant::Outline, r)
                } else {
                    let r = path.strip_prefix("kubai/line/line-duo/")?;
                    (KubaiVariant::LineDuo, r)
                };
                let slug = rest.strip_suffix(".svg")?;
                let icon = match slug {
                    $( $slug => Self::$variant, )+
                    _ => return None,
                };
                Some((icon, variant))
            }
        }
    };
}

define_kubai_icons! {
    // Global sidebar fixed entries (11)
    LayoutDashboard => ("layout-dashboard", line::layout_dashboard),
    Blocks => ("blocks", line::blocks),
    Layers => ("layers", line::layers),
    Store => ("store", line::store),
    Terminal => ("terminal", line::terminal),
    Gem => ("gem", line::gem),
    FileText => ("file-text", line::file_text),
    ChartColumn => ("chart-column", line::chart_column_increasing),
    Stethoscope => ("stethoscope", line::stethoscope),
    Scroll => ("scroll", line::scroll),
    Settings => ("settings", line::settings),
    // Central Smart views (4)
    Library => ("library", line::library),
    FolderSearch => ("folder-search", line::folder_search),
    CircleArrowUp => ("circle-arrow-up", line::circle_arrow_up),
    Sparkles => ("sparkles", line::sparkles),
    // Shell, sidebar, ballast, title bar, and facet controls (19)
    Package => ("package", line::package),
    CloudDownload => ("cloud-download", line::cloud_download),
    ArrowUpDown => ("arrow-up-down", line::arrow_up_down),
    ChevronsDownUp => ("chevrons-down-up", line::chevrons_down_up),
    ChevronsUpDown => ("chevrons-up-down", line::chevrons_up_down),
    Pin => ("pin", line::pin),
    PinOff => ("pin-off", line::pin_off),
    MoreHorizontal => ("more-horizontal", line::more_horizontal),
    PanelLeftClose => ("panel-left-close", line::panel_left_close),
    PanelLeftOpen => ("panel-left-open", line::panel_left_open),
    Search => ("search", line::search),
    Bell => ("bell", line::bell),
    ArrowUp => ("arrow-up", line::arrow_up),
    Sun => ("sun", line::sun),
    Moon => ("moon", line::moon),
    Download => ("download", line::download),
    CircleAlert => ("circle-alert", line::circle_alert),
    PanelsTopLeft => ("panels-top-left", line::panels_top_left),
    Tag => ("tag", line::tag),
    // Settings 14 fixed cards, expanders, and section headers (unique per entry)
    SunMoon => ("sun-moon", line::sun_moon),
    Languages => ("languages", line::languages),
    TextSize => ("text-size", line::text_size),
    AppWindow => ("app-window", line::app_window),
    Type => ("type", line::type_),
    Info => ("info", line::info),
    GitBranch => ("git-branch", line::git_branch),
    FolderOpen => ("folder-open", line::folder_open),
    LayoutGrid => ("layout-grid", line::layout_grid),
    Wrench => ("wrench", line::wrench),
    Eye => ("eye", line::eye),
    Cable => ("cable", line::cable),
    KeyRound => ("key-round", line::key_round),
    Bot => ("bot", line::bot),
    // Markdown code block actions and GitHub Alerts (SkillPort 2.10)
    Copy => ("copy", line::copy),
    Check => ("check", line::check),
    Lightbulb => ("lightbulb", line::lightbulb),
    TriangleAlert => ("triangle-alert", line::triangle_alert),
    OctagonAlert => ("octagon-alert", line::octagon_alert),
    // Update Center semantic action & status glyphs
    Trash => ("trash", line::trash),
    BrushCleaning => ("brush-cleaning", line::brush_cleaning),
    RotateCw => ("rotate-cw", line::rotate_cw),
    Square => ("square", line::square),
    CircleCheck => ("circle-check", line::circle_check),
    CircleX => ("circle-x", line::circle_x),
}

impl IconNamed for KubaiIcon {
    fn path(self) -> SharedString {
        SharedString::from(self.path(KubaiVariant::Outline))
    }
}

/// A Kubai icon paired with an explicit variant (`Outline` or `LineDuo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KubaiAsset {
    pub icon: KubaiIcon,
    pub variant: KubaiVariant,
}

impl IconNamed for KubaiAsset {
    fn path(self) -> SharedString {
        SharedString::from(self.icon.path(self.variant))
    }
}

/// Transitional icon handle allowing shared `ui` primitives to accept either
/// migrated [`KubaiIcon`]s or legacy [`Glyph`]s from not-yet-migrated pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiGlyph {
    Kubai(KubaiAsset),
    Lucide(Glyph),
}

impl From<KubaiIcon> for UiGlyph {
    fn from(icon: KubaiIcon) -> Self {
        Self::Kubai(icon.asset(KubaiVariant::Outline))
    }
}

impl From<KubaiAsset> for UiGlyph {
    fn from(asset: KubaiAsset) -> Self {
        Self::Kubai(asset)
    }
}

impl From<Glyph> for UiGlyph {
    fn from(glyph: Glyph) -> Self {
        Self::Lucide(glyph)
    }
}

impl IconNamed for UiGlyph {
    fn path(self) -> SharedString {
        match self {
            Self::Kubai(asset) => asset.path(),
            Self::Lucide(glyph) => glyph.path(),
        }
    }
}

/// Locked semantic Kubai icon mapping for all 14 fixed Settings cards,
/// expanders, and section headers (unique across the entire Settings page).
pub const SETTINGS_ICONS: &[(&str, KubaiIcon)] = &[
    // General & Appearance
    ("theme", KubaiIcon::SunMoon),
    ("language", KubaiIcon::Languages),
    ("font-scale", KubaiIcon::TextSize),
    ("appearance-material", KubaiIcon::AppWindow),
    ("appearance-typography", KubaiIcon::Type),
    ("about", KubaiIcon::Info),
    // Skills & Platforms
    ("central-update-check-mode", KubaiIcon::GitBranch),
    ("scan-directories", KubaiIcon::FolderOpen),
    ("platforms", KubaiIcon::LayoutGrid),
    ("custom-platforms", KubaiIcon::Wrench),
    ("platform-visibility", KubaiIcon::Eye),
    // Connections & Integrations
    ("remote-targets", KubaiIcon::Cable),
    ("github-pat", KubaiIcon::KeyRound),
    ("ai-provider", KubaiIcon::Bot),
];

/// Return the unique Kubai icon assigned to a fixed Settings card/section id.
pub fn settings_icon(id: &str) -> Option<KubaiIcon> {
    SETTINGS_ICONS
        .iter()
        .find_map(|&(entry_id, icon)| (entry_id == id).then_some(icon))
}

static SVG_CACHE: OnceLock<Vec<(String, String)>> = OnceLock::new();

fn rendered_cache() -> &'static [(String, String)] {
    SVG_CACHE.get_or_init(|| {
        let mut out = Vec::with_capacity(KubaiIcon::ALL.len());
        for &icon in KubaiIcon::ALL {
            out.push((
                icon.render_svg(KubaiVariant::Outline),
                icon.render_svg(KubaiVariant::LineDuo),
            ));
        }
        out
    })
}

fn index_of(target: KubaiIcon) -> Option<usize> {
    KubaiIcon::ALL.iter().position(|&icon| icon == target)
}

/// Serve a generated static Kubai SVG for `AppAssets::load`.
pub fn load_asset(path: &str) -> Option<Cow<'static, [u8]>> {
    let (icon, variant) = KubaiIcon::from_asset_path(path)?;
    let idx = index_of(icon)?;
    let (outline, duo) = &rendered_cache()[idx];
    let svg = match variant {
        KubaiVariant::Outline => outline,
        KubaiVariant::LineDuo => duo,
    };
    Some(Cow::Borrowed(svg.as_bytes()))
}

/// List registered Kubai SVG paths matching `prefix` for `AppAssets::list`.
pub fn list_assets(prefix: &str) -> Vec<SharedString> {
    let mut out = Vec::new();
    for &icon in KubaiIcon::ALL {
        for variant in [KubaiVariant::Outline, KubaiVariant::LineDuo] {
            let path = icon.path(variant);
            if path.starts_with(prefix) {
                out.push(SharedString::from(path));
            }
        }
    }
    out
}
