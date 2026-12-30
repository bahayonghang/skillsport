//! Design tokens, typography, the gpui-kit theme mapping and the root surface.
//!
//! - [`tokens`]: the only colour / radius / spacing / geometry values.
//! - [`typography`]: the only sizes, weights and font families.
//! - [`contrast`]: WCAG measure used by the four-chain contrast gate.
//! - [`kit`]: `DESIGN.md` roles -> gpui-kit theme.
//! - [`motion`]: durations, easing and the reduced-motion helper.
//!
//! Views never cache colours: they read [`tokens`] in `render`, so a runtime
//! [`set_appearance`] (theme or material change) reaches them on the next
//! frame. `models::appearance::AppearanceModel` is the only caller at runtime.

pub mod contrast;
pub mod kit;
pub mod markdown;
pub mod motion;
pub mod tokens;
pub mod typography;

use gpui::{
    App, Div, Global, IntoElement, Render, Stateful, Styled as _, Window, WindowAppearance,
};
use gpui_base::{LayoutDirection, RootPlugin};

use crate::platform::material::Backdrop;
use tokens::{Mode, Tint, Tokens};

/// The resolved material and light/dark mode for the app's windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    pub backdrop: Backdrop,
    pub mode: Mode,
}

impl Global for Appearance {}

impl Appearance {
    /// Mica reference tokens under Mica; the pre-composited `opaque()` set
    /// whenever the window is opaque.
    pub fn tokens(&self) -> Tokens {
        let tokens = Tokens::for_mode(self.mode);
        if self.backdrop.root_is_transparent() {
            tokens
        } else {
            tokens.opaque()
        }
    }
}

pub fn mode_for(appearance: WindowAppearance) -> Mode {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Mode::Dark,
        WindowAppearance::Light | WindowAppearance::VibrantLight => Mode::Light,
    }
}

/// Current tokens. Panics if [`init`] did not run.
pub fn tokens(cx: &App) -> Tokens {
    cx.global::<Appearance>().tokens()
}

/// Call once before `gpui_kit::init` (cold-start fast path, see
/// [`kit::preinstall`]); [`init`] completes it.
pub fn preinstall(cx: &mut App) {
    kit::preinstall(cx);
}

/// Install the theme once, right after `gpui_kit::init`: lock the layout
/// direction to LTR (gpui-base derives it from the OS locale), probe the font
/// chains, set the [`Appearance`] global, register [`MaterialRootPlugin`] and
/// map the tokens onto the gpui-kit theme.
pub fn init(backdrop: Backdrop, mode: Mode, cx: &mut App) {
    LayoutDirection::Ltr.set_global(cx);
    typography::install_fonts(cx);
    cx.set_global(Appearance { backdrop, mode });
    register_root_plugin(cx);
    let tokens = tokens(cx);
    kit::change_mode(mode, &tokens, cx);
}

/// Change light/dark: update the global and re-map the gpui-kit theme
/// (which refreshes every window).
pub fn set_mode(mode: Mode, cx: &mut App) {
    let backdrop = cx.global::<Appearance>().backdrop;
    set_appearance(Appearance { backdrop, mode }, cx);
}

/// Switch mode and / or material at runtime, without a restart: the global
/// changes (so [`MaterialRootPlugin`] paints the root solid or transparent and
/// [`tokens`] returns `opaque()` or the Mica set), then the gpui-kit theme is
/// re-mapped. A mode change reloads the library theme first
/// ([`kit::change_mode`]); a material-only change just re-applies the
/// mapping. Both refresh every window. No-op when nothing changed.
///
/// The window background itself (`set_background_appearance`) is per window
/// and belongs to the caller (`AppearanceModel`).
pub fn set_appearance(appearance: Appearance, cx: &mut App) {
    let previous = *cx.global::<Appearance>();
    if previous == appearance {
        return;
    }
    cx.set_global(appearance);
    let tokens = tokens(cx);
    if previous.mode != appearance.mode {
        kit::change_mode(appearance.mode, &tokens, cx);
    } else {
        kit::apply(&tokens, cx);
    }
}

/// Apply a font preference at runtime (spec D12): re-probe the faces with
/// the custom / fallback family, then re-map the gpui-kit theme (UI / code
/// family and the scaled rem) and refresh every window. Views read
/// [`typography`] in `render`, so the next frame uses the new faces and sizes.
pub fn set_font_preference(preference: typography::FontPreference, cx: &mut App) {
    typography::install_font_preference(preference, cx);
    let tokens = tokens(cx);
    kit::apply(&tokens, cx);
    cx.refresh_windows();
}

/// Paints the root surface: transparent under Mica so the system material
/// shows, solid `window-bg` when opaque; sets the root text contract. It is
/// registered after `gpui_kit::init`, so its `style` runs after (and
/// overrides) gpui-component's own root fill.
pub struct MaterialRootPlugin;

impl Render for MaterialRootPlugin {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::div()
    }
}

impl RootPlugin for MaterialRootPlugin {
    fn style(&self, surface: &mut Stateful<Div>, _: &mut Window, cx: &mut App) {
        let appearance = *cx.global::<Appearance>();
        let tokens = appearance.tokens();
        let fill = if appearance.backdrop.root_is_transparent() {
            Tint::TRANSPARENT
        } else {
            tokens.window_bg
        };
        let style = surface.style();
        style.background = Some(fill.into());
        style.text.color = Some(tokens.ink.into());
        typography::apply_root_text(style);
    }

    fn has_open_layers(&self, _: &App) -> bool {
        false
    }
}

/// Register [`MaterialRootPlugin`]; [`init`] calls it.
pub fn register_root_plugin(cx: &mut App) {
    gpui_base::Root::register_plugin::<MaterialRootPlugin>(cx, |_, _| MaterialRootPlugin);
}
