//! The tables of the usage page in both languages at every text size. Text size
//! and language belong to the whole process, so this is a test program of its
//! own with one test in it.
//!
//! GPUI lays text out at 0.6 em per character in tests, which is too narrow for
//! Chinese and too wide for a date. [`Faces`] has the widths of a real font.
#[path = "usage_page/fixture.rs"]
#[allow(dead_code)]
mod fixture;
mod support;
use fixture::*;
use gpui::{
    px, Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout,
    NoopTextSystem, Pixels, PlatformTextSystem, RenderGlyphParams, Size, TestAppContext,
    TestDispatcher, TextRenderingMode, VisualTestContext,
};
use skillport_core::services::usage::UsageSkillMatchStatus as Match;
use skillport_desktop::{
    i18n::{set_language, Language},
    theme::{
        self,
        typography::{FontPreference, FontScale},
    },
};
use std::{borrow::Cow, sync::Arc};

/// Microsoft YaHei UI, the widest of the faces the interface is set in.
struct Faces;

/// Its two weights, with advances in thousandths of an em.
struct Face {
    lower: [u16; 26],
    upper: [u16; 26],
    digit: u16,
    space: u16,
    hyphen: u16,
    other: u16,
}

#[rustfmt::skip]
const REGULAR: Face = Face {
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
    fn em(&self, c: char) -> f32 {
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

/// A thousand skills, the first ones with the widest figures.
fn data() -> Data {
    let mut data = Data::skills(1000);
    for (row, status) in
        data.skills
            .iter_mut()
            .zip([Match::Matched, Match::Ambiguous, Match::Unmatched])
    {
        row.skill = short_and_long()[1].clone();
        row.count += 1_234_567;
        (row.projects, row.sessions) = (12_345, 12_345);
        row.last_used_ms = 1_766_000_000_000;
        row.match_status = status;
    }
    data
}

const COLUMNS: [&str; 8] = [
    "place",
    "skill",
    "status",
    "projects",
    "sessions",
    "last-used",
    "share",
    "calls",
];

fn area(cx: &mut VisualTestContext, id: &str) -> Option<Bounds<Pixels>> {
    // `debug_bounds` takes only ids that live as long as the program.
    cx.debug_bounds(Box::leak(id.to_owned().into_boxed_str()))
}

#[track_caller]
fn inside(cx: &mut VisualTestContext, inner: &str, outer: &str, at: &str) {
    let [Some(content), Some(room)] = [inner, outer].map(|id| area(cx, id)) else {
        panic!("{at}: no {inner} or no {outer}")
    };
    assert!(
        content.left() >= room.left() - px(0.5)
            && content.right() <= room.right() + px(0.5)
            && content.top() >= room.top()
            && content.bottom() <= room.bottom(),
        "{at}: {inner} {content:?} is cut off by {outer} {room:?}"
    );
}

/// The columns of the ranking. Their titles and `rows` are all in sight and
/// next to each other.
#[track_caller]
fn ranking(cx: &mut VisualTestContext, rows: &[usize], at: &str) -> Vec<&'static str> {
    let mut shown = COLUMNS.to_vec();
    shown.retain(|column| area(cx, &format!("usage-rank-head-{column}")).is_some());
    let lines = rows.iter().map(|row| {
        let cells = format!("usage-rank-cell-{row}");
        let content = format!("usage-rank-content-{row}");
        (format!("usage-rank-line-{row}"), cells, content)
    });
    for (line, cells, content) in lines.clone() {
        for column in &shown {
            inside(
                cx,
                &format!("{content}-{column}"),
                &format!("{cells}-{column}"),
                at,
            );
            inside(cx, &format!("{cells}-{column}"), &line, at);
        }
    }
    for column in shown.iter().filter(|column| **column != "share") {
        let header = format!("usage-rank-head-{column}");
        inside(cx, &format!("{header}-title"), &header, at);
    }
    let header = area(cx, "usage-rank-head-skill").unwrap();
    let mut above = header.bottom();
    for (line, ..) in lines {
        let line = area(cx, &line).unwrap();
        assert!(line.top() >= above, "{at}: {line:?} is covered");
        above = line.bottom();
    }
    // 200 px at 80 % text.
    let name = header.size.width;
    assert!(name >= px(160.), "{at}: {name} is left for the names");
    shown
}

#[test]
fn the_tables_have_room_for_their_text() {
    let cx =
        &mut TestAppContext::build_with_text_system(TestDispatcher::new(0), None, Arc::new(Faces));
    let (_, window) = open(cx, &Usage::new(data()));
    wait(window, "usage-rank-0");
    for percent in [80, 100, 150] {
        let text = FontPreference {
            scale: FontScale::from_percent(percent).unwrap(),
            ..Default::default()
        };
        window.update(|_, cx| theme::set_font_preference(text, cx));
        for language in [Language::En, Language::Zh] {
            set_language(language);
            for width in [760., 1100., 1440., 2048.] {
                resize(window, width, 1000.);
                let at = format!("{language:?} at {percent} % in a window {width} wide");
                let shown = ranking(window, &[0, 1, 2], &at);
                assert!(width < 2048. || shown == COLUMNS, "{at}: only {shown:?}");
            }
            // The widest place is the last one.
            wheel(window, "usage-ranking", px(-100_000.));
            ranking(window, &[998, 999], &format!("{language:?} at {percent} %"));
            wheel(window, "usage-ranking", px(100_000.));
        }
    }
    cx.run_until_parked();
    cx.quit();
}
