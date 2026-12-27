use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, Entity, HitboxBehavior, Hsla, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, Refineable as _, RenderOnce, ScrollEvent, ScrollHandle, StyleRefinement,
    Styled, TouchPhase, WeakEntity, Window, canvas, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::touch::{Pan, PanStep, stop_fling};
use crate::visual::{Ease, ScalarTrack};
use crate::zoom::div;

type RefreshHandler = Rc<dyn Fn(RefreshDeferral, &mut Window, &mut App)>;

const VISUALIZER: f32 = 100.;
// the ScrollViewer adapter's FALLBACK_EXECUTION_RATIO
const EXECUTION_RATIO: f32 = 0.8;
// the indicator: a 30 box, opacity 0.4 until pending, parallax of half the
// visualizer beyond the execution ratio
const INDICATOR: f32 = 30.;
const MIN_OPACITY: f32 = 0.4;
const PARALLAX: f32 = 0.5;
// REFRESH_ANIMATION_DURATION, the pending scale up and one executing turn
const SETTLE: Duration = Duration::from_millis(100);
const SCALE_UP: Duration = Duration::from_millis(300);
const TURN: Duration = Duration::from_millis(500);
const PULL_SLOP: f32 = 4.;

/// A WinUI 3 RefreshContainer (pull-to-refresh) with its default
/// RefreshVisualizer: pull the content down past the execution ratio and
/// release to raise [`on_refresh_requested`](Self::on_refresh_requested).
///
/// WinUI pulls only by touch; here a left-button drag pulls, starting while
/// the content's [`track_scroll`](Self::track_scroll) handle is at the top.
#[derive(IntoElement)]
pub struct RefreshContainer {
    id: ElementId,
    content: Option<AnyElement>,
    indicator: Option<AnyElement>,
    scroll: Option<ScrollHandle>,
    on_refresh: Option<RefreshHandler>,
    style: StyleRefinement,
}

/// Completes a refresh (`RefreshRequestedEventArgs.GetDeferral`): the
/// visualizer stays spinning until [`complete`](Self::complete).
#[derive(Clone)]
pub struct RefreshDeferral(WeakEntity<RefreshState>);

impl RefreshDeferral {
    pub fn complete(&self, cx: &mut App) {
        if let Some(state) = self.0.upgrade() {
            state.update(cx, |s, cx| {
                if s.phase == Phase::Refreshing {
                    s.settle_to(0., Instant::now());
                    s.phase = Phase::Idle;
                    cx.notify();
                }
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Idle,
    Interacting,
    Pending,
    Refreshing,
}

#[derive(Default)]
pub struct RefreshState {
    press: Option<(f32, bool)>,
    pan: Pan,
    // how far a finger has come
    panned: f32,
    pull: f32,
    settle: Option<ScalarTrack>,
    phase: Phase,
    pending_at: Option<Instant>,
    refreshing_at: Option<Instant>,
}

impl RefreshState {
    fn pull_at(&self, now: Instant) -> f32 {
        self.settle.as_ref().map_or(self.pull, |t| t.value(now))
    }

    fn settle_to(&mut self, to: f32, now: Instant) {
        let from = self.pull_at(now);
        self.pull = to;
        self.settle = Some(ScalarTrack { from, to, start: now, duration: SETTLE, ease: Ease::Linear });
    }

    /// RefreshVisualizer's state machine for an interaction ratio.
    fn interact(&mut self, pull: f32, now: Instant) {
        self.pull = pull.max(0.);
        self.settle = None;
        let ratio = (self.pull / VISUALIZER).min(1.);
        self.phase = match self.phase {
            Phase::Refreshing => Phase::Refreshing,
            _ if ratio <= 0. => Phase::Idle,
            _ if ratio > EXECUTION_RATIO => {
                if self.phase != Phase::Pending {
                    self.pending_at = Some(now);
                }
                Phase::Pending
            }
            _ => Phase::Interacting,
        };
    }

    /// Lets go of the pull; true when that asks for a refresh.
    fn release(&mut self, now: Instant) -> bool {
        if self.phase == Phase::Pending {
            self.phase = Phase::Refreshing;
            self.refreshing_at = Some(now);
            self.settle_to(VISUALIZER * EXECUTION_RATIO, now);
            true
        } else {
            self.phase = Phase::Idle;
            self.settle_to(0., now);
            false
        }
    }
}

fn request(state: &Entity<RefreshState>, on_refresh: Option<&RefreshHandler>, window: &mut Window, cx: &mut App) {
    let deferral = RefreshDeferral(state.downgrade());
    match on_refresh.cloned() {
        Some(handler) => window.defer(cx, move |window, cx| handler(deferral, window, cx)),
        None => deferral.complete(cx),
    }
}

impl RefreshContainer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), content: None, indicator: None, scroll: None, on_refresh: None, style: StyleRefinement::default() }
    }

    pub fn child(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// `RefreshVisualizer.Content`: replaces the refresh glyph. It fades like
    /// the glyph but is neither turned nor scaled.
    pub fn indicator(mut self, indicator: impl IntoElement) -> Self {
        self.indicator = Some(indicator.into_any_element());
        self
    }

    /// The content's scroll position: a pull starts only at its top.
    pub fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    pub fn on_refresh_requested(mut self, handler: impl Fn(RefreshDeferral, &mut Window, &mut App) + 'static) -> Self {
        self.on_refresh = Some(Rc::new(handler));
        self
    }
}

impl Styled for RefreshContainer {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Segoe's Refresh glyph (E72C) at `size`, turned by `angle`: a 331 degree
/// arc ending in a right-angled arrowhead.
fn paint_refresh_glyph(bounds: Bounds<Pixels>, size: f32, angle: f32, colour: Hsla, window: &mut Window) {
    let centre = bounds.center();
    let radius = size * 0.455;
    let stroke = size * 0.06;
    let (sin, cos) = angle.sin_cos();
    let at = |x: f32, y: f32| point(centre.x + px(x * cos - y * sin), centre.y + px(x * sin + y * cos));
    let end = -29f32.to_radians();
    let sweep = TAU + end;
    let steps = 72;
    let mut arc = PathBuilder::stroke(px(stroke));
    arc.move_to(at(radius, 0.));
    for i in 1..=steps {
        let a = sweep * i as f32 / steps as f32;
        arc.line_to(at(radius * a.cos(), radius * a.sin()));
    }
    if let Ok(path) = arc.build() {
        window.paint_path(path, colour);
    }
    let (cx, cy) = (radius * end.cos(), radius * end.sin());
    let mut head = PathBuilder::stroke(px(stroke));
    head.move_to(at(cx, cy - size * 0.25));
    head.line_to(at(cx, cy));
    head.line_to(at(cx - size * 0.24, cy));
    if let Ok(path) = head.build() {
        window.paint_path(path, colour);
    }
}

impl RenderOnce for RefreshContainer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "refresh".into());
        let state = window.use_keyed_state(key, cx, |_, _| RefreshState::default());
        let now = Instant::now();
        let (pull, phase, pending_at, refreshing_at, settling) = {
            let s = state.read(cx);
            (s.pull_at(now), s.phase, s.pending_at, s.refreshing_at, s.settle.as_ref().is_some_and(|t| !t.done(now)))
        };
        let scaling = phase == Phase::Pending && pending_at.is_some_and(|at| now.duration_since(at) < SCALE_UP);
        if settling || scaling || phase == Phase::Refreshing {
            window.request_animation_frame();
        }
        let t = cx.winui();
        let foreground = t.color(keys::REFRESH_VISUALIZER_FOREGROUND);
        let visualizer_bg = t.color(keys::REFRESH_VISUALIZER_BACKGROUND);
        let container_bg = t.color(keys::REFRESH_CONTAINER_BACKGROUND_BRUSH);

        let ratio = (pull / VISUALIZER).min(1.);
        let (angle, opacity, scale, drop) = match phase {
            Phase::Idle => (0., MIN_OPACITY, 1., 0.),
            Phase::Interacting => {
                let r = ratio.clamp(0., EXECUTION_RATIO) / EXECUTION_RATIO;
                (TAU * r, MIN_OPACITY, 1., (1. - EXECUTION_RATIO) * VISUALIZER * PARALLAX * r)
            }
            Phase::Pending => {
                let t = pending_at.map_or(1., |at| (now.duration_since(at).as_secs_f32() / SCALE_UP.as_secs_f32()).min(1.));
                let scale = if t < 0.5 { 1. + t } else { 1.5 - (t - 0.5) };
                (0., 1., scale, (1. - EXECUTION_RATIO) * VISUALIZER * PARALLAX)
            }
            Phase::Refreshing => {
                let spun = refreshing_at.map_or(0., |at| now.duration_since(at).as_secs_f32() / TURN.as_secs_f32());
                (TAU * spun.fract(), 1., 1., (1. - EXECUTION_RATIO) * VISUALIZER * PARALLAX)
            }
        };

        let indicator = match self.indicator {
            Some(custom) => div().opacity(opacity).child(custom).into_any_element(),
            None => canvas(
                |bounds, _, _| crate::zoom::place(bounds),
                move |_, (bounds, zoom), window, _| paint_refresh_glyph(bounds, 20. * scale * zoom, angle, foreground.opacity(opacity), window),
            )
            .size(px(INDICATOR))
            .into_any_element(),
        };
        let visualizer = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(-VISUALIZER + pull.min(VISUALIZER)))
            .h(px(VISUALIZER))
            .bg(visualizer_bg)
            .flex()
            .items_center()
            .justify_center()
            .child(div().relative().top(px(drop)).child(indicator));

        let input = {
            let state = state.clone();
            let scroll = self.scroll.clone();
            let on_refresh = self.on_refresh.clone();
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds: Bounds<Pixels>, hitbox, window, _| {
                    let (pan_scroll, pan_refresh) = (scroll.clone(), on_refresh.clone());
                    let down = state.clone();
                    let scroll = scroll.clone();
                    window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture || e.button != MouseButton::Left || !bounds.contains(&e.position) {
                            return;
                        }
                        let at_top = scroll.as_ref().is_none_or(|h| h.offset().y.as_f32() > -1.);
                        down.update(cx, |s, _| {
                            if at_top && s.phase != Phase::Refreshing {
                                s.press = Some((e.position.y.as_f32(), false));
                            }
                        });
                    });
                    let drag = state.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let Some((start, pulling)) = drag.read(cx).press else { return };
                        if !e.dragging() {
                            return;
                        }
                        let dy = e.position.y.as_f32() - start;
                        if !pulling && dy < PULL_SLOP {
                            return;
                        }
                        drag.update(cx, |s, cx| {
                            s.press = Some((start, true));
                            s.interact(dy, Instant::now());
                            cx.notify();
                        });
                        cx.stop_propagation();
                    });
                    let up = state.clone();
                    let on_refresh = on_refresh.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                        // capture, so a pull's release never clicks what it ends over
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let Some((_, pulling)) = up.read(cx).press else { return };
                        let now = Instant::now();
                        let refresh = up.update(cx, |s, cx| {
                            s.press = None;
                            if !pulling {
                                return false;
                            }
                            cx.notify();
                            s.release(now)
                        });
                        if pulling {
                            cx.stop_propagation();
                        }
                        if refresh {
                            request(&up, on_refresh.as_ref(), window, cx);
                        }
                    });
                    let hitbox = hitbox.clone();
                    window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let at_top = pan_scroll.as_ref().is_none_or(|h| h.offset().y.as_f32() > -1.);
                        let now = Instant::now();
                        let over = hitbox.is_hovered(window);
                        let refresh = state.update(cx, |s, cx| {
                            let mut pan = s.pan;
                            let idle = s.phase != Phase::Refreshing;
                            let began = e.touch_phase == TouchPhase::Started || !pan.active();
                            let step = pan.follow(e, over, |d| at_top && idle && d.y > px(0.) && d.y.abs() > d.x.abs());
                            s.pan = pan;
                            let step = step?;
                            if began {
                                s.panned = 0.;
                            }
                            cx.notify();
                            Some(match step {
                                PanStep::Drag(d) => {
                                    s.panned += d.y.as_f32();
                                    s.interact(s.panned, now);
                                    false
                                }
                                PanStep::Release(_) => s.release(now),
                                PanStep::Cancel => {
                                    s.phase = Phase::Idle;
                                    s.settle_to(0., now);
                                    false
                                }
                                PanStep::Coast(_) => false,
                            })
                        });
                        let Some(refresh) = refresh else { return };
                        cx.stop_propagation();
                        if e.touch_phase == TouchPhase::Ended {
                            stop_fling(window, cx);
                        }
                        if refresh {
                            request(&state, pan_refresh.as_ref(), window, cx);
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
        };

        let mut root = div()
            .id(self.id)
            .relative()
            .overflow_hidden()
            .bg(container_bg)
            .child(div().relative().top(px(pull.min(VISUALIZER))).children(self.content))
            .child(visualizer)
            .child(input);
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulling_past_the_execution_ratio_is_pending() {
        let now = Instant::now();
        let mut s = RefreshState::default();
        s.interact(50., now);
        assert_eq!(s.phase, Phase::Interacting);
        s.interact(81., now);
        assert_eq!(s.phase, Phase::Pending);
        s.interact(70., now);
        assert_eq!(s.phase, Phase::Interacting);
        s.interact(0., now);
        assert_eq!(s.phase, Phase::Idle);
    }
}
