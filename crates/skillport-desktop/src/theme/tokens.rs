//! The single Rust mapping of the `DESIGN.md` colour, radius, spacing and
//! geometry tokens (spec D3 / D12 / D15). This is the only file with colour
//! literals and, with the rest of `theme/`, the only place with raw pixel
//! values; `tests/style_guard.rs` enforces both.
//!
//! - 17 canonical `style:native-glass` roles plus the SkillPort extension
//!   tokens, named after their `DESIGN.md` keys (`content-bg` -> `content_bg`).
//! - [`Tokens::light`] / [`Tokens::dark`] are the translucent Mica reference
//!   values from the frontmatter; [`Tokens::opaque`] pre-composites every
//!   surface onto its parent so each one has `alpha == 1.0`.
//! - `tests/design_drift.rs` compares every value here with `DESIGN.md`.
//!   OLED Pure Black (`-oled` keys) is deferred to 2.1 and not mapped.

use std::fmt;

use gpui::{Fill, Hsla, Rgba};

/// A colour plus its alpha, kept together so a fill and its alpha cannot
/// drift apart. Built from `DESIGN.md` hex / `rgba(...)` values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tint {
    rgb: u32,
    alpha: f32,
}

impl Tint {
    /// Fully transparent; the root fill under Mica so the material shows.
    pub const TRANSPARENT: Tint = Tint {
        rgb: 0x000000,
        alpha: 0.0,
    };

    /// An opaque `#RRGGBB` colour.
    pub const fn solid(rgb: u32) -> Self {
        Self { rgb, alpha: 1.0 }
    }

    /// `rgba(r, g, b, alpha)` written as `0xRRGGBB` plus alpha.
    pub const fn rgba(rgb: u32, alpha: f32) -> Self {
        Self { rgb, alpha }
    }

    /// The colour as `0xRRGGBB`, without alpha.
    pub fn rgb_hex(self) -> u32 {
        self.rgb
    }

    pub fn alpha(self) -> f32 {
        self.alpha
    }

    pub fn is_opaque(self) -> bool {
        self.alpha >= 1.0
    }

    /// `[r, g, b]` as 8-bit channels.
    pub fn channels(self) -> [u8; 3] {
        let [_, r, g, b] = self.rgb.to_be_bytes();
        [r, g, b]
    }

    /// Source-over compositing onto `ground`, rounded to 8 bits per channel
    /// the way the design-atlas palette generator does (`floor(x + 0.5)`), so
    /// pre-composited values match the `DESIGN.md` opaque tables exactly.
    pub fn over(self, ground: Tint) -> Tint {
        if self.is_opaque() {
            return self;
        }
        // Alpha tokens carry at most four decimals; recover the decimal value
        // so f32 storage does not move a channel across a .5 rounding edge.
        let alpha = (f64::from(self.alpha) * 10_000.0).round() / 10_000.0;
        let ground_alpha = f64::from(ground.alpha);
        let out_alpha = alpha + ground_alpha * (1.0 - alpha);
        if out_alpha <= 0.0 {
            return Tint::TRANSPARENT;
        }
        let top = self.channels();
        let base = ground.channels();
        let mut rgb = 0u32;
        for index in 0..3 {
            let value = (f64::from(top[index]) * alpha
                + f64::from(base[index]) * ground_alpha * (1.0 - alpha))
                / out_alpha;
            let channel = (value + 0.5).floor().clamp(0.0, 255.0) as u32;
            rgb = (rgb << 8) | channel;
        }
        let alpha = if ground.is_opaque() {
            1.0
        } else {
            out_alpha as f32
        };
        Tint { rgb, alpha }
    }
}

impl From<Tint> for Rgba {
    fn from(tint: Tint) -> Self {
        let [r, g, b] = tint.channels();
        Rgba {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: tint.alpha,
        }
    }
}

impl From<Tint> for Hsla {
    fn from(tint: Tint) -> Self {
        Rgba::from(tint).into()
    }
}

impl From<Tint> for Fill {
    fn from(tint: Tint) -> Self {
        Hsla::from(tint).into()
    }
}

impl fmt::Display for Tint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_opaque() {
            write!(f, "#{:06X}", self.rgb)
        } else {
            let [r, g, b] = self.channels();
            write!(f, "rgba({r},{g},{b},{:.2})", self.alpha)
        }
    }
}

/// Light or dark token values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

/// Every colour token, by its `DESIGN.md` name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    WindowBg,
    ContentBg,
    TileBg,
    CardBg,
    BarBg,
    Hover,
    Pressed,
    Selection,
    Border,
    Divider,
    ControlEdge,
    Ink,
    Muted,
    Accent,
    AccentText,
    OnAccent,
    Danger,
    Secondary,
    SecondaryText,
    SecondaryWash,
    WarningText,
    WarningWash,
    InfoText,
    InfoWash,
    DangerWash,
    AccentWash,
}

impl Role {
    /// The 17 canonical `style:native-glass` roles.
    pub const CANONICAL: [Role; 17] = [
        Role::WindowBg,
        Role::ContentBg,
        Role::TileBg,
        Role::CardBg,
        Role::BarBg,
        Role::Hover,
        Role::Pressed,
        Role::Selection,
        Role::Border,
        Role::Divider,
        Role::ControlEdge,
        Role::Ink,
        Role::Muted,
        Role::Accent,
        Role::AccentText,
        Role::OnAccent,
        Role::Danger,
    ];

    /// The SkillPort extension tokens (`DESIGN.md` "SkillPort 扩展 token").
    pub const EXTENSION: [Role; 9] = [
        Role::Secondary,
        Role::SecondaryText,
        Role::SecondaryWash,
        Role::WarningText,
        Role::WarningWash,
        Role::InfoText,
        Role::InfoWash,
        Role::DangerWash,
        Role::AccentWash,
    ];

    pub fn all() -> impl Iterator<Item = Role> {
        Self::CANONICAL.into_iter().chain(Self::EXTENSION)
    }

    /// The `DESIGN.md` key (light group; the dark key adds `-dark`).
    pub fn name(self) -> &'static str {
        match self {
            Role::WindowBg => "window-bg",
            Role::ContentBg => "content-bg",
            Role::TileBg => "tile-bg",
            Role::CardBg => "card-bg",
            Role::BarBg => "bar-bg",
            Role::Hover => "hover",
            Role::Pressed => "pressed",
            Role::Selection => "selection",
            Role::Border => "border",
            Role::Divider => "divider",
            Role::ControlEdge => "control-edge",
            Role::Ink => "ink",
            Role::Muted => "muted",
            Role::Accent => "accent",
            Role::AccentText => "accent-text",
            Role::OnAccent => "on-accent",
            Role::Danger => "danger",
            Role::Secondary => "secondary",
            Role::SecondaryText => "secondary-text",
            Role::SecondaryWash => "secondary-wash",
            Role::WarningText => "warning-text",
            Role::WarningWash => "warning-wash",
            Role::InfoText => "info-text",
            Role::InfoWash => "info-wash",
            Role::DangerWash => "danger-wash",
            Role::AccentWash => "accent-wash",
        }
    }
}

/// One complete colour set. Fields follow the `DESIGN.md` role names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    // Surface stack.
    /// Opaque reference ground; the root fill when the window is opaque.
    pub window_bg: Tint,
    /// Main scrollable canvas.
    pub content_bg: Tint,
    /// Tiles, navigation entries, recessed wells.
    pub tile_bg: Tint,
    /// 64 px setting cards, expanders, grid cards.
    pub card_bg: Tint,
    /// Title / command bar wash.
    pub bar_bg: Tint,
    // Interactive state and lines.
    pub hover: Tint,
    pub pressed: Tint,
    /// Selected row wash (paired with the 3 px accent bar).
    pub selection: Tint,
    /// Decorative 1 px hairline (exempt from 3:1).
    pub border: Tint,
    /// Decorative 1 px separator (exempt from 3:1).
    pub divider: Tint,
    /// Enabled input / checkbox / radio / switch boundary (>= 3:1).
    pub control_edge: Tint,
    // Text and semantic roles.
    pub ink: Tint,
    pub muted: Tint,
    /// Primary fill, focus ring, selection bar (>= 3:1).
    pub accent: Tint,
    /// Accent-coloured text (>= 4.5:1).
    pub accent_text: Tint,
    /// Text and icons on an `accent` fill.
    pub on_accent: Tint,
    pub danger: Tint,
    // SkillPort extension tokens.
    pub secondary: Tint,
    pub secondary_text: Tint,
    pub secondary_wash: Tint,
    pub warning_text: Tint,
    pub warning_wash: Tint,
    pub info_text: Tint,
    pub info_wash: Tint,
    pub danger_wash: Tint,
    pub accent_wash: Tint,
}

impl Tokens {
    pub fn for_mode(mode: Mode) -> Self {
        match mode {
            Mode::Light => Self::light(),
            Mode::Dark => Self::dark(),
        }
    }

    /// Light translucent-reference values (composited over `#F3F3F3`).
    pub fn light() -> Self {
        Self {
            window_bg: Tint::solid(0xF3F3F3),
            content_bg: Tint::rgba(0xFFFFFF, 0.50),
            tile_bg: Tint::rgba(0xFFFFFF, 0.65),
            card_bg: Tint::rgba(0xFFFFFF, 0.75),
            bar_bg: Tint::rgba(0xFFFFFF, 0.70),
            hover: Tint::rgba(0x000000, 0.04),
            pressed: Tint::rgba(0x000000, 0.08),
            selection: Tint::rgba(0x0E6B47, 0.12),
            border: Tint::rgba(0x000000, 0.08),
            divider: Tint::rgba(0x000000, 0.06),
            control_edge: Tint::rgba(0x000000, 0.52),
            ink: Tint::solid(0x1A1A1A),
            muted: Tint::solid(0x595959),
            accent: Tint::solid(0x0E6B47),
            accent_text: Tint::solid(0x0B5C3C),
            on_accent: Tint::solid(0xFFFFFF),
            danger: Tint::solid(0xB91C1C),
            secondary: Tint::solid(0x6A58D6),
            secondary_text: Tint::solid(0x5442BE),
            secondary_wash: Tint::rgba(0x7C6CE0, 0.12),
            warning_text: Tint::solid(0x7A4F0A),
            warning_wash: Tint::rgba(0xB7862A, 0.14),
            info_text: Tint::solid(0x1F5F82),
            info_wash: Tint::rgba(0x3A8FB7, 0.12),
            danger_wash: Tint::rgba(0xC2566F, 0.12),
            accent_wash: Tint::rgba(0x0E6B47, 0.12),
        }
    }

    /// Dark translucent-reference values (composited over `#202020`).
    pub fn dark() -> Self {
        Self {
            window_bg: Tint::solid(0x202020),
            content_bg: Tint::rgba(0xFFFFFF, 0.04),
            tile_bg: Tint::rgba(0xFFFFFF, 0.06),
            card_bg: Tint::rgba(0xFFFFFF, 0.07),
            bar_bg: Tint::rgba(0x262626, 0.70),
            hover: Tint::rgba(0xFFFFFF, 0.08),
            pressed: Tint::rgba(0xFFFFFF, 0.05),
            selection: Tint::rgba(0x62D9A6, 0.18),
            border: Tint::rgba(0xFFFFFF, 0.09),
            divider: Tint::rgba(0xFFFFFF, 0.07),
            control_edge: Tint::rgba(0xFFFFFF, 0.55),
            ink: Tint::solid(0xF3F3F3),
            muted: Tint::solid(0xB4B4B4),
            accent: Tint::solid(0x62D9A6),
            accent_text: Tint::solid(0x78E1B4),
            on_accent: Tint::solid(0x101418),
            danger: Tint::solid(0xFF99A4),
            secondary: Tint::solid(0xA79BFF),
            secondary_text: Tint::solid(0xB9AEFF),
            secondary_wash: Tint::rgba(0xA79BFF, 0.14),
            warning_text: Tint::solid(0xF0C06A),
            warning_wash: Tint::rgba(0xF0C06A, 0.12),
            info_text: Tint::solid(0x8CCBE8),
            info_wash: Tint::rgba(0x7CC4E4, 0.12),
            danger_wash: Tint::rgba(0xFF8FA3, 0.12),
            accent_wash: Tint::rgba(0x62D9A6, 0.12),
        }
    }

    /// The opaque fallback: every surface pre-composited onto its parent
    /// (`alpha == 1.0`), as `DESIGN.md` "colourway-opaque" lists it.
    ///
    /// Surfaces, states and lines composite onto `window-bg`; `selection` and
    /// the wash tokens composite onto the opaque `content-bg` they sit on, so
    /// no translucent wash darkens a second time. A wash on another parent
    /// uses `Tint::over` with that parent at the call site.
    pub fn opaque(&self) -> Self {
        let ground = self.window_bg;
        debug_assert!(ground.is_opaque(), "window-bg must be opaque");
        let content = self.content_bg.over(ground);
        Self {
            window_bg: ground,
            content_bg: content,
            tile_bg: self.tile_bg.over(ground),
            card_bg: self.card_bg.over(ground),
            bar_bg: self.bar_bg.over(ground),
            hover: self.hover.over(ground),
            pressed: self.pressed.over(ground),
            selection: self.selection.over(content),
            border: self.border.over(ground),
            divider: self.divider.over(ground),
            control_edge: self.control_edge.over(ground),
            ink: self.ink.over(ground),
            muted: self.muted.over(ground),
            accent: self.accent.over(ground),
            accent_text: self.accent_text.over(ground),
            on_accent: self.on_accent.over(ground),
            danger: self.danger.over(ground),
            secondary: self.secondary.over(ground),
            secondary_text: self.secondary_text.over(ground),
            secondary_wash: self.secondary_wash.over(content),
            warning_text: self.warning_text.over(ground),
            warning_wash: self.warning_wash.over(content),
            info_text: self.info_text.over(ground),
            info_wash: self.info_wash.over(content),
            danger_wash: self.danger_wash.over(content),
            accent_wash: self.accent_wash.over(content),
        }
    }

    /// Opaque flyout surface for menus, dropdowns, tooltips and toasts:
    /// `card-bg` pre-composited onto `window-bg` (`alpha == 1.0`) in every
    /// chain, so nothing behind a flyout shows through.
    pub fn flyout(&self) -> Tint {
        self.card_bg.over(self.window_bg)
    }

    /// Chart plot areas: opaque `card-bg` under Mica and opaque alike.
    pub fn chart_canvas(&self) -> Tint {
        self.flyout()
    }

    /// Calendar: a neutral zero and five accent intensities on the chart surface.
    pub fn usage_levels(&self) -> [Tint; 6] {
        let mut levels = [self.hover.over(self.chart_canvas()); 6];
        for (level, tint) in levels.iter_mut().enumerate().skip(1) {
            *tint = Tint::rgba(self.accent.rgb_hex(), level as f32 / 5.).over(self.chart_canvas());
        }
        levels
    }

    /// Modal scrim under a dialog or sheet (`DESIGN.md` "Do": only a modal
    /// dialog keeps a shadow, "并坐在不透明遮罩上"). A flat dim of `window-bg`,
    /// pre-composited to `alpha == 1.0` so neither the page nor the Mica
    /// wallpaper shows through behind modal content in any chain.
    pub fn scrim(&self) -> Tint {
        let dim = if self.is_dark() {
            Tint::rgba(0x000000, 0.45)
        } else {
            Tint::rgba(0x000000, 0.32)
        };
        dim.over(self.window_bg)
    }

    /// Colour of the one outer shadow a modal dialog keeps (`DESIGN.md`
    /// "Do"); geometry in [`size::DIALOG_SHADOW_Y`] / [`size::DIALOG_SHADOW_BLUR`].
    pub fn dialog_shadow(&self) -> Tint {
        if self.is_dark() {
            Tint::rgba(0x000000, 0.50)
        } else {
            Tint::rgba(0x000000, 0.22)
        }
    }

    /// Hover fill of an `accent` / `danger` button. The `hover` wash is a
    /// neutral (pre-composited in the opaque chain), so a filled button
    /// shades its own fill instead: darker in light, lighter in dark, which
    /// keeps `on-accent` text at >= 4.5:1.
    pub fn fill_hover(&self, fill: Tint) -> Tint {
        self.fill_shade(fill, 0.10)
    }

    /// Pressed fill of an `accent` / `danger` button; see [`Self::fill_hover`].
    pub fn fill_pressed(&self, fill: Tint) -> Tint {
        self.fill_shade(fill, 0.20)
    }

    fn fill_shade(&self, fill: Tint, amount: f32) -> Tint {
        let shade = if self.is_dark() {
            Tint::rgba(0xFFFFFF, amount)
        } else {
            Tint::rgba(0x000000, amount)
        };
        shade.over(fill)
    }

    /// Whether this is a dark set: dark `window-bg` is below mid grey.
    fn is_dark(&self) -> bool {
        self.window_bg
            .channels()
            .iter()
            .map(|c| u32::from(*c))
            .sum::<u32>()
            < 3 * 128
    }

    pub fn get(&self, role: Role) -> Tint {
        match role {
            Role::WindowBg => self.window_bg,
            Role::ContentBg => self.content_bg,
            Role::TileBg => self.tile_bg,
            Role::CardBg => self.card_bg,
            Role::BarBg => self.bar_bg,
            Role::Hover => self.hover,
            Role::Pressed => self.pressed,
            Role::Selection => self.selection,
            Role::Border => self.border,
            Role::Divider => self.divider,
            Role::ControlEdge => self.control_edge,
            Role::Ink => self.ink,
            Role::Muted => self.muted,
            Role::Accent => self.accent,
            Role::AccentText => self.accent_text,
            Role::OnAccent => self.on_accent,
            Role::Danger => self.danger,
            Role::Secondary => self.secondary,
            Role::SecondaryText => self.secondary_text,
            Role::SecondaryWash => self.secondary_wash,
            Role::WarningText => self.warning_text,
            Role::WarningWash => self.warning_wash,
            Role::InfoText => self.info_text,
            Role::InfoWash => self.info_wash,
            Role::DangerWash => self.danger_wash,
            Role::AccentWash => self.accent_wash,
        }
    }
}

/// `DESIGN.md` `rounded` scale.
pub mod radius {
    use gpui::{px, Pixels};

    pub const CHECK: Pixels = px(4.);
    pub const TOOLTIP: Pixels = px(4.);
    pub const CONTROL: Pixels = px(6.);
    pub const WELL: Pixels = px(6.);
    pub const CARD: Pixels = px(8.);
    pub const MENU: Pixels = px(8.);
    pub const DIALOG: Pixels = px(8.);
    pub const PILL: Pixels = px(999.);
}

/// `DESIGN.md` `spacing` scale (multiples of 4) plus the one off-scale value
/// the "Sidebar" section names.
pub mod spacing {
    use gpui::{px, Pixels};

    pub const XS: Pixels = px(4.);
    pub const SM: Pixels = px(8.);
    pub const MD: Pixels = px(12.);
    pub const LG: Pixels = px(16.);
    pub const XL: Pixels = px(24.);
    pub const XXL: Pixels = px(32.);
    /// Page padding.
    pub const PAGE: Pixels = px(24.);
    /// Horizontal padding of 32 px navigation rows and menu items.
    pub const ROW_X: Pixels = px(10.);
}

/// `SkillCard` list row / grid card geometry (`DESIGN.md` "Skill List &
/// Cards"; W2-01). Kept in its own file so page tickets editing `size` do not
/// collide with it.
pub mod skill_card;

/// Command palette, search trigger and key caps (W1-08).
pub mod palette;
/// Settings page geometry (`DESIGN.md` "Layout"; W2-17).
pub mod settings;

/// Fixed geometry named in `DESIGN.md` ("App Shell", "Sidebar", "Skill List &
/// Cards") and spec D10.
pub mod size {
    use gpui::{px, Pixels};

    pub const TITLE_BAR: Pixels = px(40.);
    /// Native caption buttons (min / max / close).
    pub const CAPTION_W: Pixels = px(46.);
    pub const CAPTION_H: Pixels = px(32.);
    /// Glyph size inside a caption button.
    pub const CAPTION_ICON: Pixels = px(14.);
    pub const PAGE_HEADER: Pixels = px(56.);
    pub const COMMAND_BAR: Pixels = px(44.);
    pub const LIST_ROW: Pixels = px(40.);
    pub const NAV_ROW: Pixels = px(32.);
    /// Smallest menu flyout width.
    pub const MENU_MIN_W: Pixels = px(160.);
    pub const WINDOW_W: Pixels = px(1200.);
    pub const WINDOW_H: Pixels = px(800.);
    /// Below this width the sidebar collapses (spec D10).
    pub const WINDOW_MIN_W: Pixels = px(760.);
    pub const WINDOW_MIN_H: Pixels = px(480.);

    // `ui/` component geometry. `DESIGN.md` names the 16 px checkbox, the
    // 20 px badge, the 2 px focus ring and the 3 px selection bar; the rest
    // are the WinUI 3 control metrics (standard control 32 px, ToggleSwitch
    // 40 x 20 with a 12 px knob, ProgressBar track, ContentDialog width).
    /// Button, input, select and segmented height.
    pub const CONTROL_H: Pixels = px(32.);
    /// Inline icon in controls and rows (`DESIGN.md` sidebar icons are 18).
    pub const ICON: Pixels = px(16.);
    /// Sidebar / navigation glyphs.
    pub const NAV_ICON: Pixels = px(18.);
    /// Checkbox and radio box (`DESIGN.md` "List 行").
    pub const CHECK: Pixels = px(16.);
    /// Glyph inside a checked checkbox.
    pub const CHECK_GLYPH: Pixels = px(12.);
    /// Dot inside a selected radio.
    pub const RADIO_DOT: Pixels = px(6.);
    pub const SWITCH_W: Pixels = px(40.);
    pub const SWITCH_H: Pixels = px(20.);
    pub const SWITCH_KNOB: Pixels = px(12.);
    /// Status badge height (`DESIGN.md` "状态与徽章").
    pub const BADGE_H: Pixels = px(20.);
    /// Keyboard focus ring width (`DESIGN.md` "Sidebar" 状态).
    pub const FOCUS_RING: Pixels = px(2.);
    /// Accent bar of the selected navigation row / tab.
    pub const SELECTION_BAR: Pixels = px(3.);
    pub const SPINNER: Pixels = px(16.);
    pub const PROGRESS_H: Pixels = px(4.);
    /// Dialog body width (WinUI ContentDialog sits between 320 and 548).
    pub const DIALOG_W: Pixels = px(440.);
    /// Side sheet / drawer width.
    pub const SHEET_W: Pixels = px(400.);
    pub const DETAIL_W: Pixels = px(980.);
    pub const DETAIL_ASIDE: Pixels = px(304.);
    pub const DETAIL_SPLIT: Pixels = px(800.);
    pub const DASHBOARD_SPLIT: Pixels = px(824.);
    pub const ACTIVITY_PLOT_H: Pixels = px(128.);
    pub const TOAST_W: Pixels = px(360.);
    pub const RULE_LIST_MIN_W: Pixels = px(160.);
    pub const RULE_DETAIL_W: Pixels = px(360.);
    pub const TOOLTIP_MAX_W: Pixels = px(320.);
    /// Reading width of an empty-state message.
    pub const EMPTY_MAX_W: Pixels = px(420.);
    /// Smallest select trigger width.
    pub const SELECT_MIN_W: Pixels = px(160.);
    /// The modal dialog shadow (the only outer shadow in the app).
    pub const DIALOG_SHADOW_Y: Pixels = px(8.);
    pub const DIALOG_SHADOW_BLUR: Pixels = px(32.);
    /// Debug `--gallery`: one state column / the row label column.
    pub const GALLERY_CELL: Pixels = px(128.);
    /// Debug `--gallery`: height of the virtual-list sample.
    pub const GALLERY_LIST_H: Pixels = px(240.);

    // App shell (`DESIGN.md` "App Shell", "Sidebar"; spec D10).
    /// Default sidebar width.
    pub const SIDEBAR_W: Pixels = px(232.);
    /// 1.x Central's unpinned facets collapse below this viewport.
    pub const CENTRAL_FACETS_BREAKPOINT: Pixels = px(1400.);
    /// Drag / keyboard resize range (also `policy::SIDEBAR_WIDTH_*`).
    pub const SIDEBAR_MIN_W: Pixels = px(200.);
    pub const SIDEBAR_MAX_W: Pixels = px(320.);
    /// Collapsed icon rail.
    pub const SIDEBAR_RAIL_W: Pixels = px(52.);
    /// The sidebar collapses to the rail below this window width.
    pub const SIDEBAR_NARROW_WINDOW: Pixels = px(760.);
    /// Resize hit strip on the sidebar's right edge.
    pub const SIDEBAR_RESIZE_HIT: Pixels = px(8.);
    /// Line shown in the hit strip on hover / focus.
    pub const SIDEBAR_RESIZE_LINE: Pixels = px(2.);
    /// One arrow-key resize step.
    pub const SIDEBAR_RESIZE_STEP: Pixels = px(8.);
    /// Selection bar inset from the row's top and bottom edges.
    pub const SELECTION_BAR_INSET: Pixels = px(8.);
    /// Monogram tile for platforms and projects (same box as `NAV_ICON`).
    pub const MONOGRAM: Pixels = px(18.);
    /// Connection status dot in the target switcher.
    pub const STATUS_DOT: Pixels = px(6.);
    /// Widest target switcher trigger; longer labels truncate.
    pub const TARGET_SWITCHER_MAX_W: Pixels = px(220.);
    /// Smallest drag area left between the title-bar controls.
    pub const TITLE_DRAG_MIN_W: Pixels = px(48.);
    /// Height of the drag strip under the caption buttons.
    pub const CAPTION_STRIP: Pixels = px(8.);
    /// Command bar: the overflow ("more") button and an icon-only command.
    pub const COMMAND_ICON_W: Pixels = px(32.);
    /// Command bar: width the leading element (search, filters) keeps before
    /// the commands start to degrade.
    pub const COMMAND_LEADING_MIN: Pixels = px(200.);
}

#[cfg(test)]
mod tests {
    use super::{Tint, Tokens};

    #[test]
    fn over_rounds_like_the_palette_generator() {
        // card-bg rgba(255,255,255,0.75) over #F3F3F3 is exactly #FCFCFC.
        assert_eq!(Tokens::light().flyout(), Tint::solid(0xFCFCFC));
        // A .5 edge: 0.18 * 166 + 0.82 * 41 = 63.5 rounds up to 0x40.
        let selection = Tint::rgba(0x62D9A6, 0.18).over(Tint::solid(0x292929));
        assert_eq!(selection, Tint::solid(0x334940));
    }

    #[test]
    fn over_a_translucent_ground_stays_translucent() {
        let top = Tint::rgba(0xFFFFFF, 0.5);
        let mixed = top.over(Tint::rgba(0x000000, 0.5));
        assert!((mixed.alpha() - 0.75).abs() < 1e-6, "{mixed}");
        assert_eq!(Tint::TRANSPARENT.over(Tint::TRANSPARENT), Tint::TRANSPARENT);
    }

    #[test]
    fn filled_button_states_stay_opaque_distinct_and_readable() {
        use crate::theme::contrast::contrast_ratio;
        for tokens in [
            Tokens::light(),
            Tokens::dark(),
            Tokens::light().opaque(),
            Tokens::dark().opaque(),
        ] {
            for fill in [tokens.accent, tokens.danger] {
                let hover = tokens.fill_hover(fill);
                let pressed = tokens.fill_pressed(fill);
                for state in [hover, pressed] {
                    assert!(state.is_opaque(), "{state}");
                    assert!(
                        contrast_ratio(tokens.on_accent, state) >= 4.5,
                        "on-accent over {state}"
                    );
                }
                assert_ne!(hover, fill);
                assert_ne!(pressed, hover);
            }
        }
    }

    #[test]
    fn scrim_is_opaque_and_darker_than_the_window_in_every_chain() {
        for tokens in [
            Tokens::light(),
            Tokens::dark(),
            Tokens::light().opaque(),
            Tokens::dark().opaque(),
        ] {
            let scrim = tokens.scrim();
            assert!(scrim.is_opaque(), "{scrim}");
            let sum = |tint: Tint| tint.channels().iter().map(|c| u32::from(*c)).sum::<u32>();
            assert!(sum(scrim) < sum(tokens.window_bg), "{scrim}");
        }
        assert_eq!(Tokens::light().scrim().to_string(), "#A5A5A5");
        assert_eq!(Tokens::dark().scrim().to_string(), "#121212");
    }

    #[test]
    fn display_matches_design_md_notation() {
        assert_eq!(Tint::solid(0x0E6B47).to_string(), "#0E6B47");
        assert_eq!(
            Tint::rgba(0xFFFFFF, 0.5).to_string(),
            "rgba(255,255,255,0.50)"
        );
    }
}
