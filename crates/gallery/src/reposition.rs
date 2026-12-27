//! The page's RepositionThemeTransition: when a sample above grows or
//! shrinks, the samples below keep their old place for a moment, then ease
//! to the new one. The card that changed size does not animate.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window, point, px,
};
use gpui_kit_winui::visual::{Ease, ScalarTrack, motion_ms};
use web_time::Instant;

// fitted to WinUI Gallery frame grabs: the samples below hold about two frames,
// then settle like a 300ms decelerate
const HOLD_MS: u64 = 50;
const MS: u32 = 300;
const EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);

#[derive(Default)]
pub struct Place {
    // the top relative to the page content, and the width it was laid out at
    at: Option<(f32, f32)>,
    moved: Option<Instant>,
    track: Option<ScalarTrack>,
}

pub type Places = Rc<RefCell<Place>>;

pub struct Reposition {
    id: ElementId,
    place: Places,
    origin: Rc<Cell<f32>>,
    child: Option<AnyElement>,
}

impl Reposition {
    /// `origin` is the page content's top this frame, set before the samples prepaint.
    pub fn new(id: impl Into<ElementId>, place: Places, origin: Rc<Cell<f32>>, child: impl IntoElement) -> Self {
        Self { id: id.into(), place, origin, child: Some(child.into_any_element()) }
    }
}

impl Element for Reposition {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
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
        let mut child = self.child.take().expect("Reposition laid out twice");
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
        let top = bounds.origin.y.as_f32() - self.origin.get();
        let width = bounds.size.width.as_f32();
        let ms = motion_ms(MS, cx);
        let mut place = self.place.borrow_mut();
        let shown = place.track.as_ref().map_or(0., |t| t.value(now));
        if let Some((old, old_width)) = place.at
            // less is a step of something that eases already
            && (old - top).abs() > 4.
        {
            // a reflow from a new width moves everything at once, and a sample that
            // animates its own height moves it every frame: follow those
            let gliding = place.moved.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(HOLD_MS));
            place.moved = Some(now);
            place.track = (old_width == width && !gliding && ms > 0).then(|| ScalarTrack {
                from: old + shown - top,
                to: 0.,
                start: now + Duration::from_millis(HOLD_MS),
                duration: Duration::from_millis(ms as u64),
                ease: EASE,
            });
        }
        place.at = Some((top, width));
        let offset = match &place.track {
            Some(track) if !track.done(now) => {
                window.request_animation_frame();
                track.value(now)
            }
            _ => 0.,
        };
        drop(place);
        window.with_element_offset(point(px(0.), px(offset)), |window| child.prepaint(window, cx));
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
