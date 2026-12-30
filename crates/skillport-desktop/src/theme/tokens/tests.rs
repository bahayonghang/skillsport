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
fn a_dimmed_workspace_remains_visible_even_when_panels_are_solid() {
    for tokens in [Tokens::light(), Tokens::dark()] {
        for tokens in [tokens, tokens.opaque()] {
            let black = Tint::solid(0x000000);
            let white = Tint::solid(0xFFFFFF);
            let dim = tokens.scrim();
            assert_ne!(dim.over(white), white);
            assert_ne!(dim.over(black), dim.over(white));
            let surface = tokens.dialog_surface();
            assert_eq!(
                surface.over(dim.over(black)) == surface.over(dim.over(white)),
                tokens.is_opaque_chain()
            );
        }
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

        let mica_glass = mica.dialog_glass_surface();
        assert!(mica_glass.alpha() > 0.0 && mica_glass.alpha() < mica_dialog.alpha());
        assert!(opaque.dialog_glass_surface().is_opaque());
        assert_eq!(opaque.dialog_glass_surface(), opaque.flyout());

        let mica_modal_card = mica.modal_card_surface();
        assert!(mica_modal_card.alpha() > 0.0 && mica_modal_card.alpha() < mica.card_bg.alpha());
        assert!(opaque.modal_card_surface().is_opaque());
        assert_eq!(opaque.modal_card_surface(), opaque.card_bg);

        let mica_dialog_border = mica.dialog_border();
        assert!(mica_dialog_border.alpha() > 0.0 && mica_dialog_border.alpha() < 1.0);
        assert!(opaque.dialog_border().is_opaque());
        assert_eq!(
            opaque.dialog_border(),
            opaque.surface_hairline(opaque.window_bg)
        );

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

#[test]
fn surface_hairline_stays_visible_between_a_dialog_and_its_card() {
    use crate::theme::contrast::contrast_ratio;
    for tokens in [
        Tokens::light(),
        Tokens::dark(),
        Tokens::light().opaque(),
        Tokens::dark().opaque(),
    ] {
        let dialog = tokens.dialog_ground();
        for surface in [tokens.dialog_surface(), dialog] {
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

#[test]
fn shared_control_surfaces_stay_opaque_distinct_and_recede_when_disabled() {
    use crate::theme::contrast::contrast_ratio;
    for mode in [super::Mode::Light, super::Mode::Dark] {
        let mica = Tokens::for_mode(mode);
        let opaque = mica.opaque();
        assert!(!mica.control_bg.is_opaque());
        assert!(opaque.control_bg.is_opaque());
        assert!(opaque.control_hover().is_opaque());
        assert!(opaque.control_pressed().is_opaque());
        assert!(opaque.control_border().is_opaque());
        assert!(opaque.control_disabled().is_opaque());
        assert!(opaque.control_disabled_border().is_opaque());
        assert!(opaque.danger_ghost_hover().is_opaque());
        assert!(opaque.danger_ghost_pressed().is_opaque());

        for tokens in [mica, opaque] {
            let card = tokens.card_bg.over(tokens.window_bg);
            let rest = tokens.control_bg.over(card);
            let hover = tokens.control_hover().over(card);
            let pressed = tokens.control_pressed().over(card);
            let disabled = tokens.control_disabled().over(card);
            assert_ne!(rest, card);
            assert_ne!(hover, rest);
            assert_ne!(pressed, rest);
            assert_ne!(pressed, hover);
            assert_ne!(disabled, rest);
            assert!(contrast_ratio(tokens.ink, rest) >= 4.5);
            assert!(contrast_ratio(tokens.ink, hover) >= 4.5);
            assert!(contrast_ratio(tokens.ink, pressed) >= 4.5);
            assert!(contrast_ratio(tokens.muted, disabled) >= 4.5);
            assert!(contrast_ratio(tokens.danger, tokens.danger_ghost_hover().over(card)) >= 4.5);
            assert!(contrast_ratio(tokens.danger, tokens.danger_ghost_pressed().over(card)) >= 4.5);
        }
    }
}

#[test]
fn glass_modal_formula_and_markdown_surface_tokens_match_2_10_contract() {
    use super::{MarkdownAlertTone, Mode, DARK_GLASS_CEILING, LIGHT_GLASS_FLOOR};

    assert_eq!(LIGHT_GLASS_FLOOR, 0xD0);
    assert_eq!(DARK_GLASS_CEILING, 0x68);

    assert_eq!(Tokens::light().scrim(), Tint::rgba(0x000000, 0.06));
    assert_eq!(Tokens::dark().scrim(), Tint::rgba(0x000000, 0.12));
    assert_eq!(
        Tokens::light().dialog_glass_surface(),
        Tint::rgba(0xFFFFFF, 0.64)
    );
    assert_eq!(
        Tokens::dark().dialog_glass_surface(),
        Tint::rgba(0x0E0E0E, 0.62)
    );
    assert_eq!(Tokens::light().dialog_surface(), Tint::rgba(0xFFFFFF, 0.92));
    assert_eq!(Tokens::dark().dialog_surface(), Tint::rgba(0x161616, 0.91));
    assert_eq!(
        Tokens::light().modal_card_surface(),
        Tint::rgba(0xFFFFFF, 0.28)
    );
    assert_eq!(
        Tokens::dark().modal_card_surface(),
        Tint::rgba(0xFFFFFF, 0.04)
    );

    assert_eq!(
        Tokens::light().markdown_table_surface(),
        Tint::rgba(0xFFFFFF, 0.24)
    );
    assert_eq!(
        Tokens::dark().markdown_table_surface(),
        Tint::rgba(0x000000, 0.16)
    );
    assert_eq!(
        Tokens::light().markdown_table_head_surface(),
        Tint::rgba(0x000000, 0.03)
    );
    assert_eq!(
        Tokens::dark().markdown_table_head_surface(),
        Tint::rgba(0xFFFFFF, 0.04)
    );
    assert_eq!(
        Tokens::light().markdown_code_surface(),
        Tint::rgba(0x000000, 0.03)
    );
    assert_eq!(
        Tokens::dark().markdown_code_surface(),
        Tint::rgba(0x000000, 0.22)
    );
    assert_eq!(
        Tokens::light().markdown_inline_code_surface(),
        Tint::rgba(0x7C6CE0, 0.11)
    );
    assert_eq!(
        Tokens::dark().markdown_inline_code_surface(),
        Tint::rgba(0x6A58D6, 0.18)
    );
    assert_eq!(
        Tokens::light().markdown_inline_code_border(),
        Tint::rgba(0x7C6CE0, 0.24)
    );
    assert_eq!(
        Tokens::dark().markdown_inline_code_border(),
        Tint::rgba(0xA79BFF, 0.26)
    );
    assert_eq!(
        Tokens::light().markdown_blockquote_surface(),
        Tint::rgba(0x0E6B47, 0.07)
    );
    assert_eq!(
        Tokens::dark().markdown_blockquote_surface(),
        Tint::rgba(0x62D9A6, 0.07)
    );

    for mode in [Mode::Light, Mode::Dark] {
        let mica = Tokens::for_mode(mode);
        let opaque = mica.opaque();
        for (name, m, o, parent) in [
            (
                "table",
                mica.markdown_table_surface(),
                opaque.markdown_table_surface(),
                opaque.card_bg,
            ),
            (
                "table_head",
                mica.markdown_table_head_surface(),
                opaque.markdown_table_head_surface(),
                opaque.markdown_table_surface(),
            ),
            (
                "code",
                mica.markdown_code_surface(),
                opaque.markdown_code_surface(),
                opaque.card_bg,
            ),
            (
                "inline_code_surface",
                mica.markdown_inline_code_surface(),
                opaque.markdown_inline_code_surface(),
                opaque.card_bg,
            ),
            (
                "inline_code_border",
                mica.markdown_inline_code_border(),
                opaque.markdown_inline_code_border(),
                opaque.card_bg,
            ),
            (
                "blockquote",
                mica.markdown_blockquote_surface(),
                opaque.markdown_blockquote_surface(),
                opaque.card_bg,
            ),
        ] {
            assert!(
                m.alpha() > 0.0 && m.alpha() < 1.0,
                "{mode:?} mica {name} must be translucent: {m}"
            );
            assert!(o.is_opaque(), "{mode:?} opaque {name} must be solid: {o}");
            assert_eq!(gpui::Rgba::from(o).a, 1.0, "{mode:?} opaque {name} alpha");
            assert_eq!(o, m.over(parent), "{mode:?} opaque {name} composite");
        }
        for tone in MarkdownAlertTone::ALL {
            let m = mica.markdown_alert_surface(tone);
            let o = opaque.markdown_alert_surface(tone);
            assert!(
                m.alpha() > 0.0 && m.alpha() < 1.0,
                "{mode:?} mica alert {tone:?} must be translucent: {m}"
            );
            assert!(
                o.is_opaque(),
                "{mode:?} opaque alert {tone:?} must be solid: {o}"
            );
            assert_eq!(
                gpui::Rgba::from(o).a,
                1.0,
                "{mode:?} opaque alert {tone:?} alpha"
            );
            assert_eq!(
                o,
                m.over(opaque.card_bg),
                "{mode:?} opaque alert {tone:?} composite"
            );
        }
    }
}
