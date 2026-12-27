//! The acrylic of the home page's link cards. gpui can't blur what is behind an
//! element, but behind these there is only the header: this makes a blurred,
//! tinted copy of it, and each card shows its own part. A photo's caption strip
//! works the same way.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gpui_kit::{Bounds, Hsla, Pixels, RenderImage, Rgba};

type Rgb = [f32; 3];

/// What the header draws, in its own coordinates: 400 high, as wide as the page.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Header {
    pub width: f32,
    /// The gradient behind the photo.
    pub backdrop: (Hsla, Hsla),
    pub photo_opacity: f32,
    /// The page's colour, which the photo fades into.
    pub page: Hsla,
    pub dark: bool,
}

/// The header's place on screen and its acrylic, once they are known.
pub(crate) type Under = Rc<RefCell<Option<(Bounds<Pixels>, Arc<RenderImage>)>>>;

pub(crate) const HEIGHT: f32 = 400.;
/// The photo's box: 500 high, 100 of it above the header.
const PHOTO: (f32, f32) = (-100., 500.);
/// Where the fade into the page starts and ends.
pub(crate) const FADE: (f32, f32) = (300., 340.);

/// The blur is worked out on cells this large, and drawn at twice the detail.
const CELL: f32 = 4.;
/// AcrylicBrush's blur, in pixels.
const BLUR: f32 = 30.;

/// The photo a quarter as large, plenty for something that gets blurred.
struct Photo {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

fn shrink(photo: &RenderImage) -> Photo {
    const BY: usize = 4;
    let size = photo.size(0);
    let source = photo.as_bytes(0).unwrap_or_default();
    let across = size.width.0 as usize;
    let (width, height) = (across / BY, size.height.0 as usize / BY);
    let pixel = |i: usize| {
        let (x, y) = (i % width * BY, i / width * BY);
        let mut sum = [0.; 4];
        for at in (0..BY * BY).map(|n| ((y + n / BY) * across + x + n % BY) * 4) {
            // straight BGRA in, premultiplied RGBA out
            let alpha = source[at + 3] as f32 / 255.;
            for (channel, from) in [(0, 2), (1, 1), (2, 0)] {
                sum[channel] += source[at + from] as f32 / 255. * alpha;
            }
            sum[3] += alpha;
        }
        sum.map(|v| v / (BY * BY) as f32)
    };
    Photo { width, height, pixels: (0..width * height).map(pixel).collect() }
}

fn rgb(color: Hsla) -> Rgb {
    let Rgba { r, g, b, .. } = color.into();
    [r, g, b]
}

fn mix(from: Rgb, to: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t)
}

/// The header's colour at a point.
fn header_at(photo: &Photo, header: &Header, x: f32, y: f32) -> Rgb {
    let base = mix(rgb(header.backdrop.0), rgb(header.backdrop.1), y / HEIGHT);
    let (w, h) = (photo.width as f32, photo.height as f32);
    // UniformToFill
    let scale = (header.width / w).max(PHOTO.1 / h);
    let across = (x - header.width / 2.) / scale + w / 2.;
    let down = (y - PHOTO.0 - PHOTO.1 / 2.) / scale + h / 2.;
    let column = (across.max(0.) as usize).min(photo.width - 1);
    let row = (down.max(0.) as usize).min(photo.height - 1);
    let [r, g, b, a] = photo.pixels[row * photo.width + column].map(|v| v * header.photo_opacity);
    let shown = [r + base[0] * (1. - a), g + base[1] * (1. - a), b + base[2] * (1. - a)];
    mix(shown, rgb(header.page), ((y - FADE.0) / (FADE.1 - FADE.0)).clamp(0., 1.))
}

/// Three box blurs, which are as good as a gaussian one.
fn blur(pixels: &mut [Rgb], width: usize, height: usize) {
    let sigma = BLUR / CELL;
    let reach = ((sigma * sigma * 4. + 1.).sqrt() / 2. - 0.5).round() as isize;
    let mut line = Vec::new();
    for (lines, length, step, next) in [(height, width, 1, width), (width, height, width, 1)] {
        for start in (0..lines).map(|n| n * next) {
            for _ in 0..3 {
                line.clear();
                line.extend((0..length).map(|i| pixels[start + i * step]));
                let at = |i: isize| line[i.clamp(0, length as isize - 1) as usize];
                let mut sum = [0.; 3];
                for i in -reach..=reach {
                    sum = std::array::from_fn(|c| sum[c] + at(i)[c]);
                }
                for i in 0..length as isize {
                    pixels[start + i as usize * step] = sum.map(|v| v / (reach * 2 + 1) as f32);
                    sum = std::array::from_fn(|c| sum[c] + at(i + reach + 1)[c] - at(i - reach)[c]);
                }
            }
        }
    }
}

fn luminosity(c: Rgb) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// The colour with another luminosity, as Direct2D's blend modes have it.
fn with_luminosity(c: Rgb, to: f32) -> Rgb {
    let from = luminosity(c);
    let moved = c.map(|v| v + to - from);
    let (low, high) = (moved.iter().copied().fold(f32::MAX, f32::min), moved.iter().copied().fold(f32::MIN, f32::max));
    let mut fit = 1f32;
    if low < 0. {
        fit = fit.min(to / (to - low));
    }
    if high > 1. {
        fit = fit.min((1. - to) / (high - to));
    }
    moved.map(|v| to + (v - to) * fit)
}

/// An AcrylicBrush's grey tint, TintOpacity and TintLuminosityOpacity.
type Tint = (f32, f32, f32);

/// AcrylicBackgroundFillColorDefaultBrush.
fn default_brush(dark: bool) -> Tint {
    if dark { (44. / 255., 0.15, 0.96) } else { (252. / 255., 0., 0.85) }
}

/// AcrylicBackgroundFillColorBaseBrush.
fn base_brush(dark: bool) -> Tint {
    if dark { (32. / 255., 0.5, 0.96) } else { (243. / 255., 0., 0.9) }
}

/// The brush over a blurred colour.
fn acrylic(behind: Rgb, (tint, tint_opacity, luminosity_opacity): Tint) -> Rgb {
    let lit = mix(behind, with_luminosity(behind, tint), luminosity_opacity);
    mix(lit, [luminosity(lit); 3], tint_opacity)
}

/// The header under acrylic. Draw it over the header's bounds.
pub(crate) fn render(photo: &RenderImage, header: &Header) -> Option<Arc<RenderImage>> {
    static PHOTO: OnceLock<Photo> = OnceLock::new();
    let photo = PHOTO.get_or_init(|| shrink(photo));
    let (width, height) = ((header.width / CELL).ceil() as usize, (HEIGHT / CELL) as usize);
    if photo.pixels.is_empty() || width == 0 {
        return None;
    }
    let centre = |i: usize, size: f32, count: usize| (i as f32 + 0.5) * size / count as f32;
    let mut cells: Vec<Rgb> =
        (0..width * height).map(|i| header_at(photo, header, centre(i % width, header.width, width), centre(i / width, HEIGHT, height))).collect();
    blur(&mut cells, width, height);
    for cell in &mut cells {
        *cell = acrylic(*cell, default_brush(header.dark));
    }
    Some(enlarged(&cells, width, height))
}

/// The bottom `strip` pixels of a photo that fills `size`, under the base acrylic.
pub(crate) fn caption(photo: &RenderImage, size: (f32, f32), strip: f32, dark: bool) -> Option<Arc<RenderImage>> {
    let photo = shrink(photo);
    let (width, height) = ((size.0 / CELL).ceil() as usize, (size.1 / CELL).ceil() as usize);
    let rows = ((strip / CELL).round() as usize).min(height);
    if photo.pixels.is_empty() || width == 0 || rows == 0 {
        return None;
    }
    let (w, h) = (photo.width as f32, photo.height as f32);
    // UniformToFill
    let scale = (size.0 / w).max(size.1 / h);
    let at = |i: usize, size: f32, from: f32, count: usize| {
        ((((i as f32 + 0.5) * CELL - size / 2.) / scale + from / 2.).max(0.) as usize).min(count - 1)
    };
    let pixel = |i: usize| {
        let [r, g, b, _] = photo.pixels[at(i / width, size.1, h, photo.height) * photo.width + at(i % width, size.0, w, photo.width)];
        [r, g, b]
    };
    let mut cells: Vec<Rgb> = (0..width * height).map(pixel).collect();
    blur(&mut cells, width, height);
    let mut cells = cells.split_off((height - rows) * width);
    for cell in &mut cells {
        *cell = acrylic(*cell, base_brush(dark));
    }
    Some(enlarged(&cells, width, rows))
}

/// The cells as a picture twice as large, smoothed.
fn enlarged(cells: &[Rgb], width: usize, height: usize) -> Arc<RenderImage> {
    let picture = image::RgbaImage::from_fn(width as u32 * 2, height as u32 * 2, |x, y| {
        // the two nearest cells and how far it is to the second
        let near = |i: u32, count: usize| {
            let at = (i as f32 / 2. - 0.25).clamp(0., count as f32 - 1.);
            (at as usize, (at as usize + 1).min(count - 1), at.fract())
        };
        let ((left, right, across), (top, bottom, down)) = (near(x, width), near(y, height));
        let row = |y: usize| mix(cells[y * width + left], cells[y * width + right], across);
        // a little noise instead of rounding, or the slow gradients show steps
        let noise = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77)).wrapping_mul(0xc2b2_ae3d) >> 16;
        let [r, g, b] = mix(row(top), row(bottom), down).map(|v| (v * 255. + noise as f32 / 65536.) as u8);
        image::Rgba([b, g, r, 255])
    });
    Arc::new(RenderImage::new([image::Frame::new(picture)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acrylic_has_winuis_colours() {
        // read off WinUI's own acrylic, over black, white, blue and orange
        let cases = [
            (true, [0, 0, 0], [42, 42, 42]),
            (true, [255, 255, 255], [52, 52, 52]),
            (true, [0, 120, 215], [7, 57, 96]),
            (true, [200, 90, 20], [82, 36, 8]),
            (false, [0, 0, 0], [214, 214, 214]),
            (false, [0, 120, 215], [212, 233, 249]),
        ];
        for (dark, behind, want) in cases {
            let got = acrylic(behind.map(|v| v as f32 / 255.), default_brush(dark)).map(|v| (v * 255.).round() as i32);
            assert!(got.iter().zip(want).all(|(a, b): (&i32, i32)| (a - b).abs() <= 1), "{behind:?}: {got:?}, not {want:?}");
        }
    }

    #[test]
    fn blur_keeps_a_flat_colour() {
        let mut pixels = vec![[0.25, 0.5, 0.75]; 40 * 30];
        blur(&mut pixels, 40, 30);
        assert!(pixels.iter().flatten().zip([0.25, 0.5, 0.75].iter().cycle()).all(|(a, b): (&f32, &f32)| (a - b).abs() < 0.001));
    }
}
