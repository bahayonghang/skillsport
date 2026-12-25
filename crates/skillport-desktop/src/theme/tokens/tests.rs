use super::{radius, spacing, Tint, Tokens};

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
fn a_day_without_calls_differs_from_the_chart_and_from_a_day_with_some() {
    use crate::theme::contrast::contrast_ratio;
    for tokens in [
        Tokens::light(),
        Tokens::dark(),
        Tokens::light().opaque(),
        Tokens::dark().opaque(),
    ] {
        let [none, few, ..] = tokens.usage_levels();
        for other in [tokens.chart_canvas(), few] {
            let ratio = contrast_ratio(none, other);
            assert!(ratio >= 1.15, "{none} next to {other}: {ratio:.2}");
        }
    }
}

#[test]
fn scrim_is_translucent_in_mica_and_opaque_in_opaque_chains() {
    for (tokens, want_alpha, want_opaque) in [
        (Tokens::light(), 0.32, "#A5A5A5"),
        (Tokens::dark(), 0.45, "#121212"),
    ] {
        let mica_scrim = tokens.scrim();
        assert!(
            !mica_scrim.is_opaque(),
            "Mica scrim must be translucent: {mica_scrim}"
        );
        assert!(
            mica_scrim.alpha() > 0.0 && mica_scrim.alpha() < 1.0,
            "{mica_scrim}"
        );
        assert!(
            (mica_scrim.alpha() - want_alpha).abs() < 1e-4,
            "{mica_scrim}"
        );
        assert_eq!(mica_scrim.rgb_hex(), 0x000000);

        let opaque = tokens.opaque();
        let opaque_scrim = opaque.scrim();
        assert!(opaque_scrim.is_opaque(), "{opaque_scrim}");
        let sum = |tint: Tint| tint.channels().iter().map(|c| u32::from(*c)).sum::<u32>();
        assert!(sum(opaque_scrim) < sum(opaque.window_bg), "{opaque_scrim}");
        assert_eq!(opaque_scrim.to_string(), want_opaque);
    }
}

#[test]
fn dialog_surface_highlight_tree_guide_and_facet_badges_respect_chain_alpha() {
    for mode in [super::Mode::Light, super::Mode::Dark] {
        let mica = Tokens::for_mode(mode);
        let opaque = mica.opaque();

        assert!(mica.flyout().is_opaque());
        assert!(opaque.flyout().is_opaque());
        assert!(mica.chart_canvas().is_opaque());
        assert!(opaque.chart_canvas().is_opaque());

        let mica_dialog = mica.dialog_surface();
        assert!(mica_dialog.alpha() > 0.0 && mica_dialog.alpha() < 1.0);
        assert!(opaque.dialog_surface().is_opaque());
        assert_eq!(opaque.dialog_surface(), opaque.flyout());

        let mica_rim = mica.dialog_top_highlight();
        assert!(mica_rim.alpha() > 0.0 && mica_rim.alpha() < 1.0);
        assert!(opaque.dialog_top_highlight().is_opaque());

        let mica_guide = mica.tree_guide();
        assert!((0.20..=0.28).contains(&mica_guide.alpha()), "{mica_guide}");
        assert!(opaque.tree_guide().is_opaque());
        assert_eq!(opaque.tree_guide(), mica_guide.over(opaque.content_bg));

        assert!(!mica.facet_active_border().is_opaque());
        assert!(opaque.facet_active_border().is_opaque());

        for tokens in [mica, opaque] {
            for wash in [tokens.warning_wash, tokens.secondary_wash] {
                let badge = tokens.facet_badge_surface(wash);
                assert!(badge.is_opaque(), "Facet badge must be opaque: {badge}");
            }
        }
    }
}

/// Fraction of the window material that survives every layer painted between it
/// and the content of a step-back dialog.
fn backdrop_share(tokens: &Tokens) -> f32 {
    let layers = [
        Some(tokens.step_back_scrim()),
        tokens.step_back_shadow(),
        Some(tokens.step_back_surface()),
    ];
    layers
        .iter()
        .flatten()
        .map(|tint| 1. - tint.alpha())
        .product()
}

#[test]
fn step_back_dialog_lets_the_material_through_in_mica_only() {
    for mode in [super::Mode::Light, super::Mode::Dark] {
        let mica = Tokens::for_mode(mode);
        assert_eq!(mica.step_back_scrim(), Tint::rgba(0x000000, 0.12));
        assert_eq!(
            mica.step_back_surface(),
            Tint::rgba(mica.flyout().rgb_hex(), 0.60)
        );
        let share = backdrop_share(&mica);
        assert!((0.15..=0.40).contains(&share), "{mode:?}: {share}");
        assert!((share - 0.352).abs() < 1e-3, "{mode:?}: {share}");

        // Opaque chains render exactly like any other dialog.
        let opaque = mica.opaque();
        assert_eq!(opaque.step_back_scrim(), opaque.scrim());
        assert_eq!(opaque.step_back_surface(), opaque.dialog_surface());
        assert_eq!(opaque.step_back_shadow(), Some(opaque.dialog_shadow()));
        assert!(opaque.step_back_scrim().is_opaque());
        assert!(opaque.step_back_surface().is_opaque());
        assert_eq!(opaque.step_back_ground(), opaque.dialog_surface());
    }
}

#[test]
fn shared_dialog_tokens_keep_their_values() {
    for (tokens, scrim, surface, shadow, flyout) in [
        (Tokens::light(), 0.32, 0.94, 0.22, 0xFCFCFC),
        (Tokens::dark(), 0.45, 0.92, 0.50, 0x303030),
    ] {
        assert_eq!(tokens.scrim(), Tint::rgba(0x000000, scrim));
        assert_eq!(tokens.dialog_surface(), Tint::rgba(flyout, surface));
        assert_eq!(tokens.dialog_shadow(), Tint::rgba(0x000000, shadow));
        assert_eq!(tokens.flyout(), Tint::solid(flyout));
    }
}

#[test]
fn surface_hairline_stays_visible_between_a_dialog_and_its_card() {
    use crate::theme::contrast::contrast_ratio;
    for tokens in [
        Tokens::light(),
        Tokens::dark(),
        Tokens::light().opaque(),
        Tokens::dark().opaque(),
    ] {
        let dialog = tokens
            .dialog_surface()
            .over(tokens.scrim().over(tokens.window_bg));
        let step_back = tokens.step_back_ground();
        for (dialog, surface) in [(dialog, tokens.dialog_surface()), (step_back, step_back)] {
            let card = tokens.card_bg.over(dialog);
            let line = tokens.surface_hairline(surface).over(card);
            for (ground, min) in [(dialog, 1.1), (card, 1.05)] {
                let ratio = contrast_ratio(line, ground);
                assert!(ratio >= min, "{line} on {ground} = {ratio:.2}");
            }
        }
    }

    // The card and the dialog share one colour here, so only the outline tells
    // them apart; the window-composited `border` token is almost the same colour.
    let dark = Tokens::dark().opaque();
    let dialog = dark.dialog_surface();
    assert_eq!(dark.card_bg, dialog);
    let line = dark.surface_hairline(dialog);
    assert!(line.is_opaque());
    assert!(contrast_ratio(line, dialog) > 1.25);
    assert!(contrast_ratio(dark.border, dialog) < 1.1);
}

#[test]
fn surface_hairline_on_step_back_ground_has_exact_rgb_and_stays_distinct() {
    use crate::theme::contrast::contrast_ratio;
    let cases = [
        (
            "light/mica",
            Tokens::light(),
            false,
            0xEDEDED,
            0xDADADA,
            1.15,
        ),
        ("dark/mica", Tokens::dark(), false, 0x282828, 0x3B3B3B, 1.20),
        (
            "light/opaque",
            Tokens::light().opaque(),
            true,
            0xFCFCFC,
            0xE8E8E8,
            1.15,
        ),
        (
            "dark/opaque",
            Tokens::dark().opaque(),
            true,
            0x303030,
            0x434343,
            1.25,
        ),
    ];
    for (chain, tokens, opaque_chain, want_ground, want_line, min_ratio) in cases {
        let ground = tokens.step_back_ground();
        let line = tokens.surface_hairline(ground);
        assert_eq!(
            ground,
            Tint::solid(want_ground),
            "{chain}: step_back_ground"
        );
        assert_eq!(
            line,
            Tint::solid(want_line),
            "{chain}: surface_hairline(step_back_ground())"
        );
        assert_ne!(line, ground, "{chain}: hairline must differ from ground");
        if opaque_chain {
            assert_eq!(line.alpha(), 1.0, "{chain}: opaque hairline alpha == 1.0");
            assert!(line.is_opaque(), "{chain}: opaque hairline must be solid");
        }
        let ratio = contrast_ratio(line, ground);
        assert!(
            ratio >= min_ratio,
            "{chain}: {line} on {ground} = {ratio:.2} < {min_ratio}"
        );
    }
}

#[test]
fn sidebar_spacing_snaps_to_4px_grid_with_gestalt_hierarchy() {
    for (name, value) in [
        ("XS", spacing::XS),
        ("SM", spacing::SM),
        ("MD", spacing::MD),
        ("LG", spacing::LG),
        ("XL", spacing::XL),
        ("XXL", spacing::XXL),
        ("PAGE", spacing::PAGE),
        ("ROW_X", spacing::ROW_X),
        ("GROUP_GAP", spacing::GROUP_GAP),
    ] {
        let px = f32::from(value);
        assert_eq!(px % 4.0, 0.0, "{name} ({px}px) must be on the 4px grid");
    }
    assert_eq!(f32::from(spacing::ROW_X), 12.0);
    assert_eq!(f32::from(spacing::GROUP_GAP), 16.0);
    assert!(f32::from(spacing::GROUP_GAP) >= f32::from(spacing::XS) * 2.0);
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

#[test]
fn flyout_accent_pill_composites_raw_accent_wash_over_flyout_across_all_four_chains() {
    for (mode, want_rgb) in [
        (super::Mode::Light, 0xDFEBE6),
        (super::Mode::Dark, 0x36443E),
    ] {
        let raw_wash = Tokens::for_mode(mode).accent_wash;
        for tokens in [Tokens::for_mode(mode), Tokens::for_mode(mode).opaque()] {
            let pill = tokens.flyout_accent_pill();
            assert!(pill.is_opaque(), "{mode:?}: pill must be opaque: {pill}");
            assert_eq!(gpui::Rgba::from(pill).a, 1.0);
            assert_eq!(pill, raw_wash.over(tokens.flyout()));
            assert_eq!(pill, Tint::solid(want_rgb), "{mode:?}: {pill}");
        }
    }

    // Regression guard: opaque.accent_wash is pre-composited onto content_bg (#303E38);
    // calling opaque.accent_wash.over(flyout) would silently keep #303E38 instead of #36443E.
    let dark_opaque = Tokens::dark().opaque();
    assert_eq!(dark_opaque.accent_wash, Tint::solid(0x303E38));
    assert_ne!(dark_opaque.flyout_accent_pill(), dark_opaque.accent_wash);
    assert_eq!(dark_opaque.flyout_accent_pill(), Tint::solid(0x36443E));
}

#[test]
fn bulk_dock_clearance_enforces_floor_and_grows_for_wrapped_heights() {
    use super::size;
    assert_eq!(f32::from(size::BULK_DOCK_CLEARANCE) % 4.0, 0.0);
    assert_eq!(
        size::bulk_dock_clearance(gpui::px(50.)),
        size::BULK_DOCK_CLEARANCE
    );
    assert_eq!(size::bulk_dock_clearance(gpui::px(90.)), gpui::px(122.));
    assert_eq!(size::bulk_dock_clearance(gpui::px(90.2)), gpui::px(123.));
}
