//! WinUI's VariableSizedWrapGrid: a wrapping grid whose items can span cells.

use gpui_kit::{
    AnyElement, App, Axis, Bounds, ElementId, IntoElement, Length, RenderOnce, Size, StyleRefinement, Styled, Window, point, size,
};

use crate::Arranged;
use crate::panel::Panel;

/// Where a child that didn't fit is put: far enough to never be seen (WinUI doesn't arrange it).
const UNPLACED: f32 = -1.0e5;

/// A grid of equal cells filled in order, down columns by default, where a child can
/// take several rows and columns. A child with its own width or height is centred in
/// its cell block, one without fills it.
#[derive(IntoElement)]
pub struct VariableSizedWrapGrid {
    id: ElementId,
    item_width: Option<f32>,
    item_height: Option<f32>,
    orientation: Axis,
    maximum: Option<usize>,
    children: Vec<AnyElement>,
    /// (rows, columns) per child
    spans: Vec<(usize, usize)>,
    style: StyleRefinement,
}

impl VariableSizedWrapGrid {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            item_width: None,
            item_height: None,
            orientation: Axis::Vertical,
            maximum: None,
            children: Vec::new(),
            spans: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    /// The width of a cell; the first child's when unset.
    pub fn item_width(mut self, width: f32) -> Self {
        self.item_width = Some(width);
        self
    }

    /// The height of a cell; the first child's when unset.
    pub fn item_height(mut self, height: f32) -> Self {
        self.item_height = Some(height);
        self
    }

    /// `Vertical` (the default) fills a column before starting the next one.
    pub fn orientation(mut self, orientation: Axis) -> Self {
        self.orientation = orientation;
        self
    }

    /// The most cells in a column (`Vertical`) or a row (`Horizontal`).
    pub fn maximum_rows_or_columns(mut self, maximum: usize) -> Self {
        self.maximum = Some(maximum);
        self
    }

    /// A child in one cell.
    pub fn child(self, child: impl IntoElement + Styled) -> Self {
        self.child_spanned(child, 1, 1)
    }

    /// A child over `row_span` rows and `column_span` columns.
    pub fn child_spanned<C: IntoElement + Styled>(mut self, mut child: C, row_span: usize, column_span: usize) -> Self {
        let style = child.style();
        // auto margins centre a sized child, but would shrink one that should fill
        if style.size.width.is_some() {
            style.margin.left.get_or_insert(Length::Auto);
            style.margin.right.get_or_insert(Length::Auto);
        }
        if style.size.height.is_some() {
            style.margin.top.get_or_insert(Length::Auto);
            style.margin.bottom.get_or_insert(Length::Auto);
        }
        self.children.push(child.into_any_element());
        self.spans.push((row_span.max(1), column_span.max(1)));
        self
    }
}

impl Styled for VariableSizedWrapGrid {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for VariableSizedWrapGrid {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { id, item_width, item_height, orientation, maximum, children, spans, style } = self;
        Panel::new(id, style, children, move |available, measure| {
            let Some(&(rows, columns)) = spans.first() else {
                return Arranged::default();
            };
            // ComputeBounds: the first child's size stands in for a missing item size
            let first = match (item_width, item_height) {
                (Some(w), Some(h)) => size(w, h),
                _ => {
                    let offered = size(
                        item_width.map(|w| w * columns as f32).or(available.width),
                        item_height.map(|h| h * rows as f32).or(available.height),
                    );
                    measure(0, offered)
                }
            };
            let item = size(item_width.unwrap_or(first.width), item_height.unwrap_or(first.height));
            arrange(&spans, item, available, orientation, maximum)
        })
    }
}

/// A child's cells: the first one along the line and across it, and how many of each.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Block {
    at: usize,
    line: usize,
    length: usize,
    lines: usize,
}

/// WinUI's OccupancyMap: each child, given as (cells along a line, lines), takes the
/// next free block at or after the one before it; earlier gaps are never refilled.
/// The result stops at the first child that doesn't fit.
fn pack(spans: &[(usize, usize)], per_line: usize, lines: usize) -> Vec<Block> {
    let mut used = vec![false; per_line * lines];
    let (mut at, mut line) = (0, 0);
    let mut blocks = Vec::with_capacity(spans.len());
    for &(length, across) in spans {
        let wanted = length.min(per_line);
        let mut wanted_lines = across.min(lines);
        while line < lines {
            if at == per_line {
                at = 0;
                line += 1;
            }
            let mut occupied = true;
            let mut j = 0;
            while j < wanted_lines {
                if line + j >= lines {
                    wanted_lines = lines.saturating_sub(line);
                    break;
                }
                for i in 0..wanted {
                    occupied = at + i >= per_line || used[(line + j) * per_line + at + i];
                    if occupied {
                        break;
                    }
                }
                if occupied {
                    break;
                }
                j += 1;
            }
            if !occupied {
                break;
            }
            at += 1;
            if at == per_line || at + wanted > per_line {
                at = 0;
                line += 1;
            }
        }
        if line >= lines || at >= per_line {
            break;
        }
        let block = Block { at, line, length: length.min(per_line - at), lines: across.min(lines - line) };
        for l in line..line + block.lines {
            used[l * per_line + at..l * per_line + at + block.length].fill(true);
        }
        blocks.push(block);
        at += length;
        if at >= per_line {
            at = 0;
            line += 1;
        }
    }
    blocks
}

/// `spans` are (rows, columns); `available` is unbounded where `None`.
fn arrange(spans: &[(usize, usize)], item: Size<f32>, available: Size<Option<f32>>, orientation: Axis, maximum: Option<usize>) -> Arranged {
    let vertical = orientation == Axis::Vertical;
    let flip = |s: Size<f32>| if vertical { size(s.height, s.width) } else { s };
    // from here on width is along a line and height across the lines
    let cell = flip(item);
    let (along_room, across_room) =
        if vertical { (available.height, available.width) } else { (available.width, available.height) };
    let oriented: Vec<(usize, usize)> = spans.iter().map(|&(r, c)| if vertical { (r, c) } else { (c, r) }).collect();
    // the epsilon keeps a room of exactly n cells from losing one to rounding
    let fit = |room: Option<f32>, cell: f32| room.filter(|_| cell > 0.).map(|room| (room / cell + 1.0e-3).floor() as usize);
    let total_along: usize = oriented.iter().map(|s| s.0).sum();
    let total_across: usize = oriented.iter().map(|s| s.1).sum();
    let mut per_line = fit(along_room, cell.width).unwrap_or(total_along).max(1);
    if let Some(maximum) = maximum.filter(|m| *m > 0) {
        per_line = per_line.min(maximum);
    }
    let lines = fit(across_room, cell.height).map_or(total_across, |n| n.min(total_across)).max(1);

    let blocks = pack(&oriented, per_line, lines);
    let used_along = blocks.iter().map(|b| b.at + b.length).max().unwrap_or(1);
    let used_lines = blocks.iter().map(|b| b.line + b.lines).max().unwrap_or(1);
    let extent = flip(size(used_along as f32 * cell.width, used_lines as f32 * cell.height));
    let rects = (0..spans.len())
        .map(|i| {
            let Some(block) = blocks.get(i) else {
                return Bounds::new(point(UNPLACED, UNPLACED), size(0., 0.));
            };
            let mut length = block.length as f32 * cell.width;
            // ArrangeOverride: a child longer than a whole line isn't cut to it if there's room
            if block.at == 0 && oriented[i].0 >= used_along {
                let room = if vertical { extent.height } else { extent.width };
                length = length.max((oriented[i].0 as f32 * cell.width).min(room));
            }
            let (x, y) = (block.at as f32 * cell.width, block.line as f32 * cell.height);
            let across = block.lines as f32 * cell.height;
            let origin = if vertical { point(y, x) } else { point(x, y) };
            Bounds::new(origin, flip(size(length, across)))
        })
        .collect();
    Arranged { rects, extent }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: [(usize, usize); 4] = [(1, 1), (2, 1), (1, 2), (2, 2)];

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<f32> {
        Bounds::new(point(x, y), size(w, h))
    }

    #[test]
    fn gallery_sample_fills_columns_of_three() {
        let a = arrange(&SAMPLE, size(44., 44.), size(Some(400.), None), Axis::Vertical, Some(3));
        assert_eq!(a.rects, [rect(0., 0., 44., 44.), rect(0., 44., 44., 88.), rect(44., 0., 88., 44.), rect(44., 44., 88., 88.)]);
        assert_eq!(a.extent, size(132., 132.));
    }

    #[test]
    fn gallery_sample_fills_rows_of_three() {
        // red and blue share the first row (blue reaching down), green doesn't fit beside them
        let a = arrange(&SAMPLE, size(44., 44.), size(Some(400.), None), Axis::Horizontal, Some(3));
        assert_eq!(a.rects, [rect(0., 0., 44., 44.), rect(44., 0., 44., 88.), rect(0., 88., 88., 44.), rect(0., 132., 88., 88.)]);
        assert_eq!(a.extent, size(88., 220.));
    }

    #[test]
    fn gaps_are_not_refilled_and_overflow_is_left_out() {
        let a = arrange(&[(1, 1), (1, 2), (1, 1)], size(10., 10.), size(Some(20.), Some(20.)), Axis::Horizontal, None);
        assert_eq!(a.rects[1], rect(0., 10., 20., 10.));
        assert_eq!(a.rects[2].origin, point(UNPLACED, UNPLACED));
        assert_eq!(a.extent, size(20., 20.));
    }
}
