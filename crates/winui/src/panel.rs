//! What the layout panels share: an element that measures its children, asks a
//! function where they go, and is as large as that says.

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement as _, LayoutId, ParentElement as _,
    Pixels, Refineable as _, Size, Style, StyleRefinement, Styled as _, Window, point, px, size,
};

use crate::Arranged;
use crate::zoom::{Look, Pen, div, zooming};

/// A child's desired size in the space offered; `None` offers as much as it wants.
pub(crate) type Measure<'a> = dyn FnMut(usize, Size<Option<f32>>) -> Size<f32> + 'a;

type Arrange = Box<dyn Fn(Size<Option<f32>>, &mut Measure<'_>) -> Arranged>;

/// WinUI's measure and arrange passes over ordinary children. A child without a
/// size of its own fills the rectangle it's given (`Stretch`); one with a size
/// sits at its start, or in the middle with `.m_auto()`.
pub(crate) struct Panel {
    id: ElementId,
    style: StyleRefinement,
    children: Vec<AnyElement>,
    /// The children's sizes with all the space they want, once measured.
    natural: Vec<Option<Size<Pixels>>>,
    arrange: Arrange,
    // taken from the style in a page that zooms
    look: Option<Look>,
}

impl Panel {
    /// `arrange` gets the space inside the padding, unbounded where it is
    /// `None`, and gives every child's rectangle and the panel's own size.
    pub(crate) fn new(
        id: ElementId,
        style: StyleRefinement,
        children: Vec<AnyElement>,
        arrange: impl Fn(Size<Option<f32>>, &mut Measure<'_>) -> Arranged + 'static,
    ) -> Self {
        // a one-cell grid stretches what has no size of its own, in both directions
        let natural = vec![None; children.len()];
        let children =
            children.into_iter().map(|child| div().size_full().grid().grid_cols(1).grid_rows(1).child(child).into_any_element()).collect();
        Self { id, style, children, natural, arrange: Box::new(arrange), look: None }
    }

    fn arrange(&mut self, space: Size<Option<f32>>, window: &mut Window, cx: &mut App) -> Arranged {
        let (children, naturals) = (&mut self.children, &mut self.natural);
        (self.arrange)(space, &mut |ix, space| {
            let offered = space.map(|s| s.map_or(AvailableSpace::MaxContent, |s| AvailableSpace::Definite(px(s))));
            // a size on offer would stretch the child to it: only the width is offered, for text to wrap in
            let natural = *naturals[ix].get_or_insert_with(|| {
                children[ix].layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx)
            });
            let natural = if space.width.is_some_and(|w| natural.width.as_f32() > w) {
                children[ix].layout_as_root(size(offered.width, AvailableSpace::MaxContent), window, cx)
            } else {
                natural
            };
            natural.map(|n| n.as_f32())
        })
    }
}

impl Element for Panel {
    /// The size the panel was arranged for.
    type RequestLayoutState = Size<Option<f32>>;
    /// What the panel cuts its children to.
    type PrepaintState = (Option<ContentMask<Pixels>>, Pen);

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        if zooming() {
            self.look = Some(Look::take(&mut self.style, window));
        }
        // text wraps in the width the panel had last frame: this frame's isn't known yet
        let last = id.and_then(|id| window.with_element_state(id, |last: Option<Size<f32>>, _| (last, last.unwrap_or_default())));
        let space = match last {
            Some(last) if last.width > 0. => size(Some(last.width), None),
            _ => size(None, None),
        };
        let height = self.arrange(space, window, cx).extent.height;
        let width = self.arrange(size(None, None), window, cx).extent.width;
        let mut style = Style::default();
        style.refine(&self.style);
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(offered) => offered.min(px(width)),
                _ => px(width),
            });
            size(width, known.height.unwrap_or(px(height)))
        });
        (layout, space)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        assumed: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let mut style = Style::default();
        style.refine(&self.style);
        let rem = window.rem_size();
        let (edges, borders) = (style.padding.to_pixels(bounds.size.into(), rem), style.border_widths.to_pixels(rem));
        let origin = bounds.origin + point(edges.left + borders.left, edges.top + borders.top);
        let inner = size(
            (bounds.size.width - edges.left - edges.right - borders.left - borders.right).max(px(0.)),
            (bounds.size.height - edges.top - edges.bottom - borders.top - borders.bottom).max(px(0.)),
        )
        .map(|s| s.as_f32());
        if let Some(id) = id {
            window.with_element_state(id, |_: Option<Size<f32>>, _| ((), inner));
        }
        let arranged = self.arrange(inner.map(Some), window, cx);
        if assumed.width != Some(inner.width) && (arranged.extent.height - inner.height).abs() > 0.5 {
            window.request_animation_frame();
        }
        // XAML's layout clip: only a panel with more in it than fits cuts it off
        let overflows = arranged.extent.width > inner.width + 0.5 || arranged.extent.height > inner.height + 0.5;
        let pen = Pen::new();
        let clip = overflows.then(|| pen.mask(bounds));
        window.with_content_mask(clip, |window| {
            for (child, rect) in self.children.iter_mut().zip(&arranged.rects) {
                child.layout_as_root(rect.size.map(|s| AvailableSpace::Definite(px(s))), window, cx);
                child.prepaint_at(origin + rect.origin.map(px), window, cx);
            }
        });
        (clip, pen)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        (clip, pen): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut style = Style::default();
        style.refine(&self.style);
        let at = pen.bounds(bounds);
        if let Some(look) = &self.look {
            look.paint_back(at, pen.scale(), window);
        }
        style.paint(at, window, cx, |window, cx| {
            window.with_content_mask(*clip, |window| {
                for child in &mut self.children {
                    child.paint(window, cx);
                }
            });
        });
        if let Some(look) = &self.look {
            look.paint_border(at, pen.scale(), window);
        }
    }
}
