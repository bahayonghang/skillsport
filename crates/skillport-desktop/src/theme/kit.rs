//! Maps the token module onto the gpui-kit theme (one source of truth; no
//! second token set). Mapping, `DESIGN.md` role -> gpui-kit slot:
//!
//! | gpui-kit semantic / `ThemeColor` | `DESIGN.md` role |
//! | --- | --- |
//! | `background` | `content-bg` (translucent under Mica) |
//! | `foreground`, `surface_foreground`, `secondary_foreground`, `accent_foreground` | `ink` |
//! | `surface` (`popover`) | opaque flyout (`card-bg` over `window-bg`) |
//! | `primary` / `primary_foreground` | `accent` / `on-accent` |
//! | `secondary`, `muted` | `tile-bg` |
//! | `muted_foreground` | `muted` |
//! | `accent` (menu / list hover wash) | `hover` |
//! | `destructive` / `destructive_foreground` | `danger` / `on-accent` |
//! | `border` | `border` |
//! | `input` (control boundary) | `control-edge` |
//! | `ring` | `accent` |
//! | `selection` (selected text) | `selection` |
//! | `title_bar`, `title_bar_border`, `sidebar` | transparent (chrome sits on the material) |
//! | `list_hover` / `list_active` / `list_active_border` | `hover` / `selection` / `accent` |
//! | `table` / `list` | transparent (rows sit on `content-bg`) |
//! | `table_head_foreground` (including Markdown tables) | `ink` |
//!
//! Plus `shadow = false`, radius 6 / 8 px (`control` / `card`), the 13 px
//! body size at the user's font scale as rem, the resolved UI and code
//! families.

use gpui::App;
use gpui_component::{Theme, ThemeMode, ThemeRegistry};

use super::tokens::{radius, Mode, Tint, Tokens};
use super::typography::{self, TextRole};

fn theme_mode(mode: Mode) -> ThemeMode {
    match mode {
        Mode::Light => ThemeMode::Light,
        Mode::Dark => ThemeMode::Dark,
    }
}

/// Write `tokens` into the gpui-kit theme. `Theme::update` reconciles the
/// colour / token copies, rebuilds the Base projection (`Theme::sync_base`,
/// which 0.13's `Theme::update` calls itself) and refreshes every window.
pub fn apply(tokens: &Tokens, cx: &mut App) {
    let fonts = typography::fonts();
    Theme::update(cx, |theme| {
        let mut semantic = theme.semantic_tokens();
        let colors = &mut semantic.colors;
        colors.background = tokens.content_bg.into();
        colors.foreground = tokens.ink.into();
        colors.surface = tokens.flyout().into();
        colors.surface_foreground = tokens.ink.into();
        colors.primary = tokens.accent.into();
        colors.primary_foreground = tokens.on_accent.into();
        colors.secondary = tokens.tile_bg.into();
        colors.secondary_foreground = tokens.ink.into();
        colors.muted = tokens.tile_bg.into();
        colors.muted_foreground = tokens.muted.into();
        colors.accent = tokens.hover.into();
        colors.accent_foreground = tokens.ink.into();
        colors.destructive = tokens.danger.into();
        colors.destructive_foreground = tokens.on_accent.into();
        colors.border = tokens.border.into();
        colors.input = tokens.control_edge.into();
        colors.ring = tokens.accent.into();
        colors.selection = tokens.selection.into();

        semantic.radius.md = radius::CONTROL;
        semantic.radius.lg = radius::CARD;
        semantic.typography.sans = fonts.ui.family.clone();
        semantic.typography.mono = fonts.code.family.clone();
        semantic.typography.md.size = typography::rem();
        semantic.typography.mono_md.size = TextRole::Code.scaled_size();
        semantic.shadow = Default::default();
        theme.apply_semantic_tokens(&semantic);
        theme.shadow = false;

        // Component slots the semantic set has no role for.
        theme.colors.title_bar = Tint::TRANSPARENT.into();
        theme.colors.title_bar_border = Tint::TRANSPARENT.into();
        theme.colors.sidebar = Tint::TRANSPARENT.into();
        theme.colors.list = Tint::TRANSPARENT.into();
        theme.colors.table = Tint::TRANSPARENT.into();
        theme.colors.table_head_foreground = tokens.ink.into();
        theme.colors.list_hover = tokens.hover.into();
        theme.colors.list_active = tokens.selection.into();
        theme.colors.list_active_border = tokens.accent.into();
    });
}

/// Before `gpui_kit::init`: install the library theme with the code family
/// already named, so gpui-component's start-up monospace probe skips. That
/// probe resolves a family nothing installs, and gpui-pre's DirectWrite text
/// system answers a missing family by rescanning the system font collection
/// (~0.4 s on the W1-09 host, the largest app-side share of cold start). The
/// name only has to differ from the library default until [`apply`] writes
/// the resolved code family; no text is laid out before that.
pub fn preinstall(cx: &mut App) {
    let mut theme = Theme::default();
    theme.mono_font_family = typography::FONT_CHAINS.code[0].into();
    cx.set_global(theme);
}

/// After `gpui_kit::init`: a [`preinstall`]ed theme kept its empty light /
/// dark configs (`Theme::change` only reads the registry when it creates the
/// global), so point them at the registry defaults, as the plain path does.
fn adopt_registry_defaults(cx: &mut App) {
    let registry = ThemeRegistry::global(cx);
    let light = registry.default_light_theme().clone();
    let dark = registry.default_dark_theme().clone();
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
}

/// Switch the gpui-kit mode, then put the token mapping back on top:
/// `Theme::change` reloads the registered theme for the mode, which replaces
/// colours, so the mapping always runs after it.
pub fn change_mode(mode: Mode, tokens: &Tokens, cx: &mut App) {
    if Theme::global(cx).light_theme.name.is_empty() {
        adopt_registry_defaults(cx);
    }
    Theme::change(theme_mode(mode), None, cx);
    apply(tokens, cx);
}
