//! Four-chain contrast gate (spec §9 layer 3, `DESIGN.md` "Accessibility"):
//! {light, dark} x {Mica reference, opaque}. The Mica reference composites
//! every translucent layer onto the opaque `window-bg` the way the palette
//! generator does; the opaque chain uses `Tokens::opaque()` as is.

mod support;

use skillport_desktop::theme::contrast::{
    contrast_ratio, relative_luminance, NON_TEXT_MIN, TEXT_MIN,
};
use skillport_desktop::theme::tokens::{
    BallastTone, MarkdownAlertTone, Role, Tint, Tokens, DARK_GLASS_CEILING, LIGHT_GLASS_FLOOR,
};
use skillport_desktop::ui::{button_palette, ButtonVariant, GlyphIconButton, Tone};
use support::design_md::{design_md, palette_tables, parse_color};

fn chains() -> [(&'static str, Tokens); 4] {
    [
        ("light/mica", Tokens::light()),
        ("dark/mica", Tokens::dark()),
        ("light/opaque", Tokens::light().opaque()),
        ("dark/opaque", Tokens::dark().opaque()),
    ]
}

/// A surface as it appears on screen in the reference chain: `selection`
/// over `content-bg`, everything else over `window-bg` (generator method).
fn ground(tokens: &Tokens, role: Role) -> Tint {
    let window = tokens.window_bg;
    match role {
        Role::Selection => tokens.selection.over(tokens.content_bg.over(window)),
        Role::Accent => tokens.accent,
        _ => tokens.get(role).over(window),
    }
}

const PRIMARY: [Role; 5] = [
    Role::WindowBg,
    Role::ContentBg,
    Role::TileBg,
    Role::CardBg,
    Role::BarBg,
];
const STATES: [Role; 3] = [Role::Hover, Role::Pressed, Role::Selection];

/// Every surface text can sit on: the primary stack, the states as the
/// generator composes them, and the states stacked on the window (sidebar on
/// Mica), on the content canvas (list rows) and on the opaque flyout (menus).
///
/// `selection` is only allowed on `window-bg` and `content-bg`: over the dark
/// flyout / `card-bg` it drops `muted` to 4.31:1 and `secondary-text` to
/// 4.49:1, so menus and cards mark the current item with `hover` + an icon.
fn interactive_grounds(tokens: &Tokens) -> Vec<(String, Tint)> {
    let window = tokens.window_bg;
    let content = tokens.content_bg.over(window);
    let mut grounds: Vec<(String, Tint)> = PRIMARY
        .iter()
        .chain(STATES.iter())
        .map(|role| (role.name().to_string(), ground(tokens, *role)))
        .collect();
    for (parent_name, parent) in [
        ("window-bg", window),
        ("content-bg", content),
        ("flyout", tokens.flyout()),
    ] {
        for state in STATES {
            if state == Role::Selection && parent_name == "flyout" {
                continue;
            }
            let name = format!("{}/{parent_name}", state.name());
            grounds.push((name, tokens.get(state).over(parent)));
        }
    }
    grounds.push(("flyout".into(), tokens.flyout()));
    grounds
}

struct Gate<'a> {
    chain: &'a str,
    failures: Vec<String>,
    checked: usize,
}

impl Gate<'_> {
    fn check(&mut self, fg_name: &str, fg: Tint, bg_name: &str, bg: Tint, min: f64) {
        self.checked += 1;
        let ratio = contrast_ratio(fg, bg);
        if ratio < min {
            self.failures.push(format!(
                "{}: {fg_name} {} on {bg_name} {bg} = {ratio:.2} < {min}",
                self.chain,
                fg.over(bg)
            ));
        }
    }

    fn check_buttons(&mut self, tokens: &Tokens, host_label: &str, host_bg: Tint) {
        for variant in ButtonVariant::ALL {
            let palette = button_palette(variant, tokens);
            assert_eq!(
                GlyphIconButton::palette(variant, tokens),
                palette,
                "{}: GlyphIconButton palette diverged from Button for {variant:?}",
                self.chain
            );
            if tokens.is_opaque_chain() {
                for (slot, tint) in [
                    ("bg", palette.bg),
                    ("hover", palette.hover),
                    ("active", palette.active),
                    ("disabled_bg", palette.disabled_bg),
                ] {
                    assert!(
                        tint == Tint::TRANSPARENT || tint.is_opaque(),
                        "{}: opaque {variant:?}.{slot} must be transparent or alpha == 1.0, got {tint}",
                        self.chain
                    );
                }
                for (slot, edge) in [
                    ("edge", palette.edge),
                    ("disabled_edge", palette.disabled_edge),
                ] {
                    if let Some(tint) = edge {
                        assert!(
                            tint.is_opaque(),
                            "{}: opaque {variant:?}.{slot} must be alpha == 1.0, got {tint}",
                            self.chain
                        );
                    }
                }
            }
            let tag = format!("{variant:?}").to_ascii_lowercase();
            for (state, bg) in [
                ("rest", palette.bg),
                ("hover", palette.hover),
                ("pressed", palette.active),
            ] {
                self.check(
                    &format!("{tag}-fg"),
                    palette.fg,
                    &format!("{tag}-{state}/{host_label}"),
                    bg.over(host_bg),
                    TEXT_MIN,
                );
            }
            self.check(
                &format!("{tag}-disabled-fg"),
                palette.disabled_fg,
                &format!("{tag}-disabled/{host_label}"),
                palette.disabled_bg.over(host_bg),
                TEXT_MIN,
            );
        }
    }
}

#[test]
fn four_chains_pass_every_gate() {
    let mut failures = Vec::new();
    let mut checked = 0;
    for (chain, tokens) in chains() {
        let mut gate = Gate {
            chain,
            failures: Vec::new(),
            checked: 0,
        };
        let interactive = interactive_grounds(&tokens);
        let primary: Vec<(String, Tint)> = PRIMARY
            .iter()
            .map(|role| (role.name().to_string(), ground(&tokens, *role)))
            .collect();

        // Readable text on every interactive surface (>= 4.5).
        for role in [
            Role::Ink,
            Role::Muted,
            Role::AccentText,
            Role::SecondaryText,
            Role::WarningText,
            Role::InfoText,
        ] {
            for (name, bg) in &interactive {
                gate.check(role.name(), tokens.get(role), name, *bg, TEXT_MIN);
            }
        }
        // Error text on the primary surfaces (>= 4.5).
        for (name, bg) in &primary {
            gate.check("danger", tokens.danger, name, *bg, TEXT_MIN);
        }
        // Text on fills: primary action and destructive action (>= 4.5).
        gate.check(
            "on-accent",
            tokens.on_accent,
            "accent",
            tokens.accent,
            TEXT_MIN,
        );
        gate.check(
            "on-accent",
            tokens.on_accent,
            "danger",
            tokens.danger,
            TEXT_MIN,
        );

        // Non-text: control edges on surfaces and hover/pressed, focus ring /
        // selection bar on the primary stack, secondary series everywhere.
        let edge_grounds = primary.iter().chain(
            interactive
                .iter()
                .filter(|(name, _)| name == "hover" || name == "pressed"),
        );
        for (name, bg) in edge_grounds {
            gate.check("control-edge", tokens.control_edge, name, *bg, NON_TEXT_MIN);
        }
        for (name, bg) in &primary {
            gate.check("accent", tokens.accent, name, *bg, NON_TEXT_MIN);
        }
        for (name, bg) in &interactive {
            gate.check("secondary", tokens.secondary, name, *bg, NON_TEXT_MIN);
        }

        // Status chips: text on its wash, the wash on content / card / tile.
        for (text, wash) in [
            (Role::AccentText, Role::AccentWash),
            (Role::SecondaryText, Role::SecondaryWash),
            (Role::WarningText, Role::WarningWash),
            (Role::InfoText, Role::InfoWash),
            (Role::Danger, Role::DangerWash),
        ] {
            for parent in [Role::ContentBg, Role::CardBg, Role::TileBg] {
                let bg = tokens.get(wash).over(ground(&tokens, parent));
                let name = format!("{}/{}", wash.name(), parent.name());
                gate.check(text.name(), tokens.get(text), &name, bg, TEXT_MIN);
            }
        }

        // Shared button variants on setting cards (card-bg over window-bg),
        // including Secondary surface/hairline separation and disabled distinction.
        let card_ground = ground(&tokens, Role::CardBg);
        gate.check_buttons(&tokens, "setting-card", card_ground);
        let secondary = button_palette(ButtonVariant::Secondary, &tokens);
        let sec_bg = secondary.bg.over(card_ground);
        let sec_disabled_bg = secondary.disabled_bg.over(card_ground);
        let sec_edge = secondary
            .edge
            .expect("Secondary button must carry a subtle hairline")
            .over(card_ground);
        let sec_disabled_edge = secondary
            .disabled_edge
            .expect("Disabled Secondary button must carry a softer hairline")
            .over(card_ground);
        assert_ne!(
            sec_bg, card_ground,
            "{chain}: Secondary button fill must be distinct from card-bg"
        );
        assert_ne!(
            sec_bg, sec_disabled_bg,
            "{chain}: disabled Secondary fill must differ from enabled fill"
        );
        assert_ne!(
            secondary.fg, secondary.disabled_fg,
            "{chain}: disabled Secondary text must differ from enabled text"
        );
        assert_ne!(
            sec_edge, sec_disabled_edge,
            "{chain}: disabled Secondary border must differ from enabled border"
        );
        let edge_ratio = contrast_ratio(sec_edge, card_ground);
        assert!(
            (1.15..NON_TEXT_MIN).contains(&edge_ratio),
            "{chain}: Secondary hairline ({sec_edge} on {card_ground}) should be visible yet softer than 3:1 control-edge, got {edge_ratio:.2}"
        );
        if chain.starts_with("dark/") {
            assert!(
                relative_luminance(sec_bg) > relative_luminance(card_ground),
                "{chain}: dark Secondary button should lift above card-bg"
            );
            assert!(
                relative_luminance(sec_disabled_bg) < relative_luminance(sec_bg),
                "{chain}: dark disabled Secondary button should recede below enabled state"
            );
        } else {
            assert!(
                relative_luminance(sec_bg) < relative_luminance(card_ground),
                "{chain}: light Secondary button should separate from card-bg"
            );
            assert!(
                relative_luminance(sec_disabled_bg) > relative_luminance(sec_bg),
                "{chain}: light disabled Secondary button should recede toward card-bg"
            );
        }

        // StatTile surfaces: ink, muted, accent-text and secondary-text on
        // accent-wash, secondary-wash, tile-bg and hover over card-bg (>= 4.5).
        for wash_role in [
            Role::AccentWash,
            Role::SecondaryWash,
            Role::TileBg,
            Role::Hover,
        ] {
            let surface = tokens.tile_surface(tokens.get(wash_role));
            let resolved_bg = surface.over(card_ground);
            let bg_name = format!("stat-tile/{}/card-bg", wash_role.name());
            for text_role in [
                Role::Ink,
                Role::Muted,
                Role::AccentText,
                Role::SecondaryText,
            ] {
                gate.check(
                    text_role.name(),
                    tokens.get(text_role),
                    &bg_name,
                    resolved_bg,
                    TEXT_MIN,
                );
            }
        }

        // Blurring can only mix channels. Test both extrema of the workspace
        // behind the same shared finish, including washes and focus indicators.
        let window = tokens.window_bg;
        for (surface_label, background) in [
            ("modal/black", Tint::solid(0x000000)),
            ("modal/white", Tint::solid(0xFFFFFF)),
            ("modal/reference", window),
        ] {
            let dialog_bg = tokens
                .dialog_surface()
                .over(tokens.scrim().over(background));
            for text_role in [
                Role::Ink,
                Role::Muted,
                Role::AccentText,
                Role::SecondaryText,
                Role::WarningText,
                Role::InfoText,
                Role::Danger,
            ] {
                gate.check(
                    text_role.name(),
                    tokens.get(text_role),
                    surface_label,
                    dialog_bg,
                    TEXT_MIN,
                );
            }
            for (text_role, wash_role) in [
                (Role::AccentText, Role::AccentWash),
                (Role::Ink, Role::AccentWash),
                (Role::Muted, Role::AccentWash),
                (Role::Ink, Role::TileBg),
                (Role::Muted, Role::TileBg),
                (Role::Ink, Role::Hover),
                (Role::Muted, Role::Hover),
                (Role::SecondaryText, Role::SecondaryWash),
                (Role::WarningText, Role::WarningWash),
                (Role::InfoText, Role::InfoWash),
                (Role::Danger, Role::DangerWash),
            ] {
                let wash_bg = tokens.get(wash_role).over(dialog_bg);
                let label = format!("{}/{surface_label}", wash_role.name());
                gate.check(
                    text_role.name(),
                    tokens.get(text_role),
                    &label,
                    wash_bg,
                    TEXT_MIN,
                );
            }

            gate.check(
                "control-edge",
                tokens.control_edge,
                &format!("controls/{surface_label}"),
                dialog_bg,
                NON_TEXT_MIN,
            );
            gate.check(
                "accent",
                tokens.accent,
                &format!("focus-ring/{surface_label}"),
                dialog_bg,
                NON_TEXT_MIN,
            );

            // Update Center list surface and Skill Detail modal internal cards
            // (`card-bg` and `modal_card_surface` over fallback `dialog_surface`):
            // all text roles, washes, interactive buttons, control edges, and
            // focus rings stay AA-compliant.
            for (list_prefix, list_bg, check_muted_washes) in [
                ("modal-card", tokens.card_bg.over(dialog_bg), false),
                (
                    "fallback-modal-card",
                    tokens.modal_card_surface().over(dialog_bg),
                    true,
                ),
            ] {
                let list_label = format!("{list_prefix}/{surface_label}");
                for text_role in [
                    Role::Ink,
                    Role::Muted,
                    Role::AccentText,
                    Role::SecondaryText,
                    Role::WarningText,
                    Role::InfoText,
                    Role::Danger,
                ] {
                    gate.check(
                        text_role.name(),
                        tokens.get(text_role),
                        &list_label,
                        list_bg,
                        TEXT_MIN,
                    );
                }
                for (text_role, wash_role) in [
                    (Role::AccentText, Role::AccentWash),
                    (Role::SecondaryText, Role::SecondaryWash),
                    (Role::WarningText, Role::WarningWash),
                    (Role::InfoText, Role::InfoWash),
                    (Role::Danger, Role::DangerWash),
                ] {
                    let wash_bg = tokens.get(wash_role).over(list_bg);
                    gate.check(
                        text_role.name(),
                        tokens.get(text_role),
                        &format!("{}/{list_label}", wash_role.name()),
                        wash_bg,
                        TEXT_MIN,
                    );
                }
                if check_muted_washes {
                    for (text_role, wash_role) in [
                        (Role::Ink, Role::AccentWash),
                        (Role::Muted, Role::AccentWash),
                        (Role::Ink, Role::TileBg),
                        (Role::Muted, Role::TileBg),
                        (Role::Ink, Role::Hover),
                        (Role::Muted, Role::Hover),
                    ] {
                        let wash_bg = tokens.get(wash_role).over(list_bg);
                        gate.check(
                            text_role.name(),
                            tokens.get(text_role),
                            &format!("{}/{list_label}", wash_role.name()),
                            wash_bg,
                            TEXT_MIN,
                        );
                    }
                }
                gate.check_buttons(&tokens, &list_label, list_bg);
                gate.check(
                    "control-edge",
                    tokens.control_edge,
                    &format!("control/{list_label}"),
                    list_bg,
                    NON_TEXT_MIN,
                );
                gate.check(
                    "accent",
                    tokens.accent,
                    &format!("focus-ring/{list_label}"),
                    list_bg,
                    NON_TEXT_MIN,
                );
            }

            // Zero-count bucket tabs: a muted numeral without a pill, directly on
            // the dialog, on the hovered tab and on the selected tab.
            for (tab_state, bg) in [
                ("resting", dialog_bg),
                ("hover", tokens.hover.over(dialog_bg)),
                ("selected", tokens.accent_wash.over(dialog_bg)),
            ] {
                gate.check(
                    "muted",
                    tokens.muted,
                    &format!("zero-count-tab/{tab_state}/{surface_label}"),
                    bg,
                    TEXT_MIN,
                );
            }
        }

        // Glass-ready modal surface paired with `modal_card_surface` over the
        // polarity-safe blur clamp bounds guaranteed by `platform::scene::raster`.
        let glass_bounds: [(&str, Tint); 3] = if chain.starts_with("dark/") {
            let ceiling = u32::from_be_bytes([
                0,
                DARK_GLASS_CEILING,
                DARK_GLASS_CEILING,
                DARK_GLASS_CEILING,
            ]);
            [
                ("glass-modal/black", Tint::solid(0x000000)),
                ("glass-modal/ceiling", Tint::solid(ceiling)),
                ("glass-modal/reference", window),
            ]
        } else {
            let floor =
                u32::from_be_bytes([0, LIGHT_GLASS_FLOOR, LIGHT_GLASS_FLOOR, LIGHT_GLASS_FLOOR]);
            [
                ("glass-modal/floor", Tint::solid(floor)),
                ("glass-modal/white", Tint::solid(0xFFFFFF)),
                ("glass-modal/reference", window),
            ]
        };
        for (surface_label, background) in glass_bounds {
            let dialog_bg = tokens
                .dialog_glass_surface()
                .over(tokens.scrim().over(background));
            let list_bg = tokens.modal_card_surface().over(dialog_bg);
            let list_label = format!("glass-card/{surface_label}");
            for (label, bg) in [(surface_label, dialog_bg), (list_label.as_str(), list_bg)] {
                for text_role in [
                    Role::Ink,
                    Role::Muted,
                    Role::AccentText,
                    Role::SecondaryText,
                    Role::WarningText,
                    Role::InfoText,
                    Role::Danger,
                ] {
                    gate.check(text_role.name(), tokens.get(text_role), label, bg, TEXT_MIN);
                }
                for (text_role, wash_role) in [
                    (Role::AccentText, Role::AccentWash),
                    (Role::Ink, Role::AccentWash),
                    (Role::Muted, Role::AccentWash),
                    (Role::Ink, Role::TileBg),
                    (Role::Muted, Role::TileBg),
                    (Role::Ink, Role::Hover),
                    (Role::Muted, Role::Hover),
                    (Role::SecondaryText, Role::SecondaryWash),
                    (Role::WarningText, Role::WarningWash),
                    (Role::InfoText, Role::InfoWash),
                    (Role::Danger, Role::DangerWash),
                ] {
                    let wash_bg = tokens.get(wash_role).over(bg);
                    gate.check(
                        text_role.name(),
                        tokens.get(text_role),
                        &format!("{}/{label}", wash_role.name()),
                        wash_bg,
                        TEXT_MIN,
                    );
                }
                gate.check_buttons(&tokens, label, bg);
                gate.check(
                    "control-edge",
                    tokens.control_edge,
                    &format!("control/{label}"),
                    bg,
                    NON_TEXT_MIN,
                );
                gate.check(
                    "accent",
                    tokens.accent,
                    &format!("focus-ring/{label}"),
                    bg,
                    NON_TEXT_MIN,
                );
            }
            for (tab_state, bg) in [
                ("resting", dialog_bg),
                ("hover", tokens.hover.over(dialog_bg)),
                ("selected", tokens.accent_wash.over(dialog_bg)),
            ] {
                gate.check(
                    "muted",
                    tokens.muted,
                    &format!("zero-count-tab/{tab_state}/{surface_label}"),
                    bg,
                    TEXT_MIN,
                );
            }

            // Markdown translucent surfaces layered on a single `modal_card_surface`
            // inside the glass-ready modal, including lavender inline code over the
            // table header and all five GitHub Alert tones.
            let md_tbl = tokens.markdown_table_surface().over(list_bg);
            let md_th = tokens.markdown_table_head_surface().over(md_tbl);
            let md_code = tokens.markdown_code_surface().over(list_bg);
            let md_bq = tokens.markdown_blockquote_surface().over(list_bg);
            let md_th_inline_code = tokens.markdown_inline_code_surface().over(md_th);
            let md_card_inline_code = tokens.markdown_inline_code_surface().over(list_bg);
            for (bg_label, bg, roles) in [
                (
                    format!("md-table/{list_label}"),
                    md_tbl,
                    &[
                        Role::Ink,
                        Role::Muted,
                        Role::AccentText,
                        Role::SecondaryText,
                        Role::Danger,
                    ][..],
                ),
                (
                    format!("md-table-head/{list_label}"),
                    md_th,
                    &[
                        Role::Ink,
                        Role::Muted,
                        Role::AccentText,
                        Role::SecondaryText,
                    ][..],
                ),
                (
                    format!("md-code/{list_label}"),
                    md_code,
                    &[
                        Role::Ink,
                        Role::Muted,
                        Role::AccentText,
                        Role::SecondaryText,
                        Role::Danger,
                    ][..],
                ),
                (
                    format!("md-blockquote/{list_label}"),
                    md_bq,
                    &[
                        Role::Ink,
                        Role::Muted,
                        Role::AccentText,
                        Role::SecondaryText,
                    ][..],
                ),
            ] {
                for &role in roles {
                    gate.check(role.name(), tokens.get(role), &bg_label, bg, TEXT_MIN);
                }
            }
            gate.check(
                "secondary-text",
                tokens.secondary_text,
                &format!("md-inline-code-in-head/{list_label}"),
                md_th_inline_code,
                TEXT_MIN,
            );
            gate.check(
                "secondary-text",
                tokens.secondary_text,
                &format!("md-inline-code/{list_label}"),
                md_card_inline_code,
                TEXT_MIN,
            );
            for tone in MarkdownAlertTone::ALL {
                let alert_bg = tokens.markdown_alert_surface(tone).over(list_bg);
                let fg_role = match tone {
                    MarkdownAlertTone::Info => Role::InfoText,
                    MarkdownAlertTone::Accent => Role::AccentText,
                    MarkdownAlertTone::Warning => Role::WarningText,
                    MarkdownAlertTone::Danger => Role::Danger,
                    MarkdownAlertTone::Secondary => Role::SecondaryText,
                };
                let alert_label = format!("md-alert-{tone:?}/{list_label}");
                for role in [Role::Ink, Role::Muted, fg_role] {
                    gate.check(
                        role.name(),
                        tokens.get(role),
                        &alert_label,
                        alert_bg,
                        TEXT_MIN,
                    );
                }
            }
        }

        // Global sidebar muted inactive icons and section headers on window_bg and hover.
        for (bg_name, bg) in [
            ("sidebar/window-bg", tokens.window_bg),
            ("sidebar/hover", tokens.hover.over(tokens.window_bg)),
        ] {
            gate.check("muted", tokens.muted, bg_name, bg, TEXT_MIN);
            gate.check("ink", tokens.ink, bg_name, bg, TEXT_MIN);
        }

        // Zone 4 sidebar Ballast status bar: all semantic tones across rest,
        // hover, and pressed states over window-bg, keeping opaque chains at
        // alpha == 1.0 and WCAG 2.2 AA contrast across all four chains.
        for tone in BallastTone::ALL {
            let palette = tokens.ballast_palette(tone);
            if tokens.is_opaque_chain() {
                for (slot, tint) in [
                    ("bg", palette.bg),
                    ("hover", palette.hover),
                    ("active", palette.active),
                    ("border", palette.border),
                ] {
                    assert!(
                        tint.is_opaque(),
                        "{chain}: opaque ballast {tone:?}.{slot} must have alpha == 1.0, got {tint}"
                    );
                }
            }
            let tag = format!("{tone:?}").to_ascii_lowercase();
            let indicator_min = match tone {
                BallastTone::Neutral => NON_TEXT_MIN,
                _ => TEXT_MIN,
            };
            for (state, bg) in [
                ("rest", palette.bg.over(tokens.window_bg)),
                ("hover", palette.hover.over(tokens.window_bg)),
                ("pressed", palette.active.over(tokens.window_bg)),
            ] {
                let surface = format!("ballast-{tag}/{state}");
                gate.check("primary_fg", palette.primary_fg, &surface, bg, TEXT_MIN);
                gate.check("detail_fg", palette.detail_fg, &surface, bg, TEXT_MIN);
                gate.check(
                    "indicator_fg",
                    palette.indicator_fg,
                    &surface,
                    bg,
                    indicator_min,
                );
            }
        }

        // Secondary Facet sidebar: recessed panel ground (content-bg), hover, and
        // local-filter active wash (accent-wash), plus Badge-Count Decoupling pills
        // (warning / secondary) across normal, hovered, and active Facet rows.
        let facet_normal = tokens.facet_panel_ground();
        let facet_hover = tokens.hover.over(facet_normal);
        let facet_active = tokens.accent_wash.over(facet_normal);
        for (row_state, row_bg) in [
            ("facet/normal", facet_normal),
            ("facet/hover", facet_hover),
            ("facet/active", facet_active),
        ] {
            for text_role in [Role::Ink, Role::Muted, Role::AccentText] {
                gate.check(
                    text_role.name(),
                    tokens.get(text_role),
                    row_state,
                    row_bg,
                    TEXT_MIN,
                );
            }
            for (text_role, wash_role) in [
                (Role::WarningText, Role::WarningWash),
                (Role::SecondaryText, Role::SecondaryWash),
            ] {
                let badge_tint = tokens.facet_badge_surface(tokens.get(wash_role));
                assert!(
                    badge_tint.is_opaque(),
                    "{chain}: facet badge {} must pre-composite to alpha == 1.0",
                    wash_role.name()
                );
                let resolved_badge_bg = badge_tint.over(row_bg);
                let label = format!("facet-badge/{}/{row_state}", wash_role.name());
                gate.check(
                    text_role.name(),
                    tokens.get(text_role),
                    &label,
                    resolved_badge_bg,
                    TEXT_MIN,
                );
            }
        }

        // Source filter tabs (All / Local / Git / Manual) directly on content-bg:
        // active uses accent-text on accent-wash/content-bg; inactive uses muted;
        // hovered inactive uses ink on hover/content-bg.
        let filter_ground = ground(&tokens, Role::ContentBg);
        gate.check(
            "accent-text",
            tokens.accent_text,
            "filter-tabs/active",
            tokens.accent_wash.over(filter_ground),
            TEXT_MIN,
        );
        gate.check(
            "muted",
            tokens.muted,
            "filter-tabs/inactive",
            filter_ground,
            TEXT_MIN,
        );
        gate.check(
            "ink",
            tokens.ink,
            "filter-tabs/hover",
            tokens.hover.over(filter_ground),
            TEXT_MIN,
        );

        // Popups have no scrim: allow both white text and dark pixels underneath.
        for under in [Tint::solid(0x000000), Tint::solid(0xFFFFFF)] {
            let popup = tokens.popup_surface().over(under);
            for (name, bg) in [
                ("popup", popup),
                ("popup/hover", tokens.hover.over(popup)),
                (
                    "popup/over-dimmed-workspace",
                    tokens.popup_surface().over(tokens.scrim().over(under)),
                ),
                ("notice", tokens.notice_surface().over(under)),
            ] {
                for role in [Role::Ink, Role::Muted, Role::AccentText, Role::Danger] {
                    gate.check(role.name(), tokens.get(role), name, bg, TEXT_MIN);
                }
                gate.check("focus", tokens.accent, name, bg, NON_TEXT_MIN);
            }
        }

        // Central bottom floating bulk action dock:
        // notice ground, selected-count pill (raw accent_wash over solid backing),
        // Primary / Secondary / Destructive / Ghost / disabled button states,
        // and control edges / focus rings (>= 3.0:1).
        let dock_bg = tokens.notice_surface().over(window);
        let pill_bg = tokens.flyout_accent_pill();
        assert!(
            pill_bg.is_opaque(),
            "{chain}: bulk dock count pill must be opaque: {pill_bg}"
        );
        gate.check(
            "accent-text",
            tokens.accent_text,
            "bulk-dock/pill",
            pill_bg,
            TEXT_MIN,
        );
        gate.check("ink", tokens.ink, "bulk-dock/flyout", dock_bg, TEXT_MIN);
        gate.check("muted", tokens.muted, "bulk-dock/flyout", dock_bg, TEXT_MIN);
        gate.check(
            "control-edge",
            tokens.control_edge,
            "bulk-dock/flyout",
            dock_bg,
            NON_TEXT_MIN,
        );
        gate.check(
            "accent",
            tokens.accent,
            "bulk-dock/focus-ring",
            dock_bg,
            NON_TEXT_MIN,
        );
        gate.check_buttons(&tokens, "bulk-dock", dock_bg);

        checked += gate.checked;
        failures.extend(gate.failures);
    }
    assert!(checked > 400, "the gate ran only {checked} checks");
    assert!(
        failures.is_empty(),
        "contrast failures:\n{}",
        failures.join("\n")
    );
}

/// `ink-content-bg` -> (Ink, ContentBg); `accent-focus-*` is the accent fill.
fn parse_pair(id: &str) -> (Role, Role) {
    let foregrounds = [
        ("accent-focus", Role::Accent),
        ("accent-text", Role::AccentText),
        ("on-accent", Role::OnAccent),
        ("control-edge", Role::ControlEdge),
        ("ink", Role::Ink),
        ("muted", Role::Muted),
        ("danger", Role::Danger),
        ("border", Role::Border),
        ("divider", Role::Divider),
    ];
    for (prefix, fg) in foregrounds {
        if let Some(rest) = id.strip_prefix(prefix).and_then(|r| r.strip_prefix('-')) {
            if let Some(bg) = Role::CANONICAL.into_iter().find(|role| role.name() == rest) {
                return (fg, bg);
            }
        }
    }
    panic!("unparsed contrast id {id}");
}

/// The measured `DESIGN.md` tables are an independent oracle: our chains
/// must reproduce each pair's composited colours and ratio, and every gated
/// row must clear its threshold.
#[test]
fn chains_reproduce_the_measured_design_md_tables() {
    let text = design_md();
    let light_opaque = Tokens::light().opaque();
    let dark_opaque = Tokens::dark().opaque();
    let opaque_tables = palette_tables(&text, "contrast-opaque");
    assert_eq!(opaque_tables.len(), 3, "light, dark and OLED opaque tables");
    let groups = [
        (
            "contrast",
            Tokens::light(),
            palette_tables(&text, "contrast").concat(),
        ),
        (
            "contrast-dark",
            Tokens::dark(),
            palette_tables(&text, "contrast-dark").concat(),
        ),
        (
            "contrast-opaque light",
            light_opaque,
            opaque_tables[0].clone(),
        ),
        (
            "contrast-opaque dark",
            dark_opaque,
            opaque_tables[1].clone(),
        ),
    ];
    let mut mismatches = Vec::new();
    for (group, tokens, rows) in groups {
        assert!(rows.len() >= 40, "{group}: only {} rows", rows.len());
        for row in rows {
            let (fg_role, bg_role) = parse_pair(&row[0]);
            let bg = ground(&tokens, bg_role);
            let fg = tokens.get(fg_role).over(bg);
            let (want_fg, _) = parse_color(&row[1]);
            let (want_bg, _) = parse_color(&row[2]);
            if fg.rgb_hex() != want_fg || bg.rgb_hex() != want_bg {
                mismatches.push(format!(
                    "{group} {}: Rust {fg} on {bg}, DESIGN.md {} on {}",
                    row[0], row[1], row[2]
                ));
                continue;
            }
            let ratio = contrast_ratio(fg, bg);
            let measured: f64 = row[3].parse().expect("ratio");
            if (ratio - measured).abs() > 0.006 {
                mismatches.push(format!(
                    "{group} {}: ratio {ratio:.3} vs {measured}",
                    row[0]
                ));
            }
            if let Ok(threshold) = row[4].parse::<f64>() {
                if ratio < threshold {
                    mismatches.push(format!("{group} {}: {ratio:.2} < {threshold}", row[0]));
                }
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "contrast table drift:\n{}",
        mismatches.join("\n")
    );
}

/// Four-chain contrast gate for Skill Audit surfaces, chips, StagingDock,
/// proportional file-size bars, and frosted Review / Archive modals (`TKR-16`),
/// explicitly preserving `ButtonVariant` transparent-button (`Tint::TRANSPARENT`)
/// and shared modal `scrim()` exceptions.
#[test]
fn skill_audit_four_chains_pass_contrast_gates() {
    let mut failures = Vec::new();
    let mut checked = 0;

    for (chain, tokens) in chains() {
        let mut gate = Gate {
            chain,
            failures: Vec::new(),
            checked: 0,
        };
        let window = tokens.window_bg;
        let content_ground = ground(&tokens, Role::ContentBg);
        let card_ground = ground(&tokens, Role::CardBg);

        // 1. Segmented KPI strip (`card-bg` over `window-bg`):
        // display metrics (`ink`), labels/subtitles (`muted`), clean/negative delta
        // (`accent-text`), positive staged delta (`warning-text`), `> 8 KB` danger (`danger`).
        for role in [
            Role::Ink,
            Role::Muted,
            Role::AccentText,
            Role::WarningText,
            Role::Danger,
        ] {
            gate.check(
                role.name(),
                tokens.get(role),
                "audit-kpi",
                card_ground,
                TEXT_MIN,
            );
        }

        // 2. Agent scope strip pills & `> 8 KB` truncation chip + warnings strip on `content-bg`.
        gate.check_buttons(&tokens, "audit-agent-strip", content_ground);
        gate.check(
            "danger-dot",
            tokens.danger,
            "audit-agent-strip",
            content_ground,
            NON_TEXT_MIN,
        );
        gate.check(
            "warning-dot",
            tokens.warning_text,
            "audit-agent-strip",
            content_ground,
            NON_TEXT_MIN,
        );
        let (danger_wash, danger_fg) = Tone::Danger.colors(&tokens);
        gate.check(
            "truncation-chip-fg",
            danger_fg,
            "audit-truncation-chip/content-bg",
            danger_wash.over(content_ground),
            TEXT_MIN,
        );
        let (warn_wash, warn_fg) = Tone::Warning.colors(&tokens);
        gate.check(
            "warnings-strip-fg",
            warn_fg,
            "audit-warnings-strip/content-bg",
            warn_wash.over(content_ground),
            TEXT_MIN,
        );

        // 3. Table rows (resting, hovered, selected) & visibility/mount/issue badges on `card-bg`.
        let row_hover = tokens.hover.over(card_ground);
        let row_selected = tokens.accent_wash.over(card_ground);
        for (state_label, bg) in [
            ("audit-row/rest", card_ground),
            ("audit-row/hover", row_hover),
            ("audit-row/selected", row_selected),
        ] {
            for role in [
                Role::Ink,
                Role::Muted,
                Role::AccentText,
                Role::WarningText,
                Role::Danger,
            ] {
                gate.check(role.name(), tokens.get(role), state_label, bg, TEXT_MIN);
            }
            gate.check(
                "control-edge",
                tokens.control_edge,
                state_label,
                bg,
                NON_TEXT_MIN,
            );
            gate.check("focus-ring", tokens.accent, state_label, bg, NON_TEXT_MIN);
        }
        for tone in [
            Tone::Success,
            Tone::Info,
            Tone::Secondary,
            Tone::Warning,
            Tone::Danger,
            Tone::Neutral,
        ] {
            let (wash, fg) = tone.colors(&tokens);
            let label = format!("audit-chip-{tone:?}/card-bg");
            gate.check("chip-fg", fg, &label, wash.over(card_ground), TEXT_MIN);
        }

        // 4. Inspector Top-5 proportional bar track (`pressed.over(chart_canvas)`) + `accent` fill.
        let file_bar_track = tokens.pressed.over(tokens.chart_canvas());
        assert!(
            file_bar_track.is_opaque(),
            "{chain}: file bar track must stay alpha == 1.0, got {file_bar_track}"
        );
        gate.check(
            "file-bar-accent",
            tokens.accent,
            "audit-file-bar-track",
            file_bar_track,
            NON_TEXT_MIN,
        );

        // 5. Layer 4 StagingDock (`BulkDockFrame::standalone`): `notice_surface` over arbitrary
        // scrolling content, `flyout_accent_pill`, shared-agents info badge, positive `+N` warning
        // delta, and all button variants (preserving `Tint::TRANSPARENT` Ghost buttons).
        let pill_bg = tokens.flyout_accent_pill();
        assert!(
            pill_bg.is_opaque(),
            "{chain}: audit StagingDock pill must be alpha == 1.0, got {pill_bg}"
        );
        gate.check(
            "accent-text",
            tokens.accent_text,
            "audit-staging-dock/pill",
            pill_bg,
            TEXT_MIN,
        );
        for (under_name, under) in [
            ("black", Tint::solid(0x000000)),
            ("white", Tint::solid(0xFFFFFF)),
            ("window", window),
        ] {
            let dock_bg = tokens.notice_surface().over(under);
            let dock_label = format!("audit-staging-dock/{under_name}");
            for role in [Role::Ink, Role::Muted, Role::AccentText, Role::WarningText] {
                gate.check(
                    role.name(),
                    tokens.get(role),
                    &dock_label,
                    dock_bg,
                    TEXT_MIN,
                );
            }
            let (info_wash, info_fg) = Tone::Info.colors(&tokens);
            gate.check(
                "shared-badge-fg",
                info_fg,
                &format!("audit-staging-dock-shared/{under_name}"),
                info_wash.over(dock_bg),
                TEXT_MIN,
            );
            gate.check(
                "control-edge",
                tokens.control_edge,
                &dock_label,
                dock_bg,
                NON_TEXT_MIN,
            );
            gate.check(
                "focus-ring",
                tokens.accent,
                &dock_label,
                dock_bg,
                NON_TEXT_MIN,
            );
            gate.check_buttons(&tokens, &dock_label, dock_bg);
        }

        // 6. 5-group Review & Execute modal and Archive History dialog across both
        // `dialog_surface` fallback extrema and polarity-clamped `dialog_glass_surface`
        // paired with `modal_card_surface` + `surface_hairline(dialog_ground())`.
        let fallback_grounds = [
            ("audit-modal-fallback/black", Tint::solid(0x000000)),
            ("audit-modal-fallback/white", Tint::solid(0xFFFFFF)),
            ("audit-modal-fallback/reference", window),
        ];
        for (label, under) in fallback_grounds {
            let dialog_bg = tokens.dialog_surface().over(tokens.scrim().over(under));
            let card_bg = tokens.modal_card_surface().over(dialog_bg);
            for (surface_name, bg) in [(label, dialog_bg), (&format!("{label}/card"), card_bg)] {
                for role in [
                    Role::Ink,
                    Role::Muted,
                    Role::AccentText,
                    Role::WarningText,
                    Role::Danger,
                    Role::InfoText,
                    Role::SecondaryText,
                ] {
                    gate.check(role.name(), tokens.get(role), surface_name, bg, TEXT_MIN);
                }
                for tone in [
                    Tone::Success,
                    Tone::Warning,
                    Tone::Danger,
                    Tone::Info,
                    Tone::Secondary,
                ] {
                    let (wash, fg) = tone.colors(&tokens);
                    gate.check(
                        "modal-chip-fg",
                        fg,
                        &format!("{surface_name}/chip-{tone:?}"),
                        wash.over(bg),
                        TEXT_MIN,
                    );
                }
                gate.check_buttons(&tokens, surface_name, bg);
                gate.check(
                    "control-edge",
                    tokens.control_edge,
                    surface_name,
                    bg,
                    NON_TEXT_MIN,
                );
                gate.check("focus-ring", tokens.accent, surface_name, bg, NON_TEXT_MIN);
            }
        }

        let glass_bounds: [(&str, Tint); 3] = if chain.starts_with("dark/") {
            let ceiling = u32::from_be_bytes([
                0,
                DARK_GLASS_CEILING,
                DARK_GLASS_CEILING,
                DARK_GLASS_CEILING,
            ]);
            [
                ("audit-modal-glass/black", Tint::solid(0x000000)),
                ("audit-modal-glass/ceiling", Tint::solid(ceiling)),
                ("audit-modal-glass/reference", window),
            ]
        } else {
            let floor =
                u32::from_be_bytes([0, LIGHT_GLASS_FLOOR, LIGHT_GLASS_FLOOR, LIGHT_GLASS_FLOOR]);
            [
                ("audit-modal-glass/floor", Tint::solid(floor)),
                ("audit-modal-glass/white", Tint::solid(0xFFFFFF)),
                ("audit-modal-glass/reference", window),
            ]
        };
        for (label, under) in glass_bounds {
            let dialog_bg = tokens
                .dialog_glass_surface()
                .over(tokens.scrim().over(under));
            let card_bg = tokens.modal_card_surface().over(dialog_bg);
            for (surface_name, bg) in [(label, dialog_bg), (&format!("{label}/card"), card_bg)] {
                for role in [
                    Role::Ink,
                    Role::Muted,
                    Role::AccentText,
                    Role::WarningText,
                    Role::Danger,
                    Role::InfoText,
                    Role::SecondaryText,
                ] {
                    gate.check(role.name(), tokens.get(role), surface_name, bg, TEXT_MIN);
                }
                for tone in [
                    Tone::Success,
                    Tone::Warning,
                    Tone::Danger,
                    Tone::Info,
                    Tone::Secondary,
                ] {
                    let (wash, fg) = tone.colors(&tokens);
                    gate.check(
                        "modal-chip-fg",
                        fg,
                        &format!("{surface_name}/chip-{tone:?}"),
                        wash.over(bg),
                        TEXT_MIN,
                    );
                }
                gate.check_buttons(&tokens, surface_name, bg);
                gate.check(
                    "control-edge",
                    tokens.control_edge,
                    surface_name,
                    bg,
                    NON_TEXT_MIN,
                );
                gate.check("focus-ring", tokens.accent, surface_name, bg, NON_TEXT_MIN);
            }
        }

        checked += gate.checked;
        failures.extend(gate.failures);
    }

    assert!(
        checked > 200,
        "Skill Audit contrast gate ran only {checked} checks"
    );
    assert!(
        failures.is_empty(),
        "Skill Audit contrast failures:\n{}",
        failures.join("\n")
    );
}
