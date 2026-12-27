use std::sync::{Arc, OnceLock};

use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Corners, DispatchPhase, ElementId, Entity, EventEmitter, HitboxBehavior, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    Refineable as _, RenderOnce, Rgba, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled,
    ImageSource, RenderImage, Subscription, TouchPhase, Window, canvas, deferred, fill, img, linear_color_stop, linear_gradient, point, px,
    rgba,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::touch::on_touch_drag;
use crate::visual::{VisualState, track_pointer};
use crate::{ComboBox, Slider, TextBox};
use crate::zoom::{Pen, div};

const SPECTRUM: f32 = 256.;
const PREVIEW_WIDTH: f32 = 44.;
const PREVIEW_GAP: f32 = 12.;
const SELECTION: f32 = 16.;
const CHANNEL_BOX_WIDTH: f32 = 120.;
const HEX_BOX_WIDTH: f32 = 132.;
const TOOL_TIP_GAP: f32 = 28.;

// the ring bitmap is drawn at twice its size, for high-DPI screens
const RING_PIXELS: u32 = 512;

/// `ColorSpectrumShape`: hue across a square, or around a disc.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorSpectrumShape {
    #[default]
    Box,
    Ring,
}

/// The colour a [`ColorPickerState`] now holds; emitted on every change.
pub struct ColorChanged(pub Rgba);

/// The colour behind a [`ColorPicker`], in HSV as WinUI keeps it (so hue
/// survives greys), plus the slider and text-field states that edit it.
pub struct ColorPickerState {
    hue: f32,
    saturation: f32,
    value: f32,
    alpha: f32,
    alpha_enabled: bool,
    hsv_fields: bool,
    more_open: bool,
    dragging: bool,
    shape: ColorSpectrumShape,
    value_slider: Entity<SliderState>,
    alpha_slider: Entity<SliderState>,
    channels: [Entity<InputState>; 3],
    alpha_input: Entity<InputState>,
    hex: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ColorChanged> for ColorPickerState {}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Spectrum,
    ValueSlider,
    AlphaSlider,
    Channel(usize),
    Alpha,
    Hex,
}

impl ColorPickerState {
    /// White, as WinUI's ColorPicker starts.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let slider = |cx: &mut Context<Self>| cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(100.));
        let value_slider = slider(cx);
        let alpha_slider = slider(cx);
        let input = |window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| crate::TextBox::state(window, cx));
        let channels = [input(window, cx), input(window, cx), input(window, cx)];
        let alpha_input = input(window, cx);
        let hex = input(window, cx);

        let mut subscriptions = vec![
            cx.subscribe_in(&value_slider, window, |this, _, e: &SliderEvent, window, cx| {
                if let SliderEvent::Change(v) = e {
                    this.value = v.end() / 100.;
                    this.changed(Source::ValueSlider, window, cx);
                }
            }),
            cx.subscribe_in(&alpha_slider, window, |this, _, e: &SliderEvent, window, cx| {
                if let SliderEvent::Change(v) = e {
                    this.alpha = v.end() / 100.;
                    this.changed(Source::AlphaSlider, window, cx);
                }
            }),
            cx.subscribe_in(&alpha_input, window, |this, input, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::Change) {
                    let text = input.read(cx).value();
                    if let Ok(v) = text.trim().trim_end_matches('%').parse::<f32>() {
                        this.alpha = (v / 100.).clamp(0., 1.);
                        this.changed(Source::Alpha, window, cx);
                    }
                }
            }),
            cx.subscribe_in(&hex, window, |this, input, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::Change) {
                    let text = input.read(cx).value();
                    if let Some(c) = parse_hex(&text, this.alpha_enabled) {
                        this.set_rgb(c);
                        this.changed(Source::Hex, window, cx);
                    }
                }
            }),
        ];
        for (i, channel) in channels.iter().enumerate() {
            subscriptions.push(cx.subscribe_in(channel, window, move |this, input, e: &InputEvent, window, cx| {
                if !matches!(e, InputEvent::Change) {
                    return;
                }
                let Ok(n) = input.read(cx).value().trim().parse::<f32>() else { return };
                if this.hsv_fields {
                    match i {
                        0 => this.hue = n.clamp(0., 359.),
                        1 => this.saturation = (n / 100.).clamp(0., 1.),
                        _ => this.value = (n / 100.).clamp(0., 1.),
                    }
                } else {
                    let mut c = this.color();
                    let n = (n / 255.).clamp(0., 1.);
                    match i {
                        0 => c.r = n,
                        1 => c.g = n,
                        _ => c.b = n,
                    }
                    this.set_rgb(c);
                }
                this.changed(Source::Channel(i), window, cx);
            }));
        }

        let mut this = Self {
            hue: 0.,
            saturation: 0.,
            value: 1.,
            alpha: 1.,
            alpha_enabled: false,
            hsv_fields: false,
            more_open: false,
            shape: ColorSpectrumShape::Box,
            dragging: false,
            value_slider,
            alpha_slider,
            channels,
            alpha_input,
            hex,
            _subscriptions: subscriptions,
        };
        this.sync(None, window, cx);
        this
    }

    /// The colour, with alpha.
    pub fn color(&self) -> Rgba {
        let [r, g, b] = hsv_to_rgb(self.hue, self.saturation, self.value);
        Rgba { r, g, b, a: self.alpha }
    }

    pub fn set_color(&mut self, color: impl Into<Rgba>, window: &mut Window, cx: &mut Context<Self>) {
        let color = color.into();
        self.set_rgb(color);
        self.alpha = color.a;
        self.changed(Source::Hex, window, cx);
        self.sync(None, window, cx);
    }

    fn set_rgb(&mut self, c: Rgba) {
        let (h, s, v) = rgb_to_hsv(c.r, c.g, c.b);
        // greys and black have no hue or saturation of their own: keep ours
        if v > 0. && s > 0. {
            self.hue = h;
        }
        if v > 0. {
            self.saturation = s;
        }
        self.value = v;
    }

    fn changed(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        self.sync(Some(source), window, cx);
        cx.emit(ColorChanged(self.color()));
        cx.notify();
    }

    /// Pushes the colour into every editor but the one it came from.
    fn sync(&mut self, source: Option<Source>, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.color();
        if source != Some(Source::ValueSlider) {
            let v = (self.value * 100.).round();
            self.value_slider.update(cx, |s, cx| s.set_value(v, window, cx));
        }
        if source != Some(Source::AlphaSlider) {
            let a = (self.alpha * 100.).round();
            self.alpha_slider.update(cx, |s, cx| s.set_value(a, window, cx));
        }
        let fields = if self.hsv_fields {
            [self.hue.round().min(359.), (self.saturation * 100.).round(), (self.value * 100.).round()]
        } else {
            [c.r, c.g, c.b].map(|x| (x * 255.).round())
        };
        for (i, (input, n)) in self.channels.iter().zip(fields).enumerate() {
            if source != Some(Source::Channel(i)) {
                input.update(cx, |s, cx| s.set_value(format!("{n}"), window, cx));
            }
        }
        if source != Some(Source::Alpha) {
            let text = format!("{}%", (self.alpha * 100.).round());
            self.alpha_input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
        if source != Some(Source::Hex) {
            let text = format_hex(c, self.alpha_enabled);
            self.hex.update(cx, |s, cx| s.set_value(text, window, cx));
        }
    }

    fn set_hsv_fields(&mut self, hsv: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.hsv_fields = hsv;
        self.sync(None, window, cx);
        cx.notify();
    }

    fn spectrum_at(&mut self, bounds: Bounds<Pixels>, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let x = (at.x - bounds.origin.x) / bounds.size.width;
        let y = (at.y - bounds.origin.y) / bounds.size.height;
        match self.shape {
            ColorSpectrumShape::Box => {
                self.hue = (x.clamp(0., 1.) * 359.).round();
                self.saturation = 1. - y.clamp(0., 1.);
            }
            // ColorSpectrum::FillPixelForRing: hue clockwise from the right,
            // saturation out from the centre; outside points come back to the edge
            ColorSpectrumShape::Ring => {
                let (dx, dy) = (x - 0.5, y - 0.5);
                self.hue = ring_hue(dx, dy);
                self.saturation = ((dx * dx + dy * dy).sqrt() * 2.).min(1.);
            }
        }
        self.changed(Source::Spectrum, window, cx);
    }
}

fn ring_hue(dx: f32, dy: f32) -> f32 {
    ((-dy).atan2(-dx).to_degrees() + 180.).floor() % 360.
}

/// The hue/saturation disc at full value, once per process.
fn ring_image() -> Arc<RenderImage> {
    static RING: OnceLock<Arc<RenderImage>> = OnceLock::new();
    RING.get_or_init(|| {
        let n = RING_PIXELS;
        let r = n as f32 / 2.;
        let mut buf = image::RgbaImage::new(n, n);
        for (x, y, px) in buf.enumerate_pixels_mut() {
            let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
            let d = (dx * dx + dy * dy).sqrt();
            let coverage = (r - d + 0.5).clamp(0., 1.);
            let [cr, cg, cb] = hsv_to_rgb(ring_hue(dx, dy), (d / r).min(1.), 1.);
            *px = image::Rgba([byte(cb), byte(cg), byte(cr), byte(coverage)]);
        }
        Arc::new(RenderImage::new([image::Frame::new(buf)]))
    })
    .clone()
}

// ColorHelper.ToDisplayName faults outside a XAML host; buckets from WinUI's ColorIntegrationTests (HSL 0-255): light, mid, dark
const COLOR_NAMES: [(&str, &str, &str, u8, u8); 23] = [
    ("Coral", "Coral", "Brown", 130, 170),
    ("Rose", "Red", "Dark red", 100, 170),
    ("Light orange", "Orange", "Brown", 115, 170),
    ("Tan", "Brown", "Brown", 100, 155),
    ("Tan", "Tan", "Brown", 100, 170),
    ("Light yellow", "Gold", "Dark yellow", 100, 170),
    ("Light yellow", "Yellow", "Dark yellow", 110, 170),
    ("Tan", "Olive green", "Brown", 75, 170),
    ("Light green", "Olive green", "Dark green", 100, 170),
    ("Lime", "Green", "Dark green", 90, 115),
    ("Light green", "Green", "Dark green", 100, 170),
    ("Light green", "Bright green", "Dark green", 100, 170),
    ("Aqua", "Teal", "Dark teal", 100, 170),
    ("Sky blue", "Aqua", "Dark teal", 100, 170),
    ("Light turquoise", "Turquoise", "Dark teal", 80, 170),
    ("Pale blue", "Pale blue", "Dark blue", 100, 170),
    ("Light blue", "Blue", "Dark blue", 100, 170),
    ("Ice blue", "Blue-gray", "Blue-gray", 100, 170),
    ("Periwinkle", "Indigo", "Indigo", 100, 150),
    ("Lavender", "Purple", "Dark purple", 100, 150),
    ("Pink", "Pink", "Plum", 100, 170),
    ("Tan", "Brown", "Brown", 100, 140),
    ("Rose", "Red", "Dark red", 100, 165),
];

const HUE_BANDS: [(u8, &[(u16, usize)]); 5] = [
    (75, &[(8, 1), (44, 4), (63, 8), (122, 11), (134, 13), (166, 18), (176, 19), (241, 20), (256, 22)]),
    (115, &[(10, 2), (32, 4), (46, 5), (60, 9), (120, 11), (131, 13), (144, 14), (158, 18), (166, 19), (241, 20), (256, 23)]),
    (150, &[(8, 2), (39, 5), (46, 6), (71, 10), (120, 11), (131, 13), (144, 14), (163, 17), (177, 19), (211, 20), (249, 21), (256, 23)]),
    (240, &[(11, 2), (26, 3), (38, 6), (45, 7), (56, 10), (100, 11), (121, 12), (129, 13), (140, 15), (180, 17), (224, 20), (241, 21), (256, 23)]),
    (255, &[(13, 2), (27, 3), (36, 6), (45, 7), (59, 10), (118, 11), (127, 13), (136, 14), (142, 15), (185, 17), (216, 20), (239, 21), (256, 23)]),
];

/// The name WinUI's spectrum tool tip shows for `c`.
fn display_name(c: Rgba) -> &'static str {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let l = (max + min) / 2.;
    let d = max - min;
    let s = if d == 0. { 0. } else { d / (1. - (2. * l - 1.).abs()) };
    let h = if d == 0. {
        0.
    } else if max == c.r {
        ((c.g - c.b) / d).rem_euclid(6.)
    } else if max == c.g {
        (c.b - c.r) / d + 2.
    } else {
        (c.r - c.g) / d + 4.
    } * 60.;
    let (h, s, l) = ((h / 360. * 255.).round() as u16, (s * 255.).round() as u8, (l * 255.).round() as u8);
    if l < 20 {
        return "Black";
    }
    if l > 240 {
        return "White";
    }
    if s <= 20 {
        return match l {
            171.. => "Light gray",
            101.. => "Gray",
            _ => "Dark gray",
        };
    }
    let (_, hues) = HUE_BANDS.iter().find(|(top, _)| s <= *top).unwrap_or(&HUE_BANDS[4]);
    let bucket = hues.iter().find(|(end, _)| h < *end).map_or(23, |(_, b)| *b);
    let (light, mid, dark, low, high) = COLOR_NAMES[bucket - 1];
    if l > high {
        light
    } else if l < low {
        dark
    } else {
        mid
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = (h.rem_euclid(360.)) / 60.;
    let f = h - h.floor();
    let (p, q, t) = (v * (1. - s), v * (1. - s * f), v * (1. - s * (1. - f)));
    match h.floor() as u32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let h = if delta == 0. {
        0.
    } else if max == r {
        60. * ((g - b) / delta).rem_euclid(6.)
    } else if max == g {
        60. * ((b - r) / delta + 2.)
    } else {
        60. * ((r - g) / delta + 4.)
    };
    let s = if max == 0. { 0. } else { delta / max };
    (h, s, max)
}

fn byte(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}

/// `#RRGGBB`, or WinUI's `#AARRGGBB` when alpha is on.
fn format_hex(c: Rgba, alpha: bool) -> String {
    let rgb = format!("{:02X}{:02X}{:02X}", byte(c.r), byte(c.g), byte(c.b));
    if alpha { format!("#{:02X}{rgb}", byte(c.a)) } else { format!("#{rgb}") }
}

fn parse_hex(text: &str, alpha: bool) -> Option<Rgba> {
    let digits = text.trim().trim_start_matches('#');
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let (a, rgb) = match digits.len() {
        6 => (255, digits),
        8 if alpha => (u8::from_str_radix(&digits[..2], 16).ok()?, &digits[2..]),
        _ => return None,
    };
    let n = u32::from_str_radix(rgb, 16).ok()?;
    Some(rgba((n << 8) | a as u32))
}

/// A WinUI 3 colour picker (vertical layout, box spectrum): hue and
/// saturation on the spectrum, value and alpha on sliders, and RGB/HSV/hex
/// text entry. The colour lives in a [`ColorPickerState`].
#[derive(IntoElement)]
pub struct ColorPicker {
    id: ElementId,
    state: Entity<ColorPickerState>,
    more_button: bool,
    color_slider: bool,
    channel_text_input: bool,
    hex_input: bool,
    alpha: bool,
    alpha_slider: bool,
    alpha_text_input: bool,
    color_preview: bool,
    shape: ColorSpectrumShape,
    style: StyleRefinement,
}

impl ColorPicker {
    pub fn new(id: impl Into<ElementId>, state: &Entity<ColorPickerState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            more_button: false,
            color_slider: true,
            channel_text_input: true,
            hex_input: true,
            alpha: false,
            alpha_slider: true,
            alpha_text_input: true,
            color_preview: true,
            shape: ColorSpectrumShape::Box,
            style: StyleRefinement::default(),
        }
    }

    /// `ColorSpectrumShape`.
    pub fn spectrum_shape(mut self, shape: ColorSpectrumShape) -> Self {
        self.shape = shape;
        self
    }

    /// Hides the text entry behind a "More" toggle.
    pub fn more_button(mut self, visible: bool) -> Self {
        self.more_button = visible;
        self
    }

    /// The value slider under the spectrum.
    pub fn color_slider(mut self, visible: bool) -> Self {
        self.color_slider = visible;
        self
    }

    /// The RGB/HSV fields and their mode box.
    pub fn channel_text_input(mut self, visible: bool) -> Self {
        self.channel_text_input = visible;
        self
    }

    pub fn hex_input(mut self, visible: bool) -> Self {
        self.hex_input = visible;
        self
    }

    /// Opacity editing; off by default, as in WinUI.
    pub fn alpha(mut self, enabled: bool) -> Self {
        self.alpha = enabled;
        self
    }

    pub fn alpha_slider(mut self, visible: bool) -> Self {
        self.alpha_slider = visible;
        self
    }

    pub fn alpha_text_input(mut self, visible: bool) -> Self {
        self.alpha_text_input = visible;
        self
    }

    pub fn color_preview(mut self, visible: bool) -> Self {
        self.color_preview = visible;
        self
    }

    fn child_id(&self, name: &'static str) -> ElementId {
        ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), name.into())
    }
}

impl Styled for ColorPicker {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// ColorHelpers' checkered backdrop for translucent colours: 4px cells of
/// `color`, kept to cells whose centre falls inside the rounded shape.
fn checker(color: Hsla, radius: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| Pen::new(),
        move |bounds: Bounds<Pixels>, pen, window, _| {
            let cell = 4.;
            let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
            let r = radius.as_f32().min(w / 2.).min(h / 2.);
            let inside = |x: f32, y: f32| {
                let dx = (r - x).max(x - (w - r)).max(0.);
                let dy = (r - y).max(y - (h - r)).max(0.);
                dx * dx + dy * dy <= r * r
            };
            for row in 0..(h / cell).ceil() as u32 {
                for col in 0..(w / cell).ceil() as u32 {
                    let (x, y) = (col as f32 * cell, row as f32 * cell);
                    if (row + col) % 2 == 1 || !inside(x + cell / 2., y + cell / 2.) {
                        continue;
                    }
                    let size = gpui_kit::size(px(cell.min(w - x)), px(cell.min(h - y)));
                    pen.quad(gpui_kit::fill(Bounds::new(bounds.origin + gpui_kit::point(px(x), px(y)), size), color), window);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// A rounded strip under a channel slider, the slider's thumb travelling over it.
fn channel_track(fill: gpui_kit::Background, radius: Pixels) -> impl IntoElement {
    div().absolute().left_0().right_0().top(px(10.)).h(px(12.)).rounded(radius).bg(fill)
}

impl RenderOnce for ColorPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let alpha_enabled = self.alpha;
        let state = self.state.clone();
        if state.read(cx).alpha_enabled != alpha_enabled {
            state.update(cx, |s, cx| {
                s.alpha_enabled = alpha_enabled;
                if !alpha_enabled {
                    s.alpha = 1.;
                }
                s.sync(None, window, cx);
            });
        }
        if state.read(cx).shape != self.shape {
            state.update(cx, |s, _| s.shape = self.shape);
        }
        let ring_shape = self.shape == ColorSpectrumShape::Ring;
        let s = state.read(cx);
        let dragging = s.dragging;
        let (hue, saturation, value, color, more_open, hsv_fields) =
            (s.hue, s.saturation, s.value, s.color(), s.more_open, s.hsv_fields);
        let spectrum_id = self.child_id("spectrum");
        let spectrum_visual = VisualState::of(&spectrum_id, window, cx);
        let more_id = self.child_id("more");
        let more_visual = VisualState::of(&more_id, window, cx);
        let theme = cx.winui();
        let border = Look::new(Template::get(styles::COLOR_PICKER_BORDER_STYLE).expect("border style"), &[], None, cx);
        let border_color = border.color(CONTROL, "Stroke");
        let border_w = border.px(CONTROL, "StrokeThickness");
        let radius = px(4.);
        let slider_radius = theme.radius(keys::COLOR_PICKER_SLIDER_CORNER_RADIUS);
        let fg = theme.color(keys::TEXT_FILL_COLOR_PRIMARY);
        let checker_color = theme.color(keys::SYSTEM_LIST_LOW_COLOR);
        let full = {
            let [r, g, b] = hsv_to_rgb(hue, saturation, 1.);
            Rgba { r, g, b, a: 1. }
        };

        let pure = |k: u32| {
            let [r, g, b] = hsv_to_rgb(k as f32 * 60., 1., 1.);
            Rgba { r, g, b, a: 1. }
        };
        let hues = canvas(
            |_, _, _| Pen::new(),
            move |bounds, pen, window, _| {
                // between pixels, what is behind would show through the seams
                let edge = |i: u32| {
                    let x = bounds.left() + bounds.size.width * (i as f32 / 6.);
                    let there = pen.at(point(x, px(0.))).x;
                    if i.is_multiple_of(6) { x } else { x + (window.pixel_snap(there) - there) / pen.scale() }
                };
                let edges: [Pixels; 7] = std::array::from_fn(|i| edge(i as u32));
                for i in 0..6 {
                    let band = Bounds::from_corners(point(edges[i], bounds.top()), point(edges[i + 1], bounds.bottom()));
                    let (left, right) = (if i == 0 { radius } else { px(0.) }, if i == 5 { radius } else { px(0.) });
                    let corners = Corners { top_left: left, bottom_left: left, top_right: right, bottom_right: right };
                    let shades = linear_gradient(90., linear_color_stop(pure(i as u32), 0.), linear_color_stop(pure(i as u32 + 1), 1.));
                    pen.quad(fill(band, shades).corner_radii(corners), window);
                }
            },
        )
        .size_full();
        let white = Hsla::white();
        let black: Hsla = gpui_kit::black();
        let [r, g, b] = [color.r, color.g, color.b];
        let light = 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.5;
        // SelectionEllipseDark on light colours
        let ring = theme.color(if light {
            keys::SYSTEM_CONTROL_BACKGROUND_CHROME_BLACK_HIGH_BRUSH
        } else {
            keys::SYSTEM_CONTROL_BACKGROUND_CHROME_WHITE_BRUSH
        });
        let hovered = spectrum_visual.read(cx).is_hovered();
        let (sel_x, sel_y) = if ring_shape {
            let (h, half) = (hue.to_radians(), SPECTRUM / 2.);
            (half + h.cos() * half * saturation, half + h.sin() * half * saturation)
        } else {
            (hue / 359. * SPECTRUM, (1. - saturation) * SPECTRUM)
        };
        let tool_tip = (hovered || dragging).then(|| display_name(color)).map(|name| {
            deferred(
                div()
                    .absolute()
                    .left(px(sel_x))
                    .top(px(sel_y - TOOL_TIP_GAP))
                    .w(px(0.))
                    .h(px(0.))
                    .flex()
                    .justify_center()
                    .items_end()
                    .child(crate::tool_tip::bubble(name, cx)),
            )
            .with_priority(crate::visual::POPUP + 1)
        });
        let selection = div()
            .absolute()
            .left(px(sel_x - SELECTION / 2.))
            .top(px(sel_y - SELECTION / 2.))
            .size(px(SELECTION))
            .rounded_full()
            .border_2()
            .border_color(ring)
            .when(hovered, |d| d.opacity(0.8));
        let input = {
            let state = state.clone();
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds: Bounds<Pixels>, hitbox, window, _| {
                    let finger = state.clone();
                    on_touch_drag(&hitbox, window, move |phase, position, window, cx| {
                        finger.update(cx, |s, cx| {
                            match phase {
                                TouchPhase::Started => s.dragging = true,
                                _ if !s.dragging => return false,
                                TouchPhase::Moved => {}
                                _ => {
                                    s.dragging = false;
                                    return true;
                                }
                            }
                            s.spectrum_at(bounds, position, window, cx);
                            true
                        })
                    });
                    let down = state.clone();
                    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && bounds.contains(&e.position) {
                            down.update(cx, |s, cx| {
                                s.dragging = true;
                                s.spectrum_at(bounds, e.position, window, cx);
                            });
                        }
                    });
                    let drag = state.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && drag.read(cx).dragging {
                            drag.update(cx, |s, cx| s.spectrum_at(bounds, e.position, window, cx));
                        }
                    });
                    let up = state.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble && up.read(cx).dragging {
                            up.update(cx, |s, _| s.dragging = false);
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
        };
        let spectrum = track_pointer(
            div()
                .id(spectrum_id)
                .relative()
                .size(px(SPECTRUM))
                .flex_none()
                .when(!ring_shape, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .overflow_hidden()
                            .rounded(radius)
                            .child(div().absolute().inset_0().child(hues))
                            .child(div().absolute().inset_0().rounded(radius).bg(linear_gradient(
                                180.,
                                linear_color_stop(white.opacity(0.), 0.),
                                linear_color_stop(white, 1.),
                            )))
                            .child(div().absolute().inset_0().rounded(radius).bg(black.opacity(1. - value)))
                            .child(div().absolute().inset_0().rounded(radius).border(border_w).border_color(border_color)),
                    )
                })
                .when(ring_shape, |d| {
                    d.child(img(ImageSource::Render(ring_image())).absolute().inset_0().size(px(SPECTRUM)))
                        .child(div().absolute().inset_0().rounded_full().bg(black.opacity(1. - value)))
                        .child(div().absolute().inset_0().rounded_full().border(border_w).border_color(border_color))
                })
                .child(selection)
                .children(tool_tip)
                .child(input),
            &spectrum_visual,
        );
        let preview = self.color_preview.then(|| {
            div()
                .ml(px(PREVIEW_GAP))
                .w(px(PREVIEW_WIDTH))
                .h(px(SPECTRUM))
                .flex_none()
                .relative()
                .rounded(radius)
                .when(alpha_enabled, |d| d.child(checker(checker_color, radius)))
                .child(div().absolute().inset_0().rounded(radius).bg(color).border(border_w).border_color(border_color))
        });

        let (value_slider, alpha_slider) = {
            let s = state.read(cx);
            (s.value_slider.clone(), s.alpha_slider.clone())
        };
        let value_row = self.color_slider.then(|| {
            Slider::new(self.child_id("value"), &value_slider)
                .accessibility_label("Value")
                .picker(channel_track(
                    linear_gradient(90., linear_color_stop(black, 0.), linear_color_stop(full, 1.)),
                    slider_radius,
                ))
                .mb(px(6.))
        });
        let opaque = Rgba { a: 1., ..color };
        let alpha_row = (alpha_enabled && self.alpha_slider).then(|| {
            Slider::new(self.child_id("alpha"), &alpha_slider)
                .accessibility_label("Opacity")
                .picker(
                    div()
                        .absolute()
                        .inset_0()
                        .child(div().absolute().left_0().right_0().top(px(10.)).h(px(12.)).child(checker(checker_color, slider_radius)))
                        .child(channel_track(
                            linear_gradient(90., linear_color_stop(opaque.opacity(0.), 0.), linear_color_stop(opaque, 1.)),
                            slider_radius,
                        )),
                )
                .mb(px(10.))
        });

        let more_toggle = self.more_button.then(|| {
            let toggle = state.clone();
            let v = more_visual.read(cx);
            let fg = if v.is_pressed() {
                theme.color(keys::SYSTEM_BASE_MEDIUM_LOW_COLOR)
            } else if v.is_hovered() {
                theme.color(keys::SYSTEM_BASE_MEDIUM_COLOR)
            } else {
                theme.color(keys::SYSTEM_BASE_HIGH_COLOR)
            };
            let label: SharedString = if more_open { "Less".into() } else { "More".into() };
            let glyph = if more_open { "\u{e70e}" } else { "\u{e70d}" };
            track_pointer(
                div()
                    .id(more_id)
                    .flex()
                    .justify_end()
                    .items_center()
                    .min_h(px(32.))
                    .text_color(fg)
                    .child(label)
                    .child(div().ml(px(8.)).font_family(theme.symbol_font()).text_size(px(12.)).child(glyph))
                    .on_click(move |_, _, cx| toggle.update(cx, |s, cx| {
                        s.more_open = !s.more_open;
                        cx.notify();
                    })),
                &more_visual,
            )
        });
        let entry_visible = !self.more_button || more_open;
        let entry = entry_visible.then(|| {
            let s = state.read(cx);
            let names = if hsv_fields { ["Hue", "Saturation", "Value"] } else { ["Red", "Green", "Blue"] };
            let field = |input: &Entity<InputState>, label: &'static str| {
                div()
                    .mt(px(12.))
                    .flex()
                    .items_center()
                    .child(TextBox::new(input).w(px(CHANNEL_BOX_WIDTH)))
                    .child(div().ml(px(8.)).child(label))
            };
            let mode = {
                let state = state.clone();
                ComboBox::new(self.child_id("mode"))
                    .items(["RGB", "HSV"])
                    .selected_index(Some(hsv_fields as usize))
                    .on_change(move |i, window, cx| state.update(cx, |s, cx| s.set_hsv_fields(*i == 1, window, cx)))
                    .w(px(CHANNEL_BOX_WIDTH))
            };
            let channels = self.channel_text_input;
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .when(channels, |d| d.justify_between().child(mode))
                        .when(self.hex_input, |d| d.child(TextBox::new(&s.hex).w(px(HEX_BOX_WIDTH)))),
                )
                .when(channels, |d| {
                    d.children(s.channels.iter().zip(names).map(|(input, name)| field(input, name)))
                })
                .when(alpha_enabled && self.alpha_text_input, |d| d.child(field(&s.alpha_input, "Opacity")))
        });

        let mut root = div()
            .id(self.id)
            .flex()
            .flex_col()
            .py(px(4.))
            .w(px(theme.number(keys::COLOR_PICKER_VERTICAL_ORIENTATION_MIN_WIDTH)))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(fg)
            .child(div().flex().mb(px(16.)).child(spectrum).children(preview))
            .children(value_row)
            .children(alpha_row)
            .child(div().flex().flex_col().mb(px(12.)).children(more_toggle).children(entry));
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips() {
        for (r, g, b) in [(1., 0., 0.), (0.2, 0.6, 0.4), (0.5, 0.5, 0.5), (0., 0., 1.)] {
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let [r2, g2, b2] = hsv_to_rgb(h, s, v);
            assert!((r - r2).abs() < 1e-5 && (g - g2).abs() < 1e-5 && (b - b2).abs() < 1e-5, "{r} {g} {b}");
        }
    }

    #[test]
    fn names_colours() {
        let name = |r: u8, g: u8, b: u8| display_name(Rgba { r: r as f32 / 255., g: g as f32 / 255., b: b as f32 / 255., a: 1. });
        assert_eq!(name(255, 255, 255), "White");
        assert_eq!(name(255, 0, 0), "Red");
        assert_eq!(name(0, 0, 255), "Blue");
        assert_eq!(name(128, 128, 128), "Gray");
        assert_eq!(name(144, 238, 144), "Light green");
    }

    #[test]
    fn hex_follows_alpha() {
        let c = parse_hex("#80FF0000", true).unwrap();
        assert_eq!(format_hex(c, true), "#80FF0000");
        assert_eq!(format_hex(c, false), "#FF0000");
        assert!(parse_hex("#80FF0000", false).is_none());
        assert!(parse_hex("+FFFFF", false).is_none());
    }
}
