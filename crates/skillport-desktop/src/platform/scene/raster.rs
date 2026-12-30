//! Resolve only the requested paint ranges. The worker receives small value
//! types and asset references, never GPUI entities or the rest of the scene.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AtlasTile, Bounds, Hsla, PathCurve, PathPaint, PathTile, PlatformTextSystem, PrimitiveBatch,
    Quad, RenderGlyphParams, RenderImage, Rgba, ScaledPixels, Scene,
};
use image::{imageops, Frame as ImageFrame, RgbaImage};

use super::atlas::{Atlas, Ink};
use super::{marker, Request};
use crate::theme::tokens::{
    Tint, DARK_GLASS_BASE_ALPHA, DARK_GLASS_CEILING, LIGHT_GLASS_BASE_ALPHA, LIGHT_GLASS_FLOOR,
};
use crate::ui::GlassFailure::{self, *};

/// Mild chroma boost preserving hue inside the polarity-safe glass clamp.
pub(crate) const GLASS_VIBRANCY: f32 = 1.30;

type Rect = Bounds<ScaledPixels>;

enum Draw {
    Quad(Quad),
    Solid(Rect, Hsla),
    Sprite(Rect, Rect, Option<Hsla>, f32, usize),
    Path(std::ops::Range<usize>),
}

pub(crate) struct Frame {
    bounds: Rect,
    scale: f32,
    draws: Vec<Draw>,
    sprites: Vec<(AtlasTile, Ink)>,
    text: Arc<dyn PlatformTextSystem>,
    paints: Vec<PathPaint>,
    curves: Vec<PathCurve>,
    tiles: Vec<PathTile>,
}

impl Frame {
    pub(super) fn from_scene(
        scene: &Scene,
        request: &Request,
        atlas: &Atlas,
        text: Arc<dyn PlatformTextSystem>,
    ) -> Result<Self, GlassFailure> {
        let mut frame = Self {
            bounds: request.bounds.scale(request.scale),
            scale: request.scale,
            draws: Vec::new(),
            sprites: Vec::new(),
            text,
            paints: Vec::new(),
            curves: Vec::new(),
            tiles: Vec::new(),
        };
        let mut sprites = HashMap::new();
        let mut sprite =
            |frame: &mut Self, tile: AtlasTile, rect: Rect, clip: Rect, color, opacity| {
                if !rect.intersect(&clip).intersects(&frame.bounds) {
                    return Ok(());
                }
                let key = (tile.texture_id, tile.tile_id.0);
                let index = if let Some(index) = sprites.get(&key) {
                    *index
                } else {
                    let index = frame.sprites.len();
                    frame
                        .sprites
                        .push((tile, atlas.ink(&tile).ok_or(MissingAsset)?));
                    sprites.insert(key, index);
                    index
                };
                frame
                    .draws
                    .push(Draw::Sprite(rect, clip, color, opacity, index));
                Ok(())
            };
        let mut next = 0;
        let mut start = 0;
        for batch in scene.batches() {
            match batch {
                PrimitiveBatch::Quads(range) => {
                    for quad in &scene.quads[range] {
                        if quad.border_color == marker(request.generation, next)
                            && quad.border_widths == Default::default()
                            && quad
                                .background
                                .as_solid()
                                .is_some_and(|c| c.a == f32::EPSILON)
                        {
                            let visible = quad.bounds.intersect(&quad.content_mask.bounds);
                            let target = frame.bounds;
                            if (visible.left().0 - target.left().0).abs() > 1.
                                || (visible.top().0 - target.top().0).abs() > 1.
                                || (visible.right().0 - target.right().0).abs() > 1.
                                || (visible.bottom().0 - target.bottom().0).abs() > 1.
                            {
                                return Err(UncleanSource);
                            }
                            if next % 2 == 0 {
                                start = frame.draws.len();
                            } else if frame.draws.len() == start {
                                return Err(UncleanSource);
                            }
                            next += 1;
                            if next == 2 * request.expected {
                                return Ok(frame);
                            }
                        } else if next % 2 == 1 {
                            frame.draws.push(Draw::Quad(*quad));
                        }
                    }
                }
                _ if next % 2 == 0 => continue,
                PrimitiveBatch::MonochromeSprites { range, .. } => {
                    for s in &scene.monochrome_sprites[range] {
                        sprite(
                            &mut frame,
                            s.tile,
                            s.bounds,
                            s.content_mask.bounds,
                            Some(s.color),
                            1.,
                        )?;
                    }
                }
                PrimitiveBatch::PolychromeSprites { range, .. } => {
                    for s in &scene.polychrome_sprites[range] {
                        sprite(
                            &mut frame,
                            s.tile,
                            s.bounds,
                            s.content_mask.bounds,
                            None,
                            s.opacity,
                        )?;
                    }
                }
                PrimitiveBatch::Underlines(range) => {
                    for u in &scene.underlines[range] {
                        frame.draws.push(Draw::Solid(
                            u.bounds.intersect(&u.content_mask.bounds),
                            u.color,
                        ));
                    }
                }
                PrimitiveBatch::Paths(range) => {
                    let first = frame.tiles.len();
                    for path in &scene.paths[range] {
                        path.append_to(&mut frame.paints, &mut frame.curves, &mut frame.tiles);
                    }
                    frame.draws.push(Draw::Path(first..frame.tiles.len()));
                }
                // Ignore the inset focus decoration. GPUI does not use LCD
                // subpixels on a transparent window or native views on Windows.
                PrimitiveBatch::Shadows(_) => {}
                _ => return Err(UncleanSource),
            }
        }
        Err(UncleanSource)
    }

    pub(crate) fn render(
        self,
        base: Tint,
        deadline: Instant,
    ) -> Result<Arc<RenderImage>, GlassFailure> {
        let [br, bg, bb] = base.channels();
        let is_dark = (u32::from(br) + u32::from(bg) + u32::from(bb)) < 3 * 128;
        let mut pixels = Canvas::new(self.bounds, self.scale, base, is_dark)?;
        let mut textures = Vec::with_capacity(self.sprites.len());
        for (tile, ink) in self.sprites {
            if Instant::now() >= deadline {
                return Err(TimedOut);
            }
            let (width, height, data) = match ink {
                Ink::Glyph(params) => rasterize(self.text.as_ref(), &params)?,
                Ink::Asset(bytes) => (tile.bounds.size.width.0, tile.bounds.size.height.0, bytes),
            };
            if width <= 0 || height <= 0 || data.len() % (width as usize * height as usize) != 0 {
                return Err(MissingAsset);
            }
            textures.push((width as usize, height as usize, data));
        }
        for draw in self.draws {
            if Instant::now() >= deadline {
                return Err(TimedOut);
            }
            match draw {
                Draw::Quad(q) => pixels.quad(q)?,
                Draw::Solid(rect, color) => pixels.fill(rect, color),
                Draw::Sprite(rect, clip, color, opacity, index) => {
                    let (w, h, bytes) = &textures[index];
                    let channels = if color.is_some() { 1 } else { 4 };
                    if bytes.len() != w * h * channels {
                        return Err(MissingAsset);
                    }
                    let tint = color.map(bgra);
                    pixels.paint(rect.intersect(&clip), |x, y| {
                        let u = ((x - rect.left().0) / rect.size.width.0 * *w as f32) as usize;
                        let v = ((y - rect.top().0) / rect.size.height.0 * *h as f32) as usize;
                        let i = v.min(h - 1) * w + u.min(w - 1);
                        if let Some(mut c) = tint {
                            c[3] *= f32::from(bytes[i]) / 255.;
                            c
                        } else {
                            let i = 4 * i;
                            [
                                bytes[i] as f32,
                                bytes[i + 1] as f32,
                                bytes[i + 2] as f32,
                                opacity * f32::from(bytes[i + 3]) / 255.,
                            ]
                        }
                    });
                }
                Draw::Path(range) => {
                    for tile in &self.tiles[range] {
                        let paint = &self.paints[tile.paint as usize];
                        let color = bgra(paint.color.as_solid().ok_or(UncleanSource)?);
                        let rect = Bounds::from_corners(
                            tile.top_left.map(ScaledPixels),
                            tile.bottom_right.map(ScaledPixels),
                        );
                        let start = tile.curve_start as usize;
                        let curves = &self.curves[start..start + tile.curve_count as usize];
                        pixels.paint(rect.intersect(&paint.content_mask.bounds), |x, y| {
                            if inside(tile, curves, x, y, paint.even_odd.as_bool()) {
                                color
                            } else {
                                [0.; 4]
                            }
                        });
                    }
                }
            }
        }
        if pixels
            .pixels
            .iter()
            .all(|p| p[0] < 0.5 && p[1] < 0.5 && p[2] < 0.5)
        {
            return Err(BlackFrame);
        }
        let mut pm_image = RgbaImage::new(pixels.width, pixels.height);
        for (dst, src) in pm_image.pixels_mut().zip(&pixels.pixels) {
            *dst = image::Rgba([
                src[0].clamp(0., 255.).round() as u8,
                src[1].clamp(0., 255.).round() as u8,
                src[2].clamp(0., 255.).round() as u8,
                (src[3] * 255.).clamp(0., 255.).round() as u8,
            ]);
        }
        // Blur in premultiplied BGRA so transparent regions preserve Mica tint
        // without dark fringes, then convert back to straight alpha for GPUI.
        let mut result = imageops::blur(&pm_image, 12. * self.scale / pixels.step);
        let (floor, ceiling) = if is_dark {
            (0., f32::from(DARK_GLASS_CEILING))
        } else {
            (f32::from(LIGHT_GLASS_FLOOR), 255.)
        };
        for p in result.pixels_mut() {
            let pa = p[3];
            let a = (f32::from(pa) / 255.).max(1. / 255.);
            let b = (f32::from(p[0]) / a).clamp(0., 255.);
            let g = (f32::from(p[1]) / a).clamp(0., 255.);
            let r = (f32::from(p[2]) / a).clamp(0., 255.);
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let b = (y + (b - y) * GLASS_VIBRANCY).clamp(floor, ceiling).round() as u8;
            let g = (y + (g - y) * GLASS_VIBRANCY).clamp(floor, ceiling).round() as u8;
            let r = (y + (r - y) * GLASS_VIBRANCY).clamp(floor, ceiling).round() as u8;
            *p = image::Rgba([b, g, r, pa]);
        }
        if Instant::now() >= deadline {
            return Err(TimedOut);
        }
        Ok(Arc::new(RenderImage::new(vec![ImageFrame::new(result)])))
    }
}

fn rasterize(
    text: &dyn PlatformTextSystem,
    params: &RenderGlyphParams,
) -> Result<(i32, i32, Arc<[u8]>), GlassFailure> {
    let bounds = text.glyph_raster_bounds(params).map_err(|_| MissingAsset)?;
    let (size, bytes) = text
        .rasterize_glyph(params, bounds)
        .map_err(|_| MissingAsset)?;
    Ok((size.width.0, size.height.0, bytes.into()))
}

// Low-resolution scan conversion of GPUI's monotone quadratic path tiles.
fn inside(tile: &PathTile, curves: &[PathCurve], x: f32, y: f32, odd: bool) -> bool {
    let mut winding = tile.backdrop;
    for curve in curves {
        for (p, sign) in [(curve.p0, 1), (curve.p1, -1)] {
            if p.x <= tile.reference.x {
                winding += sign
                    * curve.sign as i32
                    * (i32::from(p.y <= tile.reference.y) - i32::from(p.y <= y));
            }
        }
        if curve.p0.y <= y && y < curve.p1.y {
            let mut lo = 0.;
            let mut hi = 1.;
            for _ in 0..8 {
                let t = (hi + lo) / 2.;
                if (curve.a.y * t + curve.b.y) * t + curve.p0.y < y {
                    lo = t
                } else {
                    hi = t
                }
            }
            if (curve.a.x * lo + curve.b.x) * lo + curve.p0.x <= x {
                winding += curve.sign as i32;
            }
        }
    }
    if odd {
        winding % 2 != 0
    } else {
        winding != 0
    }
}

fn bgra(color: Hsla) -> [f32; 4] {
    let c = Rgba::from(color);
    [c.b * 255., c.g * 255., c.r * 255., c.a]
}

struct Canvas {
    bounds: Rect,
    step: f32,
    width: u32,
    height: u32,
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(bounds: Rect, scale: f32, base: Tint, is_dark: bool) -> Result<Self, GlassFailure> {
        let step = 3. * scale;
        let width = (bounds.size.width.0 / step).ceil() as u32;
        let height = (bounds.size.height.0 / step).ceil() as u32;
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 2_000_000 {
            return Err(InvalidSize);
        }
        let [r, g, b] = base.channels();
        let base_alpha = if is_dark {
            DARK_GLASS_BASE_ALPHA
        } else {
            LIGHT_GLASS_BASE_ALPHA
        };
        let seed = [
            f32::from(b) * base_alpha,
            f32::from(g) * base_alpha,
            f32::from(r) * base_alpha,
            base_alpha,
        ];
        Ok(Self {
            bounds,
            step,
            width,
            height,
            pixels: vec![seed; width as usize * height as usize],
        })
    }

    fn fill(&mut self, rect: Rect, color: Hsla) {
        let color = bgra(color);
        self.paint(rect, |_, _| color);
    }

    fn quad(&mut self, q: Quad) -> Result<(), GlassFailure> {
        let bounds = q.bounds;
        let visible = bounds.intersect(&q.content_mask.bounds);
        let fill = q.background.as_solid().ok_or(UncleanSource)?;
        if !fill.is_transparent() {
            self.fill(visible, fill);
        }
        let widths = q.border_widths;
        if !q.border_color.is_transparent() && widths != Default::default() {
            let mut inner = bounds;
            inner.origin.x += widths.left;
            inner.origin.y += widths.top;
            inner.size.width -= widths.left + widths.right;
            inner.size.height -= widths.top + widths.bottom;
            let color = bgra(q.border_color);
            self.paint(visible, |x, y| {
                if inner.contains(&gpui::point(ScaledPixels(x), ScaledPixels(y))) {
                    [0.; 4]
                } else {
                    color
                }
            });
        }
        Ok(())
    }

    fn paint(&mut self, rect: Rect, sample: impl Fn(f32, f32) -> [f32; 4]) {
        let visible = rect.intersect(&self.bounds);
        if visible.is_empty() {
            return;
        }
        let x0 = (visible.left().0 - self.bounds.left().0) / self.step;
        let y0 = (visible.top().0 - self.bounds.top().0) / self.step;
        let x1 = (visible.right().0 - self.bounds.left().0) / self.step;
        let y1 = (visible.bottom().0 - self.bounds.top().0) / self.step;
        for y in y0 as u32..(y1.ceil() as u32).min(self.height) {
            let top = y0.max(y as f32);
            let bottom = y1.min(y as f32 + 1.);
            let cy = self.bounds.top().0 + (top + bottom) * self.step * 0.5;
            let row = y as usize * self.width as usize;
            for x in x0 as u32..(x1.ceil() as u32).min(self.width) {
                let left = x0.max(x as f32);
                let right = x1.min(x as f32 + 1.);
                let cx = self.bounds.left().0 + (left + right) * self.step * 0.5;
                let src = sample(cx, cy);
                let alpha = (src[3] * (right - left) * (bottom - top)).clamp(0., 1.);
                if alpha <= 0. {
                    continue;
                }
                let inv = 1. - alpha;
                let dst = &mut self.pixels[row + x as usize];
                for i in 0..3 {
                    dst[i] = src[i] * alpha + dst[i] * inv;
                }
                dst[3] = alpha + dst[3] * inv;
            }
        }
    }
}
