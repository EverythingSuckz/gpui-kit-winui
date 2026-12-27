//! WinUI's `ParallaxView`: content that scrolls slower than what is over it.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, AvailableSpace, ElementId, IntoElement, Pixels, ScrollHandle, Size, StyleRefinement, Window, canvas, point, px, size};
use crate::zoom::div;

type Content = Box<dyn FnOnce(Size<Pixels>, &mut Window, &mut App) -> AnyElement>;

/// A WinUI 3 `ParallaxView`: while its source scrolls from one end to the
/// other, its child moves by the shift only, so it seems further away. The
/// child is that much larger than the view. Fills its parent unless sized.
#[derive(IntoElement)]
pub struct ParallaxView {
    id: ElementId,
    content: Content,
    source: Option<ScrollHandle>,
    shift: (f32, f32),
    style: StyleRefinement,
}

impl ParallaxView {
    /// `content` draws the child at the size it is given, at least. A
    /// [`SmoothImage`](crate::SmoothImage) glides where a plain picture goes in
    /// whole pixels.
    pub fn new<E: IntoElement>(id: impl Into<ElementId>, content: impl FnOnce(Size<Pixels>, &mut Window, &mut App) -> E + 'static) -> Self {
        Self {
            id: id.into(),
            content: Box::new(|size, window, cx| content(size, window, cx).into_any_element()),
            source: None,
            shift: (0., 0.),
            style: StyleRefinement::default(),
        }
    }

    /// `Source`: what the parallax follows, by its scroll handle.
    pub fn source(mut self, source: &ScrollHandle) -> Self {
        self.source = Some(source.clone());
        self
    }

    /// `HorizontalShift`: how far the child moves in all. Negative goes the other way.
    pub fn horizontal_shift(mut self, shift: f32) -> Self {
        self.shift.0 = shift;
        self
    }

    /// `VerticalShift`.
    pub fn vertical_shift(mut self, shift: f32) -> Self {
        self.shift.1 = shift;
        self
    }
}

impl Styled for ParallaxView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Where the child is, with its source scrolled `at` out of `end`. It never
/// moves faster than the source (`MaxVerticalShiftRatio` is 1).
// ParallaxView::GetParallaxExpression
fn shifted(shift: f32, at: f32, end: f32) -> f32 {
    if shift == 0. || end <= 0. {
        return 0.;
    }
    let at = at.clamp(0., end);
    let ratio = (shift.abs() / end).min(1.);
    if shift > 0. { -ratio * at } else { ratio * (at - end) }
}

impl RenderOnce for ParallaxView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (shift, source, content) = (self.shift, self.source, self.content);
        let known = window.use_keyed_state(self.id.clone(), cx, |_, _| None);
        let prepaint = move |bounds: gpui_kit::Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let (at, end) = source.map_or(Default::default(), |s| (s.offset(), s.max_offset()));
            // the source may be laid out after this, so look again when its extent changed
            if known.read(cx) != &Some(end) {
                known.update(cx, |known, _| *known = Some(end));
                window.request_animation_frame();
            }
            let child = bounds.size + size(px(shift.0.abs()), px(shift.1.abs()));
            let offset = point(
                px(shifted(shift.0, -at.x.as_f32(), end.x.as_f32())),
                px(shifted(shift.1, -at.y.as_f32(), end.y.as_f32())),
            );
            let mut content = content(child, window, cx);
            content.prepaint_as_root(bounds.origin + offset, child.map(AvailableSpace::Definite), window, cx);
            content
        };
        let mut root = div()
            .id(self.id)
            .size_full()
            .overflow_hidden()
            .child(canvas(prepaint, |_, mut content: AnyElement, window, cx| content.paint(window, cx)).size_full());
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_from_end_to_end() {
        assert_eq!([0., 500., 1000., 1200.].map(|at| shifted(400., at, 1000.)), [0., -200., -400., -400.]);
        assert_eq!([0., 500., 1000.].map(|at| shifted(-400., at, 1000.)), [-400., -200., 0.]);
        // a short list doesn't push the picture faster than itself
        assert_eq!(shifted(400., 100., 100.), -100.);
    }
}
