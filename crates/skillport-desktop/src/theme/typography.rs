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
    Body,
    Meta,
    /// Code, paths and IDs only; names and descriptions use the UI face.
    Code,
}

impl TextRole {
    pub const ALL: [TextRole; 6] = [
        TextRole::Display,
        TextRole::Section,
        TextRole::Title,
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
            TextRole::Body => "body",
            TextRole::Meta => "meta",
            TextRole::Code => "code",
        }
    }

    pub fn size(self) -> Pixels {
        gpui::px(match self {
            TextRole::Display => 24.,
            TextRole::Section => 20.,
            TextRole::Title => 15.,
            TextRole::Body => 13.,
            TextRole::Meta | TextRole::Code => 12.,
        })
    }

    /// Line height as a multiple of [`TextRole::size`].
    pub fn line_height(self) -> f32 {
        match self {
            TextRole::Display => 1.25,
            TextRole::Section => 1.3,
            TextRole::Title | TextRole::Meta => 1.4,
            TextRole::Body => 1.45,
            TextRole::Code => 1.5,
        }
    }

    /// Default weight; [`TypographyExt::semibold`] reinforces a single run.
    pub fn weight(self) -> FontWeight {
        match self {
            TextRole::Display | TextRole::Section | TextRole::Title => SEMIBOLD,
            TextRole::Body | TextRole::Meta | TextRole::Code => REGULAR,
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
            TextRole::Title | TextRole::Body | TextRole::Meta => Slot::Ui,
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
    /// is installed). Fallbacks = the rest of the chain, then the glyph
    /// fallbacks, so CJK always resolves to `Microsoft YaHei UI` first.
    fn pick(chain: &[&str], installed: &dyn Fn(&str) -> bool) -> Self {
        let family = chain
            .iter()
            .copied()
            .find(|family| installed(family))
            .unwrap_or(chain[0]);
        let fallbacks = chain
            .iter()
            .copied()
            .filter(|candidate| *candidate != family)
            .chain(FONT_CHAINS.glyph_fallbacks.iter().copied())
            .map(str::to_string)
            .collect();
        Self {
            family: SharedString::from(family.to_string()),
            fallbacks: FontFallbacks::from_fonts(fallbacks),
        }
    }
}

/// The faces the app renders with, one per chain.
#[derive(Debug, Clone, PartialEq)]
pub struct FontSet {
    pub ui: Face,
    pub display: Face,
    pub code: Face,
}

impl FontSet {
    /// Choose each chain's first installed family.
    pub fn resolve(installed: impl Fn(&str) -> bool) -> Self {
        Self {
            ui: Face::pick(FONT_CHAINS.ui, &installed),
            display: Face::pick(FONT_CHAINS.display, &installed),
            code: Face::pick(FONT_CHAINS.code, &installed),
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

/// Probe the host once at start-up and make the result current.
pub fn install_fonts(cx: &App) -> Arc<FontSet> {
    let set = Arc::new(FontSet::resolve(|family| family_installed(family, cx)));
    match FONT_SET.write() {
        Ok(mut current) => *current = set.clone(),
        Err(poisoned) => *poisoned.into_inner() = set.clone(),
    }
    set
}

/// The global `tnum` feature list.
pub fn tabular_figures() -> FontFeatures {
    static TNUM: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    TNUM.clone()
}

/// The `rem` the gpui-kit theme is driven from: the body size.
pub fn rem() -> Pixels {
    TextRole::Body.size()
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
    text.font_size = Some(role.size().into());
    text.line_height = Some(relative(role.line_height()));
}

/// Applies the type ramp to any element.
pub trait TypographyExt: Styled + Sized {
    /// Size, line height, weight, family, fallbacks and `tnum` of `role`.
    fn text_role(self, role: TextRole) -> Self {
        self.font(role.font())
            .text_size(role.size())
            .line_height(relative(role.line_height()))
    }

    /// 600 on top of a role (e.g. the selected navigation label).
    fn semibold(self) -> Self {
        self.font_weight(SEMIBOLD)
    }

    fn regular(self) -> Self {
        self.font_weight(REGULAR)
    }
}

impl<T: Styled> TypographyExt for T {}

#[cfg(test)]
mod tests {
    use super::{FontSet, TextRole, REGULAR, SEMIBOLD};
    use gpui::FontWeight;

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
}
