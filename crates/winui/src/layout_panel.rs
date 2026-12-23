//! WinUI's LayoutPanel: a repeater layout over ordinary children.

use gpui_kit::{AnyElement, App, Bounds, ElementId, IntoElement, ParentElement, RenderOnce, Size, StyleRefinement, Styled, Window, point, size};

use crate::panel::{Measure, Panel};
use crate::{Arranged, RepeaterLayout};

/// A panel with a border, corner radius and padding (all through [`Styled`]) whose
/// children are placed by a [`RepeaterLayout`]. Without one they all fill it.
#[derive(IntoElement)]
pub struct LayoutPanel {
    id: ElementId,
    layout: Option<RepeaterLayout>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl LayoutPanel {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), layout: None, children: Vec::new(), style: StyleRefinement::default() }
    }

    pub fn layout(mut self, layout: RepeaterLayout) -> Self {
        self.layout = Some(layout);
        self
    }
}

impl ParentElement for LayoutPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for LayoutPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for LayoutPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { id, layout, children, style } = self;
        let count = children.len();
        Panel::new(id, style, children, move |available, measure| arrange(layout.as_ref(), count, available, measure))
    }
}

fn arrange(layout: Option<&RepeaterLayout>, count: usize, available: Size<Option<f32>>, measure: &mut Measure<'_>) -> Arranged {
    let mut size_of = |i: usize| measure(i, available);
    match layout {
        None => overlay(count, available, &mut size_of),
        Some(layout) => layout.arrange(count, available.map(|s| s.unwrap_or(f32::INFINITY)), &mut size_of),
    }
}

/// Every child over the whole panel, which is as large as the largest.
fn overlay(count: usize, available: Size<Option<f32>>, size_of: &mut dyn FnMut(usize) -> Size<f32>) -> Arranged {
    let extent = (0..count).map(size_of).fold(size(0f32, 0f32), |a, b| size(a.width.max(b.width), a.height.max(b.height)));
    let slot = size(available.width.unwrap_or(extent.width), available.height.unwrap_or(extent.height));
    Arranged { rects: vec![Bounds::new(point(0., 0.), slot); count], extent }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_layout_children_share_the_panel() {
        let a = arrange(None, 2, size(Some(100.), None), &mut |i, _| size(20. + i as f32 * 10., 40. - i as f32 * 10.));
        assert_eq!(a.extent, size(30., 40.));
        assert_eq!(a.rects[1], Bounds::new(point(0., 0.), size(100., 40.)));
    }

    #[test]
    fn stack_stretches_across_and_spaces_along() {
        let layout = RepeaterLayout::Stack { vertical: true, spacing: 8. };
        let a = arrange(Some(&layout), 2, size(Some(100.), None), &mut |_, _| size(20., 40.));
        assert_eq!(a.rects[1], Bounds::new(point(0., 48.), size(100., 40.)));
        assert_eq!(a.extent, size(20., 88.));
    }
}
