use std::f32::consts::TAU;
use std::sync::OnceLock;
use web_time::Instant;

use gpui_kit::{
    App, Bounds, Hsla, IntoElement, ParentElement as _, PathBuilder, Pixels, Refineable as _, RenderOnce, StyleRefinement,
    Styled, Window, canvas, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::cubic_bezier;
use crate::zoom::div;

const SIZE: f32 = 32.;
// the Lottie's 80x80 visual: a radius 35 ellipse stroked 7.5 wide, stretched
// to the control
const RADIUS: f32 = 35. / 80.;
const STROKE: f32 = 7.5 / 80.;
const PERIOD: f32 = 2.;

/// A WinUI 3 indeterminate ProgressRing: an accent arc that turns while its
/// sweep grows and shrinks. Inactive, it keeps its size and draws nothing
/// (the template's Inactive state sets Opacity 0).
#[derive(IntoElement)]
pub struct ProgressRing {
    active: bool,
    value: Option<f32>,
    background: Option<Hsla>,
    style: StyleRefinement,
}

impl ProgressRing {
    pub fn new() -> Self {
        Self { active: true, value: None, background: None, style: StyleRefinement::default() }
    }

    /// `IsActive`.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// `IsIndeterminate="False"` with `Value` from 0 to 100: the arc runs
    /// clockwise from the top.
    pub fn value(mut self, value: f64) -> Self {
        self.value = Some((value as f32 / 100.).clamp(0., 1.));
        self
    }

    /// `Background`: the full ring under the arc.
    pub fn background(mut self, colour: impl Into<Hsla>) -> Self {
        self.background = Some(colour.into());
        self
    }
}

impl Default for ProgressRing {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for ProgressRing {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ProgressRing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colour = cx.winui().color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
        let (active, value, background) = (self.active, self.value, self.background);
        if active && value.is_none() {
            window.request_animation_frame();
        }
        static START: OnceLock<Instant> = OnceLock::new();
        let elapsed = START.get_or_init(Instant::now).elapsed().as_secs_f32();
        let mut root = div().flex_none().w(px(SIZE)).h(px(SIZE)).child(
            canvas(
                |bounds, _, _| crate::zoom::place(bounds).0,
                move |_, bounds: Bounds<Pixels>, window, _| {
                    if !active {
                        return;
                    }
                    let (start, sweep) = match value {
                        Some(v) => (-TAU / 4., v * TAU),
                        None => {
                            // each 2s loop turns 900deg while the arc's end runs to half the circle, then its start catches up
                            let phase = (elapsed / PERIOD).fract();
                            let e = |t: f32| cubic_bezier(0.167, 0.167, 0.833, 0.833, t);
                            let (half, t) = if phase < 0.5 { (0., phase * 2.) } else { (1., phase * 2. - 1.) };
                            let turn = (half + e(t)) * 1.25;
                            let (trim_start, trim_end) = if half == 0. { (0., 0.5 * e(t)) } else { (0.5 * e(t), 0.5) };
                            ((turn + trim_start) * TAU, ((trim_end - trim_start) * TAU).max(0.05))
                        }
                    };
                    let size = f32::from(bounds.size.width.min(bounds.size.height));
                    let (radius, stroke) = (size * RADIUS, size * STROKE);
                    let segments = |sweep: f32| ((sweep / TAU) * (radius * 2.).max(96.)).ceil().max(2.) as usize;
                    let centre = bounds.center();
                    let at = |a: f32| point(centre.x + px(radius * a.cos()), centre.y + px(radius * a.sin()));
                    if let Some(bg) = background {
                        let mut ring = PathBuilder::stroke(px(stroke));
                        let n = segments(TAU);
                        ring.move_to(at(0.));
                        for i in 1..=n {
                            ring.line_to(at(TAU * i as f32 / n as f32));
                        }
                        if let Ok(ring) = ring.build() {
                            window.paint_path(ring, bg);
                        }
                    }
                    if sweep <= 0. {
                        return;
                    }
                    let steps = segments(sweep);
                    let mut path = PathBuilder::stroke(px(stroke));
                    path.move_to(at(start));
                    for i in 1..=steps {
                        path.line_to(at(start + sweep * i as f32 / steps as f32));
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, colour);
                    }
                    for a in [start, start + sweep] {
                        let p = at(a);
                        let mut cap = PathBuilder::fill();
                        let r = stroke / 2.;
                        cap.move_to(point(p.x + px(r), p.y));
                        for i in 1..=24 {
                            let t = i as f32 / 24. * TAU;
                            cap.line_to(point(p.x + px(r * t.cos()), p.y + px(r * t.sin())));
                        }
                        cap.close();
                        if let Ok(cap) = cap.build() {
                            window.paint_path(cap, colour);
                        }
                    }
                },
            )
            .size_full(),
        );
        root.style().refine(&self.style);
        root
    }
}
