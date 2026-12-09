//! Window material state, tokens and the root surface plugin.

pub mod tokens;
pub mod typography;

use gpui::{
    transparent_black, App, Div, FontFallbacks, Global, IntoElement, Render, Stateful, Styled as _,
    Window, WindowAppearance,
};
use gpui_base::RootPlugin;

use crate::platform::material::Backdrop;
use tokens::{Mode, Tokens};

/// The resolved material and light/dark mode for the app's windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    pub backdrop: Backdrop,
    pub mode: Mode,
}

impl Global for Appearance {}

impl Appearance {
    pub fn tokens(&self) -> Tokens {
        Tokens::for_mode(self.mode)
    }
}

pub fn mode_for(appearance: WindowAppearance) -> Mode {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Mode::Dark,
        WindowAppearance::Light | WindowAppearance::VibrantLight => Mode::Light,
    }
}

/// Current tokens. Panics if [`Appearance`] was not installed at startup.
pub fn tokens(cx: &App) -> Tokens {
    cx.global::<Appearance>().tokens()
}

/// Paints the root surface: transparent under Mica so the system material
/// shows, solid `window-bg` when opaque. Registered after `gpui_kit::init`, so
/// its `style` runs after (and overrides) gpui-component's own root fill.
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
            transparent_black()
        } else {
            tokens.window_bg
        };
        let style = surface.style();
        style.background = Some(fill.into());
        style.text.color = Some(tokens.ink);
        style.text.font_family = Some(typography::ui_family());
        style.text.font_fallbacks = Some(FontFallbacks::from_fonts(vec![
            "Segoe UI".to_string(),
            typography::CJK_FONT_FAMILY.to_string(),
            "Segoe UI Symbol".to_string(),
        ]));
    }

    fn has_open_layers(&self, _: &App) -> bool {
        false
    }
}

/// Register [`MaterialRootPlugin`]; call once after `gpui_kit::init`.
pub fn register_root_plugin(cx: &mut App) {
    gpui_base::Root::register_plugin::<MaterialRootPlugin>(cx, |_, _| MaterialRootPlugin);
}
