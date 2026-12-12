//! The gpui-kit theme is a projection of the token module: after
//! `theme::init` / `theme::set_mode` the library theme, its Base projection
//! and the layout direction carry the `DESIGN.md` contract.

use gpui::{Hsla, TestAppContext};
use gpui_base::LayoutDirection;
use gpui_component::Theme;
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::theme::tokens::{radius, Mode, Tokens};
use skillport_desktop::theme::typography::TextRole;
use skillport_desktop::theme::{self, Appearance};

fn assert_maps(tokens: &Tokens, cx: &gpui::App) {
    let kit = Theme::global(cx);
    assert!(!kit.shadow, "library shadows are off");
    assert_eq!(kit.background, Hsla::from(tokens.content_bg), "background");
    assert_eq!(kit.foreground, Hsla::from(tokens.ink), "foreground");
    assert_eq!(kit.popover, Hsla::from(tokens.flyout()), "popover");
    assert_eq!(kit.popover.a, 1.0, "popover is an opaque flyout");
    assert_eq!(kit.primary, Hsla::from(tokens.accent), "primary");
    assert_eq!(
        kit.primary_foreground,
        Hsla::from(tokens.on_accent),
        "on primary"
    );
    assert_eq!(kit.muted_foreground, Hsla::from(tokens.muted), "muted text");
    assert_eq!(
        kit.table_head_foreground,
        Hsla::from(tokens.ink),
        "Markdown table headings must remain legible on dark surfaces"
    );
    assert_eq!(kit.accent, Hsla::from(tokens.hover), "hover wash");
    assert_eq!(kit.danger, Hsla::from(tokens.danger), "danger");
    assert_eq!(kit.border, Hsla::from(tokens.border), "border");
    assert_eq!(kit.input, Hsla::from(tokens.control_edge), "control edge");
    assert_eq!(kit.ring, Hsla::from(tokens.accent), "focus ring");
    assert_eq!(
        kit.colors.title_bar.a, 0.0,
        "title bar sits on the material"
    );
    assert_eq!(kit.radius, radius::CONTROL);
    assert_eq!(kit.radius_lg, radius::CARD);
    assert_eq!(kit.font_size, TextRole::Body.size(), "13 px rem");

    // `Theme::update` rebuilt the Base projection (`Theme::sync_base`).
    let base = cx.global::<gpui_base::Theme>();
    assert_eq!(base.tokens.colors.background, Hsla::from(tokens.content_bg));
    assert_eq!(base.tokens.colors.input, Hsla::from(tokens.control_edge));
    assert!(base.tokens.shadow.md.is_empty(), "no Base shadows");
}

#[gpui::test]
fn init_projects_the_opaque_tokens_and_locks_ltr(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        // An RTL host locale must not mirror the shell.
        LayoutDirection::Rtl.set_global(cx);
        theme::init(Backdrop::Opaque, Mode::Dark, cx);

        assert_eq!(LayoutDirection::global(cx), LayoutDirection::Ltr);
        assert!(Theme::global(cx).is_dark());
        let tokens = Tokens::dark().opaque();
        assert_eq!(theme::tokens(cx), tokens, "opaque window uses opaque()");
        assert_maps(&tokens, cx);
    });
}

/// `theme::preinstall` (before `gpui_kit::init`, W1-09) names the code family
/// up front so gpui-component skips its monospace probe, which resolves a
/// family that is not installed and makes DirectWrite rescan the system fonts
/// (~0.4 s of cold start). The result after `theme::init` must equal the
/// normal path: the registry's default configs and the same mapping.
#[gpui::test]
fn preinstall_keeps_the_library_defaults_and_the_mapping(cx: &mut TestAppContext) {
    let (plain_light, plain_dark, plain_colors) = cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Mica, Mode::Dark, cx);
        let kit = Theme::global(cx);
        (
            kit.light_theme.name.clone(),
            kit.dark_theme.name.clone(),
            kit.colors,
        )
    });
    let fresh = TestAppContext::single();
    fresh.update(|cx| {
        theme::preinstall(cx);
        assert_ne!(
            Theme::global(cx).mono_font_family,
            "Consolas",
            "the library default would be probed"
        );
        gpui_kit::init(cx);
        theme::init(Backdrop::Mica, Mode::Dark, cx);
        let kit = Theme::global(cx);
        let registry = gpui_component::ThemeRegistry::global(cx);
        assert!(std::rc::Rc::ptr_eq(
            &kit.light_theme,
            registry.default_light_theme()
        ));
        assert!(std::rc::Rc::ptr_eq(
            &kit.dark_theme,
            registry.default_dark_theme()
        ));
        assert_eq!(kit.light_theme.name, plain_light);
        assert_eq!(kit.dark_theme.name, plain_dark);
        assert_eq!(kit.colors, plain_colors, "same colours as the plain path");
        assert_maps(&Tokens::dark(), cx);
    });
}

#[gpui::test]
fn set_mode_remaps_after_the_library_reload(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Mica, Mode::Light, cx);
        assert_maps(&Tokens::light(), cx);

        theme::set_mode(Mode::Dark, cx);
        assert_eq!(cx.global::<Appearance>().mode, Mode::Dark);
        assert!(Theme::global(cx).is_dark());
        assert_maps(&Tokens::dark(), cx);
    });
}

#[gpui::test]
fn set_appearance_switches_the_material_at_runtime(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Mica, Mode::Light, cx);

        // Mica -> opaque, same mode: the opaque set is mapped, no restart.
        theme::set_appearance(
            Appearance {
                backdrop: Backdrop::Opaque,
                mode: Mode::Light,
            },
            cx,
        );
        assert_eq!(theme::tokens(cx), Tokens::light().opaque());
        assert_maps(&Tokens::light().opaque(), cx);

        // Opaque -> Mica Alt and light -> dark together.
        theme::set_appearance(
            Appearance {
                backdrop: Backdrop::MicaAlt,
                mode: Mode::Dark,
            },
            cx,
        );
        assert!(Theme::global(cx).is_dark());
        assert_eq!(
            theme::tokens(cx),
            Tokens::dark(),
            "Mica Alt uses the Mica set"
        );
        assert_maps(&Tokens::dark(), cx);
    });
}
