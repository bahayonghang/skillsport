use super::{radius, Tint, Tokens};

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

#[test]
fn tile_surface_precomposites_on_opaque_card_and_preserves_mica_wash() {
    let light_mica = Tokens::light();
    assert_eq!(
        light_mica.tile_surface(light_mica.accent_wash),
        light_mica.accent_wash
    );
    assert!(!light_mica.tile_surface(light_mica.accent_wash).is_opaque());

    for tokens in [Tokens::light().opaque(), Tokens::dark().opaque()] {
        for wash in [
            tokens.accent_wash,
            tokens.secondary_wash,
            tokens.tile_bg,
            tokens.hover,
        ] {
            let surface = tokens.tile_surface(wash);
            assert!(
                surface.is_opaque(),
                "opaque tile_surface must be solid: {surface}"
            );
        }
        // Raw translucent washes passed into an opaque token set composite onto card_bg.
        let raw_wash = Tint::rgba(0x0E6B47, 0.12);
        let composited = tokens.tile_surface(raw_wash);
        assert!(composited.is_opaque());
        assert_eq!(composited, raw_wash.over(tokens.card_bg));
    }
}

#[test]
fn repo_dot_color_cycles_five_semantic_roles() {
    for tokens in [
        Tokens::light(),
        Tokens::dark(),
        Tokens::light().opaque(),
        Tokens::dark().opaque(),
    ] {
        let expected = [
            tokens.accent,
            tokens.secondary,
            tokens.info_text,
            tokens.warning_text,
            tokens.muted,
        ];
        for (index, want) in expected.iter().enumerate() {
            assert_eq!(tokens.repo_dot_color(index), *want);
            assert_eq!(tokens.repo_dot_color(index + expected.len()), *want);
        }
    }
}

#[test]
fn scrollbar_thumb_stays_opaque_on_opaque_chain_and_translucent_on_mica() {
    for mode in [super::Mode::Light, super::Mode::Dark] {
        let mica = Tokens::for_mode(mode);
        let idle_mica = mica.scrollbar_thumb(false);
        let active_mica = mica.scrollbar_thumb(true);
        assert!(!idle_mica.is_opaque());
        assert!(!active_mica.is_opaque());
        assert_ne!(idle_mica, active_mica);

        let opaque = mica.opaque();
        for active in [false, true] {
            let thumb = opaque.scrollbar_thumb(active);
            assert!(thumb.is_opaque(), "{mode:?} active={active}: {thumb}");
            assert_eq!(gpui::Rgba::from(thumb).a, 1.0);
        }
        assert_ne!(opaque.scrollbar_thumb(false), opaque.scrollbar_thumb(true));
    }
}

#[test]
fn softer_concentric_radii_scale() {
    assert_eq!(f32::from(radius::CHECK), 4.0);
    assert_eq!(f32::from(radius::TOOLTIP), 4.0);
    assert_eq!(f32::from(radius::CONTROL), 6.0);
    assert_eq!(f32::from(radius::WELL), 8.0);
    assert_eq!(f32::from(radius::MENU), 8.0);
    assert_eq!(f32::from(radius::CARD), 12.0);
    assert_eq!(f32::from(radius::DIALOG), 12.0);
    assert_eq!(f32::from(radius::PILL), 999.0);
}
