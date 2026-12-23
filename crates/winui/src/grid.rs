//! WinUI's Grid: rows and columns sized in pixels, by content or by share.

use gpui_kit::{
    AnyElement, App, Bounds, ElementId, IntoElement, RenderOnce, Size, StyleRefinement, Styled, Window, point, size,
};

use crate::Arranged;
use crate::panel::{Measure, Panel};

/// The height of a row or the width of a column (WinUI's `GridLength`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridLength {
    Px(f32),
    /// As large as the largest child in it.
    Auto,
    /// A share of what the others leave, by weight.
    Star(f32),
}

#[derive(Clone, Copy, Debug)]
struct Cell {
    row: usize,
    column: usize,
    row_span: usize,
    column_span: usize,
}

/// A WinUI 3 Grid. Without definitions it is one star cell. A child without a
/// size of its own fills its cell; one with a size sits at the cell's start, or
/// in the middle with `.m_auto()`.
#[derive(IntoElement)]
pub struct Grid {
    id: ElementId,
    rows: Vec<GridLength>,
    columns: Vec<GridLength>,
    row_spacing: f32,
    column_spacing: f32,
    cells: Vec<Cell>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl Grid {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            rows: Vec::new(),
            columns: Vec::new(),
            row_spacing: 0.,
            column_spacing: 0.,
            cells: Vec::new(),
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    /// `ColumnDefinitions`.
    pub fn columns(mut self, columns: impl IntoIterator<Item = GridLength>) -> Self {
        self.columns = columns.into_iter().collect();
        self
    }

    /// `RowDefinitions`.
    pub fn rows(mut self, rows: impl IntoIterator<Item = GridLength>) -> Self {
        self.rows = rows.into_iter().collect();
        self
    }

    pub fn column_spacing(mut self, spacing: f32) -> Self {
        self.column_spacing = spacing;
        self
    }

    pub fn row_spacing(mut self, spacing: f32) -> Self {
        self.row_spacing = spacing;
        self
    }

    /// Puts a child in a cell. Indices past the last definition mean the last one.
    pub fn child_at(self, row: usize, column: usize, child: impl IntoElement) -> Self {
        self.child_spanning(row, column, 1, 1, child)
    }

    /// Puts a child across `row_span` rows and `column_span` columns (`Grid.RowSpan`, `Grid.ColumnSpan`).
    pub fn child_spanning(mut self, row: usize, column: usize, row_span: usize, column_span: usize, child: impl IntoElement) -> Self {
        self.cells.push(Cell { row, column, row_span, column_span });
        self.children.push(child.into_any_element());
        self
    }
}

impl Styled for Grid {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Grid {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { id, rows, columns, row_spacing, column_spacing, cells, children, style } = self;
        Panel::new(id, style, children, move |space, measure| {
            arrange(&rows, &columns, size(column_spacing, row_spacing), &cells, space, measure)
        })
    }
}

// GRID_STARVALUE_MAX, Grid.h
const STAR_MAX: f32 = f32::MAX / u32::MAX as f32 - 1.;

// CDefinitionBase
#[derive(Clone, Copy)]
struct Definition {
    length: GridLength,
    // a star in unbounded space is sized like Auto
    effective: GridLength,
    min: f32,
    size: f32,
}

impl Definition {
    fn is_auto(&self) -> bool {
        self.effective == GridLength::Auto
    }

    fn is_star(&self) -> bool {
        matches!(self.effective, GridLength::Star(_))
    }

    fn preferred(&self) -> f32 {
        if !self.is_auto() && self.min < self.size { self.size } else { self.min }
    }

    fn grow(&mut self, min: f32) {
        self.min = self.min.max(min);
    }
}

// CGrid::ValidateDefinitions
fn definitions(lengths: &[GridLength], unbounded: bool) -> Vec<Definition> {
    let lengths = if lengths.is_empty() { &[GridLength::Star(1.)][..] } else { lengths };
    lengths
        .iter()
        .map(|&length| {
            let effective = match length {
                GridLength::Star(_) if unbounded => GridLength::Auto,
                other => other,
            };
            let (min, size) = match length {
                GridLength::Px(px) => (px.max(0.), px.max(0.)),
                _ => (0., f32::INFINITY),
            };
            Definition { length, effective, min, size }
        })
        .collect()
}

// CGrid::DistributeStarSpace; `size` holds each star's weight on the way in
fn distribute_stars(defs: &mut [Definition], stars: &[usize], available: f32) -> f32 {
    let mut order: Vec<usize> = stars.to_vec();
    let ratio = |d: &Definition| if d.size > 0. { STAR_MAX / d.size } else { 0. };
    order.sort_by(|&a, &b| ratio(&defs[a]).total_cmp(&ratio(&defs[b])));
    let mut weights = vec![0.; order.len()];
    let mut sum = 0.;
    for i in (0..order.len()).rev() {
        sum += defs[order[i]].size;
        weights[i] = sum;
    }
    let mut total = 0.;
    for (&i, weight) in order.iter().zip(weights) {
        let def = &mut defs[i];
        def.size = if def.size == 0. { def.min } else { def.min.max((available - total).max(0.) * (def.size / weight)) };
        total += def.size;
    }
    total
}

fn weight(length: GridLength) -> f32 {
    match length {
        GridLength::Star(weight) if weight >= f32::EPSILON => weight.min(STAR_MAX),
        _ => 0.,
    }
}

// CGrid::ResolveStar
fn resolve_stars(defs: &mut [Definition], available: f32) {
    let mut taken = 0.;
    let mut stars = Vec::new();
    for (i, def) in defs.iter_mut().enumerate() {
        match def.effective {
            GridLength::Star(_) => {
                def.size = weight(def.effective);
                stars.push(i);
            }
            GridLength::Px(_) => taken += def.size,
            GridLength::Auto => taken += def.min,
        }
    }
    distribute_stars(defs, &stars, available - taken);
}

// CGrid::SetFinalSize
fn set_final_size(defs: &mut [Definition], available: f32) {
    let mut stars = Vec::new();
    let mut taken = 0.;
    for (i, def) in defs.iter_mut().enumerate() {
        match def.length {
            GridLength::Star(_) => {
                def.size = weight(def.length);
                stars.push(i);
                continue;
            }
            GridLength::Px(px) => def.size = def.min.max(px),
            GridLength::Auto => def.size = def.min,
        }
        taken += def.size;
    }
    let total = taken + distribute_stars(defs, &stars, available - taken);
    // too much: those with the most room above their minimum give it up
    if total - available > f32::EPSILON {
        let mut order: Vec<usize> = (0..defs.len()).collect();
        order.sort_by(|&a, &b| (defs[a].size - defs[a].min).total_cmp(&(defs[b].size - defs[b].min)));
        let mut excess = available - total;
        for (n, &i) in order.iter().enumerate() {
            let def = &mut defs[i];
            let new = (def.size + excess / (order.len() - n) as f32).max(def.min).min(def.size);
            excess -= new - def.size;
            def.size = new;
        }
    }
}

// CGrid::EnsureMinSizeInDefinitionRange (definitions have no MaxWidth/MaxHeight here)
fn spread_span(range: &mut [Definition], spacing: f32, desired: f32) {
    let count = range.len();
    let requested = (desired - spacing * (count - 1) as f32).max(0.);
    let range_min: f32 = range.iter().map(|d| d.min).sum();
    if requested <= f32::EPSILON || requested <= range_min {
        return;
    }
    let preferred: f32 = range.iter().map(Definition::preferred).sum();
    let auto = |d: &Definition| d.length == GridLength::Auto;
    let autos = range.iter().filter(|d| auto(d)).count();
    let mut order: Vec<usize> = (0..count).collect();
    if requested <= preferred {
        // Auto ones first and left tight, then the others evenly up to their preferred size
        let key = |d: &Definition| (!auto(d), if auto(d) { d.min } else { d.preferred() });
        order.sort_by(|&a, &b| {
            let (a, b) = (key(&range[a]), key(&range[b]));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        let mut left = requested;
        for (n, &i) in order.iter().enumerate() {
            if n < autos {
                left -= range[i].min;
                continue;
            }
            let min = (left / (count - n) as f32).min(range[i].preferred());
            range[i].grow(min);
            left -= min;
            if left < f32::EPSILON {
                break;
            }
        }
    } else {
        // past the preferred sizes, the others grow before the Auto ones
        order.sort_by_key(|&i| auto(&range[i]));
        let mut left = requested - preferred;
        for (n, &i) in order.iter().enumerate() {
            let before = range[i].preferred();
            let share = if n < count - autos { count - autos - n } else { count - n };
            range[i].grow(before + left / share as f32);
            left -= range[i].min - before;
            if left < f32::EPSILON {
                break;
            }
        }
    }
}

// GetAvailableSizeForRange
fn available_in(range: &[Definition], spacing: f32) -> f32 {
    range.iter().map(|d| if d.is_auto() { d.min } else { d.size }).sum::<f32>() + spacing * (range.len() - 1) as f32
}

struct Placed {
    row: std::ops::Range<usize>,
    column: std::ops::Range<usize>,
}

fn clamped(start: usize, span: usize, count: usize) -> std::ops::Range<usize> {
    let start = start.min(count - 1);
    start..start + span.clamp(1, count - start)
}

struct Measuring<'a, 'm> {
    rows: Vec<Definition>,
    columns: Vec<Definition>,
    spacing: Size<f32>,
    cells: Vec<Placed>,
    measure: &'a mut Measure<'m>,
}

impl Measuring<'_, '_> {
    // CGrid::MeasureCellsGroup
    fn group(&mut self, group: &[usize], ignore_width: bool, unbounded_height: bool) {
        // (is_column, start, end) and the largest child across it
        let mut spans: Vec<(bool, std::ops::Range<usize>, f32)> = Vec::new();
        let mut register = |column: bool, range: std::ops::Range<usize>, desired: f32| {
            match spans.iter_mut().find(|s| s.0 == column && s.1 == range) {
                Some(span) => span.2 = span.2.max(desired),
                None => spans.push((column, range, desired)),
            }
        };
        for &ix in group {
            let cell = &self.cells[ix];
            let columns = &self.columns[cell.column.clone()];
            let rows = &self.rows[cell.row.clone()];
            let free = |range: &[Definition]| range.iter().any(Definition::is_auto) && !range.iter().any(Definition::is_star);
            let width = (!free(columns)).then(|| available_in(columns, self.spacing.width)).filter(|w| w.is_finite());
            let height = (!unbounded_height && !free(rows)).then(|| available_in(rows, self.spacing.height)).filter(|h| h.is_finite());
            let desired = (self.measure)(ix, size(width, height));
            if !ignore_width {
                if cell.column.len() == 1 {
                    self.columns[cell.column.start].grow(desired.width);
                } else {
                    register(true, cell.column.clone(), desired.width);
                }
            }
            if !unbounded_height {
                if cell.row.len() == 1 {
                    self.rows[cell.row.start].grow(desired.height);
                } else {
                    register(false, cell.row.clone(), desired.height);
                }
            }
        }
        for (column, range, desired) in spans {
            let (defs, spacing) = if column { (&mut self.columns, self.spacing.width) } else { (&mut self.rows, self.spacing.height) };
            spread_span(&mut defs[range], spacing, desired);
        }
    }
}

/// CGrid's measure and arrange. `spacing` is (column, row) spacing; an
/// unbounded dimension of `space` sizes the grid by its content.
fn arrange(
    rows: &[GridLength],
    columns: &[GridLength],
    spacing: Size<f32>,
    cells: &[Cell],
    space: Size<Option<f32>>,
    measure: &mut Measure<'_>,
) -> Arranged {
    let rows = definitions(rows, space.height.is_none());
    let columns = definitions(columns, space.width.is_none());
    let cells: Vec<Placed> = cells
        .iter()
        .map(|c| Placed { row: clamped(c.row, c.row_span, rows.len()), column: clamped(c.column, c.column_span, columns.len()) })
        .collect();

    // ValidateCells: which cells to measure when
    let mut groups: [Vec<usize>; 4] = Default::default();
    let mut auto_rows_star_column = false;
    for (ix, cell) in cells.iter().enumerate() {
        let star_row = rows[cell.row.clone()].iter().any(Definition::is_star);
        let star_column = columns[cell.column.clone()].iter().any(Definition::is_star);
        let auto_column = columns[cell.column.clone()].iter().any(Definition::is_auto);
        let group = match (star_row, star_column) {
            (false, false) => 0,
            (false, true) => {
                auto_rows_star_column |= rows[cell.row.clone()].iter().any(Definition::is_auto);
                2
            }
            (true, false) if auto_column => 1,
            (true, _) => 3,
        };
        groups[group].push(ix);
    }
    let [g1, g2, g3, g4] = groups;
    let star_rows = rows.iter().any(Definition::is_star);
    let star_columns = columns.iter().any(Definition::is_star);

    let mut grid = Measuring { rows, columns, spacing, cells, measure };
    let resolve_rows = |grid: &mut Measuring| {
        if star_rows && let Some(height) = space.height {
            let gaps = spacing.height * (grid.rows.len() - 1) as f32;
            resolve_stars(&mut grid.rows, height - gaps);
        }
    };
    let resolve_columns = |grid: &mut Measuring| {
        if star_columns && let Some(width) = space.width {
            let gaps = spacing.width * (grid.columns.len() - 1) as f32;
            resolve_stars(&mut grid.columns, width - gaps);
        }
    };
    grid.group(&g1, false, false);
    if !auto_rows_star_column {
        resolve_rows(&mut grid);
        grid.group(&g2, false, false);
        resolve_columns(&mut grid);
        grid.group(&g3, false, false);
    } else if g2.is_empty() {
        resolve_columns(&mut grid);
        grid.group(&g3, false, false);
        resolve_rows(&mut grid);
    } else {
        // a cycle: take the widths of group 2 first, its heights afterwards
        grid.group(&g2, false, true);
        resolve_columns(&mut grid);
        grid.group(&g3, false, false);
        resolve_rows(&mut grid);
        grid.group(&g2, true, false);
    }
    grid.group(&g4, false, false);

    let Measuring { mut rows, mut columns, cells, .. } = grid;
    let gaps = |defs: &[Definition], spacing: f32| spacing * (defs.len() - 1) as f32;
    let extent = size(
        columns.iter().map(|d| d.min).sum::<f32>() + gaps(&columns, spacing.width),
        rows.iter().map(|d| d.min).sum::<f32>() + gaps(&rows, spacing.height),
    );

    let final_width = space.width.unwrap_or(extent.width) - gaps(&columns, spacing.width);
    let final_height = space.height.unwrap_or(extent.height) - gaps(&rows, spacing.height);
    set_final_size(&mut columns, final_width);
    set_final_size(&mut rows, final_height);

    let slot = |defs: &[Definition], range: &std::ops::Range<usize>, spacing: f32| {
        let offset = defs[..range.start].iter().map(|d| d.size).sum::<f32>() + spacing * range.start as f32;
        let length = defs[range.clone()].iter().map(|d| d.size).sum::<f32>() + spacing * (range.len() - 1) as f32;
        (offset, length)
    };
    let rects = cells
        .iter()
        .map(|cell| {
            let (x, width) = slot(&columns, &cell.column, spacing.width);
            let (y, height) = slot(&rows, &cell.row, spacing.height);
            Bounds::new(point(x, y), size(width, height))
        })
        .collect();
    Arranged { rects, extent }
}

#[cfg(test)]
mod tests {
    use super::GridLength::{Auto, Px, Star};
    use super::*;

    fn cell(row: usize, column: usize) -> Cell {
        Cell { row, column, row_span: 1, column_span: 1 }
    }

    fn run(
        rows: &[GridLength],
        columns: &[GridLength],
        spacing: (f32, f32),
        cells: &[Cell],
        space: (Option<f32>, Option<f32>),
        desired: &[(f32, f32)],
    ) -> Arranged {
        arrange(rows, columns, size(spacing.0, spacing.1), cells, size(space.0, space.1), &mut |ix, _| {
            size(desired[ix].0, desired[ix].1)
        })
    }

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<f32> {
        Bounds::new(point(x, y), size(width, height))
    }

    #[test]
    fn pixel_cells_keep_their_size_past_the_grid() {
        let px = [Px(50.), Px(50.), Px(50.)];
        let got = run(&px, &px, (8., 8.), &[cell(0, 0), cell(2, 1)], (Some(240.), Some(160.)), &[(50., 50.); 2]);
        assert_eq!(got.rects, vec![rect(0., 0., 50., 50.), rect(58., 116., 50., 50.)]);
        assert_eq!(got.extent, size(166., 166.));
    }

    #[test]
    fn stars_share_what_pixel_and_auto_leave() {
        let columns = [Px(40.), Auto, Star(1.), Star(3.)];
        let cells = [cell(0, 1), cell(0, 2), cell(0, 3)];
        let got = run(&[], &columns, (0., 0.), &cells, (Some(300.), Some(20.)), &[(60., 10.), (5., 10.), (5., 10.)]);
        assert_eq!(got.rects, vec![rect(40., 0., 60., 20.), rect(100., 0., 50., 20.), rect(150., 0., 150., 20.)]);
    }

    #[test]
    fn a_star_is_as_wide_as_its_content_needs() {
        let got = run(&[], &[Star(1.), Star(1.)], (0., 0.), &[cell(0, 0)], (Some(100.), Some(10.)), &[(80., 10.)]);
        assert_eq!(got.rects, vec![rect(0., 0., 80., 10.)]);
        assert_eq!(got.extent.width, 80.);
    }

    #[test]
    fn unbounded_stars_size_to_content() {
        let got = run(&[], &[], (0., 0.), &[cell(0, 0), cell(0, 0)], (None, None), &[(30., 10.), (20., 40.)]);
        assert_eq!(got.extent, size(30., 40.));
    }

    #[test]
    fn a_span_grows_the_auto_columns_it_crosses() {
        let cells = [cell(0, 0), Cell { row: 1, column: 0, row_span: 1, column_span: 2 }];
        let got = run(&[Auto, Auto], &[Auto, Auto], (10., 0.), &cells, (None, None), &[(20., 10.), (100., 10.)]);
        // 100 - 10 spacing = 90: the 70 past what's there is split between the two Auto columns
        assert_eq!(got.rects, vec![rect(0., 0., 55., 10.), rect(0., 10., 100., 10.)]);
    }

    #[test]
    fn a_span_prefers_the_column_that_is_not_auto() {
        let cells = [Cell { row: 0, column: 0, row_span: 1, column_span: 2 }];
        let got = run(&[], &[Auto, Px(30.)], (0., 0.), &cells, (None, None), &[(100., 10.)]);
        assert_eq!(got.extent.width, 100.);
        assert_eq!(got.rects[0].size.width, 100.);
    }

    #[test]
    fn indices_past_the_end_mean_the_last_definition() {
        let cells = [Cell { row: 9, column: 1, row_span: 4, column_span: 4 }];
        let got = run(&[Px(10.), Px(20.)], &[Px(30.), Px(40.)], (0., 0.), &cells, (None, None), &[(1., 1.)]);
        assert_eq!(got.rects, vec![rect(30., 10., 40., 20.)]);
    }
}
