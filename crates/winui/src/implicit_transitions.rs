//! WinUI's implicit transitions: a value that changes is animated to, by itself.
use std::time::Duration;

use gpui_kit::{App, ElementId, Hsla, Rgba, Window};
use web_time::Instant;

use crate::visual::{Ease, motion_ms};

/// PropertyTransitions.cpp
const EASE: Ease = Ease::Bezier([0.8, 0., 0.2, 1.]);

struct Track<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    start: Instant,
    duration: Duration,
}

impl<const N: usize> Track<N> {
    fn value(&self, now: Instant, ease: Ease) -> [f32; N] {
        let t = match self.duration.is_zero() {
            true => 1.,
            false => (now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32()).min(1.),
        };
        let t = ease.apply(t);
        std::array::from_fn(|i| if t >= 1. { self.to[i] } else { self.from[i] + (self.to[i] - self.from[i]) * t })
    }
}

/// The value to draw now: `to` jumps in the components that aren't `animated`.
fn follow<const N: usize>(
    id: impl Into<ElementId>,
    to: [f32; N],
    animated: [bool; N],
    duration: Duration,
    ease: Ease,
    window: &mut Window,
    cx: &mut App,
) -> [f32; N] {
    let now = Instant::now();
    let duration = Duration::from_millis(motion_ms(duration.as_millis() as u32, cx).into());
    let track = window.use_keyed_state(id, cx, |_, _| Track { from: to, to, start: now, duration: Duration::ZERO });
    let (value, done) = track.update(cx, |track, _| {
        if track.to != to {
            let shown = track.value(now, ease);
            let from = std::array::from_fn(|i| if animated[i] { shown[i] } else { to[i] });
            *track = Track { from, to, start: now, duration };
        }
        let value = track.value(now, ease);
        (value, value == track.to)
    });
    if !done {
        window.request_animation_frame();
    }
    value
}

/// `ScalarTransition`, for an `OpacityTransition` or a `RotationTransition`.
#[derive(Clone, Copy, Debug)]
pub struct ScalarTransition {
    pub duration: Duration,
}

impl Default for ScalarTransition {
    fn default() -> Self {
        Self { duration: Duration::from_millis(300) }
    }
}

impl ScalarTransition {
    /// What to draw `value` as this frame: when it changes, it moves there from
    /// where it is. `id` names the property.
    pub fn animate(self, id: impl Into<ElementId>, value: f32, window: &mut Window, cx: &mut App) -> f32 {
        follow(id, [value], [true], self.duration, EASE, window, cx)[0]
    }
}

/// `Vector3Transition`, for a `ScaleTransition` or a `TranslationTransition`.
#[derive(Clone, Copy, Debug)]
pub struct Vector3Transition {
    pub duration: Duration,
    /// `Components`: whether X, Y and Z animate. Those that don't jump.
    pub components: [bool; 3],
}

impl Default for Vector3Transition {
    fn default() -> Self {
        Self { duration: Duration::from_millis(300), components: [true; 3] }
    }
}

impl Vector3Transition {
    /// See [`ScalarTransition::animate`].
    pub fn animate(self, id: impl Into<ElementId>, value: [f32; 3], window: &mut Window, cx: &mut App) -> [f32; 3] {
        follow(id, value, self.components, self.duration, EASE, window, cx)
    }
}

/// `BrushTransition`, for a `BackgroundTransition`.
#[derive(Clone, Copy, Debug)]
pub struct BrushTransition {
    pub duration: Duration,
}

impl Default for BrushTransition {
    fn default() -> Self {
        Self { duration: Duration::from_millis(150) }
    }
}

impl BrushTransition {
    /// See [`ScalarTransition::animate`].
    pub fn animate(self, id: impl Into<ElementId>, color: impl Into<Hsla>, window: &mut Window, cx: &mut App) -> Hsla {
        let Rgba { r, g, b, a } = color.into().into();
        let [r, g, b, a] = follow(id, [r, g, b, a], [true; 4], self.duration, Ease::Linear, window, cx);
        Rgba { r, g, b, a }.into()
    }
}
