//! WinUI's Viewbox: scales its content to a size.
//!
//! gpui can't scale an element that's been built, so the content is built for a
//! scale: once at 1x1 to find its natural size, then at the scale that fits.

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, ParentElement as _, Pixels, Refineable as _, Size, Style, StyleRefinement, Styled, Window, point, px, size,
};
use crate::zoom::{Pen, div};

/// WinUI's `Stretch`: how a [`Viewbox`] fits its content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stretch {
    /// The content keeps its size.
    None,
    /// Each axis fills the box on its own.
    Fill,
    /// The largest uniform scale that fits.
    #[default]
    Uniform,
    /// The smallest uniform scale that covers; the rest is clipped.
    UniformToFill,
}

/// WinUI's `StretchDirection`: which way a [`Viewbox`] may scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StretchDirection {
    UpOnly,
    DownOnly,
    #[default]
    Both,
}

type Build = Box<dyn Fn(Size<f32>, &mut Window, &mut App) -> AnyElement>;

/// A box that scales its content. The content is centred when smaller than the
/// box; when larger it keeps the top left corner and is cut, as in WinUI.
pub struct Viewbox {
    id: ElementId,
    build: Build,
    stretch: Stretch,
    direction: StretchDirection,
    top: bool,
    style: StyleRefinement,
}

impl Viewbox {
    /// `build` makes the content for a scale: it multiplies every width by
    /// `scale.width` and every height by `scale.height`.
    pub fn new(id: impl Into<ElementId>, build: impl Fn(Size<f32>, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self {
            id: id.into(),
            build: Box::new(build),
            stretch: Stretch::default(),
            direction: StretchDirection::default(),
            top: false,
            style: StyleRefinement::default(),
        }
    }

    pub fn stretch(mut self, stretch: Stretch) -> Self {
        self.stretch = stretch;
        self
    }

    pub fn stretch_direction(mut self, direction: StretchDirection) -> Self {
        self.direction = direction;
        self
    }

    /// `VerticalAlignment="Top"`: shorter content sits at the top, not the middle.
    pub fn align_top(mut self) -> Self {
        self.top = true;
        self
    }
}

impl Styled for Viewbox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Viewbox.cpp `ComputeScaleFactor`; a `None` side of `available` is unbounded.
fn scale_factor(available: Size<Option<f32>>, content: Size<f32>, stretch: Stretch, direction: StretchDirection) -> Size<f32> {
    if stretch == Stretch::None || (available.width.is_none() && available.height.is_none()) {
        return size(1., 1.);
    }
    let ratio = |room: f32, content: f32| if content.abs() < 1.0e-6 { 0. } else { room / content };
    let x = available.width.map(|w| ratio(w, content.width));
    let y = available.height.map(|h| ratio(h, content.height));
    let scale = match (x, y) {
        (Some(x), Some(y)) => match stretch {
            Stretch::Uniform => size(x.min(y), x.min(y)),
            Stretch::UniformToFill => size(x.max(y), x.max(y)),
            _ => size(x, y),
        },
        (Some(one), None) | (None, Some(one)) => size(one, one),
        (None, None) => size(1., 1.),
    };
    scale.map(|s| match direction {
        StretchDirection::UpOnly => s.max(1.),
        StretchDirection::DownOnly => s.min(1.),
        StretchDirection::Both => s,
    })
}

/// Where content of length `content` starts in a box of length `room`.
fn offset(room: f32, content: f32, start: bool) -> f32 {
    if start { 0. } else { ((room - content) / 2.).max(0.) }
}

impl Element for Viewbox {
    /// The content's natural size.
    type RequestLayoutState = Size<f32>;
    /// The scaled content, and what cuts it off.
    type PrepaintState = (AnyElement, ContentMask<Pixels>);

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
    ) -> (LayoutId, Self::RequestLayoutState) {
        // its own namespace keeps the measuring copy's state apart from the drawn one's
        let natural = window.with_element_namespace("viewbox-measure", |window| {
            let mut content = (self.build)(size(1., 1.), window, cx);
            content.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx).map(|s| s.as_f32())
        });
        let mut style = Style::default();
        style.refine(&self.style);
        let (stretch, direction) = (self.stretch, self.direction);
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let room = |known: Option<Pixels>, offered: AvailableSpace| match (known, offered) {
                (Some(known), _) => Some(known.as_f32()),
                (None, AvailableSpace::Definite(offered)) => Some(offered.as_f32()),
                _ => None,
            };
            let available = size(room(known.width, available.width), room(known.height, available.height));
            let scale = scale_factor(available, natural, stretch, direction);
            size(known.width.unwrap_or(px(natural.width * scale.width)), known.height.unwrap_or(px(natural.height * scale.height)))
        });
        (layout, natural)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        natural: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let room = bounds.size.map(|s| s.as_f32());
        let scale = scale_factor(room.map(Some), *natural, self.stretch, self.direction);
        let scaled = size(natural.width * scale.width, natural.height * scale.height);
        // the one-cell grid stretches the content to the scaled size
        let mut content = div()
            .w(px(scaled.width))
            .h(px(scaled.height))
            .grid()
            .grid_cols(1)
            .grid_rows(1)
            .child((self.build)(scale, window, cx))
            .into_any_element();
        content.layout_as_root(scaled.map(|s| AvailableSpace::Definite(px(s))), window, cx);
        let origin = bounds.origin + point(px(offset(room.width, scaled.width, false)), px(offset(room.height, scaled.height, self.top)));
        let mask = Pen::new().mask(bounds);
        window.with_content_mask(Some(mask), |window| content.prepaint_at(origin, window, cx));
        (content, mask)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        (content, mask): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(*mask), |window| content.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(w: Option<f32>, h: Option<f32>, stretch: Stretch, direction: StretchDirection) -> Size<f32> {
        scale_factor(size(w, h), size(100., 50.), stretch, direction)
    }

    #[test]
    fn stretch_modes() {
        let both = StretchDirection::Both;
        assert_eq!(scale(Some(200.), Some(200.), Stretch::None, both), size(1., 1.));
        assert_eq!(scale(Some(200.), Some(200.), Stretch::Fill, both), size(2., 4.));
        assert_eq!(scale(Some(200.), Some(200.), Stretch::Uniform, both), size(2., 2.));
        assert_eq!(scale(Some(200.), Some(200.), Stretch::UniformToFill, both), size(4., 4.));
        assert_eq!(scale(None, Some(200.), Stretch::Uniform, both), size(4., 4.));
        assert_eq!(scale(None, None, Stretch::Fill, both), size(1., 1.));
    }

    #[test]
    fn stretch_directions_hold_at_one() {
        assert_eq!(scale(Some(50.), Some(200.), Stretch::Fill, StretchDirection::UpOnly), size(1., 4.));
        assert_eq!(scale(Some(50.), Some(200.), Stretch::Fill, StretchDirection::DownOnly), size(0.5, 1.));
    }

    #[test]
    fn overflow_keeps_the_corner() {
        assert_eq!(offset(200., 100., false), 50.);
        assert_eq!(offset(200., 300., false), 0.);
        assert_eq!(offset(200., 100., true), 0.);
    }
}
