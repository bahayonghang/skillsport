//! The only module that sets text sizes, line heights, weights and font
//! families (`DESIGN.md` "Typography"; spec D12). `tests/style_guard.rs`
//! rejects `text_size(` and font-family literals anywhere else.
//!
//! - Five sizes (`meta` 12 / `body` 13 / `title` 15 / `section` 20 /
//!   `display` 24) plus `code` 12, each with its frontmatter line height.
//! - Two weights only: 400 and 600 (never `FontWeight::MEDIUM`).
//! - Tabular figures (`tnum`) everywhere.
//! - System fonts only. The Windows chains below are probed once at start-up
//!   with `resolve_font` + `get_font_for_id`, because `resolve_font` silently
//!   substitutes another face for a missing family.
//! - The user's [`FontPreference`] (spec D12: system or a custom family, an
//!   optional fallback family, a scale of 80 %..150 %) is part of the same
//!   process-wide [`FontSet`]: [`TextRole::scaled_size`], [`rem`] and the root
//!   text follow it. `theme::set_font_preference` swaps it at runtime.

use std::sync::{Arc, LazyLock, RwLock};

use gpui::{
    font, relative, App, Font, FontFallbacks, FontFeatures, FontWeight, Pixels, SharedString,
    StyleRefinement, Styled,
};

pub const REGULAR: FontWeight = FontWeight::NORMAL;
pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;

/// One step of the type ramp, named after its `DESIGN.md` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextRole {
    Display,
    Section,
    Title,
    /// Long-form Markdown reading prose (`14 px / 1.6`, UI font chain).
    Prose,
    Body,
    Meta,
    /// Code, paths and IDs only; names and descriptions use the UI face.
    Code,
}

impl TextRole {
    pub const ALL: [TextRole; 7] = [
        TextRole::Display,
        TextRole::Section,
        TextRole::Title,
        TextRole::Prose,
        TextRole::Body,
        TextRole::Meta,
        TextRole::Code,
    ];

    /// The `DESIGN.md` `typography` key.
    pub fn name(self) -> &'static str {
        match self {
            TextRole::Display => "display",
            TextRole::Section => "section",
            TextRole::Title => "title",
            TextRole::Prose => "prose",
            TextRole::Body => "body",
            TextRole::Meta => "meta",
            TextRole::Code => "code",
        }
    }

    /// The `DESIGN.md` size at 100 %. Rendering uses [`TextRole::scaled_size`].
    pub fn size(self) -> Pixels {
        gpui::px(match self {
            TextRole::Display => 24.,
            TextRole::Section => 20.,
            TextRole::Title => 15.,
            TextRole::Prose => 14.,
            TextRole::Body => 13.,
            TextRole::Meta | TextRole::Code => 12.,
        })
    }

    /// The size at a given font scale.
    pub fn size_at(self, scale: FontScale) -> Pixels {
        // Multiply before dividing so 13 px at 80 % is exactly 10.4 px.
        gpui::px(f32::from(self.size()) * f32::from(scale.permille()) / 1000.)
    }

    /// The size at the user's current font scale (what views render).
    pub fn scaled_size(self) -> Pixels {
        self.size_at(fonts().scale)
    }

    /// Line height as a multiple of [`TextRole::size`].
    pub fn line_height(self) -> f32 {
        match self {
            TextRole::Display => 1.25,
            TextRole::Section => 1.3,
            TextRole::Title | TextRole::Meta => 1.4,
            TextRole::Prose => 1.6,
            TextRole::Body => 1.45,
            TextRole::Code => 1.5,
        }
    }

    /// Default weight; [`TypographyExt::semibold`] reinforces a single run.
    pub fn weight(self) -> FontWeight {
        match self {
            TextRole::Display | TextRole::Section | TextRole::Title => SEMIBOLD,
            TextRole::Prose | TextRole::Body | TextRole::Meta | TextRole::Code => REGULAR,
        }
    }

    /// The resolved font: family, weight, fallbacks and `tnum`.
    pub fn font(self) -> Font {
        let fonts = fonts();
        let face = fonts.face(FontChains::slot(self));
        Font {
            weight: self.weight(),
            features: tabular_figures(),
            fallbacks: Some(face.fallbacks.clone()),
            ..font(face.family.clone())
        }
    }
}

/// Which family chain a role reads from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Ui,
    Display,
    Code,
}

/// The Windows family chains, in preference order (`DESIGN.md` "字体链").
pub struct FontChains {
    /// Title, body and meta text.
    pub ui: &'static [&'static str],
    /// Display and section headings.
    pub display: &'static [&'static str],
    /// Code, paths and IDs.
    pub code: &'static [&'static str],
    /// Glyph fallbacks after the chosen primary: Chinese first
    /// (`Microsoft YaHei UI` ahead of `Yu Gothic UI`), then symbols.
    pub glyph_fallbacks: &'static [&'static str],
}

pub const FONT_CHAINS: FontChains = FontChains {
    ui: &["Segoe UI Variable Text", "Segoe UI"],
    display: &[
        "Segoe UI Variable Display",
        "Segoe UI Variable Text",
        "Segoe UI",
    ],
    code: &["Cascadia Mono", "Cascadia Code", "Consolas"],
    glyph_fallbacks: &["Microsoft YaHei UI", "Yu Gothic UI", "Segoe UI Symbol"],
};

impl FontChains {
    fn slot(role: TextRole) -> Slot {
        match role {
            TextRole::Display | TextRole::Section => Slot::Display,
            TextRole::Title | TextRole::Prose | TextRole::Body | TextRole::Meta => Slot::Ui,
            TextRole::Code => Slot::Code,
        }
    }

    fn chain(&self, slot: Slot) -> &'static [&'static str] {
        match slot {
            Slot::Ui => self.ui,
            Slot::Display => self.display,
            Slot::Code => self.code,
        }
    }

    pub fn for_role(&self, role: TextRole) -> &'static [&'static str] {
        self.chain(Self::slot(role))
    }
}

/// A primary family plus the fallbacks rendered after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub family: SharedString,
    pub fallbacks: FontFallbacks,
}

impl Face {
    /// Primary = first installed member of `chain` (the chain head when none
    /// is installed). Fallbacks = the rest of the chain, then `extra` (the
    /// user's fallback family), then the glyph fallbacks, so CJK resolves to
    /// the user's choice and then `Microsoft YaHei UI`. Names are listed once.
    fn pick(chain: &[&str], extra: Option<&str>, installed: &dyn Fn(&str) -> bool) -> Self {
        let family = chain
            .iter()
            .copied()
            .find(|family| installed(family))
            .unwrap_or(chain[0]);
        let mut fallbacks: Vec<String> = Vec::new();
        for candidate in chain
            .iter()
            .copied()
            .chain(extra)
            .chain(FONT_CHAINS.glyph_fallbacks.iter().copied())
        {
            if candidate != family && !fallbacks.iter().any(|seen| seen == candidate) {
                fallbacks.push(candidate.to_string());
            }
        }
        Self {
            family: SharedString::from(family.to_string()),
            fallbacks: FontFallbacks::from_fonts(fallbacks),
        }
    }
}

/// `font_scale_v1`: 80 %..150 % of the `DESIGN.md` sizes (spec D12), kept in
/// per-mille so stored decimals round-trip exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontScale(u16);

impl FontScale {
    pub const SETTING_KEY: &'static str = "font_scale_v1";
    pub const DEFAULT: Self = Self(1000);
    pub const MIN: Self = Self(skillport_core::services::settings::policy::FONT_SCALE_MIN_PERMILLE);
    pub const MAX: Self = Self(skillport_core::services::settings::policy::FONT_SCALE_MAX_PERMILLE);

    pub fn from_permille(permille: u16) -> Option<Self> {
        (Self::MIN.0..=Self::MAX.0)
            .contains(&permille)
            .then_some(Self(permille))
    }

    pub fn from_percent(percent: u16) -> Option<Self> {
        Self::from_permille(percent.checked_mul(10)?)
    }

    /// Parse a stored value with the core policy's rule (the one writes use).
    pub fn from_setting(value: &str) -> Option<Self> {
        skillport_core::services::settings::policy::parse_font_scale_permille(value)
            .and_then(Self::from_permille)
    }

    /// The stored form: the shortest plain decimal (`1`, `0.875`, `1.25`).
    pub fn as_setting(self) -> String {
        let (whole, fraction) = (self.0 / 1000, self.0 % 1000);
        if fraction == 0 {
            return whole.to_string();
        }
        let fraction = format!("{fraction:03}");
        format!("{whole}.{}", fraction.trim_end_matches('0'))
    }

    pub fn permille(self) -> u16 {
        self.0
    }

    /// Rounded percentage for labels (`0.875` -> 88).
    pub fn percent(self) -> u16 {
        (self.0 + 5) / 10
    }

    pub fn factor(self) -> f32 {
        f32::from(self.0) / 1000.
    }
}

impl Default for FontScale {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The user's font preference (spec D12): system or a custom family, an
/// optional fallback family, and a scale. `None` means the system chain.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FontPreference {
    /// Leads the UI and display chains; code keeps its own chain.
    pub family: Option<SharedString>,
    /// Inserted before the glyph fallbacks of the UI and display faces.
    pub fallback: Option<SharedString>,
    pub scale: FontScale,
}

/// The 1.x `sourceHanSerif` fallback preset. 1.x never bundled it either: it
/// only named the system-installed variable face.
pub const SOURCE_HAN_SERIF: &str = "Source Han Serif SC VF";

/// The faces the app renders with, one per chain, and the font scale.
#[derive(Debug, Clone, PartialEq)]
pub struct FontSet {
    pub ui: Face,
    pub display: Face,
    pub code: Face,
    pub scale: FontScale,
}

impl FontSet {
    /// Choose each chain's first installed family.
    pub fn resolve(installed: impl Fn(&str) -> bool) -> Self {
        Self::resolve_with(&FontPreference::default(), installed)
    }

    /// Like [`FontSet::resolve`], with the user's family put in front of the
    /// UI and display chains (skipped when not installed) and the fallback
    /// family ahead of the glyph fallbacks.
    pub fn resolve_with(preference: &FontPreference, installed: impl Fn(&str) -> bool) -> Self {
        let with_family = |chain: &'static [&'static str]| -> Vec<&str> {
            preference
                .family
                .as_deref()
                .into_iter()
                .chain(chain.iter().copied())
                .collect()
        };
        let fallback = preference.fallback.as_deref();
        Self {
            ui: Face::pick(&with_family(FONT_CHAINS.ui), fallback, &installed),
            display: Face::pick(&with_family(FONT_CHAINS.display), fallback, &installed),
            code: Face::pick(FONT_CHAINS.code, None, &installed),
            scale: preference.scale,
        }
    }

    /// Chain heads, used until [`install_fonts`] has probed the host.
    pub fn preferred() -> Self {
        Self::resolve(|_| true)
    }

    fn face(&self, slot: Slot) -> &Face {
        match slot {
            Slot::Ui => &self.ui,
            Slot::Display => &self.display,
            Slot::Code => &self.code,
        }
    }

    pub fn for_role(&self, role: TextRole) -> &Face {
        self.face(FontChains::slot(role))
    }
}

static FONT_SET: LazyLock<RwLock<Arc<FontSet>>> =
    LazyLock::new(|| RwLock::new(Arc::new(FontSet::preferred())));

/// The faces in use (process-wide; fonts are a host fact).
pub fn fonts() -> Arc<FontSet> {
    FONT_SET
        .read()
        .map(|set| set.clone())
        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
}

/// Whether `family` is really installed: `resolve_font` falls back to another
/// face for a missing family, so the face it returns must carry the name.
pub fn family_installed(family: &str, cx: &App) -> bool {
    let text_system = cx.text_system();
    let id = text_system.resolve_font(&font(family.to_string()));
    text_system
        .get_font_for_id(id)
        .is_some_and(|face| face.family.as_ref() == family)
}

static PREFERENCE: LazyLock<RwLock<FontPreference>> =
    LazyLock::new(|| RwLock::new(FontPreference::default()));

/// The font preference the current [`fonts`] were resolved with.
pub fn font_preference() -> FontPreference {
    PREFERENCE
        .read()
        .map(|preference| preference.clone())
        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
}

/// Probe the host with the current preference and make the result current.
/// `theme::init` calls it at start-up.
pub fn install_fonts(cx: &App) -> Arc<FontSet> {
    let preference = font_preference();
    let set = Arc::new(FontSet::resolve_with(&preference, |family| {
        family_installed(family, cx)
    }));
    match FONT_SET.write() {
        Ok(mut current) => *current = set.clone(),
        Err(poisoned) => *poisoned.into_inner() = set.clone(),
    }
    set
}

/// Replace the preference and re-probe. Views pick it up on their next
/// render; `theme::set_font_preference` also re-maps the gpui-kit theme and
/// refreshes the windows, so use that one at runtime.
pub fn install_font_preference(preference: FontPreference, cx: &App) -> Arc<FontSet> {
    match PREFERENCE.write() {
        Ok(mut current) => *current = preference,
        Err(poisoned) => *poisoned.into_inner() = preference,
    }
    install_fonts(cx)
}

/// The global `tnum` feature list.
pub fn tabular_figures() -> FontFeatures {
    static TNUM: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    TNUM.clone()
}

/// The `rem` the gpui-kit theme is driven from: the body size at the current
/// font scale (gpui-component's root sets the window rem from it).
pub fn rem() -> Pixels {
    TextRole::Body.scaled_size()
}

pub fn ui_family() -> SharedString {
    fonts().ui.family.clone()
}

pub fn code_family() -> SharedString {
    fonts().code.family.clone()
}

/// Root text defaults: UI face, fallbacks, `tnum`, body size and line height.
/// The root plugin applies this so every unstyled run inherits the contract.
pub fn apply_root_text(style: &mut StyleRefinement) {
    let role = TextRole::Body;
    let face = fonts().ui.clone();
    let text = &mut style.text;
    text.font_family = Some(face.family);
    text.font_fallbacks = Some(face.fallbacks);
    text.font_features = Some(tabular_figures());
    text.font_weight = Some(role.weight());
    text.font_size = Some(role.scaled_size().into());
    text.line_height = Some(relative(role.line_height()));
}

/// Applies the type ramp to any element.
pub trait TypographyExt: Styled + Sized {
    /// Size (at the user's font scale), line height, weight, family,
    /// fallbacks and `tnum` of `role`.
    fn text_role(self, role: TextRole) -> Self {
        self.font(role.font())
            .text_size(role.scaled_size())
            .line_height(relative(role.line_height()))
    }

    /// 600 on top of a role (e.g. the selected navigation label).
    fn semibold(self) -> Self {
        self.font_weight(SEMIBOLD)
    }

    fn regular(self) -> Self {
        self.font_weight(REGULAR)
    }

    /// Compact 1–2 letter uppercase monogram typography sized to stay optically
    /// centred inside an 18 px [`crate::theme::tokens::size::MONOGRAM`] badge
    /// without overflowing its 16 px interior across 80%–150% text scales.
    fn monogram_text(self) -> Self {
        self.font(TextRole::Meta.font())
            .text_size(gpui::px(10.))
            .line_height(relative(1.0))
            .font_weight(SEMIBOLD)
    }
}

impl<T: Styled> TypographyExt for T {}

#[cfg(test)]
mod tests {
    use super::{FontPreference, FontScale, FontSet, TextRole, REGULAR, SEMIBOLD};
    use gpui::{px, FontWeight, SharedString};

    fn preference(family: Option<&str>, fallback: Option<&str>) -> FontPreference {
        FontPreference {
            family: family.map(|name| SharedString::from(name.to_string())),
            fallback: fallback.map(|name| SharedString::from(name.to_string())),
            scale: FontScale::DEFAULT,
        }
    }

    #[test]
    fn a_custom_family_leads_the_ui_and_display_chains() {
        let set = FontSet::resolve_with(&preference(Some("Fira Sans"), None), |_| true);
        assert_eq!(set.ui.family.as_ref(), "Fira Sans");
        assert_eq!(set.display.family.as_ref(), "Fira Sans");
        assert_eq!(
            set.ui.fallbacks.fallback_list(),
            [
                "Segoe UI Variable Text",
                "Segoe UI",
                "Microsoft YaHei UI",
                "Yu Gothic UI",
                "Segoe UI Symbol"
            ]
        );
        assert_eq!(
            set.code,
            FontSet::preferred().code,
            "code keeps its own chain"
        );
    }

    #[test]
    fn a_missing_custom_family_keeps_the_system_face() {
        let set = FontSet::resolve_with(&preference(Some("Fira Sans"), None), |family| {
            family != "Fira Sans"
        });
        assert_eq!(set.ui.family.as_ref(), "Segoe UI Variable Text");
        assert_eq!(set.display.family.as_ref(), "Segoe UI Variable Display");
    }

    #[test]
    fn the_fallback_family_comes_before_the_glyph_fallbacks() {
        let set = FontSet::resolve_with(&preference(None, Some("LXGW WenKai")), |_| true);
        assert_eq!(set.ui.family.as_ref(), "Segoe UI Variable Text");
        assert_eq!(
            set.ui.fallbacks.fallback_list(),
            [
                "Segoe UI",
                "LXGW WenKai",
                "Microsoft YaHei UI",
                "Yu Gothic UI",
                "Segoe UI Symbol"
            ]
        );
        // The same name twice is listed once.
        let set = FontSet::resolve_with(
            &preference(Some("Segoe UI"), Some("Microsoft YaHei UI")),
            |_| true,
        );
        assert_eq!(set.ui.family.as_ref(), "Segoe UI");
        assert_eq!(
            set.ui.fallbacks.fallback_list(),
            [
                "Segoe UI Variable Text",
                "Microsoft YaHei UI",
                "Yu Gothic UI",
                "Segoe UI Symbol"
            ]
        );
    }

    #[test]
    fn the_default_preference_is_the_system_set() {
        assert_eq!(
            FontSet::resolve_with(&FontPreference::default(), |_| true),
            FontSet::preferred()
        );
    }

    #[test]
    fn the_scale_multiplies_every_role_size() {
        let large = FontScale::from_permille(1500).unwrap();
        let small = FontScale::from_permille(800).unwrap();
        assert_eq!(TextRole::Body.size_at(large), px(19.5));
        assert_eq!(TextRole::Display.size_at(large), px(36.));
        assert_eq!(TextRole::Body.size_at(small), px(10.4));
        assert_eq!(TextRole::Meta.size_at(FontScale::DEFAULT), px(12.));
    }

    #[test]
    fn font_scale_round_trips_its_setting_value() {
        for (value, percent, written) in [
            ("0.8", 80, "0.8"),
            ("0.875", 88, "0.875"),
            ("1", 100, "1"),
            ("1.0", 100, "1"),
            ("1.125", 113, "1.125"),
            ("1.25", 125, "1.25"),
            ("1.5", 150, "1.5"),
        ] {
            let scale = FontScale::from_setting(value).expect(value);
            assert_eq!(scale.percent(), percent, "{value}");
            assert_eq!(scale.as_setting(), written, "{value}");
        }
        for value in ["", "0.75", "1.6", "large", "1e0"] {
            assert_eq!(FontScale::from_setting(value), None, "{value:?}");
        }
        assert_eq!(FontScale::from_permille(799), None);
        assert_eq!(FontScale::from_permille(1501), None);
        assert_eq!(FontScale::from_percent(125).unwrap().as_setting(), "1.25");
        assert_eq!(FontScale::DEFAULT.factor(), 1.0);
    }

    #[test]
    fn only_the_two_desktop_weights_are_used() {
        assert_eq!(REGULAR, FontWeight(400.0));
        assert_eq!(SEMIBOLD, FontWeight(600.0));
        for role in TextRole::ALL {
            assert!(
                role.weight() == REGULAR || role.weight() == SEMIBOLD,
                "{role:?}"
            );
        }
    }

    #[test]
    fn missing_variable_fonts_fall_back_along_the_chain() {
        // Windows 10: no Segoe UI Variable, no Cascadia.
        let set = FontSet::resolve(|family| matches!(family, "Segoe UI" | "Consolas"));
        assert_eq!(set.ui.family.as_ref(), "Segoe UI");
        assert_eq!(set.display.family.as_ref(), "Segoe UI");
        assert_eq!(set.code.family.as_ref(), "Consolas");
        assert_eq!(
            set.ui.fallbacks.fallback_list(),
            [
                "Segoe UI Variable Text",
                "Microsoft YaHei UI",
                "Yu Gothic UI",
                "Segoe UI Symbol"
            ]
        );
    }

    #[test]
    fn chinese_prefers_yahei_over_yu_gothic() {
        let set = FontSet::preferred();
        for face in [&set.ui, &set.display, &set.code] {
            let list = face.fallbacks.fallback_list();
            let yahei = list.iter().position(|f| f == "Microsoft YaHei UI");
            let yu = list.iter().position(|f| f == "Yu Gothic UI");
            assert!(yahei.is_some() && yahei < yu, "{list:?}");
        }
    }

    #[test]
    fn nothing_installed_keeps_the_chain_head() {
        let set = FontSet::resolve(|_| false);
        assert_eq!(set.ui.family.as_ref(), "Segoe UI Variable Text");
        assert_eq!(set.code.family.as_ref(), "Cascadia Mono");
    }

    #[test]
    fn roles_carry_tabular_figures() {
        for role in TextRole::ALL {
            let font = role.font();
            assert!(
                font.features.tag_value_list().contains(&("tnum".into(), 1)),
                "{role:?}"
            );
            assert!(font.fallbacks.is_some(), "{role:?}");
        }
    }

    #[test]
    fn prose_role_scales_and_uses_ui_chain_with_tnum() {
        let small = FontScale::from_permille(800).unwrap();
        let large = FontScale::from_permille(1500).unwrap();
        assert_eq!(TextRole::Prose.name(), "prose");
        assert_eq!(TextRole::Prose.size_at(small), px(11.2));
        assert_eq!(TextRole::Prose.size_at(FontScale::DEFAULT), px(14.));
        assert_eq!(TextRole::Prose.size_at(large), px(21.));
        assert_eq!(TextRole::Prose.line_height(), 1.6);
        assert_eq!(TextRole::Prose.weight(), REGULAR);
        let font = TextRole::Prose.font();
        assert_eq!(font.family, FontSet::preferred().ui.family);
        assert!(font.features.tag_value_list().contains(&("tnum".into(), 1)));
        let fallbacks = font.fallbacks.unwrap();
        let list = fallbacks.fallback_list();
        let yahei = list.iter().position(|f| f == "Microsoft YaHei UI");
        let yu = list.iter().position(|f| f == "Yu Gothic UI");
        assert!(yahei.is_some() && yahei < yu, "{list:?}");
    }
}
