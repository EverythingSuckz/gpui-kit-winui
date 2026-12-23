//! WinUI's WrapPanel: children in a line that wraps.

use gpui_kit::{
    AnyElement, App, Axis, Bounds, ElementId, IntoElement, ParentElement, RenderOnce, Size, StyleRefinement, Styled, Window, point,
    relative, size,
};

use crate::Arranged;
use crate::panel::Panel;

/// Whether a [`WrapPanel`]'s last child fills the rest of its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapPanelItemsStretch {
    #[default]
    None,
    Last,
}

/// Children side by side (or stacked, when vertical), starting a new line when the
/// next one doesn't fit. A child without a height (width, when vertical) takes the
/// line's.
#[derive(IntoElement)]
pub struct WrapPanel {
    id: ElementId,
    orientation: Axis,
    item_spacing: f32,
    line_spacing: f32,
    items_stretch: WrapPanelItemsStretch,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl WrapPanel {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            orientation: Axis::Horizontal,
            item_spacing: 0.,
            line_spacing: 0.,
            items_stretch: WrapPanelItemsStretch::None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn orientation(mut self, orientation: Axis) -> Self {
        self.orientation = orientation;
        self
    }

    /// The gap between children in a line.
    pub fn item_spacing(mut self, spacing: f32) -> Self {
        self.item_spacing = spacing;
        self
    }

    /// The gap between lines.
    pub fn line_spacing(mut self, spacing: f32) -> Self {
        self.line_spacing = spacing;
        self
    }

    pub fn items_stretch(mut self, stretch: WrapPanelItemsStretch) -> Self {
        self.items_stretch = stretch;
        self
    }
}

impl ParentElement for WrapPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for WrapPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for WrapPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { id, orientation, item_spacing, line_spacing, items_stretch, children, style } = self;
        let vertical = orientation == Axis::Vertical;
        let count = children.len();
        let stretch_last = items_stretch == WrapPanelItemsStretch::Last;
        // children fill the panel given by a parent, so lines can wrap when vertical
        let mut style = style;
        if vertical {
            style.size.height.get_or_insert(relative(1.).into());
        }
        Panel::new(id, style, children, move |available, measure| {
            let sizes: Vec<_> = (0..count).map(|i| measure(i, available)).collect();
            arrange(&sizes, available, orientation, size(item_spacing, line_spacing), stretch_last)
        })
    }
}

/// `spacing` is (between items, between lines).
fn arrange(sizes: &[Size<f32>], available: Size<Option<f32>>, orientation: Axis, spacing: Size<f32>, stretch_last: bool) -> Arranged {
    let vertical = orientation == Axis::Vertical;
    let flip = |s: Size<f32>| if vertical { size(s.height, s.width) } else { s };
    // width is along a line, height across the lines
    let limit = if vertical { available.height } else { available.width };
    // (u, v, length) per child and (first child, thickness) per line
    let mut places: Vec<(f32, f32, f32)> = Vec::with_capacity(sizes.len());
    let mut lines: Vec<(usize, f32)> = vec![(0, 0.)];
    let (mut u, mut v, mut longest) = (0f32, 0f32, 0f32);
    for (i, &desired) in sizes.iter().enumerate() {
        let desired = flip(desired);
        // WinUI also wraps before a first child longer than the panel, leaving an empty line
        if u > 0. && limit.is_some_and(|limit| desired.width + u > limit + 1.0e-3) {
            u = 0.;
            v += lines.last().map_or(0., |l| l.1) + spacing.height;
            lines.push((i, 0.));
        }
        let mut length = desired.width;
        // up to the padding, where WinUI goes over it to the panel's edge
        if i + 1 == sizes.len()
            && stretch_last
            && let Some(limit) = limit
        {
            length = (limit - u).max(0.);
        }
        places.push((u, v, length));
        if let Some(line) = lines.last_mut() {
            line.1 = line.1.max(desired.height);
        }
        u += length + spacing.width;
        // the trailing spacing is part of WinUI's desired length
        longest = longest.max(u);
    }
    let thickness = if sizes.is_empty() { 0. } else { v + lines.last().map_or(0., |l| l.1) };
    let mut rects = Vec::with_capacity(sizes.len());
    for (n, &(first, height)) in lines.iter().enumerate() {
        let past = lines.get(n + 1).map_or(places.len(), |l| l.0);
        for &(u, v, length) in &places[first..past] {
            let origin = if vertical { point(v, u) } else { point(u, v) };
            rects.push(Bounds::new(origin, flip(size(length, height))));
        }
    }
    // layout never gives a panel more than it was offered
    let longest = limit.map_or(longest, |limit| longest.min(limit));
    Arranged { rects, extent: flip(size(longest, thickness)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<f32> {
        Bounds::new(point(x, y), size(w, h))
    }

    #[test]
    fn wraps_and_gives_each_line_its_tallest() {
        let sizes = [size(72., 30.), size(112., 37.), size(150., 30.)];
        let a = arrange(&sizes, size(Some(200.), None), Axis::Horizontal, size(8., 4.), false);
        assert_eq!(a.rects, [rect(0., 0., 72., 37.), rect(80., 0., 112., 37.), rect(0., 41., 150., 30.)]);
        assert_eq!(a.extent, size(200., 71.));
    }

    #[test]
    fn last_child_stretches_to_the_end() {
        let sizes = [size(72., 37.), size(72., 37.)];
        let a = arrange(&sizes, size(Some(334.), None), Axis::Horizontal, size(8., 0.), true);
        assert_eq!(a.rects[1], rect(80., 0., 254., 37.));
    }

    #[test]
    fn a_first_child_longer_than_the_panel_stays_on_the_first_line() {
        let sizes = [size(120., 30.), size(40., 30.)];
        let a = arrange(&sizes, size(Some(100.), None), Axis::Horizontal, size(8., 4.), false);
        assert_eq!(a.rects, [rect(0., 0., 120., 30.), rect(0., 34., 40., 30.)]);
    }

    #[test]
    fn vertical_wraps_by_height() {
        let sizes = [size(40., 30.), size(60., 30.), size(50., 30.)];
        let a = arrange(&sizes, size(None, Some(70.)), Axis::Vertical, size(8., 8.), false);
        assert_eq!(a.rects, [rect(0., 0., 60., 30.), rect(0., 38., 60., 30.), rect(68., 0., 50., 30.)]);
        assert_eq!(a.extent, size(118., 70.));
    }
}
