//! WinUI's `Frame` and the transitions between its pages.
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, ElementId, Entity, IntoElement, StyleRefinement, Window, px, relative};
use web_time::Instant;

use crate::visual::{Ease, motion_ms};
use crate::zoom::{Zoom, div};

/// The `NavigationTransitionInfo` a [`Frame`] changes pages with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationTransition {
    /// What `NavigationThemeTransition` does on its own, the same as `Entrance`.
    #[default]
    Default,
    /// `EntranceNavigationTransitionInfo`: the new page rises into place.
    Entrance,
    /// `DrillInNavigationTransitionInfo`: the new page grows out of the old one.
    DrillIn,
    /// `SuppressNavigationTransitionInfo`: no motion, for a connected animation.
    Suppress,
    /// `SlideNavigationTransitionInfo` with `Effect="FromRight"`.
    SlideFromRight,
    /// `SlideNavigationTransitionInfo` with `Effect="FromLeft"`.
    SlideFromLeft,
    /// `CommonNavigationTransitionInfo`: the pages turn about their left edge.
    /// gpui draws no perspective, so they grow and shrink from it instead.
    Common,
    /// `ContinuumNavigationTransitionInfo`.
    Continuum,
}

const ACCELERATE: Ease = Ease::Bezier([0.7, 0., 1., 0.5]);
const DECELERATE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);

/// Where a page is drawn: moved, scaled about `pivot` (a share of its size) and faded.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    offset: (f32, f32),
    scale: f32,
    pivot: (f32, f32),
    opacity: f32,
}

impl Pose {
    const REST: Self = Self { offset: (0., 0.), scale: 1., pivot: (0.5, 0.5), opacity: 1. };
}

fn circle_out(t: f32) -> f32 {
    (1. - (1. - t) * (1. - t)).sqrt()
}

fn exponential_in(t: f32) -> f32 {
    ((6. * t).exp() - 1.) / (6f32.exp() - 1.)
}

/// How far a part that starts at `start` and runs for `length` is, `ms` in.
fn part(ms: f32, start: f32, length: f32) -> f32 {
    ((ms - start) / length).clamp(0., 1.)
}

fn mix(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

impl NavigationTransition {
    pub const ALL: [Self; 8] = [
        Self::Default,
        Self::Entrance,
        Self::DrillIn,
        Self::Suppress,
        Self::SlideFromRight,
        Self::SlideFromLeft,
        Self::Common,
        Self::Continuum,
    ];

    /// Whether its pages are laid out at rest and what is in them zooms.
    /// Common's would overlap: it goes too far.
    fn zooms_parts(self) -> bool {
        matches!(self, Self::DrillIn | Self::Continuum)
    }

    /// How long it takes, in milliseconds.
    fn length(self, back: bool) -> f32 {
        match self {
            Self::Suppress => 0.,
            Self::DrillIn => if back { 333. } else { 783. },
            Self::Common => 556.,
            Self::Continuum => 617.,
            _ => 450.,
        }
    }

    /// The page `ms` into the change. `leaving` is the old one.
    // ThemeTransitions.cpp, checked against WinUI Gallery's frames
    fn pose(self, leaving: bool, back: bool, ms: f32) -> Pose {
        let shown = |visible: bool| if visible { 1. } else { 0. };
        let mut pose = Pose::REST;
        match (self, leaving) {
            (Self::Suppress, _) => pose.opacity = shown(!leaving),
            (Self::Default | Self::Entrance, true) => {
                let t = ACCELERATE.apply(part(ms, 0., 150.));
                if back {
                    pose.offset.1 = 140. * t;
                    pose.opacity = shown(ms < 150.);
                } else {
                    pose.opacity = 1. - t;
                }
            }
            (Self::Default | Self::Entrance, false) => {
                let t = DECELERATE.apply(part(ms, 150., 300.));
                if back {
                    pose.opacity = t;
                } else {
                    pose.offset.1 = 140. * (1. - t);
                    pose.opacity = shown(ms >= 150.);
                }
            }
            (Self::SlideFromRight | Self::SlideFromLeft, _) => {
                let side = if self == Self::SlideFromLeft { 1. } else { -1. };
                if leaving {
                    let to = if back { -200. } else { 150. };
                    pose.offset.0 = side * to * ACCELERATE.apply(part(ms, 0., 150.));
                    pose.opacity = shown(ms < 150.);
                } else {
                    let from = if back { 150. } else { -200. };
                    pose.offset.0 = side * from * (1. - DECELERATE.apply(part(ms, 150., 300.)));
                    pose.opacity = shown(ms >= 150.);
                }
            }
            (Self::DrillIn, _) => {
                let fade = Ease::Bezier([0.17, 0.17, 0., 1.]);
                if leaving {
                    let t = part(ms, 0., 100.);
                    pose.scale = mix(1., if back { 0.96 } else { 1.04 }, DECELERATE.apply(t));
                    pose.opacity = 1. - fade.apply(t);
                } else {
                    pose.scale = if back {
                        mix(1.06, 1., Ease::Bezier([0.12, 0., 0., 1.]).apply(part(ms, 0., 333.)))
                    } else {
                        mix(0.94, 1., DECELERATE.apply(part(ms, 0., 783.)))
                    };
                    pose.opacity = fade.apply(part(ms, 0., 333.));
                }
            }
            (Self::Common, _) => {
                pose.pivot = (0., 0.5);
                // the page that comes in was turned away, the one that goes turns to the viewer
                let (near, far) = if back { (0.72, 1.18) } else { (1.18, 0.72) };
                if leaving {
                    pose.scale = mix(1., near, exponential_in(part(ms, 0., 128.)));
                    pose.opacity = shown(ms < 128.);
                } else {
                    pose.scale = mix(far, 1., 1. - exponential_in(1. - part(ms, 128., 428.)));
                    pose.opacity = shown(ms >= 128.);
                }
            }
            (Self::Continuum, true) => {
                if back {
                    pose.offset.1 = 200. * exponential_in(part(ms, 0., 250.));
                    pose.opacity = shown(ms < 240.);
                } else {
                    pose.opacity = 1. - circle_out(part(ms, 120., 130.));
                }
            }
            (Self::Continuum, false) => {
                let t = circle_out(part(ms, 267., 350.));
                if back {
                    pose.opacity = t;
                } else {
                    pose.scale = mix(0.9, 1., t);
                    pose.opacity = shown(ms >= 267.);
                }
            }
        }
        pose
    }
}

struct Change<P> {
    from: (usize, P),
    transition: NavigationTransition,
    back: bool,
    // from the second frame: a page can be slow to build, which would eat into it
    built: bool,
    start: Option<Instant>,
}

/// The pages a [`Frame`] has been to; the last one is on show.
pub struct FrameState<P> {
    stack: Vec<(P, NavigationTransition)>,
    change: Option<Change<P>>,
}

impl<P: Clone + 'static> FrameState<P> {
    pub fn new(page: P) -> Self {
        Self { stack: vec![(page, NavigationTransition::Suppress)], change: None }
    }

    fn top(&self) -> (usize, P) {
        let at = self.stack.len() - 1;
        (at, self.stack[at].0.clone())
    }

    /// The page on show.
    pub fn page(&self) -> &P {
        &self.stack[self.stack.len() - 1].0
    }

    /// `BackStackDepth`.
    pub fn back_stack_depth(&self) -> usize {
        self.stack.len() - 1
    }

    /// `CanGoBack`.
    pub fn can_go_back(&self) -> bool {
        self.stack.len() > 1
    }

    /// `BackStack`: the pages before this one, the last one on top.
    pub fn back_stack(&self) -> impl DoubleEndedIterator<Item = &P> {
        self.stack[..self.stack.len() - 1].iter().map(|(page, _)| page)
    }

    /// Whether one page is giving way to another.
    pub fn is_navigating(&self) -> bool {
        self.change.is_some()
    }

    /// `Navigate`, with the transition that going back will reverse.
    pub fn navigate(&mut self, page: P, transition: NavigationTransition, cx: &mut Context<Self>) {
        let from = self.top();
        self.stack.push((page, transition));
        self.change = Some(Change { from, transition, back: false, built: false, start: None });
        cx.notify();
    }

    /// `GoBack`. False if there is nowhere to go.
    pub fn go_back(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.can_go_back() {
            return false;
        }
        let from = self.top();
        let (_, transition) = self.stack.pop().expect("a page to leave");
        self.change = Some(Change { from, transition, back: true, built: false, start: None });
        cx.notify();
        true
    }
}

type Page<P> = Rc<dyn Fn(&P, f32, &mut Window, &mut App) -> AnyElement>;

/// A WinUI 3 `Frame`: shows one page of its [`FrameState`] and moves between
/// them with a [`NavigationTransition`]. It fills its parent unless sized.
#[derive(IntoElement)]
pub struct Frame<P: Clone + 'static> {
    id: ElementId,
    state: Entity<FrameState<P>>,
    page: Page<P>,
    style: StyleRefinement,
}

impl<P: Clone + 'static> Frame<P> {
    /// `page` draws a page. gpui can't scale what is drawn: DrillIn and
    /// Continuum need a page built with [`zoom::div`](crate::zoom::div), which
    /// draws itself larger or smaller, and Common one that multiplies its sizes
    /// and text by the scale it is given, 1 at all other times. Any other page
    /// only fades.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        state: &Entity<FrameState<P>>,
        page: impl Fn(&P, f32, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            page: Rc::new(move |p, scale, window, cx| page(p, scale, window, cx).into_any_element()),
            style: StyleRefinement::default(),
        }
    }
}

impl<P: Clone + 'static> Styled for Frame<P> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<P: Clone + 'static> RenderOnce for Frame<P> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let still = motion_ms(1, cx) == 0;
        let running = self.state.update(cx, |state, _| {
            let change = state.change.as_mut()?;
            let start = if std::mem::replace(&mut change.built, true) { *change.start.get_or_insert(now) } else { now };
            let ms = now.saturating_duration_since(start).as_secs_f32() * 1000.;
            if still || ms >= change.transition.length(change.back) {
                state.change = None;
                return None;
            }
            Some((change.from.clone(), change.transition, change.back, ms))
        });
        let (depth, page) = self.state.read(cx).top();
        let transition = running.as_ref().map(|(_, transition, ..)| *transition);
        let mut draw = |depth: usize, page: P, pose: Pose, leaving: bool| {
            let parts = transition.is_some_and(NavigationTransition::zooms_parts);
            let scale = if parts { 1. } else { pose.scale };
            let content = (self.page)(&page, scale, window, cx);
            let gap = 1. - scale;
            let content = Zoom { scale: pose.scale / scale, pivot: pose.pivot, child: div().size_full().child(content).into_any_element() };
            div()
                .id(("page", depth))
                .absolute()
                .left(px(pose.offset.0))
                .top(px(pose.offset.1))
                .size_full()
                .opacity(pose.opacity)
                .child(
                    div()
                        .absolute()
                        .left(relative(pose.pivot.0 * gap))
                        .top(relative(pose.pivot.1 * gap))
                        .w(relative(scale))
                        .h(relative(scale))
                        .child(content),
                )
                .when(leaving, |d| d.child(div().absolute().inset_0().occlude()))
        };
        let mut pages = Vec::new();
        match running {
            Some(((from_depth, from), transition, back, ms)) => {
                pages.push(draw(from_depth, from, transition.pose(true, back, ms), true));
                pages.push(draw(depth, page, transition.pose(false, back, ms), false));
                window.request_animation_frame();
            }
            None => pages.push(draw(depth, page, Pose::REST, false)),
        }
        let mut root = div().id(self.id).relative().size_full().overflow_hidden().children(pages);
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_end_at_rest() {
        for transition in NavigationTransition::ALL {
            for back in [false, true] {
                let end = transition.length(back);
                let pose = transition.pose(false, back, end);
                assert!((pose.scale - 1.).abs() < 0.001 && pose.offset.0.abs() + pose.offset.1.abs() < 0.01, "{transition:?}: {pose:?}");
                assert!(pose.opacity > 0.999, "{transition:?}: {pose:?}");
                assert!(transition.pose(true, back, end).opacity < 0.001, "{transition:?}");
            }
        }
    }

    #[test]
    fn slides_come_from_their_side() {
        let start = |t: NavigationTransition, back| t.pose(false, back, 150.).offset.0;
        assert!((start(NavigationTransition::SlideFromRight, false) - 200.).abs() < 0.01);
        assert!((start(NavigationTransition::SlideFromLeft, false) + 200.).abs() < 0.01);
        assert!((start(NavigationTransition::SlideFromRight, true) + 150.).abs() < 0.01);
    }
}
