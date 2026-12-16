//! Per-element visual state: pointer interaction, and the animations that run
//! between template states. gpui styles snap, so controls ask this for the
//! colour or progress to paint this frame and request another frame while
//! anything is still moving.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, Entity, Hsla, MouseButton, Rgba, Window};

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

/// A value moving from `from` to `to`, shaped by `ease`.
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

/// Tracks pointer hover and press on `element` into `state`.
pub fn track_pointer<E: StatefulInteractiveElement>(element: E, state: &Entity<VisualState>) -> E {
    let hover = state.clone();
    let down = state.clone();
    let up = state.clone();
    let up_out = state.clone();
    element
        .on_hover(move |hovered, _, cx| {
            hover.update(cx, |s, cx| {
                s.hovered = *hovered;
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
    pub fn layers(self) -> Vec<gpui_kit::Div> {
        use gpui_kit::{div, px};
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

#[cfg(test)]
mod tests {
    use super::*;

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

/// The ChevronDown glyph (E70D) drawn as a path so it can turn: 0 points
/// down, 1 points up (E70E). The AnimatedIcon chevrons of Expander and
/// NavigationViewItem flip this way between their Off and On states.
pub fn chevron(turn: f32, size: gpui_kit::Pixels, color: Hsla) -> impl IntoElement {
    let em = size.as_f32();
    gpui_kit::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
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
