//! WinUI 3's `ScrollView`: a [`ScrollViewer`] that also zooms and takes
//! programmatic scrolls, with `ScrollPresenter`'s timings.

use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, DispatchPhase, ElementId, Entity, FocusHandle, HitboxBehavior,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Refineable as _,
    RenderOnce, ScrollEvent, ScrollHandle, StyleRefinement, Styled, Window, canvas, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::{Ease, focus_rect, motion_ms};
use crate::{ScrollBarVisibility, ScrollViewer};
use crate::zoom::div;

// ScrollPresenter.h: s_offsetsChange* and s_zoomFactorChange*
const OFFSETS_MS_PER_PIXEL: f32 = 5.;
const ZOOM_MS_PER_UNIT: f32 = 250.;
const CHANGE_MIN_MS: f32 = 50.;
const CHANGE_MAX_MS: f32 = 1000.;
// Composition's easing for a key frame that names none
const DEFAULT_EASING: Ease = Ease::Bezier([0.41, 0.52, 0., 0.94]);
// ScrollPresenter.cpp c_scrollPresenterDefaultInertiaDecayRate
const DEFAULT_DECAY: f32 = 0.95;
// ScrollView::DoScroll: keys scroll by a velocity that decays this fast
const KEY_DECAY: f32 = 0.9995;
// InteractionTracker ignores velocity added at rest up to this
const MIN_VELOCITY: f32 = 30.;
// keyboard scrolls move half the viewport, paging keys all of it
const ARROW_PROPORTION: f32 = 0.5;
// one wheel notch with ctrl held
const WHEEL_ZOOM_STEP: f32 = 1.1;
// ScrollView's MinZoomFactor and MaxZoomFactor setters
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 10.;

/// `ScrollingScrollMode`. `Auto` and `Enabled` behave alike here: there is only
/// something to scroll when the content is larger than the view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollingScrollMode {
    Enabled,
    Disabled,
    #[default]
    Auto,
}

/// `ScrollingZoomMode`: whether the user can zoom (ctrl+wheel). Programmatic
/// zooms work either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollingZoomMode {
    Enabled,
    #[default]
    Disabled,
}

/// `ScrollingContentOrientation`: which way the content may outgrow the view.
/// `Vertical` (the default) holds it to the view's width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollingContentOrientation {
    #[default]
    Vertical,
    Horizontal,
    None,
    Both,
}

/// How a key frame is reached from the one before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollingEasing {
    /// Composition's own curve.
    Default,
    /// `StepEasingFunction(1)`: holds the previous value, then jumps.
    Step,
    /// A cubic bezier's control points x1, y1, x2, y2.
    Bezier([f32; 4]),
}

impl ScrollingEasing {
    fn apply(self, t: f32) -> f32 {
        match self {
            Self::Default => DEFAULT_EASING.apply(t),
            Self::Step => {
                if t >= 1. {
                    1.
                } else {
                    0.
                }
            }
            Self::Bezier(points) => Ease::Bezier(points).apply(t),
        }
    }
}

/// One key frame of a custom scroll animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollKeyFrame {
    /// Where in the animation it falls, 0 to 1.
    pub progress: f32,
    /// Horizontal and vertical offsets.
    pub offset: (f32, f32),
    pub easing: ScrollingEasing,
}

/// How a programmatic scroll gets to its target (`ScrollingAnimationMode`, and
/// what `ScrollAnimationStarting` lets a WinUI app swap in).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ScrollingAnimation {
    /// Jumps there.
    Disabled,
    /// 5ms a pixel, between 50 and 1000ms.
    #[default]
    Default,
    /// Your own key frames; the last should end on the target.
    KeyFrames { duration: Duration, frames: Vec<ScrollKeyFrame> },
}

#[derive(Debug)]
enum Motion {
    Frames { from: (f32, f32), frames: Vec<ScrollKeyFrame>, duration: Duration, start: Instant },
    Inertia { from: (f32, f32), velocity: (f32, f32), decay: f32, start: Instant },
    Zoom { from: f32, to: f32, center: (f32, f32), content: (f32, f32), duration: Duration, start: Instant },
}

/// A [`ScrollView`]'s offsets and zoom factor, and the scrolls in flight.
/// Offsets count pixels from the content's start, as WinUI's do.
pub struct ScrollViewState {
    handle: ScrollHandle,
    zoom: f32,
    motion: Option<Motion>,
    focus: Option<FocusHandle>,
}

impl Default for ScrollViewState {
    fn default() -> Self {
        Self { handle: ScrollHandle::new(), zoom: 1., motion: None, focus: None }
    }
}

impl ScrollViewState {
    pub fn new() -> Self {
        Self::default()
    }

    /// The handle the view scrolls through.
    pub fn handle(&self) -> &ScrollHandle {
        &self.handle
    }

    pub fn zoom_factor(&self) -> f32 {
        self.zoom
    }

    /// `HorizontalOffset` and `VerticalOffset`.
    pub fn offset(&self) -> (f32, f32) {
        let o = self.handle.offset();
        (-o.x.as_f32(), -o.y.as_f32())
    }

    /// `ScrollableWidth` and `ScrollableHeight`, as of the last frame.
    pub fn scrollable(&self) -> (f32, f32) {
        let max = self.handle.max_offset();
        (max.x.as_f32().max(0.), max.y.as_f32().max(0.))
    }

    /// The view's size, as of the last frame.
    pub fn viewport(&self) -> (f32, f32) {
        let size = self.handle.bounds().size;
        (size.width.as_f32(), size.height.as_f32())
    }

    /// `ScrollTo`.
    pub fn scroll_to(&mut self, horizontal: f32, vertical: f32, animation: ScrollingAnimation, cx: &mut Context<Self>) {
        let max = self.scrollable();
        let target = (horizontal.clamp(0., max.0), vertical.clamp(0., max.1));
        let from = self.offset();
        let (duration, frames) = match animation {
            ScrollingAnimation::Disabled => (Duration::ZERO, Vec::new()),
            ScrollingAnimation::Default => {
                let distance = (target.0 - from.0).hypot(target.1 - from.1);
                let frame = ScrollKeyFrame { progress: 1., offset: target, easing: ScrollingEasing::Default };
                (change_duration(distance, OFFSETS_MS_PER_PIXEL), vec![frame])
            }
            ScrollingAnimation::KeyFrames { duration, frames } => (duration, frames),
        };
        if duration.is_zero() || frames.is_empty() || cx.reduce_motion() {
            self.motion = None;
            self.set_offset(target);
        } else {
            self.motion = Some(Motion::Frames { from, frames, duration, start: Instant::now() });
        }
        cx.notify();
    }

    /// `ScrollBy`.
    pub fn scroll_by(&mut self, horizontal: f32, vertical: f32, animation: ScrollingAnimation, cx: &mut Context<Self>) {
        let (x, y) = self.offset();
        self.scroll_to(x + horizontal, y + vertical, animation, cx);
    }

    /// `AddScrollVelocity`, in pixels a second. `decay` is the share of the
    /// speed lost each second: `Some(0.)` keeps it up, `None` is 0.95.
    pub fn add_scroll_velocity(&mut self, horizontal: f32, vertical: f32, decay: Option<f32>, cx: &mut Context<Self>) {
        let now = Instant::now();
        let running = match &self.motion {
            Some(Motion::Inertia { velocity, decay, start, .. }) => {
                inertia_speed(*velocity, *decay, now.saturating_duration_since(*start).as_secs_f32())
            }
            _ => (0., 0.),
        };
        let velocity = (added_velocity(running.0, horizontal), added_velocity(running.1, vertical));
        let decay = decay.unwrap_or(DEFAULT_DECAY).clamp(0., 1.);
        self.motion = (velocity != (0., 0.)).then(|| Motion::Inertia { from: self.offset(), velocity, decay, start: now });
        cx.notify();
    }

    /// Scrolls `by` more, easing out like a keyboard scroll; repeated calls add up.
    pub(crate) fn glide_by(&mut self, horizontal: f32, vertical: f32, cx: &mut Context<Self>) {
        let now = Instant::now();
        let from = self.offset();
        let left = match &self.motion {
            Some(Motion::Inertia { velocity, decay, start, .. }) if *decay == KEY_DECAY => {
                let v = inertia_speed(*velocity, *decay, now.saturating_duration_since(*start).as_secs_f32());
                (v.0 / -(1. - KEY_DECAY).ln(), v.1 / -(1. - KEY_DECAY).ln())
            }
            _ => (0., 0.),
        };
        let max = self.scrollable();
        let distance = ((left.0 + horizontal).clamp(-from.0, max.0 - from.0), (left.1 + vertical).clamp(-from.1, max.1 - from.1));
        if cx.reduce_motion() {
            self.motion = None;
            self.set_offset((from.0 + distance.0, from.1 + distance.1));
        } else {
            let k = -(1. - KEY_DECAY).ln();
            self.motion = Some(Motion::Inertia { from, velocity: (distance.0 * k, distance.1 * k), decay: KEY_DECAY, start: now });
        }
        cx.notify();
    }

    /// `ZoomTo`, about `center` in the view's coordinates (its middle if `None`).
    pub fn zoom_to(&mut self, factor: f32, center: Option<(f32, f32)>, animation: ScrollingAnimation, cx: &mut Context<Self>) {
        let factor = factor.clamp(MIN_ZOOM, MAX_ZOOM);
        let size = self.viewport();
        let center = center.unwrap_or((size.0 / 2., size.1 / 2.));
        let content = content_point(self.offset(), center, self.zoom);
        let duration = match animation {
            ScrollingAnimation::Disabled => Duration::ZERO,
            _ if cx.reduce_motion() => Duration::ZERO,
            ScrollingAnimation::Default => change_duration((factor - self.zoom).abs(), ZOOM_MS_PER_UNIT),
            ScrollingAnimation::KeyFrames { duration, .. } => duration,
        };
        if duration.is_zero() {
            self.motion = None;
            self.zoom = factor;
            self.set_offset(anchored_offset(content, center, factor));
        } else {
            self.motion = Some(Motion::Zoom { from: self.zoom, to: factor, center, content, duration, start: Instant::now() });
        }
        cx.notify();
    }

    /// Stops any programmatic scroll or zoom where it is.
    pub fn stop(&mut self) {
        self.motion = None;
    }

    fn set_offset(&self, (x, y): (f32, f32)) {
        // gpui clamps this to the content as it next lays out
        self.handle.set_offset(point(px(-x.max(0.)), px(-y.max(0.))));
    }

    /// Moves to where the motion has got to; true while there is more to come.
    fn advance(&mut self, now: Instant) -> bool {
        let max = self.scrollable();
        let Some(motion) = &self.motion else { return false };
        let (offset, zoom, done) = match motion {
            Motion::Frames { from, frames, duration, start } => {
                let t = now.saturating_duration_since(*start).as_secs_f32() / duration.as_secs_f32();
                (key_frame_offset(*from, frames, t.min(1.)), None, t >= 1.)
            }
            Motion::Inertia { from, velocity, decay, start } => {
                let t = now.saturating_duration_since(*start).as_secs_f32();
                let moved = inertia_distance(*velocity, *decay, t);
                let offset = ((from.0 + moved.0).clamp(0., max.0), (from.1 + moved.1).clamp(0., max.1));
                let speed = inertia_speed(*velocity, *decay, t);
                let stuck = |at: f32, v: f32, max: f32| v == 0. || (v > 0. && at >= max) || (v < 0. && at <= 0.);
                // under half a pixel left to go
                let spent = *decay > 0. && speed.0.hypot(speed.1) < -(1. - *decay).ln() * 0.5;
                (offset, None, spent || (stuck(offset.0, speed.0, max.0) && stuck(offset.1, speed.1, max.1)))
            }
            Motion::Zoom { from, to, center, content, duration, start } => {
                let t = (now.saturating_duration_since(*start).as_secs_f32() / duration.as_secs_f32()).min(1.);
                let zoom = from + (to - from) * DEFAULT_EASING.apply(t);
                (anchored_offset(*content, *center, zoom), Some(zoom), t >= 1.)
            }
        };
        self.zoom = zoom.unwrap_or(self.zoom);
        self.set_offset(offset);
        if done {
            self.motion = None;
        }
        !done
    }
}

fn change_duration(distance: f32, ms_per_unit: f32) -> Duration {
    Duration::from_millis((distance * ms_per_unit).clamp(CHANGE_MIN_MS, CHANGE_MAX_MS) as u64)
}

/// The velocity along one axis after adding `added` to what is `running`.
fn added_velocity(running: f32, added: f32) -> f32 {
    if running != 0. {
        return running + added;
    }
    if added.abs() <= MIN_VELOCITY { 0. } else { added }
}

fn inertia_speed(v: (f32, f32), decay: f32, t: f32) -> (f32, f32) {
    let left = (1. - decay).powf(t);
    (v.0 * left, v.1 * left)
}

fn inertia_distance(v: (f32, f32), decay: f32, t: f32) -> (f32, f32) {
    // the integral of v * (1 - decay)^t
    let seconds = if decay <= 0. { t } else { (1. - (1. - decay).powf(t)) / -(1. - decay).ln() };
    (v.0 * seconds, v.1 * seconds)
}

fn key_frame_offset(from: (f32, f32), frames: &[ScrollKeyFrame], t: f32) -> (f32, f32) {
    let (mut at, mut value) = (0., from);
    for frame in frames {
        if t < frame.progress {
            let local = (t - at) / (frame.progress - at);
            let k = frame.easing.apply(local);
            return (value.0 + (frame.offset.0 - value.0) * k, value.1 + (frame.offset.1 - value.1) * k);
        }
        (at, value) = (frame.progress, frame.offset);
    }
    value
}

/// The unzoomed content point under `at` (view coordinates).
fn content_point(offset: (f32, f32), at: (f32, f32), zoom: f32) -> (f32, f32) {
    ((offset.0 + at.0) / zoom, (offset.1 + at.1) / zoom)
}

/// The offset that keeps `content` under `at` at this zoom.
fn anchored_offset(content: (f32, f32), at: (f32, f32), zoom: f32) -> (f32, f32) {
    ((content.0 * zoom - at.0).max(0.), (content.1 * zoom - at.1).max(0.))
}

type ZoomContent = Box<dyn FnOnce(f32, &mut Window, &mut App) -> AnyElement>;

/// A WinUI 3 `ScrollView`. Give it content that fits any zoom with
/// [`ScrollView::zoom_content`]: gpui can't scale elements, so the content
/// lays itself out at the zoom factor.
#[derive(IntoElement)]
pub struct ScrollView {
    id: ElementId,
    state: Option<Entity<ScrollViewState>>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
    zoom_content: Option<ZoomContent>,
    orientation: ScrollingContentOrientation,
    modes: (ScrollingScrollMode, ScrollingScrollMode),
    bars: (ScrollBarVisibility, ScrollBarVisibility),
    zoom_mode: ScrollingZoomMode,
    tab_stop: bool,
}

impl ScrollView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            state: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
            zoom_content: None,
            orientation: ScrollingContentOrientation::default(),
            modes: Default::default(),
            bars: Default::default(),
            zoom_mode: ScrollingZoomMode::default(),
            tab_stop: false,
        }
    }

    /// Keeps the offsets and zoom in your entity, to read and drive them.
    pub fn state(mut self, state: &Entity<ScrollViewState>) -> Self {
        self.state = Some(state.clone());
        self
    }

    /// Content built for the current zoom factor.
    pub fn zoom_content<E: IntoElement>(mut self, content: impl FnOnce(f32, &mut Window, &mut App) -> E + 'static) -> Self {
        self.zoom_content = Some(Box::new(move |zoom, window, cx| content(zoom, window, cx).into_any_element()));
        self
    }

    pub fn content_orientation(mut self, orientation: ScrollingContentOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn horizontal_scroll_mode(mut self, mode: ScrollingScrollMode) -> Self {
        self.modes.0 = mode;
        self
    }

    pub fn vertical_scroll_mode(mut self, mode: ScrollingScrollMode) -> Self {
        self.modes.1 = mode;
        self
    }

    /// `HorizontalScrollBarVisibility`.
    pub fn horizontal_bar(mut self, visibility: ScrollBarVisibility) -> Self {
        self.bars.0 = visibility;
        self
    }

    /// `VerticalScrollBarVisibility`.
    pub fn vertical_bar(mut self, visibility: ScrollBarVisibility) -> Self {
        self.bars.1 = visibility;
        self
    }

    pub fn zoom_mode(mut self, mode: ScrollingZoomMode) -> Self {
        self.zoom_mode = mode;
        self
    }

    /// `IsTabStop`: takes focus, and then the arrows, Page Up/Down, Home and End scroll.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }
}

impl Styled for ScrollView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ScrollView {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for ScrollView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = |name: &'static str| ElementId::NamedChild(Arc::new(self.id.clone()), name.into());
        let (state_key, viewer_key, focus_key) = (key("winui-scroll-view-state"), key("winui-scroll-view"), key("winui-scroll-view-box"));
        let state = match self.state.take() {
            Some(state) => state,
            None => window.use_keyed_state(state_key, cx, |_, cx| cx.new(|_| ScrollViewState::new())).read(cx).clone(),
        };
        if self.tab_stop && state.read(cx).focus.is_none() {
            let focus = cx.focus_handle().tab_stop(true);
            state.update(cx, |s, _| s.focus = Some(focus));
        }
        if state.update(cx, |s, _| s.advance(Instant::now())) {
            window.request_animation_frame();
        }
        let zoom = state.read(cx).zoom;
        let handle = state.read(cx).handle.clone();
        let focus = state.read(cx).focus.clone().filter(|_| self.tab_stop);

        let mut children = std::mem::take(&mut self.children);
        if let Some(build) = self.zoom_content.take() {
            children.push(build(zoom, window, cx));
        }
        let (h_mode, v_mode) = self.modes;
        // zoomed in, even width-bound content is wider than the view
        let horizontal = (self.orientation != ScrollingContentOrientation::Vertical || zoom > 1.) && h_mode != ScrollingScrollMode::Disabled;
        let viewer = ScrollViewer::new(viewer_key)
            .track_scroll(&handle)
            .horizontal(horizontal)
            .vertical(v_mode != ScrollingScrollMode::Disabled)
            .horizontal_bar(self.bars.0)
            .vertical_bar(self.bars.1)
            .size_full()
            .children(children);

        let ring = focus.as_ref().is_some_and(|f| f.is_focused(window)) && window.last_input_was_keyboard();
        let radius = cx.winui().radius(keys::CONTROL_CORNER_RADIUS);
        let mut outer = div().id(focus_key).relative();
        outer.style().refine(&self.style);
        outer
            .child(input_canvas(state.clone(), self.zoom_mode == ScrollingZoomMode::Enabled))
            .child(viewer)
            .when_some(focus, |d, focus| {
                let click = focus.clone();
                d.track_focus(&focus)
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| window.focus(&click, cx))
                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                        if state.update(cx, |s, cx| key_scroll(s, &event.keystroke.key, (horizontal, v_mode), cx)) {
                            cx.stop_propagation();
                        }
                    })
            })
            .when(ring, |d| d.child(focus_rect([px(0.); 4], radius, cx)))
    }
}

/// `ScrollView::DoScrollForKey`; true when the key scrolled.
fn key_scroll(
    s: &mut ScrollViewState,
    key: &str,
    (horizontal, v_mode): (bool, ScrollingScrollMode),
    cx: &mut Context<ScrollViewState>,
) -> bool {
    let (x, y) = s.offset();
    let max = s.scrollable();
    let (w, h) = s.viewport();
    let vertical = v_mode != ScrollingScrollMode::Disabled;
    let (dx, dy) = match key {
        "up" => (0., -h * ARROW_PROPORTION),
        "down" => (0., h * ARROW_PROPORTION),
        "pageup" => (0., -h),
        "pagedown" => (0., h),
        "left" => (-w * ARROW_PROPORTION, 0.),
        "right" => (w * ARROW_PROPORTION, 0.),
        "home" | "end" => {
            let end = key == "end";
            let to = if vertical { (x, if end { max.1 } else { 0. }) } else { (if end { max.0 } else { 0. }, y) };
            if to == (x, y) {
                return false;
            }
            s.scroll_to(to.0, to.1, ScrollingAnimation::Default, cx);
            return true;
        }
        _ => return false,
    };
    let can = |d: f32, at: f32, max: f32, on: bool| on && ((d < 0. && at > 0.) || (d > 0. && at < max));
    if !can(dx, x, max.0, horizontal) && !can(dy, y, max.1, vertical) {
        return false;
    }
    s.glide_by(dx, dy, cx);
    true
}

/// Sees the wheel and presses before the viewer: they end programmatic motion,
/// and ctrl+wheel zooms about the pointer.
fn input_canvas(state: Entity<ScrollViewState>, zooms: bool) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds: Bounds<Pixels>, hitbox, window, _| {
            let (wheel_state, wheel_box) = (state.clone(), hitbox.clone());
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !wheel_box.is_hovered(window) {
                    return;
                }
                let lines = event.delta.pixel_delta(px(1.)).y.as_f32();
                if !zooms || !event.modifiers.control || lines == 0. {
                    wheel_state.update(cx, |s, _| s.stop());
                    return;
                }
                let at = (event.position.x - bounds.origin.x, event.position.y - bounds.origin.y);
                // a notch is three lines; a touchpad's small deltas zoom in proportion
                let notches = if event.delta.precise() { lines / 48. } else { lines.signum() };
                let duration = Duration::from_millis(motion_ms(100, cx) as u64);
                wheel_state.update(cx, |s, cx| {
                    let to = match &s.motion {
                        Some(Motion::Zoom { to, .. }) => *to,
                        _ => s.zoom,
                    };
                    let animation = ScrollingAnimation::KeyFrames { duration, frames: Vec::new() };
                    s.zoom_to(to * WHEEL_ZOOM_STEP.powf(notches), Some((at.0.as_f32(), at.1.as_f32())), animation, cx);
                });
                cx.stop_propagation();
                window.refresh();
            });
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && hitbox.is_hovered(window) {
                    state.update(cx, |s, _| s.stop());
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(progress: f32, y: f32, easing: ScrollingEasing) -> ScrollKeyFrame {
        ScrollKeyFrame { progress, offset: (0., y), easing }
    }

    #[test]
    fn durations_follow_scroll_presenter() {
        assert_eq!(change_duration(2., OFFSETS_MS_PER_PIXEL), Duration::from_millis(50));
        assert_eq!(change_duration(100., OFFSETS_MS_PER_PIXEL), Duration::from_millis(500));
        assert_eq!(change_duration(5000., OFFSETS_MS_PER_PIXEL), Duration::from_millis(1000));
        assert_eq!(change_duration(2., ZOOM_MS_PER_UNIT), Duration::from_millis(500));
    }

    #[test]
    fn velocity_has_to_beat_the_threshold() {
        assert_eq!(added_velocity(0., 30.), 0.);
        assert_eq!(added_velocity(0., -30.), 0.);
        assert_eq!(added_velocity(0., 40.), 40.);
        assert_eq!(added_velocity(0., -100.), -100.);
        assert_eq!(added_velocity(70., 10.), 80.);
    }

    #[test]
    fn key_scroll_velocity_covers_its_distance() {
        // DoScroll's 7.600855902349023 per pixel at a 0.9995 decay
        let k = -(1. - KEY_DECAY).ln();
        assert!((k - 7.6009).abs() < 0.001);
        assert!((inertia_distance((0., 100. * k), KEY_DECAY, 10.).1 - 100.).abs() < 0.001);
        assert_eq!(inertia_distance((0., 40.), 0., 2.).1, 80.);
    }

    #[test]
    fn step_frames_jump() {
        let frames = [frame(0.5, 10., ScrollingEasing::Bezier([0., 0., 1., 1.])), frame(0.6, 90., ScrollingEasing::Step)];
        assert_eq!(key_frame_offset((0., 0.), &frames, 0.55).1, 10.);
        assert_eq!(key_frame_offset((0., 0.), &frames, 0.7).1, 90.);
        assert!((key_frame_offset((0., 0.), &frames, 0.25).1 - 5.).abs() < 0.01);
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        // ZoomTo(4) about the middle of the sample's 400x266 view
        let content = content_point((0., 0.), (200., 133.), 1.);
        assert_eq!(anchored_offset(content, (200., 133.), 4.), (600., 399.));
        assert_eq!(anchored_offset(content_point((600., 399.), (0., 0.), 4.), (0., 0.), 2.), (300., 199.5));
    }
}
