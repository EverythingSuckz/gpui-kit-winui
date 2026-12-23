//! Fingers. gpui turns a touch that moves into scroll events for everything
//! under the point where it started; WinUI gives it to one element until it lifts.

use std::collections::VecDeque;
use std::time::Duration;
use web_time::Instant;

use gpui_kit::{App, DispatchPhase, Hitbox, Pixels, PlatformInput, Point, ScrollEvent, ScrollSource, TouchDragEvent, TouchEvent, TouchId, TouchPhase, Window, point, px};

/// Whose the current pan is, as one control sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pan {
    /// Another control's, or nobody's.
    #[default]
    Free,
    /// Down on the control, not moving yet.
    Undecided,
    Taken,
    /// Lifted; what follows is gpui's momentum.
    Coasting,
}

/// What a pan the control has taken does, by how far it moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PanStep {
    Drag(Point<Pixels>),
    Release(Point<Pixels>),
    Coast(Point<Pixels>),
    Cancel,
}

impl Pan {
    /// The part of `event` that is this control's, if any. A pan is offered to
    /// `wants` once, as it starts to move, when it began `over` the control.
    /// Call in the bubble phase and stop the event when this returns a step.
    pub(crate) fn follow(&mut self, event: &ScrollEvent, over: bool, wants: impl FnOnce(Point<Pixels>) -> bool) -> Option<PanStep> {
        if event.source != ScrollSource::Touch {
            return None;
        }
        let delta = event.delta.pixel_delta(px(1.));
        if event.touch_phase == TouchPhase::Started {
            *self = if over { Self::Undecided } else { Self::Free };
        }
        if *self == Self::Undecided && delta != Point::default() {
            *self = if wants(delta) { Self::Taken } else { Self::Free };
        }
        let lifts = matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
        match self {
            Self::Free => None,
            Self::Undecided => {
                if lifts {
                    *self = Self::Free;
                }
                None
            }
            Self::Coasting => Some(PanStep::Coast(delta)),
            Self::Taken if lifts => {
                *self = Self::Coasting;
                Some(if event.touch_phase == TouchPhase::Ended { PanStep::Release(delta) } else { PanStep::Cancel })
            }
            Self::Taken => Some(PanStep::Drag(delta)),
        }
    }

    /// Forgets the last pan when `event` begins a new one: something inside the
    /// control may keep that beginning. Call in the capture phase.
    pub(crate) fn renew(&mut self, event: &ScrollEvent) {
        if event.source == ScrollSource::Touch && event.touch_phase == TouchPhase::Started {
            *self = Self::Free;
        }
    }

    pub(crate) fn active(self) -> bool {
        matches!(self, Self::Taken | Self::Coasting)
    }
}

/// Ends the fling gpui starts when a finger lifts, for a control with nothing
/// left to move: the next touch would only stop it instead of being a tap.
pub(crate) fn stop_fling(window: &mut Window, cx: &mut App) {
    window.defer(cx, |window, cx| {
        for phase in [TouchPhase::Started, TouchPhase::Cancelled] {
            // no finger's number, and nowhere anything could take it
            let touch = TouchEvent { id: TouchId(u64::MAX), phase, position: point(px(-1.), px(-1.)), predicted_position: None, force: None };
            window.dispatch_event(PlatformInput::Touch(touch), cx);
        }
    });
}

/// Offers `hitbox` each finger that lands on it, before the page can pan with
/// it: `f` returns true to take the finger, and then gets its moves. Moves come
/// to every surface, so `f` has to know whether the finger is its own.
pub(crate) fn on_touch_drag(
    hitbox: &Hitbox,
    window: &mut Window,
    f: impl Fn(TouchPhase, Point<Pixels>, &mut Window, &mut App) -> bool + 'static,
) {
    let hitbox = hitbox.clone();
    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
        let started = event.phase == TouchPhase::Started;
        if phase != DispatchPhase::Bubble || (started && (window.default_prevented() || !hitbox.is_hovered(window))) {
            return;
        }
        if f(event.phase, event.position, window, cx) {
            cx.stop_propagation();
            if started {
                window.prevent_default();
            }
        }
    });
}

const VELOCITY_WINDOW: Duration = Duration::from_millis(100);

/// The last positions of a drag, for its speed at the release.
#[derive(Default)]
pub(crate) struct Samples(VecDeque<(Instant, f32)>);

impl Samples {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn push(&mut self, at: Instant, position: f32) {
        while self.0.front().is_some_and(|(then, _)| at.duration_since(*then) > VELOCITY_WINDOW) {
            self.0.pop_front();
        }
        self.0.push_back((at, position));
    }

    /// Pixels per second.
    pub(crate) fn velocity(&self, now: Instant) -> f32 {
        let mut recent = self.0.iter().filter(|(at, _)| now.saturating_duration_since(*at) <= VELOCITY_WINDOW);
        let (Some(first), Some(last)) = (recent.next(), self.0.back()) else { return 0. };
        let seconds = now.saturating_duration_since(first.0).as_secs_f32();
        if seconds > 0.005 { (last.1 - first.1) / seconds } else { 0. }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::ScrollDelta;

    fn event(touch_phase: TouchPhase, y: f32) -> ScrollEvent {
        ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.), px(y))),
            touch_phase,
            source: ScrollSource::Touch,
            ..Default::default()
        }
    }

    #[test]
    fn a_pan_belongs_to_whoever_took_its_first_movement() {
        let mut pan = Pan::default();
        // a finger that caught a fling lands without moving
        assert_eq!(pan.follow(&event(TouchPhase::Started, 0.), true, |_| true), None);
        let y = |y| point(px(0.), px(y));
        assert_eq!(pan.follow(&event(TouchPhase::Moved, 4.), false, |_| true), Some(PanStep::Drag(y(4.))));
        assert_eq!(pan.follow(&event(TouchPhase::Ended, 1.), true, |_| false), Some(PanStep::Release(y(1.))));
        assert_eq!(pan.follow(&event(TouchPhase::Moved, 9.), true, |_| false), Some(PanStep::Coast(y(9.))));
        assert_eq!(pan.follow(&event(TouchPhase::Started, 2.), true, |_| false), None);
        assert_eq!(pan.follow(&event(TouchPhase::Moved, 2.), true, |_| true), None, "refused once is refused");
        // a control that moves under a pan begun elsewhere
        assert_eq!(Pan::default().follow(&event(TouchPhase::Moved, 2.), true, |_| true), None);
    }
}
