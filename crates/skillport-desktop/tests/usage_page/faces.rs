//! GPUI lays text out at 0.6 em per character in tests, which is too narrow for
//! Chinese and too wide for a date. [`Faces`] has the widths of a real font.

use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, NoopTextSystem,
    Pixels, PlatformTextSystem, RenderGlyphParams, Size, TextRenderingMode,
};
use std::borrow::Cow;

/// Microsoft YaHei UI, the widest of the faces the interface is set in.
pub struct Faces;

/// Its two weights, with advances in thousandths of an em.
pub struct Face {
    lower: [u16; 26],
    upper: [u16; 26],
    digit: u16,
    space: u16,
    hyphen: u16,
    other: u16,
}

#[rustfmt::skip]
pub const REGULAR: Face = Face {
    lower: [
        553, 639, 501, 640, 567, 347, 640, 616, 266, 267, 544, 266, 937,
        616, 636, 639, 640, 382, 463, 373, 616, 525, 790, 507, 529, 492,
    ],
    upper: [
        704, 627, 669, 762, 550, 531, 744, 773, 294, 396, 635, 513, 977,
        813, 815, 612, 815, 653, 577, 573, 747, 676, 1018, 645, 604, 620,
    ],
    digit: 586,
    space: 296,
    hyphen: 433,
    other: 241,
};
#[rustfmt::skip]
const BOLD: Face = Face {
    lower: [
        578, 666, 517, 665, 582, 405, 665, 646, 296, 302, 596, 296, 982,
        648, 657, 666, 665, 424, 494, 414, 648, 577, 852, 585, 574, 514,
    ],
    upper: [
        752, 684, 673, 792, 572, 558, 765, 821, 335, 470, 693, 547, 1028,
        848, 818, 657, 818, 698, 602, 625, 776, 715, 1076, 700, 648, 650,
    ],
    digit: 617,
    space: 298,
    hyphen: 437,
    other: 286,
};
const BOLD_ID: FontId = FontId(2);

impl Face {
    pub fn em(&self, c: char) -> f32 {
        let thousandths = match c {
            'a'..='z' => self.lower[c as usize - 'a' as usize],
            'A'..='Z' => self.upper[c as usize - 'A' as usize],
            '0'..='9' => self.digit,
            ' ' => self.space,
            '-' => self.hyphen,
            '\u{2e80}'.. => 1000,
            _ => self.other,
        };
        f32::from(thousandths) / 1000.
    }
}

impl PlatformTextSystem for Faces {
    fn font_id(&self, font: &Font) -> gpui::Result<FontId> {
        Ok(if font.weight.0 >= 600. {
            BOLD_ID
        } else {
            FontId(1)
        })
    }
    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let mut chars = text.chars();
        let mut width = 0.;
        for run in runs {
            let face = if run.font_id == BOLD_ID {
                BOLD
            } else {
                REGULAR
            };
            let mut left = run.len;
            while left > 0 {
                let c = chars.next().unwrap();
                left -= c.len_utf8();
                width += face.em(c);
            }
        }
        LineLayout {
            width: font_size * width,
            runs: vec![],
            ..NoopTextSystem.layout_line(text, font_size, runs)
        }
    }
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        NoopTextSystem.add_fonts(fonts)
    }
    fn all_font_names(&self) -> Vec<String> {
        NoopTextSystem.all_font_names()
    }
    fn font_metrics(&self, font: FontId) -> FontMetrics {
        NoopTextSystem.font_metrics(font)
    }
    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> gpui::Result<Bounds<f32>> {
        NoopTextSystem.typographic_bounds(font, glyph)
    }
    fn advance(&self, font: FontId, glyph: GlyphId) -> gpui::Result<Size<f32>> {
        NoopTextSystem.advance(font, glyph)
    }
    fn glyph_for_char(&self, font: FontId, c: char) -> Option<GlyphId> {
        NoopTextSystem.glyph_for_char(font, c)
    }
    fn glyph_raster_bounds(&self, glyph: &RenderGlyphParams) -> gpui::Result<Bounds<DevicePixels>> {
        NoopTextSystem.glyph_raster_bounds(glyph)
    }
    fn rasterize_glyph(
        &self,
        glyph: &RenderGlyphParams,
        area: Bounds<DevicePixels>,
    ) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        NoopTextSystem.rasterize_glyph(glyph, area)
    }
    fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
        NoopTextSystem.recommended_rendering_mode(font, size)
    }
}
