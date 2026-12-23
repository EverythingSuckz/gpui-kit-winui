//! WinUI's RelativePanel: children placed by their relations to each other and the panel.

use gpui_kit::{
    AnyElement, App, Bounds, ElementId, IntoElement, RenderOnce, SharedString, Size, StyleRefinement, Styled, Window, point, size,
};

use crate::Arranged;
use crate::panel::{Measure, Panel};

// one dimension's relations: `after` is RightOf/Below, `before` LeftOf/Above
#[derive(Clone, Debug, Default)]
struct Links<T> {
    after: Option<T>,
    before: Option<T>,
    near_with: Option<T>,
    far_with: Option<T>,
    centre_with: Option<T>,
    near_panel: bool,
    far_panel: bool,
    centre_panel: bool,
}

impl<T> Links<T> {
    fn map<U>(&self, mut f: impl FnMut(&T) -> Option<U>) -> Links<U> {
        let mut f = |t: &Option<T>| t.as_ref().and_then(&mut f);
        Links {
            after: f(&self.after),
            before: f(&self.before),
            near_with: f(&self.near_with),
            far_with: f(&self.far_with),
            centre_with: f(&self.centre_with),
            near_panel: self.near_panel,
            far_panel: self.far_panel,
            centre_panel: self.centre_panel,
        }
    }
}

/// A RelativePanel child's name and how it is placed (the `RelativePanel.*`
/// attached properties). Relations name a sibling. With none it sits at the
/// panel's top left.
#[derive(Clone, Debug, Default)]
pub struct Relative {
    name: Option<SharedString>,
    // horizontal, then vertical
    axes: [Links<SharedString>; 2],
}

macro_rules! relations {
    ($($(#[$doc:meta])* $method:ident => $axis:literal . $field:ident,)*) => {
        $($(#[$doc])* pub fn $method(mut self, name: impl Into<SharedString>) -> Self {
            self.axes[$axis].$field = Some(name.into());
            self
        })*
    };
}

macro_rules! panel_relations {
    ($($(#[$doc:meta])* $method:ident => $axis:literal . $field:ident,)*) => {
        $($(#[$doc])* pub fn $method(mut self) -> Self {
            self.axes[$axis].$field = true;
            self
        })*
    };
}

impl Relative {
    /// An unnamed child.
    pub fn new() -> Self {
        Self::default()
    }

    /// A child its siblings can refer to (`x:Name`).
    pub fn named(name: impl Into<SharedString>) -> Self {
        Self { name: Some(name.into()), ..Self::default() }
    }

    relations! {
        /// `LeftOf`
        left_of => 0.before,
        /// `Above`
        above => 1.before,
        /// `RightOf`
        right_of => 0.after,
        /// `Below`
        below => 1.after,
        /// `AlignLeftWith`
        align_left_with => 0.near_with,
        /// `AlignTopWith`
        align_top_with => 1.near_with,
        /// `AlignRightWith`
        align_right_with => 0.far_with,
        /// `AlignBottomWith`
        align_bottom_with => 1.far_with,
        /// `AlignHorizontalCenterWith`
        align_horizontal_center_with => 0.centre_with,
        /// `AlignVerticalCenterWith`
        align_vertical_center_with => 1.centre_with,
    }

    panel_relations! {
        /// `AlignLeftWithPanel`
        align_left_with_panel => 0.near_panel,
        /// `AlignTopWithPanel`
        align_top_with_panel => 1.near_panel,
        /// `AlignRightWithPanel`
        align_right_with_panel => 0.far_panel,
        /// `AlignBottomWithPanel`
        align_bottom_with_panel => 1.far_panel,
        /// `AlignHorizontalCenterWithPanel`
        align_horizontal_center_with_panel => 0.centre_panel,
        /// `AlignVerticalCenterWithPanel`
        align_vertical_center_with_panel => 1.centre_panel,
    }
}

/// A WinUI 3 RelativePanel. A child without a size of its own is as large as
/// its content, or fills the space between two edges it is aligned to.
#[derive(IntoElement)]
pub struct RelativePanel {
    id: ElementId,
    relations: Vec<Relative>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl RelativePanel {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), relations: Vec::new(), children: Vec::new(), style: StyleRefinement::default() }
    }

    pub fn child(mut self, relative: Relative, child: impl IntoElement) -> Self {
        self.relations.push(relative);
        self.children.push(child.into_any_element());
        self
    }
}

impl Styled for RelativePanel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for RelativePanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut graph = Graph::new(&self.relations);
        let order = graph.order();
        debug_assert!(!order.circular, "RelativePanel: circular relation");
        let order = order.nodes;
        Panel::new(self.id, self.style, self.children, move |space, measure| graph.arrange(&order, space, measure))
    }
}

type Nodes = Vec<[Links<usize>; 2]>;

#[derive(Clone, Copy, Default)]
struct Span {
    start: f32,
    len: f32,
}

// RPGraph::Accumulate*'s running edges
#[derive(Default)]
struct Extremes {
    min: f32,
    max: f32,
    min_capped: bool,
    max_capped: bool,
}

// the port of RPGraph and RPNode, one axis at a time
struct Graph {
    nodes: Nodes,
}

struct Order {
    /// Every node after those it refers to.
    nodes: Vec<usize>,
    circular: bool,
}

impl Graph {
    fn new(relations: &[Relative]) -> Self {
        let find = |name: &SharedString| {
            let found = relations.iter().position(|r| r.name.as_ref() == Some(name));
            debug_assert!(found.is_some(), "RelativePanel: no child named {name}");
            found
        };
        Self { nodes: relations.iter().map(|r| [r.axes[0].map(find), r.axes[1].map(find)]).collect() }
    }

    // the order MeasureNode resolves in; a relation that closes a circle is dropped
    fn order(&mut self) -> Order {
        fn visit(ix: usize, nodes: &mut Nodes, pending: &mut [bool], done: &mut [bool], order: &mut Order) {
            if done[ix] {
                return;
            }
            pending[ix] = true;
            for (axis, slot) in [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2), (0, 3), (1, 3), (0, 4), (1, 4)] {
                let links = &mut nodes[ix][axis];
                let link = match slot {
                    0 => &mut links.before,
                    1 => &mut links.after,
                    2 => &mut links.near_with,
                    3 => &mut links.far_with,
                    _ => &mut links.centre_with,
                };
                let Some(other) = *link else { continue };
                if pending[other] {
                    *link = None;
                    order.circular = true;
                } else {
                    visit(other, nodes, pending, done, order);
                }
            }
            pending[ix] = false;
            done[ix] = true;
            order.nodes.push(ix);
        }
        let count = self.nodes.len();
        let mut order = Order { nodes: Vec::with_capacity(count), circular: false };
        let (mut pending, mut done) = (vec![false; count], vec![false; count]);
        for ix in 0..count {
            visit(ix, &mut self.nodes, &mut pending, &mut done, &mut order);
        }
        order
    }

    // CalculateMeasureRect{Horizontally,Vertically}
    fn measure_span(&self, ix: usize, axis: usize, available: f32, arranged: &[[Span; 2]]) -> Span {
        let mut span = Span { start: 0., len: available };
        if !available.is_finite() {
            return span;
        }
        let links = &self.nodes[ix][axis];
        let of = |other: usize| arranged[other][axis];
        let (mut from_near, mut from_far) = (false, false);
        if !links.near_panel {
            if let Some(other) = links.near_with {
                span.start = of(other).start;
                span.len -= span.start;
            } else if links.centre_with.is_some() {
                from_near = true;
            } else if let Some(other) = links.after {
                span.start = of(other).start + of(other).len;
                span.len -= span.start;
            }
        }
        if !links.far_panel {
            if let Some(other) = links.far_with {
                span.len -= available - (of(other).start + of(other).len);
            } else if links.centre_with.is_some() {
                from_far = true;
            } else if let Some(other) = links.before {
                span.len -= available - of(other).start;
            }
        }
        if from_near && from_far && let Some(other) = links.centre_with {
            let centre = of(other).start + of(other).len / 2.;
            span.len = centre.min(available - centre) * 2.;
            span.start = centre - span.len / 2.;
        }
        span
    }

    // CalculateArrangeRect{Horizontally,Vertically}
    fn arrange_span(&self, ix: usize, axis: usize, measured: Span, desired: f32) -> Span {
        let l = &self.nodes[ix][axis];
        let centred_with = l.centre_with.is_some();
        let near = l.near_panel || l.near_with.is_some() || (l.after.is_some() && !centred_with);
        let far = l.far_panel || l.far_with.is_some() || (l.before.is_some() && !centred_with);
        let len = desired.min(measured.len);
        if near && far {
            measured
        } else if near {
            Span { start: measured.start, len }
        } else if far {
            Span { start: measured.start + measured.len - len, len }
        } else if self.centre_anchored(ix, axis) {
            Span { start: measured.start + measured.len / 2. - len / 2., len }
        } else {
            Span { start: measured.start, len }
        }
    }

    // Is{Horizontal,Vertical}CenterAnchored
    fn centre_anchored(&self, ix: usize, axis: usize) -> bool {
        let l = &self.nodes[ix][axis];
        let pinned = l.near_panel || l.far_panel || l.near_with.is_some() || l.far_with.is_some();
        !pinned && ((l.centre_panel && l.before.is_none() && l.after.is_none()) || l.centre_with.is_some())
    }

    // AccumulatePositiveDesired{Width,Height}
    fn forward(&self, ix: usize, axis: usize, mut at: f32, desired: &[[f32; 2]], e: &mut Extremes) {
        let l = &self.nodes[ix][axis];
        let initial = at;
        let (mut from_near, mut from_far) = (false, false);
        at += desired[ix][axis];
        e.max = e.max.max(at);

        if l.near_panel {
            if !e.max_capped {
                e.max = at;
                e.max_capped = true;
            }
        } else if let Some(other) = l.near_with {
            // the same element on both sides is walked once, from the far one
            if l.near_with != l.far_with {
                self.backward(other, axis, at, desired, e);
            }
        } else if l.centre_with.is_some() {
            from_near = true;
        } else if let Some(other) = l.after {
            self.forward(other, axis, at, desired, e);
        }

        if l.far_panel {
            e.min = if e.min_capped { e.min.min(initial) } else { initial };
            e.min_capped = true;
        } else if let Some(other) = l.far_with {
            self.forward(other, axis, initial, desired, e);
        } else if l.centre_with.is_some() {
            from_far = true;
        } else if let Some(other) = l.before {
            self.backward(other, axis, initial, desired, e);
        }

        let centre = at - desired[ix][axis] / 2.;
        if from_near && from_far && let Some(other) = l.centre_with {
            let edge = centre - desired[other][axis] / 2.;
            e.min = e.min.min(edge);
            self.forward(other, axis, edge, desired, e);
        } else if self.centre_anchored(ix, axis) {
            e.max = (e.max - centre).max(centre - e.min) * 2.;
            e.min = 0.;
        }
    }

    // AccumulateNegativeDesired{Width,Height}
    fn backward(&self, ix: usize, axis: usize, mut at: f32, desired: &[[f32; 2]], e: &mut Extremes) {
        let l = &self.nodes[ix][axis];
        let initial = at;
        let (mut from_near, mut from_far) = (false, false);
        at -= desired[ix][axis];
        e.min = e.min.min(at);

        if l.far_panel {
            if !e.min_capped {
                e.min = at;
                e.min_capped = true;
            }
        } else if let Some(other) = l.far_with {
            if l.far_with != l.near_with {
                self.forward(other, axis, at, desired, e);
            }
        } else if l.centre_with.is_some() {
            from_far = true;
        } else if let Some(other) = l.before {
            self.backward(other, axis, at, desired, e);
        }

        if l.near_panel {
            e.max = if e.max_capped { e.max.max(initial) } else { initial };
            e.max_capped = true;
        } else if let Some(other) = l.near_with {
            self.backward(other, axis, initial, desired, e);
        } else if l.centre_with.is_some() {
            from_near = true;
        } else if let Some(other) = l.after {
            self.forward(other, axis, initial, desired, e);
        }

        let centre = at + desired[ix][axis] / 2.;
        if from_near && from_far && let Some(other) = l.centre_with {
            let edge = centre + desired[other][axis] / 2.;
            e.max = e.max.max(edge);
            self.backward(other, axis, edge, desired, e);
        } else if self.centre_anchored(ix, axis) {
            e.max = (e.max - centre).max(centre - e.min) * 2.;
            e.min = 0.;
        }
    }

    // CalculateDesiredSize: the longest chain, walked from each node nothing hangs on
    fn desired_size(&self, axis: usize, desired: &[[f32; 2]]) -> f32 {
        let mut leaf = vec![true; self.nodes.len()];
        for node in &self.nodes {
            let l = &node[axis];
            let (mut from_near, mut from_far) = (false, false);
            if !l.near_panel {
                if let Some(other) = l.near_with {
                    leaf[other] = false;
                } else if l.centre_with.is_some() {
                    from_near = true;
                } else if let Some(other) = l.after {
                    leaf[other] = false;
                }
            }
            if !l.far_panel {
                if let Some(other) = l.far_with {
                    leaf[other] = false;
                } else if l.centre_with.is_some() {
                    from_far = true;
                } else if let Some(other) = l.before {
                    leaf[other] = false;
                }
            }
            if from_near && from_far && let Some(other) = l.centre_with {
                leaf[other] = false;
            }
        }
        (0..self.nodes.len()).filter(|&ix| leaf[ix]).fold(0., |longest, ix| {
            let mut e = Extremes::default();
            self.forward(ix, axis, 0., desired, &mut e);
            longest.max(e.max - e.min)
        })
    }

    // MeasureNodes, CalculateDesiredSize and ArrangeNodes
    fn arrange(&self, order: &[usize], space: Size<Option<f32>>, measure: &mut Measure<'_>) -> Arranged {
        let available = [space.width.unwrap_or(f32::INFINITY), space.height.unwrap_or(f32::INFINITY)];
        let mut measured = vec![[Span::default(); 2]; self.nodes.len()];
        let mut arranged = measured.clone();
        let mut desired = vec![[0.; 2]; self.nodes.len()];
        for &ix in order {
            for axis in 0..2 {
                measured[ix][axis] = self.measure_span(ix, axis, available[axis], &arranged);
            }
            let [width, height] = measured[ix].map(|s| s.len.is_finite().then(|| s.len.max(0.)));
            let child = measure(ix, size(width, height));
            // a child never asks for more than it was offered
            desired[ix] = [child.width.min(width.unwrap_or(f32::INFINITY)), child.height.min(height.unwrap_or(f32::INFINITY))];
            for axis in 0..2 {
                if available[axis].is_finite() {
                    arranged[ix][axis] = self.arrange_span(ix, axis, measured[ix][axis], desired[ix][axis]);
                }
            }
        }
        let extent = [self.desired_size(0, &desired), self.desired_size(1, &desired)];
        for axis in 0..2 {
            if available[axis].is_finite() {
                continue;
            }
            for &ix in order {
                measured[ix][axis] = self.measure_span(ix, axis, extent[axis], &arranged);
                arranged[ix][axis] = self.arrange_span(ix, axis, measured[ix][axis], desired[ix][axis]);
            }
        }
        let rects = arranged
            .iter()
            .map(|[h, v]| Bounds::new(point(h.start.max(0.), v.start.max(0.)), size(h.len.max(0.), v.len.max(0.))))
            .collect();
        Arranged { rects, extent: size(extent[0], extent[1]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(children: &[(Relative, f32, f32)], width: Option<f32>, height: Option<f32>) -> Arranged {
        let relations: Vec<Relative> = children.iter().map(|c| c.0.clone()).collect();
        let mut graph = Graph::new(&relations);
        let order = graph.order().nodes;
        graph.arrange(&order, size(width, height), &mut |ix, _| size(children[ix].1, children[ix].2))
    }

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<f32> {
        Bounds::new(point(x, y), size(width, height))
    }

    #[test]
    fn the_gallery_sample() {
        // the blue and yellow children's margins are part of their size
        let got = run(
            &[
                (Relative::named("1"), 50., 50.),
                (Relative::named("2").right_of("1"), 58., 50.),
                (Relative::named("3").align_right_with_panel(), 50., 50.),
                (Relative::named("4").below("3").align_horizontal_center_with("3"), 50., 58.),
            ],
            Some(300.),
            None,
        );
        assert_eq!(got.rects, vec![rect(0., 0., 50., 50.), rect(50., 0., 58., 50.), rect(250., 0., 50., 50.), rect(250., 50., 50., 58.)]);
        assert_eq!(got.extent, size(108., 108.));
    }

    #[test]
    fn a_child_can_refer_to_a_later_one() {
        let got = run(
            &[(Relative::new().left_of("b").above("b"), 20., 10.), (Relative::named("b").align_right_with_panel().align_bottom_with_panel(), 30., 40.)],
            Some(100.),
            Some(100.),
        );
        assert_eq!(got.rects, vec![rect(50., 50., 20., 10.), rect(70., 60., 30., 40.)]);
    }

    #[test]
    fn two_aligned_edges_stretch() {
        let got = run(
            &[
                (Relative::named("a"), 20., 10.),
                (Relative::new().right_of("a").align_right_with_panel().align_top_with("a").align_bottom_with("a"), 5., 5.),
            ],
            Some(100.),
            Some(50.),
        );
        assert_eq!(got.rects[1], rect(20., 0., 80., 10.));
    }

    #[test]
    fn centred_in_the_panel() {
        let child = Relative::new().align_horizontal_center_with_panel().align_vertical_center_with_panel();
        let got = run(&[(child, 20., 10.)], Some(100.), Some(50.));
        assert_eq!(got.rects, vec![rect(40., 20., 20., 10.)]);
        assert_eq!(got.extent, size(20., 10.));
    }

    #[test]
    fn a_circle_is_found_and_cut() {
        let mut graph = Graph::new(&[Relative::named("a").right_of("b"), Relative::named("b").right_of("a")]);
        let order = graph.order();
        assert!(order.circular);
        assert_eq!(order.nodes, vec![1, 0]);
        assert!(!graph.order().circular);
    }
}
