//! Design Atlas Markdown styling layer over `gpui_base::TextView`.
//!
//! Centralizes every `TextViewStyle`, heading anchor, translucent table /
//! code / blockquote surface, lavender inline-code pill, and GitHub Alert
//! container so `ui/document.rs` stays thin and `tests/style_guard.rs` keeps
//! zero `ALLOW` entries. All colours come from [`Tokens`] and all sizes,
//! weights, and families come from [`TextRole`].

use gpui::{
    div, rems, App, Div, HighlightStyle, Overflow, ParentElement as _, Rems, StyleRefinement,
    Styled as _, Window,
};
use gpui_base::{MarkdownExtensions, TextViewStyle};

use super::{
    tokens::{radius, size, spacing, MarkdownAlertTone, Tint, Tokens},
    typography::{TextRole, TypographyExt as _},
};

/// Stable parser revision shared by every `DocumentReader` preview so rebuilt
/// theme closures never trigger redundant Markdown reparsing.
pub const PARSER_REVISION: u64 = 1;

/// Vertical rhythm between adjacent Markdown blocks (`0.85 rem`).
pub const PARAGRAPH_GAP_REMS: f32 = 0.85;

pub fn paragraph_gap() -> Rems {
    rems(PARAGRAPH_GAP_REMS)
}

/// Metadata binding one GitHub Alert marker (`[!NOTE]`, etc.) to its token tone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertSpec {
    pub marker: &'static str,
    pub tone: MarkdownAlertTone,
}

pub const ALERTS: [AlertSpec; 5] = [
    AlertSpec {
        marker: "note",
        tone: MarkdownAlertTone::Info,
    },
    AlertSpec {
        marker: "tip",
        tone: MarkdownAlertTone::Accent,
    },
    AlertSpec {
        marker: "warning",
        tone: MarkdownAlertTone::Warning,
    },
    AlertSpec {
        marker: "caution",
        tone: MarkdownAlertTone::Danger,
    },
    AlertSpec {
        marker: "important",
        tone: MarkdownAlertTone::Secondary,
    },
];

/// Left 3 px vertical accent bar colour for one GitHub Alert tone.
pub fn alert_accent(tone: MarkdownAlertTone, tokens: &Tokens) -> Tint {
    match tone {
        MarkdownAlertTone::Info => tokens.info_text,
        MarkdownAlertTone::Accent => tokens.accent,
        MarkdownAlertTone::Warning => tokens.warning_text,
        MarkdownAlertTone::Danger => tokens.danger,
        MarkdownAlertTone::Secondary => tokens.secondary,
    }
}

/// Semantic heading / icon foreground for one GitHub Alert tone (>= 4.5:1 AA).
pub fn alert_text(tone: MarkdownAlertTone, tokens: &Tokens) -> Tint {
    match tone {
        MarkdownAlertTone::Info => tokens.info_text,
        MarkdownAlertTone::Accent => tokens.accent_text,
        MarkdownAlertTone::Warning => tokens.warning_text,
        MarkdownAlertTone::Danger => tokens.danger,
        MarkdownAlertTone::Secondary => tokens.secondary_text,
    }
}

/// Build the container div for a GitHub Alert `block_surface`.
pub fn alert_surface(
    tone: MarkdownAlertTone,
    tokens: &Tokens,
    header: impl gpui::IntoElement,
) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(spacing::XS)
        .bg(tokens.markdown_alert_surface(tone))
        .border_l(size::SELECTION_BAR)
        .border_color(alert_accent(tone, tokens))
        .rounded(radius::CONTROL)
        .px(spacing::LG)
        .py(spacing::SM)
        .child(header)
}

pub fn alert_marker(tone: MarkdownAlertTone) -> &'static str {
    ALERTS
        .iter()
        .find(|spec| spec.tone == tone)
        .map(|spec| spec.marker)
        .unwrap_or("note")
}

/// Build the `emerald + lavender` [`TextViewStyle`] for the active token set,
/// computing code/table hairline borders against `ground`.
pub fn style(tokens: &Tokens, ground: Tint) -> TextViewStyle {
    let ink = tokens.ink;
    let muted = tokens.muted;
    let accent_text = tokens.accent_text;
    let divider = tokens.divider;
    let hairline = tokens.surface_hairline(ground);

    let inline_code_bg = tokens.markdown_inline_code_surface();
    let inline_code_border = tokens.markdown_inline_code_border();
    let inline_code_style = StyleRefinement::default()
        .text_role(TextRole::Code)
        .text_color(tokens.secondary_text)
        .bg(inline_code_bg)
        .border_1()
        .border_color(inline_code_border)
        .rounded(radius::CHECK)
        .px(spacing::XS);

    let list_style = StyleRefinement::default().text_color(muted);

    let blockquote_style = StyleRefinement::default()
        .text_color(muted)
        .border_l(size::SELECTION_BAR)
        .border_color(tokens.accent)
        .bg(tokens.markdown_blockquote_surface())
        .rounded(radius::CONTROL)
        .px(spacing::LG)
        .py(spacing::SM);

    // Override gpui-base's opaque `surface` default (`flyout()`) via
    // `table`'s refinement, which runs after `.bg(table_background)`.
    let mut table = StyleRefinement::default()
        .bg(tokens.markdown_table_surface())
        .border_1()
        .border_color(hairline)
        .rounded(radius::WELL);
    table.overflow.x = Some(Overflow::Scroll);

    let table_head = StyleRefinement::default()
        .bg(tokens.markdown_table_head_surface())
        .text_color(ink)
        .semibold()
        .border_b_1()
        .border_color(divider);

    let mut code_block = StyleRefinement::default()
        .bg(tokens.markdown_code_surface())
        .border_1()
        .border_color(hairline)
        .rounded(radius::WELL)
        .pt(spacing::MD)
        .pr(spacing::XXL + spacing::MD);
    code_block.overflow.x = Some(Overflow::Scroll);

    TextViewStyle::default()
        .with_foreground(ink.into())
        .with_muted_foreground(muted.into())
        .with_link(accent_text.into())
        .with_link_hover(tokens.accent.into())
        .with_selection(tokens.selection.into())
        .with_code_background(tokens.markdown_code_surface().into())
        .with_border(divider.into())
        .with_paragraph_gap(paragraph_gap())
        .with_heading(move |level| match level {
            1 => StyleRefinement::default()
                .text_role(TextRole::Display)
                .semibold()
                .text_color(ink)
                .pb(spacing::SM)
                .border_b_1()
                .border_color(divider),
            2 => StyleRefinement::default()
                .text_role(TextRole::Section)
                .semibold()
                .text_color(accent_text)
                .pt(spacing::SM),
            3 => StyleRefinement::default()
                .text_role(TextRole::Title)
                .semibold()
                .text_color(ink),
            _ => StyleRefinement::default()
                .text_role(TextRole::Prose)
                .semibold()
                .text_color(muted),
        })
        .with_inline_code(HighlightStyle {
            color: Some(tokens.secondary_text.into()),
            background_color: Some(inline_code_bg.into()),
            ..Default::default()
        })
        .with_inline_code_style(inline_code_style)
        .with_list_style(list_style)
        .with_blockquote_style(blockquote_style)
        .with_table(table)
        .with_table_head(table_head)
        .with_table_row_hover(tokens.hover.into())
        .with_code_block(code_block)
        .with_dark(tokens.is_dark())
}

/// Build [`MarkdownExtensions`] with raw HTML disabled, stable parser revision,
/// and all five GitHub Alert `block_surface` callouts.
pub fn extensions<F, E>(render_header: F) -> MarkdownExtensions
where
    F: Fn(MarkdownAlertTone, &Tokens, &mut Window, &mut App) -> E + Send + Sync + 'static,
    E: gpui::IntoElement,
{
    let render_header = std::sync::Arc::new(render_header);
    let mut ext = MarkdownExtensions::default()
        .parser_revision(PARSER_REVISION)
        .raw_html(false);
    for spec in ALERTS {
        let header = render_header.clone();
        let tone = spec.tone;
        ext = ext.block_surface(spec.marker, move |window, cx| {
            let tokens = super::tokens(cx);
            let el = header(tone, &tokens, window, cx);
            alert_surface(tone, &tokens, el)
        });
    }
    ext
}

#[cfg(test)]
mod tests {
    use gpui::{Hsla, Overflow};

    use super::{extensions, paragraph_gap, style, ALERTS, PARSER_REVISION};
    use crate::theme::{
        tokens::{radius, size, Mode, Tokens},
        typography::{TextRole, SEMIBOLD},
    };

    #[test]
    fn heading_hierarchy_uses_emerald_accent_on_h2_and_only_semibold() {
        let tokens = Tokens::dark();
        let tv = style(&tokens, tokens.dialog_ground());

        let h1 = tv.heading(1);
        assert_eq!(h1.text.color, Some(Hsla::from(tokens.ink)));
        assert_eq!(h1.text.font_weight, Some(SEMIBOLD));
        assert_eq!(h1.border_widths.bottom, Some(gpui::px(1.).into()));
        assert_eq!(h1.border_color, Some(Hsla::from(tokens.divider)));
        assert_eq!(
            h1.text.font_size,
            Some(TextRole::Display.scaled_size().into())
        );

        let h2 = tv.heading(2);
        assert_eq!(h2.text.color, Some(Hsla::from(tokens.accent_text)));
        assert_eq!(h2.text.font_weight, Some(SEMIBOLD));
        assert_eq!(
            h2.text.font_size,
            Some(TextRole::Section.scaled_size().into())
        );

        let h3 = tv.heading(3);
        assert_eq!(h3.text.color, Some(Hsla::from(tokens.ink)));
        assert_eq!(h3.text.font_weight, Some(SEMIBOLD));
        assert_eq!(
            h3.text.font_size,
            Some(TextRole::Title.scaled_size().into())
        );

        for level in 4..=6 {
            let h = tv.heading(level);
            assert_eq!(h.text.color, Some(Hsla::from(tokens.muted)));
            assert_eq!(h.text.font_weight, Some(SEMIBOLD));
            assert_eq!(h.text.font_size, Some(TextRole::Prose.scaled_size().into()));
        }
    }

    #[test]
    fn surfaces_inline_code_blockquote_and_tables_follow_design_atlas() {
        for mode in [Mode::Light, Mode::Dark] {
            let tokens = Tokens::for_mode(mode);
            let tv = style(&tokens, tokens.dialog_ground());

            assert_eq!(tv.paragraph_gap(), paragraph_gap());
            assert_eq!(tv.paragraph_gap(), gpui::rems(0.85));
            assert_eq!(tv.list_style().text.color, Some(Hsla::from(tokens.muted)));

            // Table overrides opaque flyout() and enables adaptive horizontal scroll.
            assert_eq!(
                tv.table().background,
                Some(Hsla::from(tokens.markdown_table_surface()).into())
            );
            assert_ne!(
                tv.table().background,
                Some(Hsla::from(tokens.flyout()).into())
            );
            assert_eq!(tv.table().overflow.x, Some(Overflow::Scroll));
            assert_eq!(
                tv.table_head().background,
                Some(Hsla::from(tokens.markdown_table_head_surface()).into())
            );
            assert_eq!(tv.table_head().text.font_weight, Some(SEMIBOLD));
            assert_eq!(tv.table_row_hover(), Some(Hsla::from(tokens.hover)));

            // Inline code uses monospace + lavender pill + border.
            let ic = tv.inline_code_style();
            assert_eq!(ic.text.font_family, Some(TextRole::Code.font().family));
            assert_eq!(ic.text.color, Some(Hsla::from(tokens.secondary_text)));
            assert_eq!(
                ic.background,
                Some(Hsla::from(tokens.markdown_inline_code_surface()).into())
            );
            assert_eq!(
                ic.border_color,
                Some(Hsla::from(tokens.markdown_inline_code_border()))
            );
            assert_eq!(ic.corner_radii.top_left, Some(radius::CHECK.into()));

            // Blockquote carries 3 px emerald bar and translucent wash.
            let bq = tv.blockquote_style();
            assert_eq!(bq.border_widths.left, Some(size::SELECTION_BAR.into()));
            assert_eq!(bq.border_color, Some(Hsla::from(tokens.accent)));
            assert_eq!(
                bq.background,
                Some(Hsla::from(tokens.markdown_blockquote_surface()).into())
            );

            // Code block uses translucent surface and well radius.
            let cb = tv.code_block();
            assert_eq!(
                cb.background,
                Some(Hsla::from(tokens.markdown_code_surface()).into())
            );
            assert_eq!(cb.corner_radii.top_left, Some(radius::WELL.into()));
            assert_eq!(cb.overflow.x, Some(Overflow::Scroll));

            // Non-modal backing ground produces hairlines against card_bg rather than dialog_ground.
            let inline_tv = style(&tokens, tokens.card_bg);
            assert_eq!(
                inline_tv.code_block().border_color,
                Some(Hsla::from(tokens.surface_hairline(tokens.card_bg)))
            );
            assert_eq!(
                inline_tv.table().border_color,
                Some(Hsla::from(tokens.surface_hairline(tokens.card_bg)))
            );
        }
    }

    #[test]
    fn extensions_register_all_five_alerts_with_stable_revision() {
        assert_eq!(PARSER_REVISION, 1);
        let markers: Vec<&str> = ALERTS.iter().map(|spec| spec.marker).collect();
        assert_eq!(markers, ["note", "tip", "warning", "caution", "important"]);
        let _ = extensions(|_, _, _, _| gpui::div());
    }
}
