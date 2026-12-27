//! WinUI's theme transitions: how things come in, move over and change.
// the numbers are the system's own animations (uxtheme), which WinUI plays
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, IntoElement, GlobalElementId, InspectorElementId, LayoutId, Pixels, Point, Size, StyleRefinement, Window,
    canvas, point, px,
};
use web_time::Instant;

use crate::visual::{Ease, motion_ms};
use crate::zoom::div;

pub(crate) const DECELERATE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);

/// `EntranceThemeTransition`: an element fades and moves into place.
#[derive(Clone, Copy, Debug)]
pub struct EntranceThemeTransition {
    pub from_horizontal_offset: f32,
    pub from_vertical_offset: f32,
    /// `IsStaggeringEnabled`: elements that come in together follow one another.
    pub staggering: bool,
}

impl Default for EntranceThemeTransition {
    fn default() -> Self {
        Self { from_horizontal_offset: 0., from_vertical_offset: 28., staggering: false }
    }
}

impl EntranceThemeTransition {
    const MS: f32 = 667.;

    /// The offset and opacity `ms` in.
    fn frame(&self, ms: f32) -> (Point<Pixels>, f32) {
        let t = DECELERATE.apply((ms / Self::MS).clamp(0., 1.));
        (point(px(self.from_horizontal_offset * (1. - t)), px(self.from_vertical_offset * (1. - t))), t)
    }
}

/// `RepositionThemeTransition`: an element that lands elsewhere glides there.
#[derive(Clone, Copy, Debug)]
pub struct RepositionThemeTransition {
    /// `IsStaggeringEnabled`.
    pub staggering: bool,
}

impl Default for RepositionThemeTransition {
    fn default() -> Self {
        Self { staggering: true }
    }
}

/// `ContentThemeTransition`, for a [`ContentTransition`].
#[derive(Clone, Copy, Debug)]
pub struct ContentThemeTransition {
    pub horizontal_offset: f32,
    pub vertical_offset: f32,
}

impl Default for ContentThemeTransition {
    fn default() -> Self {
        Self { horizontal_offset: 0., vertical_offset: 28. }
    }
}

/// `PopupThemeTransition`, for a [`Popup`](crate::Popup).
#[derive(Clone, Copy, Debug)]
pub struct PopupThemeTransition {
    pub from_horizontal_offset: f32,
    pub from_vertical_offset: f32,
}

impl Default for PopupThemeTransition {
    fn default() -> Self {
        Self { from_horizontal_offset: 0., from_vertical_offset: 40. }
    }
}

impl PopupThemeTransition {
    pub(crate) const OPEN_MS: f32 = 367.;
    pub(crate) const CLOSE_MS: f32 = 83.;

    /// The offset and opacity `ms` after it opened.
    pub(crate) fn frame(&self, ms: f32) -> (Point<Pixels>, f32) {
        let away = 1. - DECELERATE.apply((ms / Self::OPEN_MS).clamp(0., 1.));
        (point(px(self.from_horizontal_offset * away), px(self.from_vertical_offset * away)), ((ms - 83.) / 83.).clamp(0., 1.))
    }
}

#[derive(Default)]
struct Place {
    /// Relative to the panel.
    at: Option<Point<Pixels>>,
    glide: Option<(Point<Pixels>, Instant)>,
    size: Option<Size<Pixels>>,
}

impl Place {
    const MS: f32 = 367.;

    /// How far from its slot the element still is.
    fn offset(&self, now: Instant) -> Point<Pixels> {
        let Some((from, start)) = self.glide else { return Point::default() };
        let t = now.saturating_duration_since(start).as_secs_f32() * 1000. / Self::MS;
        from * (1. - DECELERATE.apply(t.min(1.)))
    }

    fn running(&self, now: Instant) -> bool {
        self.glide.is_some_and(|(_, start)| now.saturating_duration_since(start).as_secs_f32() * 1000. < Self::MS)
    }
}

struct ChildState {
    // when it came in
    start: Instant,
    place: Rc<RefCell<Place>>,
}

#[derive(Default)]
struct PanelState {
    children: HashMap<ElementId, ChildState>,
    // the panel's place and width, and how many children set off this frame
    origin: Rc<Cell<Point<Pixels>>>,
    width: Rc<Cell<Option<Pixels>>>,
    resized: Rc<Cell<bool>>,
    moved: Rc<Cell<u32>>,
}

/// A panel with `ChildrenTransitions`: its children come in and make room by
/// themselves. Style it like a div.
#[derive(IntoElement)]
pub struct ChildrenTransitions {
    id: ElementId,
    style: StyleRefinement,
    entrance: Option<EntranceThemeTransition>,
    reposition: Option<RepositionThemeTransition>,
    children: Vec<(ElementId, AnyElement)>,
}

impl ChildrenTransitions {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), style: StyleRefinement::default(), entrance: None, reposition: None, children: Vec::new() }
    }

    pub fn entrance(mut self, transition: EntranceThemeTransition) -> Self {
        self.entrance = Some(transition);
        self
    }

    pub fn reposition(mut self, transition: RepositionThemeTransition) -> Self {
        self.reposition = Some(transition);
        self
    }

    /// Adds a child. `key` tells it apart from the others, wherever it is.
    pub fn child(mut self, key: impl Into<ElementId>, child: impl IntoElement) -> Self {
        self.children.push((key.into(), child.into_any_element()));
        self
    }
}

impl Styled for ChildrenTransitions {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ChildrenTransitions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let still = motion_ms(1, cx) == 0;
        let state = window.use_keyed_state(self.id, cx, |_, _| PanelState::default());
        let mut running = false;
        let mut same = true;
        let children = state.update(cx, |state, _| {
            let here: Vec<ElementId> = self.children.iter().map(|(key, _)| key.clone()).collect();
            let before = state.children.len();
            state.children.retain(|key, _| here.contains(key));
            same = before == state.children.len() && before == here.len();
            let mut entered = 0;
            let mut out = Vec::with_capacity(self.children.len());
            for (key, child) in self.children {
                let child_state = state.children.entry(key).or_insert_with(|| {
                    let delay = match self.entrance {
                        Some(e) if e.staggering => (35 * entered).min(333),
                        _ => 0,
                    };
                    entered += 1;
                    ChildState { start: now + Duration::from_millis(delay), place: Rc::default() }
                });
                let ms = now.saturating_duration_since(child_state.start).as_secs_f32() * 1000.;
                let waiting = now < child_state.start;
                let (shift, opacity) = match self.entrance {
                    Some(e) if !still && (waiting || ms < EntranceThemeTransition::MS) => {
                        running = true;
                        e.frame(ms)
                    }
                    _ => (Point::default(), 1.),
                };
                out.push(Moved {
                    child: Some(div().flex_none().opacity(opacity).child(child).into_any_element()),
                    shift,
                    reposition: self.reposition.filter(|_| !still),
                    place: child_state.place.clone(),
                    origin: state.origin.clone(),
                    resized: state.resized.clone(),
                    moved: state.moved.clone(),
                });
            }
            out
        });
        if running {
            window.request_animation_frame();
        }
        let s = state.read(cx);
        let (origin, width, resized, moved) = (s.origin.clone(), s.width.clone(), s.resized.clone(), s.moved.clone());
        // before the children: they are placed relative to this
        let probe = canvas(
            move |bounds, _, _| {
                origin.set(bounds.origin);
                // a panel that hugs its children is also resized by one that comes or goes
                resized.set(width.replace(Some(bounds.size.width)).is_some_and(|w| w != bounds.size.width) && same);
                moved.set(0);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let mut root = div().relative().child(probe).children(children);
        root.style().refine(&self.style);
        root
    }
}

/// Draws its child away from its slot.
struct Moved {
    child: Option<AnyElement>,
    shift: Point<Pixels>,
    reposition: Option<RepositionThemeTransition>,
    place: Rc<RefCell<Place>>,
    origin: Rc<Cell<Point<Pixels>>>,
    resized: Rc<Cell<bool>>,
    moved: Rc<Cell<u32>>,
}

impl Element for Moved {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let mut child = self.child.take().expect("Moved laid out twice");
        (child.request_layout(window, cx), child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        let now = Instant::now();
        let at = bounds.origin - self.origin.get();
        let mut place = self.place.borrow_mut();
        let old = place.at.replace(at);
        if place.size.replace(bounds.size).is_some_and(|size| size != bounds.size) {
            self.resized.set(false);
        }
        if let (Some(transition), Some(old)) = (self.reposition, old)
            && ((old.x - at.x).abs() > px(0.5) || (old.y - at.y).abs() > px(0.5))
        {
            // a reflow from a new width moves everything at once: follow it
            place.glide = (!self.resized.get()).then(|| {
                let turn = self.moved.replace(self.moved.get() + 1);
                let delay = if transition.staggering { (33 * turn).min(250) } else { 0 };
                (old + place.offset(now) - at, now + Duration::from_millis(delay.into()))
            });
        }
        let offset = place.offset(now) + self.shift;
        if place.running(now) {
            window.request_animation_frame();
        }
        drop(place);
        window.with_element_offset(offset, |window| child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        child.paint(window, cx);
    }
}

type Build = Rc<dyn Fn() -> AnyElement>;

struct ContentState {
    version: ElementId,
    build: Build,
    old: Option<(Build, Instant)>,
}

/// Content with a [`ContentThemeTransition`]: when `version` changes, what was
/// there goes and the new content moves in.
#[derive(IntoElement)]
pub struct ContentTransition {
    id: ElementId,
    version: ElementId,
    build: Build,
    transition: ContentThemeTransition,
}

impl ContentTransition {
    /// `build` is called for the old content too while it goes, so it needs its
    /// own copy of the data.
    pub fn new<E: IntoElement>(id: impl Into<ElementId>, version: impl Into<ElementId>, build: impl Fn() -> E + 'static) -> Self {
        Self {
            id: id.into(),
            version: version.into(),
            build: Rc::new(move || build().into_any_element()),
            transition: ContentThemeTransition::default(),
        }
    }

    pub fn transition(mut self, transition: ContentThemeTransition) -> Self {
        self.transition = transition;
        self
    }
}

impl RenderOnce for ContentTransition {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let still = motion_ms(1, cx) == 0;
        let (version, build) = (self.version, self.build);
        let state = window.use_keyed_state(self.id, cx, |_, _| ContentState { version: version.clone(), build: build.clone(), old: None });
        let old = state.update(cx, |s, _| {
            let last = std::mem::replace(&mut s.build, build.clone());
            if s.version != version {
                s.version = version;
                s.old = (!still).then_some((last, now));
            }
            s.old = s.old.take().filter(|(_, start)| now.saturating_duration_since(*start).as_millis() < 500);
            s.old.clone()
        });
        let root = div().relative();
        let Some((last, start)) = old else {
            return root.child(build());
        };
        window.request_animation_frame();
        let ms = now.saturating_duration_since(start).as_secs_f32() * 1000.;
        let away = 1. - DECELERATE.apply(ms / 500.);
        let opacity = DECELERATE.apply(((ms - 50.) / 170.).clamp(0., 1.));
        root.child(
            div()
                .relative()
                .left(px(self.transition.horizontal_offset * away))
                .top(px(self.transition.vertical_offset * away))
                .opacity(opacity)
                .child(build()),
        )
        // its own id, or the state kept by id would be the new content's
        .when(ms < 50., |d| d.child(div().id("old").absolute().inset_0().opacity(1. - ms / 50.).child(last())))
    }
}
