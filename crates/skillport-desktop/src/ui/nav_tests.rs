use super::*;
use crate::theme::contrast::{contrast_ratio, NON_TEXT_MIN, TEXT_MIN};

#[test]
fn nav_row_palette_enforces_semantic_restraint_and_four_chain_wcag_aa() {
    let chains = [
        ("light/mica", Tokens::light()),
        ("dark/mica", Tokens::dark()),
        ("light/opaque", Tokens::light().opaque()),
        ("dark/opaque", Tokens::dark().opaque()),
    ];
    for (name, tokens) in chains {
        let window = tokens.window_bg;
        let hover = tokens.hover.over(window);
        let selected_bg = tokens.selection.over(window);
        let tile = tokens.tile_bg.over(window);

        let (inactive, active) = (
            nav_row_colors(false, &tokens),
            nav_row_colors(true, &tokens),
        );
        assert_eq!(inactive.bg, Tint::TRANSPARENT, "{name} inactive bg");
        assert_eq!(inactive.bar, None, "{name} inactive bar");
        assert_eq!(inactive.icon_fg, tokens.muted, "{name} inactive icon");
        assert_eq!(
            inactive.icon_hover_fg, tokens.ink,
            "{name} inactive hover icon"
        );
        assert_eq!(inactive.label_fg, tokens.ink, "{name} inactive label");
        assert_eq!(inactive.count_fg, tokens.muted, "{name} inactive count");
        assert_eq!(active.bg, tokens.selection, "{name} active bg");
        assert_eq!(active.bar, Some(tokens.accent), "{name} active bar");
        assert_eq!(active.icon_fg, tokens.accent_text, "{name} active icon");
        assert_eq!(active.label_fg, tokens.ink, "{name} active label");
        assert_eq!(active.count_fg, tokens.accent_text, "{name} active count");
        for (label, fg, bg, min) in [
            (
                "muted icon on window_bg",
                inactive.icon_fg,
                window,
                TEXT_MIN,
            ),
            (
                "hover icon on hover",
                inactive.icon_hover_fg,
                hover,
                TEXT_MIN,
            ),
            ("label on window_bg", inactive.label_fg, window, TEXT_MIN),
            (
                "inactive monogram on tile_bg",
                inactive.icon_fg,
                tile,
                TEXT_MIN,
            ),
            (
                "active icon on selection",
                active.icon_fg,
                selected_bg,
                TEXT_MIN,
            ),
            ("active monogram on tile_bg", active.icon_fg, tile, TEXT_MIN),
            (
                "active label on selection",
                active.label_fg,
                selected_bg,
                TEXT_MIN,
            ),
            (
                "active count on selection",
                active.count_fg,
                selected_bg,
                TEXT_MIN,
            ),
            (
                "accent bar on window_bg",
                active.bar.unwrap(),
                window,
                NON_TEXT_MIN,
            ),
            (
                "accent bar on selection",
                active.bar.unwrap(),
                selected_bg,
                NON_TEXT_MIN,
            ),
        ] {
            assert!(contrast_ratio(fg, bg) >= min, "{name} {label}");
        }
    }
}

#[test]
fn nav_icon_variant_uses_outline_at_rest_and_line_duo_when_selected() {
    assert_eq!(nav_icon_variant(false), KubaiVariant::Outline);
    assert_eq!(nav_icon_variant(true), KubaiVariant::LineDuo);
}

#[test]
fn rail_accessible_label_carries_count_without_crowding_expanded_mode() {
    let label = SharedString::from("Central Skills");
    assert_eq!(
        nav_row_accessible_label(&label, Some(12), true),
        "Central Skills (12)"
    );
    assert_eq!(
        nav_row_accessible_label(&label, None, true),
        "Central Skills"
    );
    assert_eq!(
        nav_row_accessible_label(&label, Some(12), false),
        "Central Skills"
    );
}
