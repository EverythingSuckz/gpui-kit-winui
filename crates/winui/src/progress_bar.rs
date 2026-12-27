use std::sync::Arc;

use gpui_kit::{
    App, ElementId, Hsla, IntoElement, ParentElement as _, Pixels, Refineable as _, RenderOnce, StyleRefinement, Styled, Window, px, relative,
};
use web_time::Instant;

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::cubic_bezier;
use crate::zoom::div;

// the indeterminate storyboard loops every 2s; both indicators move as
// fractions of the bar's width (ProgressBar.xaml, sized in
// ProgressBar.cpp: 40% and 60% of the width).
const PERIOD: f32 = 2.;
const FIRST_WIDTH: f32 = 0.4;
const SECOND_WIDTH: f32 = 0.6;

/// A WinUI 3 ProgressBar: a 1px track under a 3px rounded indicator. Indeterminate
/// bars sweep two indicators; paused and error bars keep the indicator's colour
/// for the state (WinUI's paused and error templates drop the sweep).
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    value: f64,
    minimum: f64,
    maximum: f64,
    indeterminate: bool,
    show_paused: bool,
    show_error: bool,
    style: StyleRefinement,
}

impl ProgressBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: 0.,
            minimum: 0.,
            maximum: 100.,
            indeterminate: false,
            show_paused: false,
            show_error: false,
            style: StyleRefinement::default(),
        }
    }

    /// `Value`, kept within `minimum..=maximum`.
    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    /// `Minimum`, 0 by default.
    pub fn minimum(mut self, minimum: f64) -> Self {
        self.minimum = minimum;
        self
    }

    /// `Maximum`, 100 by default.
    pub fn maximum(mut self, maximum: f64) -> Self {
        self.maximum = maximum;
        self
    }

    /// `IsIndeterminate`.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// `ShowPaused`: the paused colour.
    pub fn show_paused(mut self, show: bool) -> Self {
        self.show_paused = show;
        self
    }

    /// `ShowError`: the error colour; takes precedence over paused.
    pub fn show_error(mut self, show: bool) -> Self {
        self.show_error = show;
        self
    }
}

impl Styled for ProgressBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// The two indicators' left edges as fractions of the bar's width, `phase`
/// seconds into the loop.
fn sweep(phase: f32) -> (f32, f32) {
    let ease = |t: f32| cubic_bezier(0.4, 0., 0.6, 1., t);
    let phase = phase % PERIOD;
    // first: -100% to 300% of its own width over 1.5s, then held
    let (start, end) = (-FIRST_WIDTH, 3. * FIRST_WIDTH);
    let first = if phase < 1.5 { start + (end - start) * ease(phase / 1.5) } else { end };
    // second: held at -150% of its width for 0.75s, then to 166%
    let (start, end) = (-1.5 * SECOND_WIDTH, 1.66 * SECOND_WIDTH);
    let second = if phase < 0.75 { start } else { start + (end - start) * ease((phase - 0.75) / 1.25) };
    (first, second)
}

fn indicator(left: f32, width: f32, radius: Pixels, fill: Hsla) -> crate::zoom::Div {
    div().absolute().top_0().bottom_0().left(relative(left)).w(relative(width)).rounded(radius).bg(fill)
}

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (track, fill, height, track_height, radius, track_radius) = {
            let t = cx.winui();
            let fill = if self.show_error {
                t.color(keys::PROGRESS_BAR_ERROR_FOREGROUND_COLOR)
            } else if self.show_paused {
                t.color(keys::PROGRESS_BAR_PAUSED_FOREGROUND_COLOR)
            } else {
                t.color(keys::PROGRESS_BAR_FOREGROUND)
            };
            (
                t.color(keys::PROGRESS_BAR_BACKGROUND),
                fill,
                t.number(keys::PROGRESS_BAR_MIN_HEIGHT),
                t.number(keys::PROGRESS_BAR_TRACK_HEIGHT),
                t.radius(keys::PROGRESS_BAR_CORNER_RADIUS),
                t.radius(keys::PROGRESS_BAR_TRACK_CORNER_RADIUS),
            )
        };
        let mut root = div().relative().w_full().h(px(height)).overflow_hidden().rounded(radius);
        if self.indeterminate {
            if self.show_paused || self.show_error {
                root = root.child(indicator(0., 1., radius, fill));
            } else {
                window.request_animation_frame();
                let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-progress-bar".into());
                let started = *window.use_keyed_state(key, cx, |_, _| Instant::now()).read(cx);
                let (first, second) = sweep(started.elapsed().as_secs_f32());
                root = root.child(indicator(first, FIRST_WIDTH, radius, fill)).child(indicator(second, SECOND_WIDTH, radius, fill));
            }
        } else {
            root = root.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((height - track_height) / 2.))
                    .h(px(track_height))
                    .rounded(track_radius)
                    .bg(track)
                    ,
            );
            let span = self.maximum - self.minimum;
            let fraction =
                if span.abs() > f64::EPSILON { (self.value.clamp(self.minimum, self.maximum) - self.minimum) / span } else { 0. };
            root = root.child(indicator(0., fraction as f32, radius, fill));
        }
        root.style().refine(&self.style);
        root
    }
}
