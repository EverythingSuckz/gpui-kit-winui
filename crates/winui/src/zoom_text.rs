//! Text drawn through a scale. gpui puts its glyphs on whole pixels, so text that
//! is laid out larger each frame jitters. It can transform a one-colour SVG
//! freely though, so a zooming text becomes one: a picture of the bitmaps gpui draws
//! its glyphs with. Those are fitted to the pixels, which outlines aren't, and would
//! show it when they land. Turned text goes the same way.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::{
    App, Bounds, ContentMask, Font, FontId, FontStyle, GlyphId, HighlightStyle, Hsla, Pixels, Point, Rgba, ShapedLine, SharedString, TextAlign, TextLayout,
    TextStyle, TransformationMatrix, UnderlineStyle, Window, WrapBoundary,
    get_gamma_correction_ratios, point, px, size,
};

// room for what reaches out of the text's box, in pixels of the screen
const EDGE: f32 = 4.;

/// A font, as the ways of drawing it look it up.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Face {
    family: SharedString,
    weight: u32,
    style: FontStyle,
}

/// A glyph and where its baseline starts, in pixels of the screen.
struct Placed {
    face: Face,
    id: GlyphId,
    size: f32,
    x: f32,
    y: f32,
}

thread_local! {
    /// The last few texts that zoomed: gpui asks for the data every frame.
    static MADE: RefCell<Vec<(u64, Rc<Picture>)>> = const { RefCell::new(Vec::new()) };
}

/// The glyphs drawn together: how much of each pixel they cover, and that as an SVG.
struct Picture {
    page: Vec<u8>,
    width: usize,
    svg: String,
    /// The last colour it was in, and how bright it is halfway between the pixels.
    halfway: Cell<Option<([f32; 3], [f32; 3])>>,
}

impl Picture {
    /// How bright the text is at a scale, next to how bright it is at rest. gpui
    /// corrects a pixel's cover for the eye after it has blended it with its
    /// neighbours, which makes text on the way look bolder or thinner. By how much
    /// depends on how far between the pixels it lies: measured halfway, across, down
    /// and both, it is known for the rest.
    fn brightness(&self, scale: f32, (dx, dy): (f32, f32), color: Rgba) -> f32 {
        let color = [color.r, color.g, color.b];
        let known = self.halfway.get().filter(|k| k.0 == color).map(|k| k.1);
        let [across, down, both] = known.unwrap_or_else(|| {
            let halfway = self.halfway_brightness(&corrected(color));
            self.halfway.set(Some((color, halfway)));
            halfway
        });
        // 0 on the pixels, 1 halfway, over all the places in a scaled text
        let between = |d: f32, length: usize| {
            const PLACES: usize = 16;
            let pixel = |i: usize| ((i as f32 + 0.5) / PLACES as f32 * length as f32 * scale).floor();
            let places = (0..PLACES).map(|i| ((pixel(i) + 0.5 - d) / scale - 0.5).rem_euclid(1.));
            places.map(|u| 4. * u * (1. - u)).sum::<f32>() / PLACES as f32
        };
        let (u, v) = (between(dx, self.width), between(dy, self.page.len() / self.width));
        let upper = 1. + (across - 1.) * u;
        upper + (down + (both - down) * u - upper) * v
    }

    fn halfway_brightness(&self, seen: &[f32; 256]) -> [f32; 3] {
        let w = self.width;
        let mut sums = [0f32; 4];
        for rows in self.page.chunks_exact(w).zip(self.page.chunks_exact(w).skip(1)) {
            for x in 0..w - 1 {
                let (a, b, c, d) = (rows.0[x] as u32, rows.0[x + 1] as u32, rows.1[x] as u32, rows.1[x + 1] as u32);
                if a + b + c + d == 0 {
                    continue;
                }
                let blended = [a, (a + b) / 2, (a + c) / 2, (a + b + c + d) / 4];
                for (sum, cover) in sums.iter_mut().zip(blended) {
                    *sum += seen[cover as usize];
                }
            }
        }
        let [rest, halfway @ ..] = sums;
        halfway.map(|sum| if rest > 0. { sum / rest } else { 1. })
    }
}

/// What gpui's shaders make of a pixel's cover, for text of a colour.
fn corrected([red, green, blue]: [f32; 3]) -> [f32; 256] {
    let (gamma, contrast) = draw::correction();
    let g = get_gamma_correction_ratios(gamma);
    let brightness = 0.3 * red + 0.59 * green + 0.11 * blue;
    let k = contrast * (4. * (0.75 - brightness)).clamp(0., 1.);
    std::array::from_fn(|i| {
        let a = i as f32 / 255.;
        let a = a * (k + 1.) / (a * k + 1.);
        a + a * (1. - a) * ((g[0] * brightness + g[1]) * a + g[2] * brightness + g[3])
    })
}

/// A scale, and the point that stays.
type Scaling = (f32, Point<Pixels>);

/// Where a text's pixels at rest end up on the screen.
#[derive(Clone, Copy, Debug)]
struct Way {
    matrix: [[f32; 2]; 2],
    shift: [f32; 2],
    turned: bool,
}

impl Way {
    /// Turned to read upwards about a pixel's corner, if one is given, and then scaled.
    fn new(turned_about: Option<(f32, f32)>, (scale, pivot): Scaling, device: f32) -> Self {
        let pivot = (pivot.x.as_f32() * device, pivot.y.as_f32() * device);
        let matrix = match turned_about {
            None => [[scale, 0.], [0., scale]],
            Some(_) => [[0., scale], [-scale, 0.]],
        };
        let (x, y) = turned_about.unwrap_or(pivot);
        let shift = [
            pivot.0 + (x - pivot.0) * scale - matrix[0][0] * x - matrix[0][1] * y,
            pivot.1 + (y - pivot.1) * scale - matrix[1][0] * x - matrix[1][1] * y,
        ];
        Self { matrix, shift, turned: turned_about.is_some() }
    }

    fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let [across, down] = self.matrix;
        (across[0] * x + across[1] * y + self.shift[0], down[0] * x + down[1] * y + self.shift[1])
    }

    fn scale(&self) -> f32 {
        self.matrix[0][0].max(self.matrix[0][1])
    }

    /// The box from one corner to the other, in our pixels, made smaller by `inset` of
    /// the screen's.
    fn bounds(&self, from: (f32, f32), to: (f32, f32), inset: f32, device: f32) -> Bounds<Pixels> {
        let (a, b) = (self.at(from), self.at(to));
        let corner = |x: f32, y: f32| point(px(x / device), px(y / device));
        Bounds::from_corners(
            corner(a.0.min(b.0) + inset, a.1.min(b.1) + inset),
            corner(a.0.max(b.0) - inset, a.1.max(b.1) - inset),
        )
    }

    /// How far past a pixel's edge the picture starts, along it and down it.
    fn offset(&self, origin: (f32, f32)) -> (f32, f32) {
        let (x, y) = self.at(origin);
        let (along, down) = if self.turned { (-y, x) } else { (x, y) };
        (along.rem_euclid(1.), down.rem_euclid(1.))
    }
}

type Highlights = [(Range<usize>, HighlightStyle)];

fn face(font: FontId, window: &Window) -> Option<Face> {
    window.text_system().get_font_for_id(font).map(|f| Face { family: f.family, weight: f.weight.0 as u32, style: f.style })
}

/// Whether a text can zoom and still look the same.
pub(crate) fn can_zoom(layout: &TextLayout, style: &TextStyle, highlights: &Highlights, window: &Window) -> bool {
    let plain = style.strikethrough.is_none()
        && highlights.iter().all(|(_, h)| h.underline.is_none() && h.strikethrough.is_none() && h.background_color.is_none());
    plain
        && layout.line_layouts().iter().flat_map(|l| l.runs()).all(|run| {
            face(run.font_id, window).is_some_and(|face| draw::has(&face)) && !run.glyphs.iter().any(|g| g.is_emoji)
        })
}

/// Rounds as gpui does.
fn half_down(v: f32) -> f32 {
    (v - 0.5).ceil()
}

/// A glyph in the places and sizes of the page at rest.
#[derive(Clone)]
pub(crate) struct Glyph {
    pub(crate) font: FontId,
    pub(crate) id: GlyphId,
    /// Where its baseline starts.
    pub(crate) at: Point<Pixels>,
    pub(crate) size: Pixels,
    pub(crate) color: Hsla,
    pub(crate) emoji: bool,
}

impl Glyph {
    pub(crate) fn paint(&self, window: &mut Window) {
        let painted = match self.emoji {
            true => window.paint_emoji(self.at, self.font, self.id, self.size),
            false => window.paint_glyph(self.at, self.font, self.id, self.size, self.color),
        };
        painted.ok();
    }
}

/// Paints a text that was laid out at rest, scaled about `pivot`.
pub(crate) fn paint(layout: &TextLayout, style: &TextStyle, highlights: &Highlights, zoom: Scaling, window: &mut Window, cx: &App) {
    let bounds = layout.bounds();
    let line_height = layout.line_height();
    let mut glyphs = Vec::new();
    // where each line's underline starts, and how long it is
    let mut under = Vec::new();
    let (mut top, mut before) = (bounds.top(), 0);
    for shaped in layout.line_layouts() {
        let above = (line_height - shaped.ascent() - shaped.descent()) / 2. + shaped.ascent();
        let mut wraps = shaped.wrap_boundaries().iter().peekable();
        let glyph_x = |at: &WrapBoundary| shaped.runs()[at.run_ix].glyphs[at.glyph_ix].position.x;
        let length = |from: Pixels, to: Option<&&WrapBoundary>| to.map_or(shaped.unwrapped_layout.width, |to| glyph_x(to)) - from;
        // how far in a line from one place to another starts
        let indent = |from: Pixels, to: Option<&&WrapBoundary>| {
            let room = bounds.size.width - length(from, to);
            match style.text_align {
                TextAlign::Left => px(0.),
                TextAlign::Center => room / 2.,
                TextAlign::Right => room,
            }
        };
        let mut from = px(0.);
        let mut start = indent(from, wraps.peek());
        // where gpui draws it
        let drop = above + shaped.descent() * 0.618;
        under.push((point(bounds.left() + start, top + drop), length(from, wraps.peek())));
        for (run_ix, run) in shaped.runs().iter().enumerate() {
            for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                let x = glyph.position.x;
                if wraps.peek() == Some(&&WrapBoundary { run_ix, glyph_ix }) {
                    wraps.next();
                    from = x;
                    start = indent(from, wraps.peek());
                    top += line_height;
                    under.push((point(bounds.left() + start, top + drop), length(from, wraps.peek())));
                }
                let index = before + glyph.index;
                let color = highlights.iter().find(|(range, _)| range.contains(&index)).map_or(style.color, |(_, h)| highlighted(style.color, h));
                let at = point(bounds.left() + start + x - from, top + above);
                glyphs.push(Glyph { font: run.font_id, id: glyph.id, at, size: shaped.font_size(), color, emoji: glyph.is_emoji });
            }
        }
        top += line_height;
        // and the line break
        before += shaped.len() + 1;
    }
    if let Some(line) = &style.underline {
        let line = UnderlineStyle { color: line.color.or(Some(style.color)), thickness: line.thickness * zoom.0, ..*line };
        for (at, length) in under {
            window.paint_underline(zoom.1 + (at - zoom.1) * zoom.0, length * zoom.0, &line);
        }
    }
    paint_glyphs(glyphs, bounds, zoom, window, cx);
}

/// The colour gpui gives a highlighted text.
fn highlighted(color: Hsla, highlight: &HighlightStyle) -> Hsla {
    let mut color = highlight.color.map_or(color, |over| color.blend(over));
    if let Some(fade) = highlight.fade_out {
        color.fade_out(fade);
    }
    color
}

/// Whether every glyph of `line` can be drawn turned. `font` is what it was shaped with.
pub(crate) fn can_turn(line: &ShapedLine, font: &Font, window: &Window) -> bool {
    line.runs.iter().all(|run| {
        // gpui keeps to itself which font stands in for one that lacks a character,
        // until it is asked for that font by name
        let known = window.text_system().get_font_for_id(run.font_id).is_some()
            || run.glyphs.iter().any(|glyph| {
                let stands_in = draw::stand_in(&line.text, glyph.index, font);
                stands_in.is_some_and(|font| window.text_system().resolve_font(&font) == run.font_id)
            });
        known && face(run.font_id, window).is_some_and(|face| draw::has(&face))
    })
}

/// Paints a line that reads upwards from `foot`, where its baseline starts.
pub(crate) fn paint_upright(line: &ShapedLine, foot: Point<Pixels>, color: Hsla, zoom: Option<Scaling>, window: &mut Window, cx: &App) {
    let device = window.scale_factor();
    // a quarter turn about a corner of a pixel puts pixels on pixels
    let corner = ((foot.x.as_f32() * device).round(), (foot.y.as_f32() * device).round());
    let foot = point(px(corner.0 / device), px(corner.1 / device));
    let glyphs = line.runs.iter().flat_map(|run| {
        run.glyphs.iter().map(|glyph| Glyph {
            font: run.font_id,
            id: glyph.id,
            at: foot + glyph.position,
            size: line.font_size,
            color,
            emoji: glyph.is_emoji,
        })
    });
    let bounds = Bounds::new(point(foot.x, foot.y - line.ascent), size(line.width, line.ascent + line.descent));
    let way = Way::new(Some(corner), zoom.unwrap_or((1., Point::default())), device);
    paint_way(glyphs.collect(), bounds, way, window, cx);
}

/// Paints the glyphs of a text in `bounds`, scaled about `pivot`.
pub(crate) fn paint_glyphs(glyphs: Vec<Glyph>, bounds: Bounds<Pixels>, zoom: Scaling, window: &mut Window, cx: &App) {
    let way = Way::new(None, zoom, window.scale_factor());
    paint_way(glyphs, bounds, way, window, cx);
}

fn paint_way(glyphs: Vec<Glyph>, bounds: Bounds<Pixels>, way: Way, window: &mut Window, cx: &App) {
    let device = window.scale_factor();
    let (left, top) = (bounds.left().as_f32() * device, bounds.top().as_f32() * device);
    let end = (bounds.right().as_f32() * device, bounds.bottom().as_f32() * device);
    // a pixel or two of a glyph may reach out of its line
    if !way.bounds((left, top), end, -EDGE, device).intersects(&window.content_mask().bounds) {
        return;
    }
    let origin = ((left - EDGE).floor(), (top - EDGE).floor());
    let even = |v: f32| (v / 2.).ceil() * 2.;
    let (width, height) = (even(end.0 + EDGE - origin.0), even(end.1 + EDGE - origin.1));
    let mut faces: Vec<(FontId, Option<Face>)> = Vec::new();
    // the glyphs of each colour
    let mut inks: Vec<(Hsla, Vec<Placed>)> = Vec::new();
    for glyph in glyphs {
        let known = faces.iter().position(|(id, _)| *id == glyph.font).unwrap_or_else(|| {
            faces.push((glyph.font, face(glyph.font, window).filter(draw::has)));
            faces.len() - 1
        });
        // turned, an emoji is its shape in the text's colour
        let Some(face) = faces[known].1.clone().filter(|_| way.turned || !glyph.emoji) else {
            // the nearest gpui can do on its own
            let (x, y) = way.at((glyph.at.x.as_f32() * device, glyph.at.y.as_f32() * device));
            Glyph { at: point(px(x / device), px(y / device)), size: glyph.size * way.scale(), ..glyph }.paint(window);
            continue;
        };
        let ink = inks.iter().position(|(color, _)| *color == glyph.color).unwrap_or_else(|| {
            inks.push((glyph.color, Vec::new()));
            inks.len() - 1
        });
        inks[ink].1.push(Placed {
            face,
            id: glyph.id,
            size: glyph.size.as_f32() * device,
            // the places gpui rounds a glyph to
            x: half_down(glyph.at.x.as_f32() * device * 4.) / 4. - origin.0,
            y: half_down(glyph.at.y.as_f32() * device) - origin.1,
        });
    }
    for (color, glyphs) in inks {
        paint_ink(&glyphs, color, Page { origin, width, height, device }, way, window, cx);
    }
}

/// The picture's box at rest, in pixels of the screen, of which there are `device` to
/// one of ours.
struct Page {
    origin: (f32, f32),
    width: f32,
    height: f32,
    device: f32,
}

fn paint_ink(glyphs: &[Placed], color: Hsla, page: Page, way: Way, window: &mut Window, cx: &App) {
    let Page { origin, width, height, device } = page;
    let mut hasher = DefaultHasher::new();
    (width.to_bits(), height.to_bits()).hash(&mut hasher);
    for g in glyphs {
        (&g.face, g.id, g.size.to_bits(), g.x.to_bits(), g.y.to_bits()).hash(&mut hasher);
    }
    let key = hasher.finish();
    let found = MADE.with_borrow(|all| all.iter().find(|m| m.0 == key).map(|m| m.1.clone()));
    let made = found.unwrap_or_else(|| {
        let made = Rc::new(picture(glyphs, device, (width as usize, height as usize)));
        MADE.with_borrow_mut(|all| {
            // all the texts of two pages
            all.truncate(1023);
            all.insert(0, (key, made.clone()));
        });
        made
    });
    // its last pixels are mixed with the picture next to it in gpui's texture
    let mask = ContentMask { bounds: way.bounds(origin, (origin.0 + width, origin.1 + height), 1., device) };
    // gpui makes an SVG at twice the size it is asked for, so ask for less and let
    // the transform make up for it. It skips one that is out of view before the
    // transform, hence a place in the middle of what is seen of the text.
    let share = 0.5;
    let seen = mask.bounds.intersect(&window.content_mask().bounds).center();
    let from = (
        (seen.x.as_f32() * device - width * share / 2.).round(),
        (seen.y.as_f32() * device - height * share / 2.).round(),
    );
    let place = Bounds::new(point(px(from.0 / device), px(from.1 / device)), size(px(width * share / device), px(height * share / device)));
    let start = way.at((origin.0 - from.0 / share, origin.1 - from.1 / share));
    let transformation =
        TransformationMatrix { rotation_scale: way.matrix.map(|row| row.map(|v| v / share)), translation: [start.0, start.1] };
    let brightness = made.brightness(way.scale(), way.offset(origin), color.into());
    let color = color.opacity((1. / brightness).min(1.));
    let name = format!("winui-zoom-text:{key:x}").into();
    window.with_content_mask(Some(mask), |window| {
        window.paint_svg(place, name, Some(made.svg.as_bytes()), transformation, color, cx).ok();
    });
}

/// What a glyph covers: where it starts from its baseline, how wide it is and how
/// much of each pixel is its.
struct Cover {
    left: i32,
    top: i32,
    width: usize,
    pixels: Vec<u8>,
}

/// A picture of the glyphs, for a screen with `device` pixels to one of ours.
fn picture(glyphs: &[Placed], device: f32, (width, height): (usize, usize)) -> Picture {
    let mut page = vec![0u8; width * height];
    let mut covers = HashMap::new();
    for g in glyphs {
        let quarter = (g.x.fract() * 4.) as u8;
        let cover = covers.entry((&g.face, g.id, g.size.to_bits(), quarter)).or_insert_with(|| draw::cover(&g.face, g.id.0 as u16, g.size, device, quarter as f32 / 4.));
        let Some(cover) = cover else { continue };
        let (left, top) = (g.x.trunc() as i32 + cover.left, g.y as i32 + cover.top);
        for (i, c) in cover.pixels.iter().enumerate() {
            let (x, y) = (left + (i % cover.width) as i32, top + (i / cover.width) as i32);
            if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
                let under = &mut page[y as usize * width + x as usize];
                *under = 255 - ((255 - *under as u32) * (255 - *c as u32) / 255) as u8;
            }
        }
    }
    let pixels: Vec<u8> = page.iter().flat_map(|a| [255, 255, 255, *a]).collect();
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png);
    // writing to memory can't fail
    let _ = image::ImageEncoder::write_image(encoder, &pixels, width as u32, height as u32, image::ExtendedColorType::Rgba8);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><image width="{width}" height="{height}" image-rendering="optimizeSpeed" href="data:image/png;base64,{}"/></svg>"#,
        base64(&png)
    );
    Picture { page, width, svg, halfway: Cell::new(None) }
}

/// A short text cut to its ink, as how much of each pixel it covers.
pub(crate) struct Mask {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// None if the font isn't there.
#[cfg_attr(not(any(windows, target_family = "wasm")), allow(dead_code))]
pub(crate) fn mask(text: &str, family: SharedString, weight: u32, size: f32) -> Option<Mask> {
    let face = Face { family, weight, style: FontStyle::Normal };
    let mut covers = Vec::new();
    let mut x = 0.;
    for (id, advance) in draw::line(&face, text, size)? {
        let cover = draw::cover(&face, id, size, 1., 0.)?;
        if !cover.pixels.is_empty() {
            covers.push((x as i32 + cover.left, cover));
        }
        x += advance;
    }
    let bottom = |cover: &Cover| cover.top + (cover.pixels.len() / cover.width) as i32;
    let left = covers.iter().map(|(x, _)| *x).min()?;
    let top = covers.iter().map(|(_, cover)| cover.top).min()?;
    let width = covers.iter().map(|(x, cover)| x + cover.width as i32).max()? - left;
    let height = covers.iter().map(|(_, cover)| bottom(cover)).max()? - top;
    let (width, height) = (width as usize, height as usize);
    let mut pixels = vec![0u8; width * height];
    for (x, cover) in &covers {
        for (i, c) in cover.pixels.iter().enumerate() {
            let at = ((cover.top - top) as usize + i / cover.width) * width + (x - left) as usize + i % cover.width;
            pixels[at] = pixels[at].max(*c);
        }
    }
    Some(Mask { width, height, pixels })
}

fn base64(data: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for three in data.chunks(3) {
        let bits = three.iter().fold(0u32, |all, b| all << 8 | *b as u32) << (8 * (3 - three.len()));
        for i in 0..4 {
            out.push(if i <= three.len() { DIGITS[(bits >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

#[cfg(windows)]
mod draw {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use gpui_kit::{Font, FontFeatures, FontStyle, FontWeight};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::core::{BOOL, HSTRING, Interface as _, PCWSTR, Result, implement, w};

    use super::{Cover, Face};

    struct Fonts {
        factory: IDWriteFactory5,
        set: IDWriteFontSet,
        /// None: there is no such font.
        faces: HashMap<Face, Option<IDWriteFontFace3>>,
    }

    thread_local! {
        static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
    }

    impl Fonts {
        fn new() -> Result<Self> {
            // SAFETY: plain COM calls, the out pointer is a live local
            unsafe {
                let factory: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
                let mut collection: Option<IDWriteFontCollection1> = None;
                factory.GetSystemFontCollection(false, &mut collection, false)?;
                let set = collection.ok_or_else(windows::core::Error::empty)?.GetFontSet()?;
                Ok(Self { factory, set, faces: HashMap::new() })
            }
        }

        fn face(&mut self, face: &Face) -> Option<IDWriteFontFace3> {
            if let Some(found) = self.faces.get(face) {
                return found.clone();
            }
            let find = || -> Result<Option<IDWriteFontFace3>> {
                let family = HSTRING::from(face.family.as_ref());
                // SAFETY: plain COM calls on a live font set
                unsafe {
                    let fonts =
                        self.set.GetMatchingFonts(&family, DWRITE_FONT_WEIGHT(face.weight as i32), DWRITE_FONT_STRETCH_NORMAL, style(face.style))?;
                    if fonts.GetFontCount() == 0 {
                        return Ok(None);
                    }
                    fonts.GetFontFaceReference(0)?.CreateFontFace().map(Some)
                }
            };
            // a font that is there but didn't open is tried again the next time
            let found = find().ok()?;
            self.faces.insert(face.clone(), found.clone());
            found
        }
    }

    fn style(style: FontStyle) -> DWRITE_FONT_STYLE {
        match style {
            FontStyle::Normal => DWRITE_FONT_STYLE_NORMAL,
            FontStyle::Italic => DWRITE_FONT_STYLE_ITALIC,
            FontStyle::Oblique => DWRITE_FONT_STYLE_OBLIQUE,
        }
    }

    fn with_fonts<R>(f: impl FnOnce(&mut Fonts) -> R) -> Option<R> {
        FONTS.with_borrow_mut(|fonts| {
            if fonts.is_none() {
                *fonts = Fonts::new().ok();
            }
            fonts.as_mut().map(f)
        })
    }

    pub(super) fn has(face: &Face) -> bool {
        with_fonts(|fonts| fonts.face(face).is_some()).unwrap_or(false)
    }

    /// The font Windows takes for the character at `index` of a text in `font`.
    pub(super) fn stand_in(text: &str, index: usize, font: &Font) -> Option<Font> {
        let at = text.get(..index)?.encode_utf16().count() as u32;
        let mut locale = [0u16; 85];
        // SAFETY: the buffer is as long as a locale's name can be
        let length = unsafe { GetUserDefaultLocaleName(&mut locale) };
        let locale = HSTRING::from_wide(&locale[..(length.max(1) - 1) as usize]);
        let text: Vec<u16> = text.encode_utf16().collect();
        let rest = (text.len() as u32).checked_sub(at)?;
        let source: IDWriteTextAnalysisSource = Text { text, locale: locale.clone() }.into();
        with_fonts(|fonts| {
            let (mut mapped, mut found, mut scale) = (0, None, 1.);
            // SAFETY: plain COM calls, the out pointers are live locals
            unsafe {
                let fallback = fonts.factory.GetSystemFontFallback().ok()?;
                fallback
                    .MapCharacters(
                        &source,
                        at,
                        rest,
                        None,
                        &HSTRING::from(font.family.as_ref()),
                        DWRITE_FONT_WEIGHT(font.weight.0 as i32),
                        style(font.style),
                        DWRITE_FONT_STRETCH_NORMAL,
                        &mut mapped,
                        &mut found,
                        &mut scale,
                    )
                    .ok()?;
                let face: IDWriteFontFace3 = found?.CreateFontFace().ok()?.cast().ok()?;
                // named as gpui names it
                Some(Font {
                    family: name(&face.GetFamilyNames().ok()?, &locale).ok()?.into(),
                    features: FontFeatures::default(),
                    fallbacks: None,
                    weight: FontWeight(face.GetWeight().0 as f32),
                    style: match face.GetStyle() {
                        DWRITE_FONT_STYLE_ITALIC => FontStyle::Italic,
                        DWRITE_FONT_STYLE_OBLIQUE => FontStyle::Oblique,
                        _ => FontStyle::Normal,
                    },
                })
            }
        })
        .flatten()
    }

    fn name(names: &IDWriteLocalizedStrings, locale: &HSTRING) -> Result<String> {
        let (mut index, mut exists) = (0, BOOL(0));
        // SAFETY: plain COM calls, the buffer has room for the closing zero
        unsafe {
            names.FindLocaleName(locale, &mut index, &mut exists)?;
            if !exists.as_bool() {
                names.FindLocaleName(w!("en-US"), &mut index, &mut exists)?;
            }
            let index = if exists.as_bool() { index } else { 0 };
            let mut name = vec![0; names.GetStringLength(index)? as usize + 1];
            names.GetString(index, &mut name)?;
            name.pop();
            Ok(String::from_utf16_lossy(&name))
        }
    }

    /// A text for DirectWrite to look at.
    #[implement(IDWriteTextAnalysisSource)]
    struct Text {
        text: Vec<u16>,
        locale: HSTRING,
    }

    impl IDWriteTextAnalysisSource_Impl for Text_Impl {
        fn GetTextAtPosition(&self, at: u32, text: *mut *mut u16, length: *mut u32) -> Result<()> {
            let rest = self.text.get(at as usize..).unwrap_or_default();
            // SAFETY: the caller passes live out pointers and only reads the text
            unsafe {
                *text = if rest.is_empty() { std::ptr::null_mut() } else { rest.as_ptr().cast_mut() };
                *length = rest.len() as u32;
            }
            Ok(())
        }

        fn GetTextBeforePosition(&self, at: u32, text: *mut *mut u16, length: *mut u32) -> Result<()> {
            let before = self.text.get(..at as usize).unwrap_or_default();
            // SAFETY: as above
            unsafe {
                *text = if before.is_empty() { std::ptr::null_mut() } else { before.as_ptr().cast_mut() };
                *length = before.len() as u32;
            }
            Ok(())
        }

        fn GetParagraphReadingDirection(&self) -> DWRITE_READING_DIRECTION {
            DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
        }

        fn GetLocaleName(&self, at: u32, length: *mut u32, name: *mut *mut u16) -> Result<()> {
            // SAFETY: as above
            unsafe {
                *length = (self.text.len() as u32).saturating_sub(at);
                *name = PCWSTR(self.locale.as_ptr()).0.cast_mut();
            }
            Ok(())
        }

        fn GetNumberSubstitution(&self, at: u32, length: *mut u32, substitution: windows::core::OutRef<IDWriteNumberSubstitution>) -> Result<()> {
            // SAFETY: as above
            unsafe { *length = (self.text.len() as u32).saturating_sub(at) };
            substitution.write(None)
        }
    }

    pub(super) fn cover(face: &Face, id: u16, size: f32, _: f32, x: f32) -> Option<Cover> {
        with_fonts(|fonts| {
            let face = fonts.face(face)?;
            let (area, pixels) = analyse(&fonts.factory, &face, id, size, x).ok()?;
            Some(Cover { left: area.left, top: area.top, width: (area.right - area.left).max(1) as usize, pixels })
        })
        .flatten()
    }

    /// The glyphs of a text and how far each moves the pen.
    pub(super) fn line(face: &Face, text: &str, size: f32) -> Option<Vec<(u16, f32)>> {
        with_fonts(|fonts| {
            let face = fonts.face(face)?;
            let points: Vec<u32> = text.chars().map(|c| c as u32).collect();
            let mut ids = vec![0u16; points.len()];
            let mut metrics = vec![DWRITE_GLYPH_METRICS::default(); points.len()];
            let mut font = DWRITE_FONT_METRICS::default();
            // SAFETY: the buffers hold as many entries as the calls are told
            unsafe {
                face.GetGlyphIndices(points.as_ptr(), points.len() as u32, ids.as_mut_ptr()).ok()?;
                face.GetDesignGlyphMetrics(ids.as_ptr(), ids.len() as u32, metrics.as_mut_ptr(), false).ok()?;
                (*face).GetMetrics(&mut font as *mut _ as *mut _);
            }
            let scale = size / font.designUnitsPerEm as f32;
            Some(ids.into_iter().zip(metrics).map(|(id, m)| (id, m.advanceWidth as f32 * scale)).collect())
        })
        .flatten()
    }

    /// The gamma and contrast gpui corrects text with.
    pub(super) fn correction() -> (f32, f32) {
        with_fonts(|fonts| {
            // SAFETY: plain COM calls on a live factory
            unsafe {
                let params: IDWriteRenderingParams1 = fonts.factory.CreateRenderingParams().ok()?.cast().ok()?;
                Some((params.GetGamma(), params.GetGrayscaleEnhancedContrast()))
            }
        })
        .flatten()
        .unwrap_or((1.8, 1.))
    }

    /// As gpui's text system makes it.
    fn analyse(factory: &IDWriteFactory5, face: &IDWriteFontFace3, id: u16, size: f32, x: f32) -> Result<(RECT, Vec<u8>)> {
        let mut mode = DWRITE_RENDERING_MODE1::default();
        let mut fit = DWRITE_GRID_FIT_MODE::default();
        let (advance, offset) = (0f32, DWRITE_GLYPH_OFFSET::default());
        // SAFETY: the run borrows locals that outlive the call, and its face is
        // released again below
        unsafe {
            face.GetRecommendedRenderingMode(
                size,
                96.,
                96.,
                None,
                false,
                DWRITE_OUTLINE_THRESHOLD_ANTIALIASED,
                DWRITE_MEASURING_MODE_NATURAL,
                None,
                &mut mode,
                &mut fit,
            )?;
            if mode == DWRITE_RENDERING_MODE1_OUTLINE {
                mode = DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC;
            }
            let mut run = DWRITE_GLYPH_RUN {
                fontFace: std::mem::ManuallyDrop::new(Some(face.cast()?)),
                fontEmSize: size,
                glyphCount: 1,
                glyphIndices: &id,
                glyphAdvances: &advance,
                glyphOffsets: &offset,
                isSideways: false.into(),
                bidiLevel: 0,
            };
            let analysis = factory.CreateGlyphRunAnalysis(
                &run,
                None,
                mode,
                DWRITE_MEASURING_MODE_NATURAL,
                fit,
                DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                x,
                0.,
            );
            std::mem::ManuallyDrop::drop(&mut run.fontFace);
            let analysis = analysis?;
            let area = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
            let mut covered = vec![0; ((area.right - area.left).max(0) * (area.bottom - area.top).max(0)) as usize];
            if !covered.is_empty() {
                analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &area, &mut covered)?;
            }
            Ok((area, covered))
        }
    }
}

#[cfg(target_family = "wasm")]
mod draw {
    use std::cell::RefCell;

    use gpui_kit::{Font, FontStyle};
    use swash::scale::{Render, ScaleContext, Source, StrikeWith};
    use swash::zeno::{Format, Vector};

    use super::{Cover, Face};
    use crate::web::{ICON_FAMILY, ICONS, TEXT, TEXT_FAMILY};

    thread_local! {
        static CONTEXT: RefCell<ScaleContext> = RefCell::new(ScaleContext::new());
    }

    fn font(face: &Face) -> Option<&'static [u8]> {
        if face.family == ICON_FAMILY {
            return Some(ICONS);
        }
        let ours = face.family == TEXT_FAMILY && face.style == FontStyle::Normal;
        TEXT.iter().find(|(weight, _)| ours && *weight == face.weight).map(|(_, font)| *font)
    }

    pub(super) fn has(face: &Face) -> bool {
        font(face).is_some()
    }

    pub(super) fn stand_in(_: &str, _: usize, _: &Font) -> Option<Font> {
        None
    }

    /// The glyphs of a text and how far each moves the pen.
    pub(super) fn line(face: &Face, text: &str, size: f32) -> Option<Vec<(u16, f32)>> {
        let font = swash::FontRef::from_index(font(face)?, 0)?;
        let widths = font.glyph_metrics(&[]).scale(size);
        let ids = text.chars().map(|c| font.charmap().map(c));
        Some(ids.map(|id| (id, widths.advance_width(id))).collect())
    }

    /// The gamma and contrast gpui corrects text with.
    pub(super) fn correction() -> (f32, f32) {
        (1.8, 1.)
    }

    /// As gpui's text system makes it.
    pub(super) fn cover(face: &Face, id: u16, size: f32, device: f32, x: f32) -> Option<Cover> {
        let font = swash::FontRef::from_index(font(face)?, 0)?;
        CONTEXT.with_borrow_mut(|context| {
            let mut scaler = context.builder(font).size(size).hint(true).build();
            let image = Render::new(&[Source::Bitmap(StrikeWith::ExactSize), Source::Outline])
                .format(Format::Alpha)
                .offset(Vector::new(x / device, 0.))
                .render(&mut scaler, id)?;
            let place = image.placement;
            Some(Cover { left: place.left, top: -place.top, width: place.width.max(1) as usize, pixels: image.data })
        })
    }
}

/// The controls are for Windows and the web: elsewhere text keeps its size.
#[cfg(not(any(windows, target_family = "wasm")))]
mod draw {
    use gpui_kit::Font;

    use super::{Cover, Face};

    pub(super) fn has(_: &Face) -> bool {
        false
    }

    pub(super) fn stand_in(_: &str, _: usize, _: &Font) -> Option<Font> {
        None
    }

    pub(super) fn correction() -> (f32, f32) {
        (1., 0.)
    }

    pub(super) fn cover(_: &Face, _: u16, _: f32, _: f32, _: f32) -> Option<Cover> {
        None
    }

    pub(super) fn line(_: &Face, _: &str, _: f32) -> Option<Vec<(u16, f32)>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads() {
        assert_eq!([b"Man".as_slice(), b"Ma", b"M"].map(base64), ["TWFu", "TWE=", "TQ=="]);
    }

    #[test]
    fn a_quarter_turn_puts_pixels_on_pixels() {
        let way = Way::new(Some((100., 200.)), (1., Point::default()), 1.25);
        // the baseline's start stays, what follows it goes up, what is above it left
        assert_eq!([(100., 200.), (107., 200.), (100., 190.)].map(|p| way.at(p)), [(100., 200.), (100., 193.), (90., 200.)]);
        assert_eq!(way.offset((96., 180.)), (0., 0.));
        // and a zoom scales what was turned
        let zoomed = Way::new(Some((100., 200.)), (0.5, point(px(80.), px(160.))), 1.);
        assert_eq!([(100., 200.), (107., 200.)].map(|p| zoomed.at(p)), [(90., 180.), (90., 176.5)]);
        assert_eq!(zoomed.offset((107., 200.)), (0.5, 0.));
    }

    #[cfg(windows)]
    #[test]
    fn stand_ins_are_found_by_name() {
        let text = gpui_kit::platform::current_platform(false).text_system();
        let mut app = gpui_kit::TestApp::with_text_system(text);
        let mut window = app.open_window(|_, _| gpui_kit::Empty);
        window.update(|_, window, _| {
            let turns = |text: &'static str, family: &'static str| {
                let font = gpui_kit::font(family);
                let run = gpui_kit::TextRun { len: text.len(), font: font.clone(), color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
                can_turn(&window.text_system().shape_line(text.into(), px(11.), &[run], None), &font, window)
            };
            for text in ["Profit", "利益 (円)", "利润", "이익", "Прибыль", "ربح العام", "लाभ", "Profit 🎉", ""] {
                assert!(turns(text, "Segoe UI"), "{text}");
            }
            // one the app brings itself isn't known to Windows
            let icons = include_bytes!("../assets/web/winui-icons.ttf");
            window.text_system().add_fonts(vec![icons.as_slice().into()]).unwrap();
            assert!(!turns("\u{e700}", "gpui-kit-winui Icons"));
        });
    }

    #[test]
    fn a_text_is_as_bright_at_rest() {
        let page = (0..400).map(|i| if i % 20 % 4 == 2 && (40..360).contains(&i) { 255 } else { 0 }).collect();
        let text = Picture { page, width: 20, svg: String::new(), halfway: Cell::new(None) };
        let white = gpui_kit::rgb(0xffffff);
        assert!((text.brightness(1., (0., 0.), white) - 1.).abs() < 0.01);
        // white text gains while its edges lie between pixels
        assert!(text.brightness(1., (0., 0.5), white) > 1.);
    }

    #[cfg(windows)]
    #[test]
    fn windows_draws_the_glyphs() {
        let face = Face { family: "Segoe UI".into(), weight: 400, style: FontStyle::Normal };
        assert!(draw::has(&face));
        assert!(!draw::has(&Face { family: "No Such Font".into(), ..face.clone() }));
        // some letter of Segoe UI: it stands on its baseline, above it
        let cover = draw::cover(&face, 40, 20., 1., 0.25).expect("a glyph");
        assert!(cover.top < 0 && cover.pixels.iter().any(|p| *p > 200));
    }
}
