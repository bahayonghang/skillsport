//! Design tokens, typography, the gpui-kit theme mapping and the root surface.
//!
//! - [`tokens`]: the only colour / radius / spacing / geometry values.
//! - [`typography`]: the only sizes, weights and font families.
//! - [`contrast`]: WCAG measure used by the four-chain contrast gate.
//! - [`kit`]: `DESIGN.md` roles -> gpui-kit theme.

pub mod contrast;
pub mod kit;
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
    cx.global_mut::<Appearance>().mode = mode;
    let tokens = tokens(cx);
    kit::change_mode(mode, &tokens, cx);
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
