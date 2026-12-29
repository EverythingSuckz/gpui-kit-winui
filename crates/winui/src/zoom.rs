//! Elements that zoom with the page they are in.
//!
//! gpui can't scale an element, so while a [`Frame`](crate::Frame) zooms its page
//! ([`NavigationTransition::DrillIn`](crate::NavigationTransition::DrillIn)), what is
//! in the page has to draw itself larger or smaller. The [`div`] here does: use it in
//! place of gpui's, and the boxes, texts and pictures of a page follow the zoom. At
//! rest it is gpui's own.
//!
//! What a canvas draws goes through [`place`], and coloured text through [`text`].
//! Any other element in a page keeps its size; in [`whole`] it moves with the rest.
use std::cell::Cell;
use std::ops::Range;

use gpui_kit::prelude::*;
use gpui_kit::{
    AbsoluteLength, AnyElement, App, Bounds, BoxShadow, ContentMask, Corners, Display, Edges, Element, ElementId, Fill, FillOptions, FillRule, GlobalElementId, HighlightStyle,
    Hitbox, Hsla, Img, InspectorElementId, Interactivity, IntoElement, LayoutId, Overflow, PaintQuad, PathBuilder, PathStyle, Pixels, Point, ShapedLine, SharedString, StyleRefinement,
    StyledText, TextLayout, TextStyle, Visibility, Window, img, point, px,
};

use crate::zoom_text::{self, Glyph};

type Scaling = (f32, Point<Pixels>);

thread_local! {
    /// The zoom of the page being placed: its scale, and the point that stays.
    static ZOOM: Cell<Option<Scaling>> = const { Cell::new(None) };
    /// Whether what is laid out is in a page that zooms.
    static ZOOMING: Cell<bool> = const { Cell::new(false) };
}

/// Whether what is being built or laid out is in a page that zooms.
// what is built while the page is placed, such as a list's rows, has only ZOOM
pub(crate) fn zooming() -> bool {
    ZOOMING.get() || ZOOM.get().is_some()
}

fn zoomed(at: Point<Pixels>, (scale, pivot): Scaling) -> Point<Pixels> {
    pivot + (at - pivot) * scale
}

fn zoomed_bounds(b: Bounds<Pixels>, zoom: Scaling) -> Bounds<Pixels> {
    Bounds::from_corners(zoomed(b.origin, zoom), zoomed(b.bottom_right(), zoom))
}

/// Where the zoom of the page puts what a canvas draws in `bounds`, and at what
/// scale. Only known while the canvas is prepainted.
pub fn place(bounds: Bounds<Pixels>) -> (Bounds<Pixels>, f32) {
    let pen = Pen::new();
    (pen.bounds(bounds), pen.scale())
}

/// Draws what is given in the places and sizes of the page at rest where the zoom
/// of the page puts it. Made while an element is prepainted, for when it is painted.
#[derive(Clone, Copy, Default)]
pub(crate) struct Pen(Option<Scaling>);

impl Pen {
    pub(crate) fn new() -> Self {
        Self(ZOOM.get())
    }

    pub(crate) fn scale(self) -> f32 {
        self.0.map_or(1., |zoom| zoom.0)
    }

    pub(crate) fn at(self, p: Point<Pixels>) -> Point<Pixels> {
        self.0.map_or(p, |zoom| zoomed(p, zoom))
    }

    pub(crate) fn bounds(self, b: Bounds<Pixels>) -> Bounds<Pixels> {
        self.0.map_or(b, |zoom| zoomed_bounds(b, zoom))
    }

    pub(crate) fn mask(self, bounds: Bounds<Pixels>) -> ContentMask<Pixels> {
        ContentMask { bounds: self.bounds(bounds) }
    }

    pub(crate) fn quad(self, quad: PaintQuad, window: &mut Window) {
        if self.0.is_none() {
            return window.paint_quad(quad);
        }
        let look = Look {
            fill: Some(Fill::Color(quad.background)),
            border: quad.border_color,
            widths: quad.border_widths.map(|w| stroke(*w, window)),
            radii: quad.corner_radii,
            shadows: Vec::new(),
            clips: point(false, false),
        };
        let at = self.bounds(quad.bounds);
        look.paint_back(at, self.scale(), window);
        look.paint_border(at, self.scale(), window);
    }

    /// A line of text, in the middle of `bounds`' height.
    pub(crate) fn line(self, line: &ShapedLine, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, cx: &App) {
        let baseline = bounds.top() + (bounds.size.height - line.ascent - line.descent) / 2. + line.ascent;
        let glyphs = line.runs.iter().flat_map(|run| {
            run.glyphs.iter().map(|glyph| Glyph {
                font: run.font_id,
                id: glyph.id,
                at: point(bounds.left() + glyph.position.x, baseline + glyph.position.y),
                size: line.font_size,
                color,
                emoji: glyph.is_emoji,
            })
        });
        self.glyphs(glyphs.collect(), bounds, window, cx);
    }

    /// A line that reads upwards from `foot`, where its baseline starts.
    pub(crate) fn upright_line(self, line: &ShapedLine, foot: Point<Pixels>, color: Hsla, window: &mut Window, cx: &App) {
        zoom_text::paint_upright(line, foot, color, self.0, window, cx);
    }

    /// `glyphs` of a text in `bounds`.
    pub(crate) fn glyphs(self, glyphs: Vec<Glyph>, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let Some(zoom) = self.0 else {
            for glyph in glyphs {
                glyph.paint(window);
            }
            return;
        };
        zoom_text::paint_glyphs(glyphs, bounds, zoom, window, cx);
    }
}

/// Moves what `prepaint` places by whole pixels, to where the zoom puts the middle of
/// `bounds`. What zooms on its own in there still ends up where it would have.
fn moved<R>(bounds: Bounds<Pixels>, zoom: Scaling, window: &mut Window, prepaint: impl FnOnce(Point<Pixels>, &mut Window) -> R) -> R {
    let to = zoomed(bounds.center(), zoom) - bounds.center();
    let by = point(window.pixel_snap(to.x), window.pixel_snap(to.y));
    let (scale, pivot) = zoom;
    ZOOM.set(Some((scale, pivot - by * (scale / (1. - scale)))));
    let result = window.with_element_offset(by, |window| prepaint(by, window));
    ZOOM.set(Some(zoom));
    result
}

/// Sets the zoom for what is in `child`.
pub(crate) struct Zoom {
    pub(crate) scale: f32,
    pub(crate) pivot: (f32, f32),
    pub(crate) child: AnyElement,
}

impl Element for Zoom {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        // a page at rest may be in one that zooms
        let outer = ZOOMING.replace(self.scale != 1. || ZOOMING.get());
        let layout = self.child.request_layout(window, cx);
        ZOOMING.set(outer);
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let pivot = bounds.origin + point(bounds.size.width * self.pivot.0, bounds.size.height * self.pivot.1);
        let outer = ZOOM.get();
        if self.scale != 1. {
            ZOOM.set(Some((self.scale, pivot)));
        }
        self.child.prepaint(window, cx);
        ZOOM.set(outer);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// What a box draws itself while it zooms, taken out of its style.
pub(crate) struct Look {
    fill: Option<Fill>,
    border: Hsla,
    widths: Edges<Pixels>,
    radii: Corners<Pixels>,
    shadows: Vec<BoxShadow>,
    clips: Point<bool>,
}

impl Look {
    pub(crate) fn take(style: &mut StyleRefinement, window: &Window) -> Self {
        let rem = window.rem_size();
        let cuts = |o: Option<Overflow>| matches!(o, Some(Overflow::Hidden | Overflow::Scroll));
        let clips = point(cuts(style.overflow.x), cuts(style.overflow.y));
        // it clips where it is, not where it will be. One that scrolls has to
        if !scrolls(style) {
            if clips.x {
                style.overflow.x = None;
                // what hiding the overflow meant for its size
                style.min_size.width.get_or_insert(px(0.).into());
            }
            if clips.y {
                style.overflow.y = None;
                style.min_size.height.get_or_insert(px(0.).into());
            }
        }
        let opacity = style.opacity.unwrap_or(1.);
        let width = |w: Option<AbsoluteLength>| w.map_or(px(0.), |w| w.to_pixels(rem));
        let (widths, radii) = (&style.border_widths, &style.corner_radii);
        let mut look = Self {
            widths: Edges { top: width(widths.top), right: width(widths.right), bottom: width(widths.bottom), left: width(widths.left) }
                .map(|w| stroke(*w, window)),
            radii: Corners {
                top_left: width(radii.top_left),
                top_right: width(radii.top_right),
                bottom_right: width(radii.bottom_right),
                bottom_left: width(radii.bottom_left),
            },
            fill: style.background.take().map(|Fill::Color(c)| Fill::Color(c.opacity(opacity))),
            border: style.border_color.take().unwrap_or_default().opacity(opacity),
            shadows: style.box_shadow.take().unwrap_or_default(),
            clips,
        };
        for shadow in &mut look.shadows {
            shadow.color = shadow.color.opacity(opacity);
        }
        if style.visibility == Some(Visibility::Hidden) || style.display == Some(Display::None) {
            (look.fill, look.border, look.shadows) = (None, Hsla::default(), Vec::new());
        }
        look
    }

    fn mask(&self, b: Bounds<Pixels>, scale: f32) -> Option<ContentMask<Pixels>> {
        if !self.clips.x && !self.clips.y {
            return None;
        }
        // the side that doesn't clip
        const FAR: Pixels = px(100_000.);
        let w = self.widths.map(|w| *w * scale);
        let mut inner = Bounds::from_corners(point(b.left() + w.left, b.top() + w.top), point(b.right() - w.right, b.bottom() - w.bottom));
        if !self.clips.x {
            (inner.origin.x, inner.size.width) = (-FAR, FAR * 2.);
        }
        if !self.clips.y {
            (inner.origin.y, inner.size.height) = (-FAR, FAR * 2.);
        }
        Some(ContentMask { bounds: inner })
    }

    // paths, whose edges can lie between pixels
    pub(crate) fn paint_back(&self, b: Bounds<Pixels>, scale: f32, window: &mut Window) {
        if !self.shadows.is_empty() {
            let shadows: Vec<_> = self
                .shadows
                .iter()
                .map(|s| BoxShadow { offset: s.offset * scale, blur_radius: s.blur_radius * scale, spread_radius: s.spread_radius * scale, ..s.clone() })
                .collect();
            window.paint_drop_shadows(b, self.radii.map(|r| *r * scale), &shadows);
        }
        if let Some(Fill::Color(color)) = self.fill
            && b.intersects(&window.content_mask().bounds)
        {
            let mut path = PathBuilder::fill();
            add(&mut path, &rounded(b, self.radii.map(|r| point(*r, *r) * scale)));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }

    pub(crate) fn paint_border(&self, b: Bounds<Pixels>, scale: f32, window: &mut Window) {
        let (radii, w) = (self.radii.map(|r| *r * scale), self.widths.map(|w| *w * scale));
        let none = self.border.a == 0. || (w.top + w.right + w.bottom + w.left) <= px(0.);
        if none || !b.intersects(&window.content_mask().bounds) {
            return;
        }
        let mut path = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }));
        for outline in ring(b, radii, w) {
            add(&mut path, &outline);
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, self.border);
        }
    }
}

/// How wide gpui draws a border at rest, in whole pixels of the screen: scaled from
/// there, or its weight would change as the zoom ends.
fn stroke(width: Pixels, window: &Window) -> Pixels {
    let scale = window.scale_factor();
    if width > px(0.) { px((width.as_f32() * scale - 0.5).ceil().max(1.) / scale) } else { width }
}

fn scrolls(style: &StyleRefinement) -> bool {
    [style.overflow.x, style.overflow.y].contains(&Some(Overflow::Scroll))
}

/// The outlines of a border: around it, and back along its inside. Where a side has no
/// border the two are the same line, and only cancel out if they run opposite ways: the
/// even-odd rule would add up their edges and draw it.
fn ring(b: Bounds<Pixels>, radii: Corners<Pixels>, w: Edges<Pixels>) -> [[Point<Pixels>; 16]; 2] {
    let inner = Bounds::from_corners(point(b.left() + w.left, b.top() + w.top), point(b.right() - w.right, b.bottom() - w.bottom));
    let mut inside = rounded(
        inner,
        Corners {
            top_left: point(radii.top_left - w.left, radii.top_left - w.top),
            top_right: point(radii.top_right - w.right, radii.top_right - w.top),
            bottom_right: point(radii.bottom_right - w.right, radii.bottom_right - w.bottom),
            bottom_left: point(radii.bottom_left - w.left, radii.bottom_left - w.bottom),
        },
    );
    inside.reverse();
    [rounded(b, radii.map(|r| point(*r, *r))), inside]
}

/// The outline of a box with round corners: where each corner starts, its curve's two
/// handles, and where it ends.
fn rounded(b: Bounds<Pixels>, radii: Corners<Point<Pixels>>) -> [Point<Pixels>; 16] {
    let most = b.size.width.min(b.size.height) / 2.;
    let r = radii.map(|r| r.map(|r| r.min(most).max(px(0.))));
    // how far a curve's handles are from the corner, to look like a circle
    let k = 1. - 0.5523;
    let o = px(0.);
    let corner = |p: Point<Pixels>, from: Point<Pixels>, to: Point<Pixels>| [p + from, p + from * k, p + to * k, p + to];
    let corners = [
        corner(b.origin, point(o, r.top_left.y), point(r.top_left.x, o)),
        corner(b.top_right(), point(-r.top_right.x, o), point(o, r.top_right.y)),
        corner(b.bottom_right(), point(o, -r.bottom_right.y), point(-r.bottom_right.x, o)),
        corner(b.bottom_left(), point(r.bottom_left.x, o), point(o, -r.bottom_left.y)),
    ];
    std::array::from_fn(|i| corners[i / 4][i % 4])
}

fn add(path: &mut PathBuilder, outline: &[Point<Pixels>; 16]) {
    path.move_to(outline[0]);
    for corner in outline.as_chunks::<4>().0 {
        path.line_to(corner[0]);
        path.cubic_bezier_to(corner[3], corner[1], corner[2]);
    }
    path.close();
}

/// gpui's `div`, which also zooms with the page it is in.
pub struct Div {
    inner: gpui_kit::Div,
    // handed to `inner` when it is laid out
    children: Vec<AnyElement>,
    look: Option<Look>,
}

/// gpui's `div`, which also zooms with the page it is in.
#[track_caller]
pub fn div() -> Div {
    Div { inner: gpui_kit::div(), children: Vec::new(), look: None }
}

impl Styled for Div {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}

impl InteractiveElement for Div {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.inner.interactivity()
    }
}

impl ParentElement for Div {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// Swaps the plain texts and pictures for ones that zoom.
fn that_zooms(mut child: AnyElement) -> AnyElement {
    if let Some(plain) = child.downcast_mut::<SharedString>() {
        return Text::new(std::mem::take(plain)).into_any();
    }
    if let Some(plain) = child.downcast_mut::<&'static str>() {
        return Text::new(*plain).into_any();
    }
    if let Some(picture) = child.downcast_mut::<Img>() {
        return Picture(std::mem::replace(picture, img(""))).into_any();
    }
    child
}

/// What goes straight into one of gpui-base's elements, whose own `div` leaves plain
/// texts and pictures as they are.
pub(crate) fn inside(children: impl IntoIterator<Item = AnyElement>) -> impl Iterator<Item = AnyElement> {
    let zooming = zooming();
    children.into_iter().map(move |child| if zooming { that_zooms(child) } else { child })
}

/// Where a box was put: itself, its scale, and what gpui's own `div` is told.
pub struct Placed {
    hitbox: Option<Hitbox>,
    at: Bounds<Pixels>,
    scale: f32,
    inner: Bounds<Pixels>,
}

impl Element for Div {
    type RequestLayoutState = <gpui_kit::Div as Element>::RequestLayoutState;
    type PrepaintState = Placed;

    fn id(&self) -> Option<ElementId> {
        Element::id(&self.inner)
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.inner.source_location()
    }

    fn a11y_role(&self) -> Option<gpui_kit::accesskit::Role> {
        self.inner.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut gpui_kit::accesskit::Node) {
        self.inner.write_a11y_info(node);
    }

    fn a11y_synthetic_children(&mut self, placed: &mut Placed, builder: &mut gpui_kit::A11ySubtreeBuilder) {
        self.inner.a11y_synthetic_children(&mut placed.hitbox, builder);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let children = std::mem::take(&mut self.children);
        if zooming() {
            self.look = Some(Look::take(self.inner.style(), window));
            self.inner.extend(children.into_iter().map(that_zooms));
        } else {
            self.inner.extend(children);
        }
        self.inner.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Placed {
        let Some(look) = &self.look else {
            let hitbox = self.inner.prepaint(id, inspector, bounds, state, window, cx);
            return Placed { hitbox, at: bounds, scale: 1., inner: bounds };
        };
        let (at, scale) = place(bounds);
        let mask = look.mask(at, scale);
        let scrolls = scrolls(self.inner.style());
        let inner = &mut self.inner;
        window.with_content_mask(mask, |window| match ZOOM.get() {
            // the size of what it shows and where its content is depend on its own
            Some(zoom) if scrolls => moved(bounds, zoom, window, |by, window| {
                let inside = bounds + by;
                Placed { hitbox: inner.prepaint(id, inspector, inside, state, window, cx), at, scale, inner: inside }
            }),
            _ => Placed { hitbox: inner.prepaint(id, inspector, bounds, state, window, cx), at, scale, inner: at },
        })
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        placed: &mut Placed,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Placed { hitbox, at, scale, inner } = placed;
        if let Some(look) = &self.look {
            look.paint_back(*at, *scale, window);
        }
        let mask = self.look.as_ref().and_then(|look| look.mask(*at, *scale));
        window.with_content_mask(mask, |window| self.inner.paint(id, inspector, *inner, state, hitbox, window, cx));
        if let Some(look) = &self.look {
            look.paint_border(*at, *scale, window);
        }
    }
}

/// A picture that zooms.
struct Picture(Img);

impl Element for Picture {
    type RequestLayoutState = <Img as Element>::RequestLayoutState;
    type PrepaintState = (<Img as Element>::PrepaintState, Bounds<Pixels>);

    fn id(&self) -> Option<ElementId> {
        Element::id(&self.0)
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.0.source_location()
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.0.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        (self.0.prepaint(id, inspector, bounds, state, window, cx), place(bounds).0)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        (hitbox, at): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(id, inspector, *at, state, hitbox, window, cx);
    }
}

/// Text in the style around it, with some of it in other colours or weights.
pub fn text(text: impl Into<SharedString>, highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>) -> Text {
    let highlights: Vec<_> = highlights.into_iter().collect();
    let child = StyledText::new(text).with_highlights(highlights.iter().cloned());
    Text { layout: child.layout().clone(), style: TextStyle::default(), highlights, child }
}

/// Text that zooms with its page. It has to be in a font that Windows has, on the web
/// in the theme's own, and without a line through it: other text only moves.
/// Made by [`text`]; the plain texts in a [`div`] become one on their own.
pub struct Text {
    child: StyledText,
    layout: TextLayout,
    style: TextStyle,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
}

impl Text {
    fn new(text: impl Into<SharedString>) -> Self {
        let child = StyledText::new(text);
        Self { layout: child.layout().clone(), style: TextStyle::default(), highlights: Vec::new(), child }
    }
}

impl Element for Text {
    type RequestLayoutState = ();
    type PrepaintState = Option<Scaling>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.style = window.text_style();
        self.child.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Scaling> {
        let zoom = ZOOM.get().filter(|_| zoom_text::can_zoom(&self.layout, &self.style, &self.highlights, window));
        let at = match ZOOM.get() {
            Some(_) if zoom.is_none() => {
                // whole pixels down, so all lines move at once
                let mut to = place(bounds).0;
                to.origin.y = bounds.origin.y + window.pixel_snap(to.origin.y - bounds.origin.y);
                Bounds::new(to.origin, bounds.size)
            }
            _ => bounds,
        };
        self.child.prepaint(id, inspector, at, &mut (), window, cx);
        zoom
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        zoom: &mut Option<Scaling>,
        window: &mut Window,
        cx: &mut App,
    ) {
        match zoom {
            Some(zoom) => zoom_text::paint(&self.layout, &self.style, &self.highlights, *zoom, window, cx),
            None => self.child.paint(id, inspector, bounds, &mut (), &mut (), window, cx),
        }
    }
}

/// An element that can't zoom itself: it keeps its size and moves with the page. What
/// is in it zooms if it can.
pub fn whole(child: impl IntoElement) -> Whole {
    Whole(child.into_any_element())
}

/// Made by [`whole`].
pub struct Whole(AnyElement);

impl Element for Whole {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.0.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        match ZOOM.get() {
            Some(zoom) => moved(bounds, zoom, window, |_, window| {
                self.0.prepaint(window, cx);
            }),
            None => {
                self.0.prepaint(window, cx);
            }
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a border covers, as the winding of its outlines adds up.
    fn covered(widths: Edges<Pixels>) -> f32 {
        let b = Bounds::new(point(px(10.), px(20.)), gpui_kit::size(px(120.), px(32.)));
        let area = |p: [Point<Pixels>; 16]| (0..16).map(|i| (p[i].x * p[(i + 1) % 16].y.as_f32() - p[(i + 1) % 16].x * p[i].y.as_f32()).as_f32() / 2.).sum::<f32>();
        ring(b, Corners::all(px(4.)), widths).map(area).iter().sum()
    }

    #[test]
    fn a_side_without_a_border_is_not_drawn() {
        let none = Edges::all(px(0.));
        assert!(covered(none).abs() < 0.01);
        // a text box's bottom line: its straight part and the corners it runs out in
        let bottom = covered(Edges { bottom: px(1.), ..none });
        assert!((112. ..120.).contains(&bottom), "{bottom}");
        assert!((covered(Edges::all(px(1.))) - 300.).abs() < 10.);
    }
}
