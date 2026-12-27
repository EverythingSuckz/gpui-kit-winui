//! Per-element visual state: pointer interaction, and the animations that run
//! between template states. gpui styles snap, so controls ask this for the
//! colour or progress to paint this frame and request another frame while
//! anything is still moving.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, Entity, Hsla, MouseButton, Rgba, Subscription, Window};

/// WinUI's `CommonStates` for a pointer-driven control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommonState {
    Normal,
    PointerOver,
    Pressed,
    Disabled,
}

impl CommonState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::PointerOver => "PointerOver",
            Self::Pressed => "Pressed",
            Self::Disabled => "Disabled",
        }
    }
}

#[derive(Default)]
pub struct VisualState {
    hovered: bool,
    pressed: bool,
    colors: HashMap<&'static str, ColorTrack>,
    scalars: HashMap<&'static str, ScalarTrack>,
}

struct ColorTrack {
    from: Hsla,
    to: Hsla,
    start: Instant,
    duration: Duration,
}

/// An easing curve, as XAML's `KeySpline` or Composition's cubic bezier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    /// Control points x1, y1, x2, y2.
    Bezier([f32; 4]),
}

impl Ease {
    pub fn apply(self, t: f32) -> f32 {
        match self {
            Self::Linear => t,
            Self::Bezier([x1, y1, x2, y2]) => cubic_bezier(x1, y1, x2, y2, t),
        }
    }
}

/// A critically damped spring in pixels. Unlike an eased track it keeps its speed
/// when it is sent elsewhere mid-way, so interrupted moves stay smooth.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spring {
    pub to: f32,
    offset: f32,
    speed: f32,
    start: Instant,
}

impl Spring {
    // halfway in 75ms, within 1% in 300ms
    const RATE: f32 = 22.;

    pub fn at(value: f32, now: Instant) -> Self {
        Self { to: value, offset: 0., speed: 0., start: now }
    }

    /// The offset from `to`, and its speed.
    fn sample(&self, now: Instant) -> (f32, f32) {
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        let slope = self.speed + Self::RATE * self.offset;
        let decay = (-Self::RATE * t).exp();
        let offset = self.offset + slope * t;
        (offset * decay, (slope - Self::RATE * offset) * decay)
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.to + self.sample(now).0
    }

    /// Pixels a second.
    pub fn speed(&self, now: Instant) -> f32 {
        self.sample(now).1
    }

    pub fn retarget(&self, to: f32, now: Instant) -> Self {
        let (offset, speed) = self.sample(now);
        Self { to, offset: self.to + offset - to, speed, start: now }
    }

    /// The same motion with its value `by` further on.
    pub fn moved(&self, by: f32, now: Instant) -> Self {
        let (offset, speed) = self.sample(now);
        Self { to: self.to, offset: offset + by, speed, start: now }
    }

    pub fn done(&self, now: Instant) -> bool {
        let (offset, speed) = self.sample(now);
        offset.abs() < 0.1 && speed.abs() < 5.
    }
}

/// A value moving from `from` to `to`, shaped by `ease`.
#[derive(Clone, Copy)]
pub struct ScalarTrack {
    pub from: f32,
    pub to: f32,
    pub start: Instant,
    pub duration: Duration,
    pub ease: Ease,
}

impl ScalarTrack {
    pub fn t(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32()).min(1.)
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * self.ease.apply(self.t(now))
    }

    pub fn done(&self, now: Instant) -> bool {
        self.t(now) >= 1.
    }
}

impl VisualState {
    /// The keyed visual state of the element `id`, kept across frames.
    pub fn of(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let key = ElementId::NamedChild(Arc::new(id.clone()), "winui-visual".into());
        window.use_keyed_state(key, cx, |_, _| Self::default())
    }

    /// The common state, the way WinUI's ButtonBase derives it: pressed only
    /// while the pointer that pressed is still over the control.
    pub fn common(&self, disabled: bool) -> CommonState {
        if disabled {
            CommonState::Disabled
        } else if self.pressed && self.hovered {
            CommonState::Pressed
        } else if self.hovered {
            CommonState::PointerOver
        } else {
            CommonState::Normal
        }
    }

    /// The colour to paint now for `key`, moving toward `target` over
    /// `duration_ms` whenever the target changes.
    pub fn color(&mut self, key: &'static str, target: Hsla, duration_ms: u32, now: Instant) -> Hsla {
        let duration = Duration::from_millis(duration_ms as u64);
        let track = self.colors.entry(key).or_insert(ColorTrack { from: target, to: target, start: now, duration });
        if track.to != target {
            track.from = track.current(now);
            track.to = target;
            track.start = now;
            track.duration = duration;
        }
        track.current(now)
    }

    /// The value to paint now for `key`, moving toward `target` over
    /// `duration_ms` whenever the target changes.
    pub fn scalar_to(&mut self, key: &'static str, target: f32, duration_ms: u32, ease: Ease, now: Instant) -> f32 {
        let duration = Duration::from_millis(duration_ms as u64);
        let track = self.scalars.entry(key).or_insert(ScalarTrack { from: target, to: target, start: now, duration, ease });
        if track.to != target {
            *track = ScalarTrack { from: track.value(now), to: target, start: now, duration, ease };
        }
        track.value(now)
    }

    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    pub fn is_pressed(&self) -> bool {
        self.pressed && self.hovered
    }

    /// Whether a press that started on the element is still down, wherever
    /// the pointer has gone since: a drag.
    pub fn is_held(&self) -> bool {
        self.pressed
    }

    pub fn scalar(&self, key: &'static str) -> Option<&ScalarTrack> {
        self.scalars.get(key)
    }

    pub fn set_scalar(&mut self, key: &'static str, track: ScalarTrack) {
        self.scalars.insert(key, track);
    }

    /// Whether anything still needs frames.
    pub fn animating(&self, now: Instant) -> bool {
        self.colors.values().any(|t| t.current(now) != t.to) || self.scalars.values().any(|t| !t.done(now))
    }
}

impl ColorTrack {
    fn current(&self, now: Instant) -> Hsla {
        let elapsed = now.saturating_duration_since(self.start);
        if self.duration.is_zero() || elapsed >= self.duration {
            return self.to;
        }
        let t = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        let (a, b): (Rgba, Rgba) = (self.from.to_rgb(), self.to.to_rgb());
        Rgba {
            r: a.r + (b.r - a.r) * t,
            g: a.g + (b.g - a.g) * t,
            b: a.b + (b.b - a.b) * t,
            a: a.a + (b.a - a.a) * t,
        }
        .into()
    }
}

/// Animation durations, or zero when the user asked for reduced motion.
pub fn motion_ms(duration_ms: u32, cx: &App) -> u32 {
    if cx.reduce_motion() { 0 } else { duration_ms }
}

/// Deferred priority of flyouts, lists and tips: above gpui-base's dialogs,
/// which start at 10, so one opened from a dialog isn't drawn under it.
pub(crate) const POPUP: usize = 50;

type Deactivated = Rc<dyn Fn(&mut Window, &mut App)>;

struct DeactivationWatch {
    run: Option<Deactivated>,
    _subscription: Subscription,
}

/// Runs `run` when the window loses focus, for as long as this is called on
/// each render: WinUI's light-dismiss popups close with their window's focus.
pub(crate) fn on_deactivate(owner: &ElementId, window: &mut Window, cx: &mut App, run: impl Fn(&mut Window, &mut App) + 'static) {
    let key = ElementId::NamedChild(Arc::new(owner.clone()), "winui-deactivation".into());
    let watch = window.use_keyed_state(key, cx, |window, cx| DeactivationWatch {
        run: None,
        _subscription: cx.observe_window_activation(window, |watch: &mut DeactivationWatch, window, cx| {
            if !window.is_window_active()
                && let Some(run) = watch.run.clone()
            {
                window.defer(cx, move |window, cx| run(window, cx));
            }
        }),
    });
    watch.update(cx, |watch, _| watch.run = Some(Rc::new(run)));
}

/// WinUI's focus rect as an overlay for a control whose own fill is see-through
/// (a shadow ring would show through it). `margin` is how far it reaches out of
/// the parent on each side: left, top, right, bottom.
pub(crate) fn focus_rect(margin: [gpui_kit::Pixels; 4], radius: gpui_kit::Pixels, cx: &App) -> crate::zoom::Div {
    use crate::ActiveWinUiTheme as _;
    use crate::tokens::keys;
    use gpui_kit::{ParentElement as _, Styled as _, px};
    let theme = cx.winui();
    let [l, t, r, b] = margin;
    div()
        .absolute()
        .left(-l)
        .top(-t)
        .right(-r)
        .bottom(-b)
        .rounded(radius)
        .border_2()
        .border_color(theme.color(keys::FOCUS_STROKE_COLOR_OUTER))
        .child(
            div()
                .size_full()
                .rounded((radius - px(2.)).max(px(0.)))
                .border_1()
                .border_color(theme.color(keys::FOCUS_STROKE_COLOR_INNER)),
        )
}

/// Tracks pointer hover and press on `element` into `state`.
pub fn track_pointer<E: StatefulInteractiveElement>(element: E, state: &Entity<VisualState>) -> E {
    let hover = state.clone();
    let down = state.clone();
    let up = state.clone();
    let up_out = state.clone();
    element
        .on_hover(move |hovered, window, cx| {
            // a touch moves gpui's pointer but never leaves: no PointerOver for touch, as in WinUI
            let hovered = *hovered && !window.last_input_was_touch();
            hover.update(cx, |s, cx| {
                s.hovered = hovered;
                cx.notify();
            })
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            down.update(cx, |s, cx| {
                s.pressed = true;
                cx.notify();
            })
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            up.update(cx, |s, cx| {
                s.pressed = false;
                cx.notify();
            })
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            up_out.update(cx, |s, cx| {
                s.pressed = false;
                cx.notify();
            })
        })
}

/// Tracks presses on the parent into `state`, even ones its children stop
/// from bubbling (a slider thumb's drag, say). Fills the parent; add it last.
pub fn track_press(state: &Entity<VisualState>) -> impl IntoElement + use<> {
    use gpui_kit::{DispatchPhase, HitboxBehavior, MouseDownEvent, MouseUpEvent, canvas};
    let state = state.clone();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let down = state.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                    down.update(cx, |s, cx| {
                        s.pressed = true;
                        cx.notify();
                    });
                }
            });
            let up = state.clone();
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left && up.read(cx).pressed {
                    up.update(cx, |s, cx| {
                        s.pressed = false;
                        cx.notify();
                    });
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Cubic bezier easing with control points (x1, y1) and (x2, y2), like
/// XAML's `KeySpline` and Composition's `CubicBezierEasingFunction`.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let bez = |a: f32, b: f32, s: f32| 3. * a * s * (1. - s).powi(2) + 3. * b * s * s * (1. - s) + s.powi(3);
    // solve x(s) = t by bisection; x is monotonic for x1, x2 in [0, 1]
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.;
        if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.)
}

/// A WinUI `Border`/`ContentPresenter` background and border, painted as
/// layers behind the content. The host element must not have a gpui border
/// of its own: pad it by `widths` instead.
pub struct Chrome {
    pub fill: Hsla,
    pub stroke: crate::tokens::Stroke,
    /// Left, top, right, bottom.
    pub widths: [gpui_kit::Pixels; 4],
    pub radius: gpui_kit::Pixels,
    /// `BackgroundSizing="InnerBorderEdge"`: the fill stops inside the border
    /// instead of running under it.
    pub inner_fill: bool,
}

impl Chrome {
    pub fn layers(self) -> Vec<crate::zoom::Div> {
        use gpui_kit::px;
        let [l, t, r, b] = self.widths;
        let fill = if self.inner_fill {
            div().absolute().left(l).top(t).right(r).bottom(b).rounded(self.radius - t).bg(self.fill)
        } else {
            div().absolute().inset_0().rounded(self.radius).bg(self.fill)
        };
        let layer = |color: Hsla, [l, t, r, b]: [gpui_kit::Pixels; 4]| {
            div().absolute().inset_0().rounded(self.radius).border_color(color).border_l(l).border_t(t).border_r(r).border_b(b)
        };
        let s = self.stroke;
        if s.edge == s.color {
            return vec![fill, layer(s.color, self.widths)];
        }
        // gpui borders take one colour; the gradient's distinct first row is its own layer so the corners meet
        let zero = px(0.);
        let (body, edge) = if s.edge_at_bottom {
            ([l, t, r, zero], [zero, zero, zero, b])
        } else {
            ([l, zero, r, b], [zero, t, zero, zero])
        };
        vec![fill, layer(s.color, body), layer(s.edge, edge)]
    }
}

/// The ChevronDown glyph (E70D) drawn as a path so it can turn: 0 points
/// down, 1 points up (E70E). The AnimatedIcon chevrons of Expander and
/// NavigationViewItem flip this way between their Off and On states.
pub fn chevron(turn: f32, size: gpui_kit::Pixels, color: Hsla) -> impl IntoElement {
    let em = size.as_f32();
    gpui_kit::canvas(
        |bounds, _, _| crate::zoom::place(bounds),
        move |_, (bounds, scale), window, _| {
            let em = em * scale;
            let options = gpui_kit::StrokeOptions {
                line_width: em / 16.,
                line_cap: gpui_kit::LineCap::Round,
                line_join: gpui_kit::LineJoin::Round,
                ..Default::default()
            };
            let mut path = gpui_kit::PathBuilder::stroke(gpui_kit::px(em / 16.))
                .with_style(gpui_kit::PathStyle::Stroke(options));
            // the glyph's centre line in em units, rotated about the em box centre
            let (sin, cos) = (turn * std::f32::consts::PI).sin_cos();
            let at = |x: f32, y: f32| {
                let (dx, dy) = (x - 0.5, y - 0.5);
                bounds.origin
                    + gpui_kit::point(gpui_kit::px((0.5 + dx * cos - dy * sin) * em), gpui_kit::px((0.5 + dx * sin + dy * cos) * em))
            };
            path.move_to(at(0.15625, 0.34375));
            path.line_to(at(0.5, 0.6875));
            path.line_to(at(0.84375, 0.34375));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .size(size)
}

enum Gear {
    M(f32, f32),
    L(f32, f32),
    C(f32, f32, f32, f32, f32, f32),
    Z,
}

// AnimatedSettingsVisualSource's gear (four nested rings: teeth, cutout, hub,
// hole), centred, in 1/16 em; Lottie draws the curves as control, control, end
use Gear::{C, L, M, Z};
use crate::zoom::div;
#[allow(clippy::approx_constant)]
const GEAR: &[Gear] = &[
    M(-6.979, -2.258),
    C(-6.66, -3.243, -6.136, -4.147, -5.443, -4.914),
    C(-5.326, -5.044, -5.142, -5.09, -4.978, -5.031),
    L(-3.323, -4.44),
    C(-2.874, -4.28, -2.38, -4.513, -2.22, -4.962),
    C(-2.204, -5.006, -2.192, -5.051, -2.184, -5.097),
    L(-1.869, -6.828),
    C(-1.838, -7., -1.705, -7.137, -1.534, -7.173),
    C(-1.033, -7.28, -0.52, -7.333, 0., -7.333),
    C(0.52, -7.333, 1.033, -7.279, 1.533, -7.173),
    C(1.704, -7.137, 1.836, -7., 1.867, -6.828),
    L(2.183, -5.097),
    C(2.269, -4.628, 2.718, -4.318, 3.187, -4.403),
    C(3.233, -4.411, 3.278, -4.424, 3.322, -4.44),
    L(4.977, -5.031),
    C(5.141, -5.09, 5.326, -5.044, 5.443, -4.914),
    C(6.136, -4.147, 6.66, -3.243, 6.979, -2.258),
    C(7.033, -2.092, 6.98, -1.909, 6.847, -1.796),
    L(5.506, -0.658),
    C(5.143, -0.35, 5.099, 0.196, 5.407, 0.559),
    C(5.437, 0.595, 5.47, 0.628, 5.506, 0.658),
    L(6.847, 1.797),
    C(6.98, 1.91, 7.033, 2.092, 6.979, 2.258),
    C(6.66, 3.243, 6.136, 4.148, 5.443, 4.915),
    C(5.326, 5.045, 5.141, 5.091, 4.977, 5.032),
    L(3.322, 4.44),
    C(2.873, 4.28, 2.38, 4.513, 2.22, 4.962),
    C(2.204, 5.006, 2.191, 5.052, 2.183, 5.098),
    L(1.867, 6.829),
    C(1.836, 7.001, 1.704, 7.137, 1.533, 7.173),
    C(1.033, 7.279, 0.52, 7.334, 0., 7.334),
    C(-0.52, 7.334, -1.033, 7.28, -1.534, 7.173),
    C(-1.705, 7.137, -1.838, 7., -1.869, 6.828),
    L(-2.184, 5.098),
    C(-2.269, 4.629, -2.718, 4.318, -3.187, 4.404),
    C(-3.233, 4.412, -3.279, 4.424, -3.323, 4.44),
    L(-4.978, 5.032),
    C(-5.142, 5.091, -5.326, 5.045, -5.443, 4.915),
    C(-6.136, 4.148, -6.66, 3.243, -6.979, 2.258),
    C(-7.033, 2.092, -6.981, 1.91, -6.848, 1.797),
    L(-5.507, 0.658),
    C(-5.144, 0.35, -5.099, -0.195, -5.407, -0.558),
    C(-5.437, -0.594, -5.471, -0.628, -5.507, -0.658),
    L(-6.848, -1.796),
    C(-6.981, -1.909, -7.033, -2.092, -6.979, -2.258),
    Z,
    M(-6.064, -2.263),
    L(-4.948, -1.315),
    C(-4.877, -1.254, -4.811, -1.188, -4.75, -1.117),
    C(-4.133, -0.391, -4.222, 0.698, -4.948, 1.315),
    L(-6.064, 2.263),
    C(-5.812, 2.938, -5.449, 3.565, -4.99, 4.12),
    L(-3.613, 3.628),
    C(-3.525, 3.596, -3.434, 3.572, -3.342, 3.555),
    C(-2.404, 3.384, -1.506, 4.005, -1.335, 4.943),
    L(-1.073, 6.382),
    C(-0.721, 6.441, -0.362, 6.471, 0., 6.471),
    C(0.362, 6.471, 0.72, 6.441, 1.072, 6.382),
    L(1.335, 4.943),
    C(1.352, 4.851, 1.375, 4.76, 1.407, 4.672),
    C(1.728, 3.775, 2.715, 3.307, 3.613, 3.628),
    L(4.99, 4.12),
    C(5.448, 3.565, 5.812, 2.938, 6.064, 2.263),
    L(4.948, 1.315),
    C(4.877, 1.254, 4.81, 1.188, 4.749, 1.117),
    C(4.132, 0.391, 4.222, -0.698, 4.948, -1.315),
    L(6.064, -2.263),
    C(5.812, -2.938, 5.448, -3.565, 4.99, -4.12),
    L(3.613, -3.627),
    C(3.525, -3.595, 3.434, -3.572, 3.342, -3.555),
    C(2.405, -3.384, 1.506, -4.005, 1.335, -4.942),
    L(1.072, -6.382),
    C(0.72, -6.441, 0.362, -6.471, 0., -6.471),
    C(-0.362, -6.471, -0.721, -6.441, -1.073, -6.382),
    L(-1.335, -4.943),
    C(-1.352, -4.851, -1.376, -4.759, -1.408, -4.671),
    C(-1.729, -3.774, -2.716, -3.306, -3.613, -3.627),
    L(-4.99, -4.12),
    C(-5.449, -3.565, -5.812, -2.938, -6.064, -2.263),
    Z,
    M(-2.157, 0.),
    C(-2.157, -1.191, -1.191, -2.157, 0., -2.157),
    C(1.191, -2.157, 2.157, -1.191, 2.157, 0.),
    C(2.157, 1.191, 1.191, 2.157, 0., 2.157),
    C(-1.191, 2.157, -2.157, 1.191, -2.157, 0.),
    Z,
    M(-1.294, 0.),
    C(-1.294, 0.715, -0.715, 1.294, 0., 1.294),
    C(0.715, 1.294, 1.294, 0.715, 1.294, 0.),
    C(1.294, -0.715, 0.715, -1.294, 0., -1.294),
    C(-0.715, -1.294, -1.294, -0.715, -1.294, 0.),
    Z,
];

/// The settings gear of WinUI's AnimatedSettingsVisualSource, turned
/// `degrees` clockwise about its centre.
pub fn settings_gear(degrees: f32, size: gpui_kit::Pixels, color: Hsla) -> impl IntoElement {
    let em = size.as_f32();
    gpui_kit::canvas(
        |bounds, _, _| crate::zoom::place(bounds),
        move |_, (bounds, scale), window, _| {
            let em = em * scale;
            let (sin, cos) = degrees.to_radians().sin_cos();
            let at = |x: f32, y: f32| {
                let scale = em / 16.;
                bounds.origin
                    + gpui_kit::point(
                        gpui_kit::px(em / 2. + (x * cos - y * sin) * scale),
                        gpui_kit::px(em / 2. + (x * sin + y * cos) * scale),
                    )
            };
            let mut path = gpui_kit::PathBuilder::fill();
            for op in GEAR {
                match *op {
                    M(x, y) => path.move_to(at(x, y)),
                    L(x, y) => path.line_to(at(x, y)),
                    C(ax, ay, bx, by, x, y) => path.cubic_bezier_to(at(x, y), at(ax, ay), at(bx, by)),
                    Z => path.close(),
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .size(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_spring_keeps_its_speed_and_target() {
        let t0 = Instant::now();
        let spring = Spring::at(0., t0).retarget(100., t0);
        let mid = t0 + Duration::from_millis(60);
        let moved = spring.moved(40., mid);
        assert!((moved.value(mid) - spring.value(mid) - 40.).abs() < 0.01);
        assert!((moved.sample(mid).1 - spring.sample(mid).1).abs() < 0.01);
        assert!((moved.value(t0 + Duration::from_secs(1)) - 100.).abs() < 0.1);
    }

    #[test]
    fn colours_move_toward_a_new_target_and_settle() {
        let mut s = VisualState::default();
        let t0 = Instant::now();
        let a = gpui_kit::hsla(0., 0., 0., 1.);
        let b = gpui_kit::hsla(0., 0., 1., 1.);
        assert_eq!(s.color("bg", a, 100, t0), a);
        let mid = s.color("bg", b, 100, t0 + Duration::from_millis(1));
        assert!(mid.l < 0.1, "starts from the old colour");
        let half = s.color("bg", b, 100, t0 + Duration::from_millis(51));
        assert!((half.l - 0.5).abs() < 0.1);
        assert!(s.animating(t0 + Duration::from_millis(51)));
        assert_eq!(s.color("bg", b, 100, t0 + Duration::from_millis(200)), b);
        assert!(!s.animating(t0 + Duration::from_millis(200)));
    }

    #[test]
    fn cubic_bezier_matches_its_endpoints_and_shape() {
        assert!(cubic_bezier(0.55, 0., 0., 1., 0.).abs() < 1e-3);
        assert!((cubic_bezier(0.55, 0., 0., 1., 1.) - 1.).abs() < 1e-3);
        assert!(cubic_bezier(0.55, 0., 0., 1., 0.25) < 0.25);
        assert!(cubic_bezier(0.55, 0., 0., 1., 0.75) > 0.9);
    }
}
