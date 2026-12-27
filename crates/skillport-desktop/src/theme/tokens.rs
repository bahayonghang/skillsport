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

    /// Solid backing for plots, inset controls and opaque fallback surfaces.
    pub fn flyout(&self) -> Tint {
        self.card_bg.over(self.window_bg)
    }

    /// Menus sit directly over text, without a modal scrim. Start darker
    /// than a card in dark mode so highlighted rows retain contrast.
    pub fn popup_surface(&self) -> Tint {
        if self.is_opaque_chain() {
            self.flyout()
        } else if self.is_dark() {
            Tint::rgba(self.window_bg.rgb_hex(), 0.96)
        } else {
            Tint::rgba(self.flyout().rgb_hex(), 0.97)
        }
    }

    /// Extra coverage for notices and toolbars over scrolling content.
    pub fn notice_surface(&self) -> Tint {
        let base = self.flyout();
        if self.is_opaque_chain() {
            base
        } else {
            Tint::rgba(base.rgb_hex(), 0.98)
        }
    }

    pub fn popup_edge(&self) -> Tint {
        if self.is_opaque_chain() {
            self.surface_hairline(self.flyout())
        } else {
            Tint::rgba(self.ink.rgb_hex(), 0.16)
        }
    }

    /// Chart plot areas: opaque `card-bg` under Mica and opaque alike.
    pub fn chart_canvas(&self) -> Tint {
        self.flyout()
    }

    /// Surface wash for a `StatTile` inside a card or content area.
    /// Pre-composites `wash` onto `card_bg` when `card_bg` is opaque so the
    /// opaque chain stays `alpha == 1.0` without double-darkening.
    pub fn tile_surface(&self, wash: Tint) -> Tint {
        if self.card_bg.is_opaque() {
            wash.over(self.card_bg)
        } else {
            wash
        }
    }

    /// Overlay scrollbar thumb tint for idle (`active == false`) and
    /// hovered/scrolling (`active == true`) states. Pre-composites onto
    /// `content_bg` in opaque chains so every painted surface keeps `alpha == 1.0`.
    pub fn scrollbar_thumb(&self, active: bool) -> Tint {
        let alpha = if active { 0.75 } else { 0.45 };
        let wash = Tint::rgba(self.muted.rgb_hex(), alpha);
        if self.content_bg.is_opaque() {
            wash.over(self.content_bg)
        } else {
            wash
        }
    }

    /// Deterministic repository dot colour cycling five existing semantic
    /// roles with zero extra colour literals.
    pub fn repo_dot_color(&self, index: usize) -> Tint {
        let palette = [
            self.accent,
            self.secondary,
            self.info_text,
            self.warning_text,
            self.muted,
        ];
        palette[index % palette.len()]
    }

    /// Calendar: a neutral zero and five accent intensities on the chart surface.
    /// Zero is not `hover`: that is mixed for the window in opaque chains, and
    /// on the dark chart a day without calls looked like no day at all.
    pub fn usage_levels(&self) -> [Tint; 6] {
        let mut levels = [Tint::rgba(self.ink.rgb_hex(), 0.08).over(self.chart_canvas()); 6];
        for (level, tint) in levels.iter_mut().enumerate().skip(1) {
            *tint = Tint::rgba(self.accent.rgb_hex(), level as f32 / 5.).over(self.chart_canvas());
        }
        levels
    }

    /// Modal scrim under a dialog or sheet (`DESIGN.md` "Do"): a true
    /// semi-transparent dim veil (`0 < alpha < 1`) in Mica chains so the
    /// workspace context remains visible behind centered modals and sheets,
    /// pre-composited onto `window-bg` (`alpha == 1.0`) in opaque / high-
    /// contrast / reduced-transparency chains.
    pub fn scrim(&self) -> Tint {
        let dim = if self.is_dark() {
            Tint::rgba(0x000000, 0.45)
        } else {
            Tint::rgba(0x000000, 0.32)
        };
        if self.is_opaque_chain() {
            dim.over(self.window_bg)
        } else {
            dim
        }
    }

    /// Centered dialogs use a translucent finish on Mica
    /// and the solid backing in opaque chains.
    pub fn dialog_surface(&self) -> Tint {
        let base = self.flyout();
        if self.is_opaque_chain() {
            base
        } else {
            let alpha = if self.is_dark() { 0.92 } else { 0.94 };
            Tint::rgba(base.rgb_hex(), alpha)
        }
    }

    /// Scrim under a dialog that makes the workspace step back
    /// (`ui::Dialog::step_back`). The page is not painted then, so the veil
    /// only has to separate the dialog from the material around it. Opaque
    /// chains keep [`Self::scrim`].
    pub fn step_back_scrim(&self) -> Tint {
        if self.is_opaque_chain() {
            self.scrim()
        } else {
            Tint::rgba(0x000000, 0.12)
        }
    }

    /// Fill of a step-back dialog: thin enough for the system material to tint
    /// it. Opaque chains keep [`Self::dialog_surface`].
    pub fn step_back_surface(&self) -> Tint {
        if self.is_opaque_chain() {
            self.dialog_surface()
        } else {
            Tint::rgba(self.flyout().rgb_hex(), 0.60)
        }
    }

    /// A step-back dialog on the reference ground. Outlines inside it composite
    /// on this: over the thin fill alone they nearly match the light dialog.
    pub fn step_back_ground(&self) -> Tint {
        self.step_back_surface()
            .over(self.step_back_scrim().over(self.window_bg))
    }

    /// Shadow of a step-back dialog. GPUI fills the whole dialog rectangle with
    /// a drop shadow, which would darken the thin fill from below, so Mica
    /// chains paint none.
    pub fn step_back_shadow(&self) -> Option<Tint> {
        self.is_opaque_chain().then(|| self.dialog_shadow())
    }

    /// 1 px top specular inner highlight on a centered modal dialog surface.
    /// Pre-composited onto [`Self::dialog_surface`] in opaque chains so
    /// `alpha == 1.0` holds everywhere in opaque mode.
    pub fn dialog_top_highlight(&self) -> Tint {
        let alpha = if self.is_dark() { 0.14 } else { 0.72 };
        let rim = Tint::rgba(0xFFFFFF, alpha);
        if self.is_opaque_chain() {
            rim.over(self.dialog_surface())
        } else {
            rim
        }
    }

    /// 1 px outline of a card that sits on `surface`, for example the list of a
    /// dialog. The plain `border` token is composited on `window-bg`, which in
    /// the dark opaque chain nearly equals a card on a dialog.
    pub fn surface_hairline(&self, surface: Tint) -> Tint {
        let mode = if self.is_dark() {
            Mode::Dark
        } else {
            Mode::Light
        };
        Self::for_mode(mode).border.over(surface)
    }

    /// Opaque accent pill surface resting on [`Self::flyout`] (such as the
    /// Central floating bulk dock selected-count badge): composites the active
    /// mode's raw translucent `accent_wash` onto `self.flyout()` so every
    /// chain keeps `alpha == 1.0` without inheriting `content_bg`'s opaque
    /// composite.
    pub fn flyout_accent_pill(&self) -> Tint {
        let mode = if self.is_dark() {
            Mode::Dark
        } else {
            Mode::Light
        };
        Self::for_mode(mode).accent_wash.over(self.flyout())
    }

    /// 1 px vertical tree guide line for secondary Facet repository trees
    /// (`0.20..=0.28` alpha in Mica chains; pre-composited onto `content_bg`
    /// in opaque chains).
    pub fn tree_guide(&self) -> Tint {
        let guide = Tint::rgba(self.muted.rgb_hex(), 0.24);
        if self.is_opaque_chain() {
            guide.over(self.content_bg)
        } else {
            guide
        }
    }

    /// Opaque Facet panel reference ground (`content-bg` over `window-bg`).
    pub fn facet_panel_ground(&self) -> Tint {
        self.content_bg.over(self.window_bg)
    }

    /// Actionable Facet capsule badge surface (Badge-Count Decoupling):
    /// independently pre-composited onto [`Self::facet_panel_ground`] so every
    /// badge has `alpha == 1.0` and never double-stacks onto an active row's
    /// `accent_wash` or `hover` tint (keeping dark active badges `>= 4.5:1`).
    pub fn facet_badge_surface(&self, wash: Tint) -> Tint {
        wash.over(self.facet_panel_ground())
    }

    /// Subtle accent hairline around an active local-filter Facet row.
    pub fn facet_active_border(&self) -> Tint {
        let border = Tint::rgba(self.accent.rgb_hex(), 0.24);
        if self.is_opaque_chain() {
            border.over(self.content_bg)
        } else {
            border
        }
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

    /// Whether this token set is the pre-composited opaque fallback chain.
    pub fn is_opaque_chain(&self) -> bool {
        self.content_bg.is_opaque()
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
    pub const WELL: Pixels = px(8.);
    pub const CARD: Pixels = px(12.);
    pub const MENU: Pixels = px(8.);
    pub const DIALOG: Pixels = px(12.);
    pub const PILL: Pixels = px(999.);
}

/// `DESIGN.md` `spacing` scale (strict multiples of 4 px).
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
    /// Horizontal padding of 32 px navigation rows and menu items (4px grid).
    pub const ROW_X: Pixels = MD;
    /// Gestalt gap between sibling sidebar navigation groups (4x intra-group `XS`).
    pub const GROUP_GAP: Pixels = LG;
}

/// `SkillCard` list row / grid card geometry (`DESIGN.md` "Skill List &
/// Cards"; W2-01). Kept in its own file so page tickets editing `size` do not
/// collide with it.
pub mod skill_card;

/// Dashboard layout geometry and responsive breakpoints (UI-05).
pub mod dashboard;
/// Command palette, search trigger and key caps (W1-08).
pub mod palette;
/// Settings page geometry (`DESIGN.md` "Layout"; W2-17).
pub mod settings;
/// Smooth-scroll container and overlay scrollbar geometry.
pub mod smooth_scroll;
/// Skill usage page geometry.
pub mod usage;

/// Fixed geometry named in `DESIGN.md` ("App Shell", "Sidebar", "Skill List &
/// Cards") and spec D10.
pub mod size;

#[cfg(test)]
mod tests;
