//! WinUI's connected animations: something on one page flies to its place on
//! the next.
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, BoxShadow, Context, ElementId, IntoElement, Entity, Pixels, SharedString, Size, StyleRefinement, Window,
    canvas, hsla, point, px, size,
};
use web_time::Instant;

use crate::visual::{Ease, motion_ms};
use crate::zoom::div;

type Look = Rc<dyn Fn(Size<Pixels>, f32, &mut Window, &mut App) -> AnyElement>;
type Completed = Rc<dyn Fn(&mut Window, &mut App)>;

/// `ConnectedAnimationConfiguration`: how it flies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectedAnimationConfiguration {
    /// It lifts off with a shadow under it. For going forward. WinUI's also
    /// dips 80px on the way, which looks like a bounce.
    #[default]
    Gravity,
    /// Straight there, and quicker. For going back.
    Direct,
    /// Straight there.
    Basic,
}

impl ConnectedAnimationConfiguration {
    fn duration(self) -> Duration {
        Duration::from_millis(match self {
            Self::Gravity => 333,
            Self::Direct => 200,
            Self::Basic => 300,
        })
    }

    fn ease(self) -> Ease {
        Ease::Bezier(match self {
            // off at once: WinUI's, the same as Basic's, hardly moves for the first 100ms
            Self::Gravity => [0.4, 0., 0.2, 1.],
            Self::Direct => [0.1, 0.9, 0.2, 1.],
            Self::Basic => [0.8, 0., 0.2, 1.],
        })
    }

    /// How much of Gravity's shadow there is, `t` in.
    fn lift(self, t: f32) -> f32 {
        if self == Self::Gravity { (std::f32::consts::PI * t).sin().powi(2) } else { 0. }
    }
}

/// An animation for [`ConnectedAnimations::start`].
#[derive(Clone, Default)]
pub struct ConnectedAnimation {
    configuration: ConnectedAnimationConfiguration,
    coordinated: Vec<ElementId>,
    on_completed: Option<Completed>,
}

impl ConnectedAnimation {
    pub fn new(configuration: ConnectedAnimationConfiguration) -> Self {
        Self { configuration, ..Self::default() }
    }

    /// `TryStart`'s coordinated elements: they come along, beside the destination.
    pub fn coordinated<I: Into<ElementId>>(mut self, elements: impl IntoIterator<Item = I>) -> Self {
        self.coordinated = elements.into_iter().map(Into::into).collect();
        self
    }

    /// `Completed`.
    pub fn on_completed(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_completed = Some(Rc::new(handler));
        self
    }
}

/// An element as it was last drawn.
#[derive(Clone)]
struct Seen {
    bounds: Bounds<Pixels>,
    // the part that wasn't scrolled or clipped away
    visible: Bounds<Pixels>,
    look: Look,
}

struct Flight {
    from: ElementId,
    source: Seen,
    animation: ConnectedAnimation,
    asked: Instant,
    // from the first frame its destination is there
    start: Option<Instant>,
    now: Option<Bounds<Pixels>>,
    // drawn at its end; it goes with the next frame, once those that came along are there too
    landed: bool,
}

impl Flight {
    fn t(&self, now: Instant) -> Option<f32> {
        let duration = self.animation.configuration.duration().as_secs_f32();
        Some((now.saturating_duration_since(self.start?).as_secs_f32() / duration).min(1.))
    }
}

/// `ConnectedAnimationService`: knows where every [`ConnectedElement`] was, to
/// animate one into another. Keep one in the view that shows both pages.
#[derive(Default)]
pub struct ConnectedAnimations {
    seen: HashMap<ElementId, Seen>,
    prepared: HashMap<SharedString, (ElementId, Seen, Instant)>,
    flights: HashMap<ElementId, Flight>,
}

/// How long a prepared or started animation waits for its destination.
const WAIT: Duration = Duration::from_secs(1);

impl ConnectedAnimations {
    pub fn new() -> Self {
        Self::default()
    }

    /// `PrepareToAnimate`: remembers how `source` looks and where it is, under
    /// `key`. Call it before leaving the page. One that is still flying goes
    /// on from where it is.
    pub fn prepare(&mut self, key: impl Into<SharedString>, source: impl Into<ElementId>) {
        let source = source.into();
        let Some(mut seen) = self.seen.get(&source).cloned() else { return };
        if let Some(now) = self.flights.remove(&source).and_then(|f| f.now) {
            seen.bounds = now;
            seen.visible = now;
        }
        self.prepared.insert(key.into(), (source, seen, Instant::now()));
    }

    /// `GetAnimation(key).TryStart(destination)`: flies what was prepared to the
    /// element with that id, which may only appear in the next frame. False if
    /// nothing was prepared.
    pub fn start(
        &mut self,
        key: impl Into<SharedString>,
        destination: impl Into<ElementId>,
        animation: ConnectedAnimation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let now = Instant::now();
        let source = self.prepared.remove(&key.into()).filter(|(.., at)| now.saturating_duration_since(*at) < WAIT);
        self.flights.retain(|_, f| f.start.is_some() || now.saturating_duration_since(f.asked) < WAIT);
        let (Some((from, source, _)), true) = (source, motion_ms(1, cx) > 0) else {
            if let Some(completed) = animation.on_completed {
                window.defer(cx, move |window, cx| completed(window, cx));
            }
            return false;
        };
        self.flights.insert(destination.into(), Flight { from, source, animation, asked: now, start: None, now: None, landed: false });
        cx.notify();
        true
    }

    /// Whether `id` flies, or comes along with one that does.
    fn away(&self, id: &ElementId, now: Instant) -> bool {
        self.flights.iter().any(|(to, f)| {
            (to == id || f.animation.coordinated.contains(id)) && !f.landed && (f.start.is_some() || now.saturating_duration_since(f.asked) < WAIT)
        })
    }

    /// Whether what is flying left `id`, whose place stays empty meanwhile.
    fn left(&self, id: &ElementId) -> bool {
        self.flights.values().any(|f| f.from == *id && f.start.is_some() && !f.landed)
    }
}

/// How much of the source's look and of the destination's shows. One is always
/// whole, or the page would show through both.
fn crossfade(e: f32) -> (f32, f32) {
    ((2. - 2. * e).min(1.), (2. * e).min(1.))
}

fn mix(from: Pixels, to: Pixels, t: f32) -> Pixels {
    from + (to - from) * t
}

fn mix_bounds(from: Bounds<Pixels>, to: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(mix(from.origin.x, to.origin.x, t), mix(from.origin.y, to.origin.y, t)),
        size(mix(from.size.width, to.size.width, t), mix(from.size.height, to.size.height, t)),
    )
}

/// `of`'s place beside `to`, when `to` is still at `from`.
fn beside(of: Bounds<Pixels>, from: Bounds<Pixels>, to: Bounds<Pixels>) -> Bounds<Pixels> {
    let (x, y) = (from.size.width / to.size.width, from.size.height / to.size.height);
    Bounds::new(
        point(from.origin.x + (of.origin.x - to.origin.x) * x, from.origin.y + (of.origin.y - to.origin.y) * y),
        size(of.size.width * x, of.size.height * y),
    )
}

/// An element a connected animation can start from or go to. Its child is what
/// it draws at rest; style it like a div.
#[derive(IntoElement)]
pub struct ConnectedElement {
    id: ElementId,
    service: Entity<ConnectedAnimations>,
    look: Look,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ConnectedElement {
    /// `look` draws the element in flight, at the size it is given and with its
    /// text scaled by the factor: gpui can't scale what is drawn. It is also
    /// called once the element's page is gone, so it needs its own copy of the
    /// data.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        service: &Entity<ConnectedAnimations>,
        look: impl Fn(Size<Pixels>, f32, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            service: service.clone(),
            look: Rc::new(move |size, scale, window, cx| look(size, scale, window, cx).into_any_element()),
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }
}

impl Styled for ConnectedElement {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ConnectedElement {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// Draws `layers` over the page at `bounds`, cut to `clip`.
fn fly(bounds: Bounds<Pixels>, clip: Option<Bounds<Pixels>>, shadow: f32, layers: Vec<AnyElement>, window: &mut Window, cx: &mut App) {
    let shown = clip.unwrap_or(bounds);
    let shadows = vec![BoxShadow {
        color: hsla(0., 0., 0., 0.26 * shadow),
        offset: point(px(0.), px(16. * shadow)),
        blur_radius: px(32. * shadow),
        spread_radius: px(0.),
        inset: false,
    }];
    let inner = div()
        .absolute()
        .left(bounds.origin.x - shown.origin.x)
        .top(bounds.origin.y - shown.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
        .children(layers);
    let mut root = div()
        .relative()
        .w(shown.size.width)
        .h(shown.size.height)
        .when(clip.is_some(), |d| d.overflow_hidden())
        .when(shadow > 0., |d| d.shadow(shadows))
        .child(inner)
        .into_any_element();
    root.layout_as_root(shown.size.map(AvailableSpace::Definite), window, cx);
    window.defer_draw(root, shown.origin, 0, None);
}

impl RenderOnce for ConnectedElement {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (id, service, look) = (self.id, self.service, self.look);
        let away = service.read(cx).away(&id, Instant::now());
        let hidden = away || service.read(cx).left(&id);
        let prepaint = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let now = Instant::now();
            let seen = Seen { bounds, visible: bounds.intersect(&window.content_mask().bounds), look: look.clone() };
            // what to draw: the place, its clip, the shadow and the source's look
            let flight = service.update(cx, |s, _| {
                s.seen.insert(id.clone(), seen);
                if !away {
                    s.flights.retain(|to, f| *to != id || !f.landed);
                    return None;
                }
                if let Some(flight) = s.flights.get_mut(&id) {
                    flight.start.get_or_insert(now);
                    let t = flight.t(now)?;
                    let configuration = flight.animation.configuration;
                    let e = configuration.ease().apply(t);
                    let source = flight.source.clone();
                    let place = mix_bounds(source.bounds, bounds, e);
                    flight.now = Some(place);
                    let clip = (source.visible != source.bounds).then(|| {
                        // the insets close as it goes
                        let left = 1. - e;
                        let (w, h) = (place.size.width / source.bounds.size.width, place.size.height / source.bounds.size.height);
                        let from = (source.visible.origin - source.bounds.origin) * left;
                        let to = (source.bounds.bottom_right() - source.visible.bottom_right()) * left;
                        Bounds::from_corners(
                            place.origin + point(from.x * w, from.y * h),
                            place.bottom_right() - point(to.x * w, to.y * h),
                        )
                    });
                    flight.landed = t >= 1.;
                    let completed = flight.landed.then(|| flight.animation.on_completed.take());
                    return Some((place, clip, configuration.lift(t), Some((source, e)), completed));
                }
                let (to, flight) = s.flights.iter().find(|(_, f)| f.animation.coordinated.contains(&id))?;
                let base = s.seen.get(to)?.bounds;
                let t = flight.t(now)?;
                let source = beside(bounds, flight.source.bounds, base);
                Some((mix_bounds(source, bounds, flight.animation.configuration.ease().apply(t)), None, 0., None, None))
            });
            if away {
                window.request_animation_frame();
            }
            let Some((place, clip, lift, source, completed)) = flight else { return };
            let mut layers = Vec::new();
            let mut opacity = 1.;
            if let Some((source, e)) = source {
                let under = (source.look)(place.size, place.size.width / source.bounds.size.width, window, cx);
                let (under_opacity, over_opacity) = crossfade(e);
                layers.push(div().absolute().inset_0().opacity(under_opacity).child(under).into_any_element());
                opacity = over_opacity;
            }
            let over = look(place.size, place.size.width / bounds.size.width, window, cx);
            layers.push(div().absolute().inset_0().opacity(opacity).child(over).into_any_element());
            fly(place, clip, lift, layers, window, cx);
            if let Some(completed) = completed {
                window.request_animation_frame();
                if let Some(completed) = completed {
                    window.defer(cx, move |window, cx| completed(window, cx));
                }
            }
        };
        let mut root = div()
            .relative()
            .child(div().size_full().when(hidden, |d| d.opacity(0.)).children(self.children))
            .child(canvas(prepaint, |_, _, _, _| {}).absolute().inset_0());
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn coordinated_elements_keep_their_place_beside_the_destination() {
        let (from, to) = (rect(10., 20., 100., 50.), rect(0., 100., 400., 200.));
        // right of a destination four times the size of its source
        assert_eq!(beside(rect(420., 100., 80., 40.), from, to), rect(115., 20., 20., 10.));
        assert_eq!(beside(to, from, to), from);
    }

    #[test]
    fn one_look_is_always_whole() {
        assert_eq!((crossfade(0.), crossfade(0.5), crossfade(1.)), ((1., 0.), (1., 1.), (0., 1.)));
    }

    #[test]
    fn gravity_lands() {
        let gravity = ConnectedAnimationConfiguration::Gravity;
        assert!(gravity.lift(0.).abs() < 0.001 && (gravity.lift(0.5) - 1.).abs() < 0.001 && gravity.lift(1.).abs() < 0.001);
        assert_eq!(ConnectedAnimationConfiguration::Direct.lift(0.5), 0.);
    }
}
