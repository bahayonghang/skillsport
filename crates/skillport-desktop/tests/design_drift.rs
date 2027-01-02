//! Drift gate: every token in `theme/` equals its `DESIGN.md` value, and every
//! `DESIGN.md` token (except the deferred OLED group) has a Rust mapping.

mod support;

use std::collections::BTreeSet;

use gpui::FontWeight;
use skillport_desktop::theme::tokens::{
    radius, size, skill_audit as audit_geo, spacing, BallastTone, MarkdownAlertTone, Role, Tint,
    Tokens,
};
use skillport_desktop::theme::typography::{TextRole, FONT_CHAINS};
use support::design_md::{
    design_md, first_family, frontmatter, palette_table, parse_color, parse_px,
};

fn tint_of(value: &str) -> Tint {
    let (rgb, alpha) = parse_color(value);
    if alpha >= 1.0 {
        Tint::solid(rgb)
    } else {
        Tint::rgba(rgb, alpha)
    }
}

#[test]
fn colour_tokens_match_the_frontmatter_in_both_modes() {
    let text = design_md();
    let front = frontmatter(&text);
    let colors = front.get("colors").map();
    let mut mismatches = Vec::new();
    for (suffix, tokens) in [("", Tokens::light()), ("-dark", Tokens::dark())] {
        for role in Role::all() {
            let key = format!("{}{suffix}", role.name());
            let Some(value) = colors.get(&key) else {
                mismatches.push(format!("{key}: missing from DESIGN.md"));
                continue;
            };
            let expected = tint_of(value.scalar());
            let actual = tokens.get(role);
            if actual != expected {
                mismatches.push(format!("{key}: Rust {actual}, DESIGN.md {expected}"));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "token drift:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn every_design_md_colour_has_a_rust_token() {
    let text = design_md();
    let front = frontmatter(&text);
    let mapped: BTreeSet<String> = Role::all()
        .flat_map(|role| [role.name().to_string(), format!("{}-dark", role.name())])
        .collect();
    let unmapped: Vec<&String> = front
        .get("colors")
        .map()
        .keys()
        // OLED Pure Black tokens stay generated and retained in 2.1.0 without exposing the `black` UI option (DESIGN.md Known Gaps).
        .filter(|key| !key.ends_with("-oled") && !mapped.contains(*key))
        .collect();
    assert!(
        unmapped.is_empty(),
        "DESIGN.md colours without a token: {unmapped:?}"
    );
}

#[test]
fn opaque_tokens_match_the_colourway_opaque_table() {
    let text = design_md();
    let rows = palette_table(&text, "colourway-opaque");
    assert_eq!(
        rows.len(),
        Role::CANONICAL.len(),
        "one row per canonical role"
    );
    let light = Tokens::light().opaque();
    let dark = Tokens::dark().opaque();
    let mut mismatches = Vec::new();
    for row in rows {
        let role = Role::all()
            .find(|role| role.name() == row[0])
            .unwrap_or_else(|| panic!("unknown role {}", row[0]));
        for (column, tokens) in [(1, &light), (2, &dark)] {
            let expected = tint_of(&row[column]);
            let actual = tokens.get(role);
            if actual != expected {
                mismatches.push(format!(
                    "{} col {column}: Rust {actual}, DESIGN.md {expected}",
                    row[0]
                ));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "opaque drift:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn opaque_leaves_every_surface_fully_opaque() {
    for (name, tokens) in [("light", Tokens::light()), ("dark", Tokens::dark())] {
        let opaque = tokens.opaque();
        for role in Role::all() {
            assert_eq!(
                opaque.get(role).alpha(),
                1.0,
                "{name} opaque {}",
                role.name()
            );
        }
        // Shared flyout and chart_canvas remain opaque in all four chains.
        assert_eq!(opaque.flyout().alpha(), 1.0, "{name} opaque flyout");
        assert_eq!(tokens.flyout().alpha(), 1.0, "{name} Mica flyout");
        assert_eq!(
            opaque.flyout_accent_pill().alpha(),
            1.0,
            "{name} opaque flyout_accent_pill"
        );
        assert_eq!(
            tokens.flyout_accent_pill().alpha(),
            1.0,
            "{name} Mica flyout_accent_pill"
        );
        assert_eq!(
            opaque.chart_canvas().alpha(),
            1.0,
            "{name} opaque chart canvas"
        );
        assert_eq!(
            tokens.chart_canvas().alpha(),
            1.0,
            "{name} Mica chart canvas"
        );

        assert!(tokens.popup_surface().alpha() < tokens.notice_surface().alpha());
        assert!(tokens.notice_surface().alpha() < 1.0);
        assert_eq!(opaque.popup_surface(), opaque.flyout());
        assert_eq!(opaque.notice_surface(), opaque.flyout());
        assert!(opaque.popup_edge().is_opaque());

        for chain in [tokens, opaque] {
            assert!(
                chain.scrim().alpha() > 0.0 && !chain.scrim().is_opaque(),
                "{name}: modal cannot replace the workspace"
            );
        }

        assert!(
            tokens.dialog_surface().alpha() > 0.0 && tokens.dialog_surface().alpha() < 1.0,
            "{name} Mica dialog_surface must be translucent: {}",
            tokens.dialog_surface()
        );
        assert_eq!(
            opaque.dialog_surface().alpha(),
            1.0,
            "{name} opaque dialog_surface"
        );

        assert!(
            tokens.dialog_glass_surface().alpha() > 0.0
                && tokens.dialog_glass_surface().alpha() < tokens.dialog_surface().alpha(),
            "{name} Mica dialog_glass_surface must be more translucent than fallback: {}",
            tokens.dialog_glass_surface()
        );
        assert_eq!(opaque.dialog_glass_surface(), opaque.flyout());

        assert!(
            tokens.modal_card_surface().alpha() > 0.0
                && tokens.modal_card_surface().alpha() < tokens.card_bg.alpha(),
            "{name} Mica modal_card_surface must be lighter than card_bg: {}",
            tokens.modal_card_surface()
        );
        assert_eq!(opaque.modal_card_surface(), opaque.card_bg);

        for (label, mica_tint, opaque_tint) in [
            (
                "markdown_table_surface",
                tokens.markdown_table_surface(),
                opaque.markdown_table_surface(),
            ),
            (
                "markdown_table_head_surface",
                tokens.markdown_table_head_surface(),
                opaque.markdown_table_head_surface(),
            ),
            (
                "markdown_code_surface",
                tokens.markdown_code_surface(),
                opaque.markdown_code_surface(),
            ),
            (
                "markdown_inline_code_surface",
                tokens.markdown_inline_code_surface(),
                opaque.markdown_inline_code_surface(),
            ),
            (
                "markdown_inline_code_border",
                tokens.markdown_inline_code_border(),
                opaque.markdown_inline_code_border(),
            ),
            (
                "markdown_blockquote_surface",
                tokens.markdown_blockquote_surface(),
                opaque.markdown_blockquote_surface(),
            ),
        ] {
            assert!(
                mica_tint.alpha() > 0.0 && mica_tint.alpha() < 1.0,
                "{name} Mica {label} must be translucent: {mica_tint}"
            );
            assert_eq!(opaque_tint.alpha(), 1.0, "{name} opaque {label}");
        }
        for tone in MarkdownAlertTone::ALL {
            let mica_alert = tokens.markdown_alert_surface(tone);
            let opaque_alert = opaque.markdown_alert_surface(tone);
            assert!(
                mica_alert.alpha() > 0.0 && mica_alert.alpha() < 1.0,
                "{name} Mica markdown_alert_surface({tone:?}) must be translucent: {mica_alert}"
            );
            assert_eq!(
                opaque_alert.alpha(),
                1.0,
                "{name} opaque markdown_alert_surface({tone:?})"
            );
        }

        assert!(
            tokens.dialog_border().alpha() > 0.0 && tokens.dialog_border().alpha() < 1.0,
            "{name} Mica dialog_border must be translucent: {}",
            tokens.dialog_border()
        );
        assert_eq!(
            opaque.dialog_border().alpha(),
            1.0,
            "{name} opaque dialog_border"
        );

        assert!(
            tokens.dialog_top_highlight().alpha() > 0.0
                && tokens.dialog_top_highlight().alpha() < 1.0,
            "{name} Mica dialog_top_highlight must be translucent: {}",
            tokens.dialog_top_highlight()
        );
        assert_eq!(
            opaque.dialog_top_highlight().alpha(),
            1.0,
            "{name} opaque dialog_top_highlight"
        );

        assert!(
            (0.20..=0.28).contains(&tokens.tree_guide().alpha()),
            "{name} Mica tree_guide alpha must be within 0.20..=0.28: {}",
            tokens.tree_guide()
        );
        assert_eq!(opaque.tree_guide().alpha(), 1.0, "{name} opaque tree_guide");
        assert_eq!(
            opaque.facet_active_border().alpha(),
            1.0,
            "{name} opaque facet_active_border"
        );
        assert_eq!(
            opaque.surface_hairline(opaque.dialog_ground()).alpha(),
            1.0,
            "{name} opaque dialog surface_hairline"
        );

        assert!(
            tokens.control_bg.alpha() > 0.0 && tokens.control_bg.alpha() < 1.0,
            "{name} Mica control_bg must be translucent: {}",
            tokens.control_bg
        );
        assert_eq!(opaque.control_bg.alpha(), 1.0, "{name} opaque control_bg");
        assert_ne!(
            opaque.control_bg, opaque.card_bg,
            "{name} opaque control_bg must remain distinct from card_bg"
        );
        for (label, tint) in [
            ("control_hover", opaque.control_hover()),
            ("control_pressed", opaque.control_pressed()),
            ("control_border", opaque.control_border()),
            ("control_disabled", opaque.control_disabled()),
            ("control_disabled_border", opaque.control_disabled_border()),
            ("danger_ghost_hover", opaque.danger_ghost_hover()),
            ("danger_ghost_pressed", opaque.danger_ghost_pressed()),
        ] {
            assert_eq!(tint.alpha(), 1.0, "{name} opaque {label} must be solid");
        }
        for chain in [tokens, opaque] {
            let card = chain.card_bg.over(chain.window_bg);
            let rest = chain.control_bg.over(card);
            let hover = chain.control_hover().over(card);
            let pressed = chain.control_pressed().over(card);
            let disabled = chain.control_disabled().over(card);
            assert_ne!(rest, card, "{name}: control_bg must differ from card_bg");
            assert_ne!(hover, rest, "{name}: control_hover must differ from rest");
            assert_ne!(
                pressed, rest,
                "{name}: control_pressed must differ from rest"
            );
            assert_ne!(
                pressed, hover,
                "{name}: control_pressed must differ from hover"
            );
            assert_ne!(
                disabled, rest,
                "{name}: control_disabled must differ from rest"
            );
            assert_ne!(
                chain.control_border().over(card),
                chain.control_disabled_border().over(card),
                "{name}: control_border must differ from control_disabled_border"
            );
        }

        for wash in [
            Role::WarningWash,
            Role::SecondaryWash,
            Role::AccentWash,
            Role::InfoWash,
            Role::DangerWash,
        ] {
            assert_eq!(
                tokens.facet_badge_surface(tokens.get(wash)).alpha(),
                1.0,
                "{name} Mica facet_badge_surface({}) must pre-composite to alpha == 1.0",
                wash.name()
            );
            assert_eq!(
                opaque.facet_badge_surface(opaque.get(wash)).alpha(),
                1.0,
                "{name} opaque facet_badge_surface({})",
                wash.name()
            );
        }

        for tone in BallastTone::ALL {
            let mica_ballast = tokens.ballast_palette(tone);
            let opaque_ballast = opaque.ballast_palette(tone);
            assert!(
                mica_ballast.bg.alpha() > 0.0 && mica_ballast.bg.alpha() < 1.0,
                "{name} Mica ballast {tone:?} bg must stay translucent: {}",
                mica_ballast.bg
            );
            for (slot, tint) in [
                ("bg", opaque_ballast.bg),
                ("hover", opaque_ballast.hover),
                ("active", opaque_ballast.active),
                ("border", opaque_ballast.border),
            ] {
                assert_eq!(
                    tint.alpha(),
                    1.0,
                    "{name} opaque ballast {tone:?}.{slot} must be solid"
                );
            }
        }

        assert_eq!(opaque.opaque(), opaque, "{name} opaque() is idempotent");
    }
}

#[test]
fn all_spacing_tokens_follow_4px_grid() {
    for (name, value) in [
        ("xs", spacing::XS),
        ("sm", spacing::SM),
        ("md", spacing::MD),
        ("lg", spacing::LG),
        ("xl", spacing::XL),
        ("2xl", spacing::XXL),
        ("page", spacing::PAGE),
        ("row_x", spacing::ROW_X),
        ("group_gap", spacing::GROUP_GAP),
    ] {
        assert_eq!(
            f32::from(value) % 4.0,
            0.0,
            "spacing.{name} ({value:?}) drifted off the 4px grid"
        );
    }
    assert!(
        f32::from(spacing::GROUP_GAP) >= 16.0 && f32::from(spacing::GROUP_GAP) <= 20.0,
        "GROUP_GAP must be within 16..=20 px"
    );
}

#[test]
fn radius_and_spacing_match_the_frontmatter() {
    let text = design_md();
    let front = frontmatter(&text);
    let rounded = [
        ("check", radius::CHECK),
        ("tooltip", radius::TOOLTIP),
        ("control", radius::CONTROL),
        ("well", radius::WELL),
        ("card", radius::CARD),
        ("menu", radius::MENU),
        ("dialog", radius::DIALOG),
        ("pill", radius::PILL),
    ];
    let spaces = [
        ("xs", spacing::XS),
        ("sm", spacing::SM),
        ("md", spacing::MD),
        ("lg", spacing::LG),
        ("xl", spacing::XL),
        ("2xl", spacing::XXL),
        ("page", spacing::PAGE),
    ];
    for (group, values) in [("rounded", &rounded[..]), ("spacing", &spaces[..])] {
        let map = front.get(group).map();
        assert_eq!(map.len(), values.len(), "{group}: every key is mapped");
        for (key, value) in values {
            let expected = parse_px(
                map.get(*key)
                    .unwrap_or_else(|| panic!("{group}.{key}"))
                    .scalar(),
            );
            assert_eq!(f32::from(*value), expected, "{group}.{key}");
        }
    }
}

#[test]
fn text_roles_match_the_frontmatter_typography() {
    let text = design_md();
    let front = frontmatter(&text);
    let typography = front.get("typography").map();
    assert_eq!(
        typography.len(),
        TextRole::ALL.len(),
        "every type role is mapped"
    );
    for role in TextRole::ALL {
        let spec = typography
            .get(role.name())
            .unwrap_or_else(|| panic!("typography.{}", role.name()));
        let name = role.name();
        assert_eq!(
            f32::from(role.size()),
            parse_px(spec.get("fontSize").scalar()),
            "{name} size"
        );
        let line_height: f32 = spec.get("lineHeight").scalar().parse().expect("lineHeight");
        assert_eq!(role.line_height(), line_height, "{name} line height");
        let weight: f32 = spec.get("fontWeight").scalar().parse().expect("fontWeight");
        assert_eq!(role.weight(), FontWeight(weight), "{name} weight");
        let primary = FONT_CHAINS.for_role(role)[0];
        assert_eq!(
            primary,
            first_family(spec.get("fontFamily").scalar()),
            "{name} family"
        );
    }
}

#[test]
fn size_tokens_match_the_frontmatter() {
    let text = design_md();
    let front = frontmatter(&text);
    let sizes = [
        ("import-dialog-w", size::IMPORT_DIALOG_W),
        ("import-workspace-h", size::IMPORT_WORKSPACE_H),
        ("update-dialog-w", size::UPDATE_DIALOG_W),
        ("update-dialog-compact-h", size::UPDATE_DIALOG_COMPACT_H),
        ("update-dialog-max-h", size::UPDATE_DIALOG_MAX_H),
        ("update-action-bar-h", size::UPDATE_ACTION_BAR_H),
        ("update-inventory-row-h", size::UPDATE_INVENTORY_ROW_H),
        ("update-progress-row-h", size::UPDATE_PROGRESS_ROW_H),
        ("detail-dialog-w", size::DETAIL_DIALOG_W),
        ("detail-dialog-h", size::DETAIL_DIALOG_H),
        ("detail-aside", size::DETAIL_ASIDE),
        ("bulk-dock-clearance", size::BULK_DOCK_CLEARANCE),
    ];
    let map = front.get("size").map();
    assert_eq!(map.len(), sizes.len(), "size: every key is mapped");
    for (key, value) in sizes {
        let expected = parse_px(
            map.get(key)
                .unwrap_or_else(|| panic!("size.{key}"))
                .scalar(),
        );
        assert_eq!(f32::from(value), expected, "size.{key}");
        assert_eq!(
            f32::from(value) % 4.0,
            0.0,
            "size.{key} ({value:?}) drifted off the 4px grid"
        );
    }
}

/// Scoped opaque `alpha == 1.0` contract for Skill Audit's solid data surfaces,
/// proportional file bar track/fill, StagingDock, and opaque Review / Archive
/// modals, while explicitly preserving the shared `scrim()` (`0 < alpha < 1`)
/// exception (`TKR-16`).
#[test]
fn skill_audit_opaque_surfaces_are_solid_preserving_scrim_exception() {
    for (name, mica) in [("light", Tokens::light()), ("dark", Tokens::dark())] {
        let opaque = mica.opaque();

        // 1. Segmented KPI strip & table/inspector data surfaces in opaque chains.
        for (label, tint) in [
            ("kpi/card_bg", opaque.card_bg),
            ("kpi/border", opaque.border),
            ("kpi/divider", opaque.divider),
            ("table/hover", opaque.hover),
            ("table/selected_wash", opaque.accent_wash),
            ("chip/warning_wash", opaque.warning_wash),
            ("chip/danger_wash", opaque.danger_wash),
            ("chip/info_wash", opaque.info_wash),
            ("chip/secondary_wash", opaque.secondary_wash),
        ] {
            assert_eq!(
                tint.alpha(),
                1.0,
                "{name} opaque Skill Audit {label} must stay alpha == 1.0, got {tint}"
            );
        }

        // 2. Inspector Top-5 proportional bar track (`pressed.over(chart_canvas)`) & `accent` fill:
        // solid in BOTH Mica and opaque chains so wallpaper never bleeds through data bars.
        for (chain_name, chain) in [("mica", mica), ("opaque", opaque)] {
            let track = chain.pressed.over(chain.chart_canvas());
            assert_eq!(
                track.alpha(),
                1.0,
                "{name}/{chain_name} Skill Audit file bar track must be alpha == 1.0, got {track}"
            );
            assert_eq!(
                chain.accent.alpha(),
                1.0,
                "{name}/{chain_name} Skill Audit file bar fill must be alpha == 1.0"
            );
        }

        // 3. Layer 4 StagingDock (`BulkDockFrame::standalone`): solid in opaque chains;
        // `flyout_accent_pill()` stays alpha == 1.0 across all four chains.
        assert_eq!(
            mica.flyout_accent_pill().alpha(),
            1.0,
            "{name} Mica StagingDock count pill must be alpha == 1.0"
        );
        for (label, tint) in [
            ("staging_dock/notice_surface", opaque.notice_surface()),
            ("staging_dock/popup_edge", opaque.popup_edge()),
            (
                "staging_dock/dialog_top_highlight",
                opaque.dialog_top_highlight(),
            ),
            (
                "staging_dock/flyout_accent_pill",
                opaque.flyout_accent_pill(),
            ),
        ] {
            assert_eq!(
                tint.alpha(),
                1.0,
                "{name} opaque {label} must be alpha == 1.0, got {tint}"
            );
        }

        // 4. Opaque 5-group Review & Execute and Archive History dialog surfaces.
        for (label, tint) in [
            ("dialog/dialog_surface", opaque.dialog_surface()),
            ("dialog/dialog_glass_surface", opaque.dialog_glass_surface()),
            ("dialog/modal_card_surface", opaque.modal_card_surface()),
            ("dialog/dialog_border", opaque.dialog_border()),
            ("dialog/dialog_top_highlight", opaque.dialog_top_highlight()),
            (
                "dialog/modal_card_hairline",
                opaque.surface_hairline(opaque.dialog_ground()),
            ),
        ] {
            assert_eq!(
                tint.alpha(),
                1.0,
                "{name} opaque Skill Audit {label} must be alpha == 1.0, got {tint}"
            );
        }

        // 5. Explicitly preserve the shared modal `scrim()` translucent exception in both chains.
        for (chain_name, chain) in [("mica", mica), ("opaque", opaque)] {
            let alpha = chain.scrim().alpha();
            assert!(
                alpha > 0.0 && alpha < 1.0,
                "{name}/{chain_name}: shared scrim() exception must remain translucent (0 < alpha < 1), got {alpha}"
            );
        }
    }

    // Skill Audit modal & layout dimensions follow the 4 px grid.
    for (name, value) in [
        ("SPLIT_MIN_W", audit_geo::SPLIT_MIN_W),
        ("ASIDE_MIN_W", audit_geo::ASIDE_MIN_W),
        ("ASIDE_MAX_W", audit_geo::ASIDE_MAX_W),
        ("HEAD_H", audit_geo::HEAD_H),
        ("REVIEW_DIALOG_W", audit_geo::REVIEW_DIALOG_W),
        ("REVIEW_DIALOG_H", audit_geo::REVIEW_DIALOG_H),
        ("ARCHIVE_DIALOG_W", audit_geo::ARCHIVE_DIALOG_W),
        ("ARCHIVE_DIALOG_H", audit_geo::ARCHIVE_DIALOG_H),
    ] {
        assert_eq!(
            f32::from(value) % 4.0,
            0.0,
            "skill_audit.{name} ({value:?}) drifted off the 4px grid"
        );
    }
}
