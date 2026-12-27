//! Drift gate: every token in `theme/` equals its `DESIGN.md` value, and every
//! `DESIGN.md` token (except the deferred OLED group) has a Rust mapping.

mod support;

use std::collections::BTreeSet;

use gpui::FontWeight;
use skillport_desktop::theme::tokens::{radius, size, spacing, Role, Tint, Tokens};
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
        // OLED Pure Black is generated but deferred to 2.1 (DESIGN.md Known Gaps).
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

        // Modal scrim, centered glass dialog surface, top highlight, and tree guide:
        // translucent in Mica chains, strictly alpha == 1.0 in opaque chains.
        assert!(
            tokens.scrim().alpha() > 0.0 && tokens.scrim().alpha() < 1.0,
            "{name} Mica scrim must be translucent: {}",
            tokens.scrim()
        );
        assert_eq!(opaque.scrim().alpha(), 1.0, "{name} opaque scrim");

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
            opaque.surface_hairline(opaque.step_back_ground()).alpha(),
            1.0,
            "{name} opaque step_back surface_hairline"
        );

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
