//! What WinUI's Image does beyond gpui's `img`: nine-grid stretching, GIF
//! playback and moving by less than a pixel.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Context, Corners, ElementId, Entity, Image, IntoElement, Pixels, Task, Window, canvas, point, px, size,
};
use web_time::Instant;
use crate::zoom::{Pen, div};

// the element's size and, inside it, the picture's [x, y, width, height]:
// Stretch="Uniform", with a side that isn't given following from the other
fn uniform(natural: (f32, f32), width: Option<Pixels>, height: Option<Pixels>) -> ((f32, f32), [f32; 4]) {
    let (w, h) = (width.map(f32::from), height.map(f32::from));
    let scale = match (w, h) {
        (Some(w), Some(h)) => (w / natural.0).min(h / natural.1),
        (Some(w), None) => w / natural.0,
        (None, Some(h)) => h / natural.1,
        (None, None) => 1.,
    };
    let drawn = (natural.0 * scale, natural.1 * scale);
    let element = (w.unwrap_or(drawn.0), h.unwrap_or(drawn.1));
    (element, [(element.0 - drawn.0) / 2., (element.1 - drawn.1) / 2., drawn.0, drawn.1])
}

// the four edges of the three slices along one axis, in the source and in the
// destination. borders that don't fit shrink in proportion
fn slices(source: f32, dest: f32, near: f32, far: f32) -> ([f32; 4], [f32; 4]) {
    let near = near.clamp(0., source);
    let far = far.clamp(0., source - near);
    let shrink = if near + far > dest { dest / (near + far) } else { 1. };
    ([0., near, source - far, source], [0., near * shrink, dest - far * shrink, dest])
}

/// An image stretched as WinUI's `Image.NineGrid` does: the corners keep their
/// size, the edges stretch one way and the middle both ways.
#[derive(IntoElement)]
pub struct NineGridImage {
    image: Arc<Image>,
    insets: [f32; 4],
    width: Option<Pixels>,
    height: Option<Pixels>,
}

impl NineGridImage {
    pub fn new(image: Arc<Image>) -> Self {
        Self { image, insets: [0.; 4], width: None, height: None }
    }

    /// The border widths `[left, top, right, bottom]`, in the image's pixels.
    pub fn nine_grid(mut self, insets: [f32; 4]) -> Self {
        self.insets = insets;
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: Pixels) -> Self {
        self.height = Some(height);
        self
    }
}

impl RenderOnce for NineGridImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // nothing, and no size, until the image has decoded
        let Some(data) = self.image.use_render_image(window, cx) else {
            return div().into_any_element();
        };
        let natural = data.size(0);
        let natural = (natural.width.0 as f32, natural.height.0 as f32);
        let (element, [x, y, width, height]) = uniform(natural, self.width, self.height);
        let [left, top, right, bottom] = self.insets;
        let paint = move |bounds: Bounds<Pixels>, pen: Pen, window: &mut Window, _: &mut App| {
            let scale = window.scale_factor();
            let (source_x, dest_x) = slices(natural.0, width, left, right);
            let (source_y, dest_y) = slices(natural.1, height, top, bottom);
            // on device pixels, so neighbouring slices round to the same edge
            let snap = |v: f32| (v * scale).round() / scale;
            let at = |x: f32, y: f32| pen.at(bounds.origin + point(px(x), px(y)));
            let dest_x = dest_x.map(|v| snap(f32::from(at(x + v, 0.).x)));
            let dest_y = dest_y.map(|v| snap(f32::from(at(0., y + v).y)));
            for row in 0..3 {
                for column in 0..3 {
                    let (from_w, from_h) = (source_x[column + 1] - source_x[column], source_y[row + 1] - source_y[row]);
                    let (to_w, to_h) = (dest_x[column + 1] - dest_x[column], dest_y[row + 1] - dest_y[row]);
                    if from_w <= 0. || from_h <= 0. || to_w <= 0. || to_h <= 0. {
                        continue;
                    }
                    let (sx, sy) = (to_w / from_w, to_h / from_h);
                    let slice = Bounds::new(point(px(dest_x[column]), px(dest_y[row])), size(px(to_w), px(to_h)));
                    // the whole picture, placed so this source slice lands on `slice`
                    let whole = Bounds::new(
                        point(px(dest_x[column] - source_x[column] * sx), px(dest_y[row] - source_y[row] * sy)),
                        size(px(natural.0 * sx), px(natural.1 * sy)),
                    );
                    // fails only if the atlas can't take the image
                    let _ = window.paint_image(slice, whole, Corners::default(), data.clone(), 0, false);
                }
            }
        };
        canvas(|_, _, _| Pen::new(), paint).flex_none().w(px(element.0)).h(px(element.1)).into_any_element()
    }
}

// what to draw, bottom first, for a picture whose edges [left, top, right, bottom]
// fall between pixels: copies on whole pixels, each with its opacity, that
// average out to the exact edges. the copy furthest along goes first, so the
// strip it uncovers shows what lies behind. only the edges that move are
// spread, over a two pixel wide kernel: with just the two nearest pixels the
// picture would pulse between sharp and soft as it goes
fn blended(edges: [f32; 4], moving: [bool; 4]) -> Vec<([f32; 4], f32)> {
    // the share of the kernel below `w`
    let below = |w: f32| 0.25 * (w + 0.5).clamp(0., 0.5) + 0.75 * w.clamp(0., 1.) + 0.25 * (w - 1.).clamp(0., 0.5);
    let mut steps = vec![-0.5];
    for (edge, _) in edges.iter().zip(moving).filter(|(_, moving)| *moving) {
        let crossings = [0., 1., 2.].map(|whole| whole - (edge - edge.floor()));
        steps.extend(crossings.into_iter().filter(|step| (-0.49..1.49).contains(step)));
    }
    steps.sort_by(|a, b| b.total_cmp(a));
    steps.dedup_by(|a, b| *b - *a < 0.01);
    let (mut from, mut drawn) = (1.5, 0.);
    steps
        .into_iter()
        .map(|step| {
            let middle = (from + step) / 2.;
            let copy = std::array::from_fn(|i| if moving[i] { (edges[i] + middle).floor() } else { edges[i].round() });
            let share = below(from) - below(step);
            drawn += share;
            from = step;
            (copy, share / drawn)
        })
        .collect()
}

/// An opaque picture that glides. gpui draws pictures on whole pixels, so slow
/// scrolls and zooms go in steps; while this one moves it is drawn between
/// them, as WinUI's are.
#[derive(IntoElement)]
pub struct SmoothImage {
    id: ElementId,
    image: Arc<Image>,
    width: Pixels,
    height: Pixels,
}

impl SmoothImage {
    pub fn new(id: impl Into<ElementId>, image: Arc<Image>, width: Pixels, height: Pixels) -> Self {
        Self { id: id.into(), image, width, height }
    }
}

impl RenderOnce for SmoothImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (width, height) = (self.width, self.height);
        let last = window.use_keyed_state(self.id, cx, |_, _| None::<[f32; 4]>);
        let data = self.image.use_render_image(window, cx);
        let prepaint = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| -> Vec<AnyElement> {
            let Some(data) = data else { return Vec::new() };
            // `bounds` has the scroll offset rounded; this is what that left out
            let offset = window.element_offset();
            let origin = bounds.origin + offset - window.pixel_snap_point(offset);
            let scale = window.scale_factor();
            let drawn = Pen::new().bounds(Bounds::new(origin, size(width, height)));
            let at = [drawn.left(), drawn.top(), drawn.right(), drawn.bottom()].map(|v| f32::from(v) * scale);
            let last_at = last.read(cx).unwrap_or(at);
            let moves = |i: usize| (last_at[i] - at[i]).abs() > 0.001;
            let (across, down) = (moves(0) || moves(2), moves(1) || moves(3));
            last.update(cx, |last, _| *last = Some(at));
            if across || down {
                // once it stops it settles on whole pixels, where it is sharp
                window.request_animation_frame();
            }
            let copies = blended(at, [across, down, across, down]).into_iter().map(|([left, top, right, bottom], opacity)| {
                let data = data.clone();
                let picture = Bounds::from_corners(point(px(left / scale), px(top / scale)), point(px(right / scale), px(bottom / scale)));
                let paint = move |_: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
                    // fails only if the atlas can't take the image
                    let _ = window.paint_image(picture, picture, Corners::default(), data, 0, false);
                };
                let mut copy = div().size_full().opacity(opacity).child(canvas(|_, _, _| (), paint).size_full()).into_any_element();
                copy.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
                copy
            });
            copies.collect()
        };
        let paint = |_: Bounds<Pixels>, copies: Vec<AnyElement>, window: &mut Window, cx: &mut App| {
            for mut copy in copies {
                copy.paint(window, cx);
            }
        };
        canvas(prepaint, paint).flex_none().w(width).h(height)
    }
}

// GetLoopCount in WicService.cpp: once unless the file says otherwise, 0 is forever
fn loop_count(gif: &[u8]) -> u16 {
    gif.windows(16)
        .find(|w| (w.starts_with(b"NETSCAPE2.0") || w.starts_with(b"ANIMEXTS1.0")) && w[11] > 0 && w[12] == 1)
        .map_or(1, |w| u16::from_le_bytes([w[13], w[14]]))
}

// WicAnimatedGifDecoder.cpp: delays of 0 or 1 hundredths play as 10
fn frame_delay(delay: Duration) -> Duration {
    if delay < Duration::from_millis(20) { Duration::from_millis(100) } else { delay }
}

// the frame and finished loops after these, or None once the last loop is over
fn next_frame(frame: usize, loops: u16, frames: usize, loop_count: u16) -> Option<(usize, u16)> {
    if frame + 1 < frames {
        return Some((frame + 1, loops));
    }
    let loops = loops.saturating_add(1);
    (loop_count == 0 || loops < loop_count).then_some((0, loops))
}

/// The playback of an animated GIF: WinUI's `BitmapImage`.
pub struct AnimatedImageState {
    image: Arc<Image>,
    loop_count: u16,
    playing: bool,
    frame: usize,
    loops: u16,
    // when the current frame was due, so that late timers don't add up
    due: Option<Instant>,
    timer: Option<Task<()>>,
}

impl AnimatedImageState {
    pub fn new(image: Arc<Image>) -> Self {
        let loop_count = loop_count(image.bytes());
        Self { image, loop_count, playing: true, frame: 0, loops: 0, due: None, timer: None }
    }

    /// Whether it plays without [`Self::play`] being called; true by default.
    pub fn auto_play(mut self, auto_play: bool) -> Self {
        self.playing = auto_play;
        self
    }

    /// Resumes a stopped animation.
    pub fn play(&mut self, cx: &mut Context<Self>) {
        if !self.playing {
            self.playing = true;
            cx.notify();
        }
    }

    /// Stops and goes back to the first frame.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.playing = false;
        self.frame = 0;
        self.loops = 0;
        self.due = None;
        self.timer = None;
        cx.notify();
    }

    fn schedule(&mut self, delay: Duration, frames: usize, cx: &mut Context<Self>) {
        if !self.playing || self.timer.is_some() || next_frame(self.frame, self.loops, frames, self.loop_count).is_none() {
            return;
        }
        let now = Instant::now();
        // after a pause (off screen, say) start the frame's time over
        let due = self.due.map(|due| due + delay).filter(|due| *due > now).unwrap_or(now + delay);
        self.due = Some(due);
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(due - now).await;
            // the state may be gone with its page
            let _ = this.update(cx, |state, cx| {
                state.timer = None;
                if let Some((frame, loops)) = next_frame(state.frame, state.loops, frames, state.loop_count) {
                    (state.frame, state.loops) = (frame, loops);
                    cx.notify();
                }
            });
        }));
    }
}

/// An animated GIF. It only moves while it is on screen.
#[derive(IntoElement)]
pub struct AnimatedImage {
    state: Entity<AnimatedImageState>,
    width: Option<Pixels>,
    height: Option<Pixels>,
}

impl AnimatedImage {
    pub fn new(state: &Entity<AnimatedImageState>) -> Self {
        Self { state: state.clone(), width: None, height: None }
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: Pixels) -> Self {
        self.height = Some(height);
        self
    }
}

impl RenderOnce for AnimatedImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state.read(cx);
        let (image, frame) = (state.image.clone(), state.frame);
        let Some(data) = image.use_render_image(window, cx) else {
            return div().into_any_element();
        };
        let frames = data.frame_count();
        let frame = frame.min(frames.saturating_sub(1));
        let natural = data.size(frame);
        let (element, [x, y, width, height]) = uniform((natural.width.0 as f32, natural.height.0 as f32), self.width, self.height);
        let state = self.state;
        let paint = move |bounds: Bounds<Pixels>, pen: Pen, window: &mut Window, cx: &mut App| {
            let picture = pen.bounds(Bounds::new(bounds.origin + point(px(x), px(y)), size(px(width), px(height))));
            // fails only if the atlas can't take the image
            let _ = window.paint_image(picture, picture, Corners::default(), data.clone(), frame, false);
            let seen = picture.intersect(&window.content_mask().bounds);
            if frames > 1 && seen.size.width > px(0.) && seen.size.height > px(0.) {
                let delay = frame_delay(Duration::from(data.delay(frame)));
                state.update(cx, |state, cx| state.schedule(delay, frames, cx));
            }
        };
        canvas(|_, _, _| Pen::new(), paint).flex_none().w(px(element.0)).h(px(element.1)).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_keeps_the_aspect_ratio() {
        assert_eq!(uniform((82., 82.), None, Some(px(164.))), ((164., 164.), [0., 0., 164., 164.]));
        assert_eq!(uniform((88., 31.), None, None), ((88., 31.), [0., 0., 88., 31.]));
        assert_eq!(uniform((200., 100.), Some(px(100.)), Some(px(100.))), ((100., 100.), [0., 25., 100., 50.]));
    }

    #[test]
    fn nine_grid_keeps_the_borders() {
        assert_eq!(slices(82., 164., 30., 30.), ([0., 30., 52., 82.], [0., 30., 134., 164.]));
        assert_eq!(slices(82., 164., 20., 20.), ([0., 20., 62., 82.], [0., 20., 144., 164.]));
        // too small for both borders
        assert_eq!(slices(82., 30., 30., 30.), ([0., 30., 52., 82.], [0., 15., 15., 30.]));
    }

    #[test]
    fn copies_average_out_to_the_exact_edges() {
        assert_eq!(blended([4.2, 8., 12.2, 16.], [false; 4]), vec![([4., 8., 12., 16.], 1.)]);
        for edges in [[4., 8., 12., 16.], [0., 10.25, 100., 42.25], [3.5, -7.75, 103.9, 20.1], [0.2, 0.4, 0.6, 0.8]] {
            let mut mean = [0.; 4];
            for (copy, opacity) in blended(edges, [true; 4]) {
                for (mean, edge) in mean.iter_mut().zip(copy) {
                    *mean = *mean * (1. - opacity) + edge * opacity;
                }
            }
            for (mean, edge) in mean.iter().zip(edges) {
                assert!((mean - edge).abs() < 0.02, "{mean} {edge}");
            }
        }
    }

    #[test]
    fn gif_loops_and_delays_follow_winui() {
        assert_eq!(loop_count(b"..NETSCAPE2.0\x03\x01\xe8\x03\x00"), 1000);
        assert_eq!(loop_count(b"GIF89a without the extension"), 1);
        assert_eq!(frame_delay(Duration::from_millis(10)), Duration::from_millis(100));
        assert_eq!(frame_delay(Duration::from_millis(20)), Duration::from_millis(20));
        assert_eq!(next_frame(0, 0, 3, 1), Some((1, 0)));
        assert_eq!(next_frame(2, 0, 3, 1), None);
        assert_eq!(next_frame(2, 0, 3, 2), Some((0, 1)));
        assert_eq!(next_frame(2, 1, 3, 2), None);
        assert_eq!(next_frame(2, 7, 3, 0), Some((0, 8)));
    }
}
