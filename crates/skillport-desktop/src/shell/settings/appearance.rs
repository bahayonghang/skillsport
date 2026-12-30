//! Appearance: theme, window material (options by system capability, with
//! the reason when the window is forced opaque), language, text size and
//! fonts (`DESIGN.md` "Theme & Material Settings"; spec D12, D13). Every
//! choice applies at once through `AppearanceModel` / `SettingsModel`.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _,
};

use super::fonts::FontField;
use super::shared::card_pair;
use super::SettingsPage;
use crate::i18n::{keys, t, t_with, Language};
use crate::models::appearance::ThemePreference;
use crate::models::settings::SettingsModel;
use crate::platform::material::{Backdrop, BackdropPreference, OpaqueReason};
use crate::theme;
use crate::theme::tokens::{settings as geo, spacing};
use crate::theme::typography::{FontScale, TextRole, TypographyExt as _};
use crate::ui::{
    settings_icon, Button, ButtonVariant, FontPicker, Segmented, Select, SettingCard,
    SettingExpander, SettingRow,
};
use crate::views::settings::catalog::expander;

use keys::settingsPage::appearance as k;

/// Font reset buttons use `Secondary` so enabled and disabled states remain
/// clearly distinguishable on `card-bg` (`#193`).
const FONT_RESET_VARIANT: ButtonVariant = ButtonVariant::Secondary;

/// Text-size steps offered (spec D12: 80 %..150 %).
pub const SCALE_STEPS: [u16; 8] = [80, 90, 100, 110, 120, 130, 140, 150];

const THEMES: [ThemePreference; 3] = [
    ThemePreference::System,
    ThemePreference::Light,
    ThemePreference::Dark,
];

/// The material choices the host can show (DESIGN.md: Mica options only on
/// Windows 11 build >= 22621).
pub fn backdrop_options(mica_supported: bool) -> Vec<BackdropPreference> {
    if mica_supported {
        vec![
            BackdropPreference::Mica,
            BackdropPreference::MicaAlt,
            BackdropPreference::Solid,
        ]
    } else {
        vec![BackdropPreference::Solid]
    }
}

fn backdrop_label(choice: BackdropPreference) -> SharedString {
    t(match choice {
        BackdropPreference::Mica => k::materialMica,
        BackdropPreference::MicaAlt => k::materialMicaAlt,
        BackdropPreference::Solid => k::materialSolid,
    })
}

/// "In use" text: the material showing, then why it is opaque.
pub fn material_status(backdrop: Backdrop, reason: Option<OpaqueReason>) -> SharedString {
    let in_use = t(match backdrop {
        Backdrop::Mica => k::materialInUseMica,
        Backdrop::MicaAlt => k::materialInUseMicaAlt,
        Backdrop::Opaque => k::materialInUseSolid,
    });
    let reason = reason.map(|reason| {
        t(match reason {
            OpaqueReason::HighContrast => k::opaqueHighContrast,
            OpaqueReason::InAppSolid => k::opaqueInAppSolid,
            OpaqueReason::TransparencyOff => k::opaqueTransparencyOff,
            OpaqueReason::UnsupportedBuild => k::opaqueUnsupportedBuild,
            OpaqueReason::NonWindows => k::opaqueNonWindows,
        })
    });
    match reason {
        Some(reason) => SharedString::from(format!("{in_use} {reason}")),
        None => in_use,
    }
}

/// The scale steps plus a stored off-grid value (1.x `0.875`).
pub fn scale_steps(current: FontScale) -> Vec<FontScale> {
    let mut steps: Vec<FontScale> = SCALE_STEPS
        .iter()
        .filter_map(|percent| FontScale::from_percent(*percent))
        .collect();
    if !steps.contains(&current) {
        steps.push(current);
        steps.sort_by_key(|scale| scale.permille());
    }
    steps
}

pub(super) fn render(page: &mut SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let wide = page.is_wide();
    let appearance = page.appearance.clone();
    let (stored, resolved, mica) = {
        let model = appearance.read(cx);
        (model.stored(), model.resolved(), model.mica_supported())
    };

    // Theme
    let mut theme = SettingCard::new("theme", t(k::themeTitle))
        .icon(settings_icon("theme").expect("theme icon"))
        .description(t(k::themeDesc))
        .control(
            Segmented::new("settings-theme", t(k::themeTitle))
                .items([t(k::themeSystem), t(k::themeLight), t(k::themeDark)])
                .selected(THEMES.iter().position(|v| *v == stored.theme).unwrap_or(0))
                .on_change(|index, _, cx| SettingsModel::set_theme(THEMES[index], cx)),
            geo::CONTROL_SEGMENTED_W,
        )
        .highlighted(page.is_highlighted("theme"));
    if wide {
        theme = theme.fill_height();
    }

    // Window material
    let options = backdrop_options(mica);
    let selected = options.iter().position(|o| *o == stored.backdrop);
    let material_open = page.expander_open(expander::MATERIAL, cx);
    let title = t(k::materialTitle);
    let model = appearance.clone();
    let choices = options.clone();
    let material = SettingExpander::new(
        expander::MATERIAL,
        title.clone(),
        page.toggle_label(&title, material_open),
        material_open,
    )
    .icon(settings_icon(expander::MATERIAL).expect("appearance-material icon"))
    .description(t(k::materialDesc))
    .summary(backdrop_label(
        selected.map_or(BackdropPreference::Solid, |i| options[i]),
    ))
    .highlighted(page.is_highlighted(expander::MATERIAL))
    .on_toggle(page.toggle_handler(expander::MATERIAL))
    .row(
        page.anchor(
            "backdrop",
            SettingRow::new("backdrop", t(k::materialChoice))
                .description(t(k::materialChoiceDesc))
                .control(
                    Select::new("settings-backdrop", t(k::materialChoice))
                        .options(options.iter().map(|o| backdrop_label(*o)))
                        .selected(selected.or(Some(0)))
                        .disabled(options.len() < 2)
                        .on_change(move |index, _, cx| {
                            let choice = choices[index];
                            model.update(cx, |model, cx| model.set_backdrop(choice, cx));
                        }),
                    geo::CONTROL_SELECT_W,
                )
                .highlighted(page.is_highlighted("backdrop")),
        ),
    )
    .row(
        page.anchor(
            "backdrop-status",
            SettingRow::new("backdrop-status", t(k::materialStatus))
                .description(material_status(
                    resolved.material.backdrop,
                    resolved.material.opaque_reason,
                ))
                .highlighted(page.is_highlighted("backdrop-status")),
        ),
    );

    // Language (1.x offers the two languages; until one is chosen the system
    // language applies).
    let language = page.settings.read(cx).language();
    let languages = [Language::Zh, Language::En];
    let settings = page.settings.clone();
    let mut language_card = SettingCard::new("language", t(k::languageTitle))
        .icon(settings_icon("language").expect("language icon"))
        .description(t(k::languageDesc))
        .control(
            Segmented::new("settings-language", t(k::languageTitle))
                .items([t(keys::settings::chinese), t(keys::settings::english)])
                .selected(languages.iter().position(|l| *l == language).unwrap_or(1))
                .on_change(move |index, _, cx| {
                    settings.update(cx, |settings, cx| {
                        settings.set_language(languages[index], cx)
                    })
                }),
            geo::CONTROL_SELECT_W,
        )
        .highlighted(page.is_highlighted("language"));
    if wide {
        language_card = language_card.fill_height();
    }

    // Text size
    let current = page.settings.read(cx).font().scale;
    let steps = scale_steps(current);
    let settings = page.settings.clone();
    let chosen = steps.clone();
    let scale = SettingCard::new("font-scale", t(k::scaleTitle))
        .icon(settings_icon("font-scale").expect("font-scale icon"))
        .description(t(k::scaleDesc))
        .control(
            Select::new("settings-font-scale", t(k::scaleTitle))
                .options(
                    steps
                        .iter()
                        .map(|s| SharedString::from(format!("{}%", s.percent()))),
                )
                .selected(steps.iter().position(|s| *s == current))
                .on_change(move |index, _, cx| {
                    let scale = chosen[index];
                    settings.update(cx, |settings, cx| settings.set_font_scale(scale, cx))
                }),
            geo::CONTROL_SELECT_W,
        )
        .highlighted(page.is_highlighted("font-scale"));

    // Fonts
    let typography_open = page.expander_open(expander::TYPOGRAPHY, cx);
    let title = t(k::typographyTitle);
    let mut typography = SettingExpander::new(
        expander::TYPOGRAPHY,
        title.clone(),
        page.toggle_label(&title, typography_open),
        typography_open,
    )
    .icon(settings_icon(expander::TYPOGRAPHY).expect("appearance-typography icon"))
    .description(t(k::typographyDesc))
    .highlighted(page.is_highlighted(expander::TYPOGRAPHY))
    .on_toggle(page.toggle_handler(expander::TYPOGRAPHY));
    if typography_open {
        page.ensure_font_catalog(cx);
        if wide {
            let tokens = theme::tokens(cx);
            let left = gpui::div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(font_row(page, FontField::Family, true, cx))
                .child(font_row(page, FontField::Fallback, false, cx));
            let right = gpui::div()
                .flex()
                .flex_col()
                .w(geo::PREVIEW_PANE_W)
                .flex_shrink_0()
                .border_l_1()
                .border_color(tokens.divider)
                .child(specimen(true, cx));
            typography = typography.row(
                gpui::div()
                    .debug_selector(|| "settings-typography-wide".into())
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .w_full()
                    .border_t_1()
                    .border_color(tokens.divider)
                    .child(left)
                    .child(right),
            );
        } else {
            typography = typography
                .row(font_row(page, FontField::Family, false, cx))
                .row(font_row(page, FontField::Fallback, false, cx))
                .row(specimen(false, cx));
        }
    }

    if wide {
        vec![gpui::div()
            .debug_selector(|| "settings-appearance-grid".into())
            .flex()
            .flex_col()
            .w_full()
            .gap(geo::GRID_GAP)
            .child(card_pair(
                page.anchor("theme", theme),
                page.anchor("language", language_card),
                true,
            ))
            .child(card_pair(
                page.anchor("font-scale", scale),
                page.anchor(expander::MATERIAL, material),
                false,
            ))
            .child(page.anchor(expander::TYPOGRAPHY, typography))
            .into_any_element()]
    } else {
        vec![
            page.anchor("theme", theme),
            page.anchor(expander::MATERIAL, material),
            page.anchor("language", language_card),
            page.anchor("font-scale", scale),
            page.anchor(expander::TYPOGRAPHY, typography),
        ]
        .into_iter()
        .map(|element| element.into_any_element())
        .collect()
    }
}

fn font_row(
    page: &SettingsPage,
    field: FontField,
    no_top_border: bool,
    cx: &mut Context<SettingsPage>,
) -> AnyElement {
    let (id, title, description, system_label_key, reset_label_key) = match field {
        FontField::Family => (
            "font-family",
            k::fontFamily,
            k::fontFamilyDesc,
            k::fontSystemDefault,
            k::fontReset,
        ),
        FontField::Fallback => (
            "font-fallback",
            k::fallbackFamily,
            k::fallbackFamilyDesc,
            k::fontFallbackNone,
            k::fontFallbackReset,
        ),
    };
    let current = {
        let font = page.settings.read(cx).font();
        match field {
            FontField::Family => font.family.clone(),
            FontField::Fallback => font.fallback.clone(),
        }
    };
    let feedback = page.fonts.feedback(field).clone();
    let entries = page.fonts.installed.entries();
    let entity = cx.entity();
    let reset_entity = entity.clone();
    let tokens = theme::tokens(cx);
    let field_id = SharedString::from(format!("settings-{id}"));
    let reset_selector = format!("{field_id}-reset");

    let control = gpui::div()
        .flex()
        .flex_row()
        .flex_wrap()
        .min_w_0()
        .max_w_full()
        .items_center()
        .gap(spacing::SM)
        .child(
            FontPicker::new(field_id.clone(), t(title))
                .debug_id(field_id.clone())
                .entries(entries)
                .selected(current.clone())
                .system_label(t(system_label_key))
                .search_placeholder(t(k::fontPickerSearch))
                .on_select(move |choice, _, cx| {
                    entity.update(cx, |page, cx| page.select_font(field, choice, cx));
                }),
        )
        .child(
            gpui::div()
                .min_w(geo::CONTROL_BUTTON_W)
                .flex()
                .justify_end()
                .child(
                    gpui::div().debug_selector(move || reset_selector).child(
                        Button::new(
                            SharedString::from(format!("{field_id}-reset")),
                            t(reset_label_key),
                        )
                        .variant(FONT_RESET_VARIANT)
                        .disabled(current.is_none())
                        .on_click(move |_, _, cx| {
                            reset_entity.update(cx, |page, cx| page.reset_font(field, cx));
                        }),
                    ),
                ),
        );

    let mut row = SettingRow::new(id, t(title))
        .description(t(description))
        .control(control, geo::FONT_PICKER_CONTROL_W)
        .highlighted(page.is_highlighted(id));
    if no_top_border {
        row = row.no_top_border();
    }

    if let Some(note) = feedback.note {
        let color = if feedback.invalid {
            tokens.danger
        } else {
            tokens.warning_text
        };
        let note_selector = if feedback.invalid {
            format!("{field_id}-error")
        } else {
            format!("{field_id}-warning")
        };
        let mut body = gpui::div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(spacing::SM)
            .child(
                gpui::div()
                    .debug_selector(move || note_selector)
                    .text_role(TextRole::Meta)
                    .text_color(color)
                    .child(note),
            );
        if let Some(suggested) = feedback.suggested.filter(|_| !feedback.invalid) {
            let apply_entity = cx.entity();
            let apply_selector = format!("{field_id}-apply-suggested");
            let button_label = t_with(k::fontUseSuggested, &[("name", suggested.as_str())]);
            body = body.child(
                gpui::div().debug_selector(move || apply_selector).child(
                    Button::new(
                        SharedString::from(format!("{field_id}-apply-suggested")),
                        button_label,
                    )
                    .variant(FONT_RESET_VARIANT)
                    .on_click(move |_, _, cx| {
                        let canonical = suggested.clone();
                        apply_entity.update(cx, |page, cx| {
                            page.select_font(field, Some(canonical), cx);
                        });
                    }),
                ),
            );
        }
        row = row.body(body);
    }
    page.anchor(id, row)
}

fn specimen(side_pane: bool, cx: &mut Context<SettingsPage>) -> AnyElement {
    let tokens = theme::tokens(cx);
    let mut row = SettingRow::new("font-specimen", t(k::specimenTitle)).body(
        gpui::div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(spacing::XS)
            .child(
                gpui::div()
                    .debug_selector(|| "settings-font-specimen-ui".into())
                    .text_role(TextRole::Title)
                    .text_color(tokens.ink)
                    .child(t(k::specimen)),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "settings-font-specimen-code".into())
                    .text_role(TextRole::Code)
                    .text_color(tokens.muted)
                    .child(t(k::specimenCode)),
            ),
    );
    if side_pane {
        row = row.no_top_border().compact_indent().fill_height();
    }
    row.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tokens::Tokens;
    use crate::ui::button_palette;

    #[test]
    fn font_reset_uses_secondary_palette_with_distinguishable_disabled_state() {
        assert_eq!(FONT_RESET_VARIANT, ButtonVariant::Secondary);
        for (name, tokens) in [
            ("light/mica", Tokens::light()),
            ("dark/mica", Tokens::dark()),
            ("light/opaque", Tokens::light().opaque()),
            ("dark/opaque", Tokens::dark().opaque()),
        ] {
            let palette = button_palette(FONT_RESET_VARIANT, &tokens);
            assert!(
                palette.edge.is_some() && palette.disabled_edge.is_some(),
                "Secondary reset button keeps hairline borders in {name}"
            );
            assert_ne!(
                palette.bg, palette.disabled_bg,
                "Enabled and disabled surfaces must differ in {name}"
            );
            assert_ne!(
                palette.fg, palette.disabled_fg,
                "Enabled and disabled text roles must differ in {name}"
            );
        }
    }

    #[test]
    fn material_status_reports_reason_when_forced_opaque() {
        for reason in [
            OpaqueReason::HighContrast,
            OpaqueReason::InAppSolid,
            OpaqueReason::TransparencyOff,
            OpaqueReason::UnsupportedBuild,
            OpaqueReason::NonWindows,
        ] {
            let text = material_status(Backdrop::Opaque, Some(reason));
            let base = material_status(Backdrop::Opaque, None);
            assert!(
                text.len() > base.len() && text.starts_with(base.as_ref()),
                "Opaque reason {reason:?} must append an explanation: {text:?}"
            );
        }
    }
}
