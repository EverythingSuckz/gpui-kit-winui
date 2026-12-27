//! The TableView's parts: header, rows, group headers and cells.

use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, Entity, FontWeight, GlobalElementId, Hsla, InspectorElementId,
    InteractiveElement as _, IntoElement, LayoutId, MouseButton, ParentElement as _, Pixels, Refineable as _, RenderOnce, SharedString, Size,
    StatefulInteractiveElement as _, Style, Styled as _, Window, point, px, size,
};

use super::columns::{self, Track};
use super::shape::{self, Row, RowKind};
use super::state::{Cursor, MenuTarget, Slide, SortDirection, TableViewState};
use super::{Cell, TableView, TableViewColumn, TableViewDensity, TableViewGridLines, input};
use crate::list_view::{IndicatorAnim, SelectionMode};
use crate::scroll_viewer::ScrollViewer;
use crate::templates::{CONTROL, Override};
use crate::text_box::TextBox;
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, Spring, VisualState, chevron, focus_rect, motion_ms, track_pointer};
use crate::{ActiveWinUiTheme as _, tool_tip};
use crate::zoom::div;

/// The line of a 14px TextBlock.
pub(super) const LINE: f32 = 19.;
// PART_RowExpanderIcon and PART_ExpanderIcon
const CHEVRON: f32 = 12.;
// PART_SelectionIndicator: width, height, radius, distance from the row's edge
const INDICATOR: [f32; 4] = [3., 16., 1.5, 2.];
const TURN_MS: u32 = 167;
const APPEAR: Duration = Duration::from_millis(150);
// the glyphs of SortIndicator's Ascending and Descending states
const ASCENDING: &str = "\u{e96d}";
const DESCENDING: &str = "\u{e96e}";
/// The rows an `Auto` column is measured by before any have been drawn.
const FIRST_ROWS: usize = 30;

/// Sizes that hold for the whole table, on whole device pixels.
#[derive(Clone, Copy)]
struct Metrics {
    scale: f32,
    cell_padding: [Pixels; 4],
    header_padding: [Pixels; 4],
    /// A grid line, and the rows' own, which is 0 without horizontal lines.
    line: f32,
    row_line: f32,
    min_row: f32,
    row: f32,
    group: f32,
    header: f32,
    expander: f32,
    indent: f32,
    /// What a group's header puts before its name.
    group_offset: f32,
}

fn snap(v: f32, scale: f32) -> f32 {
    (v * scale).round() / scale
}

impl Metrics {
    fn new<T: 'static>(table: &TableView<T>, window: &Window, cx: &App) -> Self {
        let t = cx.winui();
        let scale = window.scale_factor();
        let (min_row, cell, header) = match table.density {
            TableViewDensity::Compact => {
                (keys::TABLE_VIEW_ROW_MIN_HEIGHT_COMPACT, keys::TABLE_VIEW_CELL_PADDING_COMPACT, keys::TABLE_VIEW_HEADER_CELL_PADDING_COMPACT)
            }
            TableViewDensity::Standard => (keys::TABLE_VIEW_ROW_MIN_HEIGHT, keys::TABLE_VIEW_CELL_PADDING, keys::TABLE_VIEW_HEADER_CELL_PADDING),
            TableViewDensity::Comfortable => (
                keys::TABLE_VIEW_ROW_MIN_HEIGHT_COMFORTABLE,
                keys::TABLE_VIEW_CELL_PADDING_COMFORTABLE,
                keys::TABLE_VIEW_HEADER_CELL_PADDING_COMFORTABLE,
            ),
        };
        let min_row = snap(t.number(min_row), scale);
        let line = scale.floor().max(1.) / scale;
        let horizontal = matches!(table.grid_lines, TableViewGridLines::All | TableViewGridLines::Horizontal);
        let row_line = if horizontal { line } else { 0. };
        let [_, top, _, bottom] = t.edges(keys::TABLE_VIEW_GROUP_HEADER_PADDING);
        Self {
            scale,
            cell_padding: t.edges(cell),
            header_padding: t.edges(header),
            line,
            row_line,
            min_row,
            row: min_row + row_line,
            group: snap((top + bottom).as_f32() + 20., scale),
            header: if table.headers { min_row + line } else { 0. },
            expander: t.number(keys::TABLE_VIEW_ROW_EXPANDER_SIZE),
            indent: t.number(keys::TABLE_VIEW_ROW_INDENT_SIZE),
            group_offset: t.number(keys::TABLE_VIEW_GROUP_EXPANDER_SIZE) + t.number(keys::TABLE_VIEW_GROUP_EXPANDER_SPACING),
        }
    }

    /// Where a nested row's expander starts.
    fn indent(&self, level: usize, grouped: bool) -> f32 {
        (if grouped { self.group_offset } else { 0. }) + level.saturating_sub(1) as f32 * self.indent
    }
}

/// The table under its border: its natural size, then its parts once the size it gets is known.
pub(super) fn body<T: 'static>(
    table: &Rc<TableView<T>>,
    state: &Entity<TableViewState>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<T> {
    let mut m = Metrics::new(table, window, cx);
    m.row = row_height(table, state, &m, window, cx);
    measure_content(table, state, &m, window, cx);
    let shown: Vec<usize> = (0..table.columns.len()).filter(|&i| table.columns[i].visible).collect();
    let tracks = tracks(table, &shown, state.read(cx));
    let rows = state.read(cx).rows.clone();
    let mut tops = Vec::with_capacity(rows.len() + 1);
    let mut at = 0.;
    tops.push(at);
    for row in rows.iter() {
        at += if row.item().is_some() { m.row } else { m.group };
        tops.push(at);
    }
    let tops = Rc::new(tops);
    state.update(cx, |s, _| s.tops = tops.clone());
    let natural = size(px((columns::natural_width(&tracks) * m.scale).ceil() / m.scale), px(m.header + at));
    let (table, state) = (table.clone(), state.clone());
    Fill {
        natural,
        build: Some(Box::new(move |size, window, cx| {
            let (width, height) = (size.width.as_f32(), size.height.as_f32());
            let edges = columns::edges(&tracks, width, m.scale);
            let frozen = shown.iter().take_while(|&&i| table.columns[i].frozen).count();
            let view = (height - m.header).max(0.);
            Rc::new(Layout { table, state, m, shown, tracks, edges, frozen, width, view, rows, tops }).element(window, cx)
        })),
    }
}

fn tracks<T: 'static>(table: &TableView<T>, shown: &[usize], s: &TableViewState) -> Vec<Track> {
    shown
        .iter()
        .map(|&i| {
            let c = &table.columns[i];
            Track {
                width: s.widths.get(&c.id).map_or(c.width, |&w| columns::TableViewColumnWidth::Px(w)),
                min: c.min_width,
                max: c.max_width.max(c.min_width),
                content: s.content.get(&c.id).copied().unwrap_or(0.),
                resizable: c.can_resize && !c.frozen,
            }
        })
        .collect()
}

fn measure(element: AnyElement, window: &mut Window, cx: &mut App) -> Size<f32> {
    let font = cx.winui().font_family.clone();
    let mut element = div().font_family(font).text_size(px(14.)).line_height(px(LINE)).child(element).into_any_element();
    element.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx).map(|s| s.as_f32())
}

/// Text rows are as high as the density says; other cells are measured in the first row.
fn row_height<T: 'static>(table: &TableView<T>, state: &Entity<TableViewState>, m: &Metrics, window: &mut Window, cx: &mut App) -> f32 {
    let s = state.read(cx);
    let (shaped, density) = (s.shaped, table.density);
    if let Some((for_rows, for_density, height)) = s.row_height
        && (for_rows, for_density) == (shaped, density)
    {
        return height + m.row_line;
    }
    let mut height = m.min_row;
    if let Some(item) = s.rows.iter().find_map(Row::item).and_then(|i| table.items.get(i)) {
        for column in table.columns.iter().filter(|c| c.visible && matches!(c.cell, Cell::Element(_))) {
            height = height.max(measure(cell_content(column, item, m, window, cx), window, cx).height);
        }
    }
    let height = snap(height, m.scale);
    state.update(cx, |s, _| s.row_height = Some((shaped, density, height)));
    height + m.row_line
}

/// Measures what `Auto` columns hold, once a row, and a column to be fitted to its content.
fn measure_content<T: 'static>(table: &TableView<T>, state: &Entity<TableViewState>, m: &Metrics, window: &mut Window, cx: &mut App) {
    let fit = state.update(cx, |s, _| s.fit.take());
    let needs = |s: &TableViewState, c: &TableViewColumn<T>| {
        c.visible && (fit.as_ref() == Some(&c.id) || (c.width == columns::TableViewColumnWidth::Auto && !s.widths.contains_key(&c.id)))
    };
    let s = state.read(cx);
    if !table.columns.iter().any(|c| needs(s, c)) {
        return;
    }
    let rows = s.rows.clone();
    let mut realized: Vec<usize> = s.slides.values().map(|slide| slide.index).filter(|&i| i < rows.len()).collect();
    if realized.is_empty() {
        realized = (0..rows.len().min(FIRST_ROWS)).collect();
    }
    let first = table.columns.iter().position(|c| c.visible);
    for (i, column) in table.columns.iter().enumerate() {
        if !needs(state.read(cx), column) {
            continue;
        }
        let fitting = fit.as_ref() == Some(&column.id);
        let mut width = if table.headers { header_width(table, column, m, window, cx) } else { 0. };
        for &row in &realized {
            let Some(item) = rows[row].item() else { continue };
            let seen = (column.id.clone(), item);
            if !fitting && state.read(cx).measured.contains(&seen) {
                continue;
            }
            let lead = if first == Some(i) && rows[row].level() > 0 {
                m.indent(rows[row].level(), table.group.is_some()) + m.expander
            } else {
                0.
            };
            width = width.max(lead + m.line + measure(cell_content(column, &table.items[item], m, window, cx), window, cx).width);
            state.update(cx, |s, _| s.measured.insert(seen));
        }
        // a hair more, or rounding could cut the text it was measured from
        let width = width.ceil();
        state.update(cx, |s, _| {
            if fitting {
                s.widths.insert(column.id.clone(), width.min(column.max_width).max(column.min_width));
            } else {
                let content = s.content.entry(column.id.clone()).or_default();
                *content = content.max(width);
            }
        });
    }
}

fn header_width<T: 'static>(table: &TableView<T>, column: &TableViewColumn<T>, m: &Metrics, window: &mut Window, cx: &mut App) -> f32 {
    let [l, _, r, _] = m.header_padding;
    let reserve = if table.sortable(column) { cx.winui().number(keys::SORT_INDICATOR_SIZE) } else { 0. };
    let mut content = div().font_weight(FontWeight::SEMIBOLD).child(header_content(column, window, cx));
    content.style().refine(&column.header_style);
    measure(content.into_any_element(), window, cx).width + (l + r).as_f32() + reserve + m.line
}

fn header_content<T: 'static>(column: &TableViewColumn<T>, window: &mut Window, cx: &mut App) -> AnyElement {
    let content = match &column.header_content {
        Some(content) => content(window, cx),
        None => column.header.clone().into_any_element(),
    };
    div().min_w_0().truncate().child(content).into_any_element()
}

fn cell_content<T: 'static>(column: &TableViewColumn<T>, item: &T, m: &Metrics, window: &mut Window, cx: &mut App) -> AnyElement {
    match &column.cell {
        Cell::Text(text) => {
            let [l, t, r, b] = m.cell_padding;
            div().flex_1().min_w_0().pl(l).pt(t).pr(r).pb(b).truncate().child(text(item)).into_any_element()
        }
        // a one-cell grid stretches the content both ways, as a ContentPresenter does
        Cell::Element(cell) => {
            let content = cell(item, window, cx);
            div().flex_1().min_w_0().h_full().grid().grid_cols(1).grid_rows(1).child(content).into_any_element()
        }
    }
}

/// How the table's parts sit in the size it got.
pub(super) struct Layout<T: 'static> {
    pub table: Rc<TableView<T>>,
    pub state: Entity<TableViewState>,
    m: Metrics,
    /// The shown columns, and as many edges and one more.
    pub shown: Vec<usize>,
    pub tracks: Vec<Track>,
    pub edges: Vec<f32>,
    pub frozen: usize,
    pub width: f32,
    /// The height the rows scroll in.
    view: f32,
    rows: Rc<Vec<Row>>,
    tops: Rc<Vec<f32>>,
}

impl<T: 'static> Layout<T> {
    fn column(&self, i: usize) -> &TableViewColumn<T> {
        &self.table.columns[self.shown[i]]
    }

    pub fn row_at(&self, ix: usize) -> Option<&Row> {
        self.rows.get(ix)
    }

    /// The shown column at `x` from the table's left edge.
    pub fn column_at(&self, x: f32, scrolled: f32) -> Option<&TableViewColumn<T>> {
        let x = if x < self.edges[self.frozen] { x } else { x + scrolled };
        (0..self.shown.len()).find(|&i| x >= self.edges[i] && x < self.edges[i + 1]).map(|i| self.column(i))
    }

    fn element(self: Rc<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let page = (self.view / self.m.row).floor() as usize;
        self.state.update(cx, |s, _| {
            s.laid = (0..self.shown.len()).map(|i| (self.column(i).id.clone(), self.edges[i], self.edges[i + 1] - self.edges[i])).collect();
            s.page = page.max(1);
        });
        self.reveal(cx);
        let body = div().flex_1().min_h_0().w_full().relative().on_mouse_down(MouseButton::Right, {
            let layout = self.clone();
            move |event, window, cx| input::open_menu(&layout.table, &layout.state, MenuTarget::Table, event.position, window, cx)
        });
        let body = match self.table.empty.as_ref().filter(|_| self.rows.is_empty()) {
            Some(empty) => body.flex().items_center().justify_center().child(empty(window, cx)),
            None => {
                let layout = self.clone();
                let rows = Late(Box::new(move |window, cx| layout.rows(window, cx)));
                let handle = self.state.read(cx).scroll.clone();
                body.child(ScrollViewer::new("rows").horizontal(true).track_scroll(&handle).size_full().child(rows))
            }
        };
        // the header comes after the rows, so it reads the offset their viewer has just moved to
        div()
            .size_full()
            .flex()
            .flex_col_reverse()
            .child(body)
            .when(self.table.headers, |d| d.child(Late(Box::new(move |window, cx| self.header(window, cx)))))
            .into_any_element()
    }

    /// Scrolls what the keyboard has moved to into view.
    fn reveal(&self, cx: &mut App) {
        let s = self.state.read(cx);
        if !s.reveal {
            return;
        }
        let (row, column) = match &s.cursor {
            Cursor::None => (None, None),
            Cursor::Header(column) => (None, Some(column)),
            Cursor::Row(key) => (s.row_index(key), None),
            Cursor::Cell(key, column) => (s.row_index(key), Some(column)),
        };
        let offset = s.scroll.offset();
        let (mut x, mut y) = (-offset.x.as_f32(), -offset.y.as_f32());
        if let Some(row) = row {
            y = y.min(self.tops[row]).max(self.tops[row + 1] - self.view);
        }
        let pinned = self.edges[self.frozen];
        if let Some(i) = column.and_then(|id| (self.frozen..self.shown.len()).find(|&i| &self.column(i).id == id)) {
            x = x.max(self.edges[i + 1] - self.width).min(self.edges[i] - pinned);
        }
        let handle = s.scroll.clone();
        handle.set_offset(point(px(-x.max(0.)), px(-y.max(0.))));
        self.state.update(cx, |s, _| s.reveal = false);
    }

    /// Lays cells out: frozen ones pinned, the rest cut off where they'd run under them.
    /// `moves` is whether the row itself scrolls (the header doesn't).
    fn strip(&self, scrolled: f32, moves: bool, mut cell: impl FnMut(usize) -> crate::zoom::Div) -> Vec<AnyElement> {
        let pinned = self.edges[self.frozen];
        let (stay, slide) = if moves { (scrolled, 0.) } else { (0., -scrolled) };
        let at = |d: crate::zoom::Div, i: usize, left: f32| {
            d.absolute().top_0().bottom_0().left(px(self.edges[i] + left)).w(px(self.edges[i + 1] - self.edges[i])).into_any_element()
        };
        let mut cells: Vec<AnyElement> = (0..self.frozen).map(|i| at(cell(i), i, stay)).collect();
        let in_view = (self.frozen..self.shown.len()).filter(|&i| self.edges[i + 1] - scrolled > pinned && self.edges[i] - scrolled < self.width);
        if self.frozen == 0 {
            cells.extend(in_view.map(|i| at(cell(i), i, slide)));
        } else {
            let clip = div().absolute().top_0().bottom_0().left(px(pinned + stay)).w(px((self.width - pinned).max(0.))).overflow_hidden();
            cells.push(clip.children(in_view.map(|i| at(cell(i), i, -pinned - scrolled))).into_any_element());
        }
        cells
    }

    /// Whether column `i`'s line falls on the table's own border.
    fn on_border(&self, i: usize) -> bool {
        i + 1 == self.shown.len() && (self.edges[i + 1] - self.width).abs() < 0.5
    }

    fn vertical_line(&self, color: Hsla) -> impl IntoElement + use<T> {
        div().absolute().top_0().bottom_0().right_0().w(px(self.m.line)).bg(color)
    }

    fn header(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = cx.winui();
        let background = t.color(keys::TABULAR_SURFACE_HEADER_BACKGROUND_BRUSH);
        let separator = t.color(keys::TABULAR_SURFACE_HEADER_SEPARATOR_BRUSH);
        let scrolled = -self.state.read(cx).scroll.offset().x.as_f32();
        div()
            .flex_none()
            .relative()
            .w_full()
            .h(px(self.m.header))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(self.m.header - self.m.line))
                    .bg(background)
                    .children(self.strip(scrolled, false, |i| self.header_cell(i, separator, window, cx))),
            )
            .child(div().absolute().left_0().right_0().bottom_0().h(px(self.m.line)).bg(separator))
            .into_any_element()
    }

    fn header_cell(&self, i: usize, separator: Hsla, window: &mut Window, cx: &mut App) -> crate::zoom::Div {
        let column = self.column(i);
        let id = self.table.child_id(format!("header-{}", column.id));
        let visual = VisualState::of(&id, window, cx);
        let common = visual.read(cx).common(false);
        let content = header_content(column, window, cx);
        let sortable = self.table.sortable(column);
        let s = self.state.read(cx);
        let direction = s.direction_of(&column.id);
        let ring = s.focus.is_focused(window) && window.last_input_was_keyboard() && s.cursor == Cursor::Header(column.id.clone());
        let t = cx.winui();
        let [l, _, r, _] = self.m.header_padding;
        let reserve = px(if sortable { t.number(keys::SORT_INDICATOR_SIZE) } else { 0. });
        let indicator = direction.map(|direction| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(t.number(keys::SORT_INDICATOR_SIZE)))
                .flex()
                .items_center()
                .justify_center()
                .font_family(t.symbol_font())
                .text_size(px(t.number(keys::SORT_INDICATOR_GLYPH_SIZE)))
                .line_height(px(t.number(keys::SORT_INDICATOR_SIZE)))
                .font_weight(FontWeight::NORMAL)
                .text_color(t.color(keys::SORT_INDICATOR_FOREGROUND))
                .child(if direction == SortDirection::Ascending { ASCENDING } else { DESCENDING })
        });
        let mut cell = div().id(id).size_full().relative().flex().items_center().pl(l).pr(r + reserve).font_weight(FontWeight::SEMIBOLD);
        cell.style().refine(&column.header_style);
        let over = match common {
            CommonState::PointerOver => Some(keys::TABULAR_SURFACE_HEADER_BACKGROUND_POINTER_OVER_BRUSH),
            CommonState::Pressed => Some(keys::TABULAR_SURFACE_HEADER_BACKGROUND_PRESSED_BRUSH),
            _ => None,
        };
        let cell = cell
            .when_some(over.map(|key| t.color(key)), |d, color| d.bg(color))
            .child(content)
            .when(!self.on_border(i), |d| d.child(self.vertical_line(separator)))
            .children(indicator)
            .when(ring, |d| d.child(focus_rect([px(0.); 4], px(0.), cx)))
            .when_some(column.header_tooltip.clone(), |d, text| d.tooltip(tool_tip(text)));
        let cell = track_pointer(cell, &visual);
        let cell = input::header_events(cell, self, column).children(input::gripper(self, i, cx));
        div().child(cell)
    }

    fn rows(self: &Rc<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let height = self.tops[self.rows.len()];
        let offset = self.state.read(cx).scroll.offset();
        let scrolled = -offset.x.as_f32();
        let top = (-offset.y.as_f32()).min(height - self.view).max(0.);
        let first = self.tops.partition_point(|&t| t <= top).saturating_sub(2);
        let last = (self.tops.partition_point(|&t| t < top + self.view) + 1).min(self.rows.len());
        let placed = self.place(first..last, (top, top + self.view), window, cx);
        let width = self.width.max(self.edges[self.shown.len()]);
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .children(placed.into_iter().map(|(ix, top, opacity)| {
                let row = match self.rows[ix].kind {
                    RowKind::Group { count } => self.group_header(ix, count, scrolled, window, cx),
                    RowKind::Item { index, level } => self.row(ix, index, level, scrolled, window, cx),
                };
                div().absolute().left_0().top(px(top)).w(px(width)).when(opacity < 1., |d| d.opacity(opacity)).child(row)
            }))
            .into_any_element()
    }

    /// The rows to draw, where they are now and how far they've faded in. After
    /// a change rows slide to their new place, keeping their speed when the next
    /// change comes before they're there.
    fn place(&self, range: std::ops::Range<usize>, view: (f32, f32), window: &mut Window, cx: &mut App) -> Vec<(usize, f32, f32)> {
        let now = Instant::now();
        let reduced = cx.reduce_motion();
        let (rows, tops, height) = (&self.rows, &self.tops, self.m.row);
        let (placed, moving) = self.state.update(cx, |s, _| {
            let changed = s.drawn != s.shaped;
            let still = reduced || s.drawn == 0;
            s.drawn = s.shaped;
            let before = std::mem::take(&mut s.before);
            let mut old = std::mem::take(&mut s.slides);
            let mut slides = std::collections::HashMap::with_capacity(range.len());
            // a row off screen sets out from just outside the view, however far it really was
            let near = |top: f32| top.clamp(view.0 - height, view.1.max(view.0 - height));
            for index in range.clone() {
                let top = tops[index];
                let at_rest = Slide { top: Spring::at(top, now), born: None, index };
                let slide = match old.remove(&rows[index].key) {
                    _ if still => at_rest,
                    Some(slide) if slide.top.to == top => Slide { index, ..slide },
                    Some(slide) if changed => Slide { top: slide.top.retarget(top, now), index, ..slide },
                    None if changed => match before.get(&rows[index].key) {
                        Some(&from) => Slide { top: Spring::at(near(from), now).retarget(top, now), ..at_rest },
                        None => Slide { born: Some(now), ..at_rest },
                    },
                    _ => at_rest,
                };
                slides.insert(rows[index].key.clone(), slide);
            }
            if changed && !still && !old.is_empty() {
                // the rest are on their way out of view, or gone
                for (index, row) in rows.iter().enumerate() {
                    if let Some(slide) = old.remove(&row.key) {
                        slides.insert(row.key.clone(), Slide { top: slide.top.retarget(near(tops[index]), now), index, ..slide });
                    }
                }
            } else if !changed && !still {
                slides.extend(old.into_iter().filter(|(_, slide)| slide.index < rows.len() && !slide.top.done(now)));
            }
            // the row being edited keeps its text box even out of view
            if let Some(key) = s.editing.as_ref().map(|e| e.key.clone())
                && !slides.contains_key(&key)
                && let Some(index) = rows.iter().position(|row| row.key == key)
            {
                slides.insert(key, Slide { top: Spring::at(tops[index], now), born: None, index });
            }
            let mut moving = false;
            let mut placed: Vec<(usize, f32, f32)> = slides
                .values()
                .map(|slide| {
                    let shown = slide.born.map_or(1., |at| (now.saturating_duration_since(at).as_secs_f32() / APPEAR.as_secs_f32()).min(1.));
                    let done = slide.top.done(now);
                    moving |= !done || shown < 1.;
                    (slide.index, if done { slide.top.to } else { slide.top.value(now) }, shown)
                })
                .collect();
            placed.sort_by_key(|(index, ..)| *index);
            s.slides = slides;
            (placed, moving)
        });
        if moving {
            window.request_animation_frame();
        }
        placed
    }

    fn expander(&self, visual: &Entity<VisualState>, expanded: bool, color: Hsla, window: &mut Window, cx: &mut App) -> impl IntoElement + use<T> {
        let now = Instant::now();
        let ms = motion_ms(TURN_MS, cx);
        let (turn, moving) = visual.update(cx, |v, _| {
            // half a turn is the glyph upside down: closed points right
            let turn = v.scalar_to("turn", if expanded { 0. } else { -0.5 }, ms, Ease::Bezier([0., 0., 0., 1.]), now);
            (turn, v.animating(now))
        });
        if moving {
            window.request_animation_frame();
        }
        chevron(turn, px(CHEVRON), color)
    }

    fn group_header(self: &Rc<Self>, ix: usize, count: usize, scrolled: f32, window: &mut Window, cx: &mut App) -> AnyElement {
        let row = &self.rows[ix];
        let id = self.table.child_id(format!("row-{}", row.key));
        let visual = VisualState::of(&id, window, cx);
        let t = cx.winui();
        let (background, foreground) = match visual.read(cx).common(false) {
            CommonState::PointerOver => {
                (keys::TABULAR_SURFACE_ROW_BACKGROUND_POINTER_OVER_BRUSH, keys::TABULAR_SURFACE_ROW_FOREGROUND_POINTER_OVER_BRUSH)
            }
            CommonState::Pressed => (keys::TABULAR_SURFACE_ROW_BACKGROUND_PRESSED_BRUSH, keys::TABULAR_SURFACE_ROW_FOREGROUND_PRESSED_BRUSH),
            _ => (keys::TABULAR_SURFACE_GROUP_HEADER_BACKGROUND_BRUSH, keys::TABULAR_SURFACE_GROUP_HEADER_FOREGROUND_BRUSH),
        };
        let (background, foreground) = (t.color(background), t.color(foreground));
        let count_opacity = t.number(keys::TABULAR_SURFACE_GROUP_HEADER_COUNT_OPACITY);
        let expander = t.number(keys::TABLE_VIEW_GROUP_EXPANDER_SIZE);
        let gap = px(t.number(keys::TABLE_VIEW_GROUP_EXPANDER_SPACING));
        let [l, _, r, _] = t.edges(keys::TABLE_VIEW_GROUP_HEADER_PADDING);
        let ring = self.ring(&Cursor::Row(row.key.clone()), px(0.), window, cx);
        let chevron = self.expander(&visual, row.expanded, foreground, window, cx);
        let header = div()
            .id(id)
            .relative()
            .h(px(self.m.group))
            .bg(background)
            .text_color(foreground)
            .flex()
            .items_center()
            .pl(l + px(scrolled))
            .pr(r)
            .gap(gap)
            .child(div().flex_none().w(px(expander)).flex().justify_center().child(chevron))
            .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(shape::group_name(&row.key)))
            .child(div().flex_none().opacity(count_opacity).child(format!("({count})")))
            .children(ring);
        input::group_events(track_pointer(header, &visual), self, ix).into_any_element()
    }

    fn ring(&self, on: &Cursor, inset: Pixels, window: &Window, cx: &App) -> Option<AnyElement> {
        let s = self.state.read(cx);
        let shown = s.focus.is_focused(window) && window.last_input_was_keyboard() && s.cursor == *on;
        shown.then(|| focus_rect([-inset; 4], px(0.), cx).into_any_element())
    }

    fn row(self: &Rc<Self>, ix: usize, item: usize, level: usize, scrolled: f32, window: &mut Window, cx: &mut App) -> AnyElement {
        let row = &self.rows[ix];
        let id = self.table.child_id(format!("row-{}", row.key));
        let visual = VisualState::of(&id, window, cx);
        let selected = self.table.mode != SelectionMode::None && self.state.read(cx).selected.as_ref() == Some(&row.key);
        let (background, foreground) = self.row_colors(ix, visual.read(cx).common(false), selected, cx);
        let indicator = self.indicator(&row.key, selected, scrolled, window, cx);
        let grouped = self.table.group.is_some();
        let lead = if level > 0 { self.m.indent(level, grouped) + self.m.expander } else { 0. };
        let gutter = row.expandable.then(|| {
            let chevron = self.expander(&visual, row.expanded, foreground, window, cx);
            let pin = if self.frozen > 0 { scrolled } else { 0. };
            let gutter = div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(lead - self.m.expander + pin))
                .w(px(self.m.expander))
                .flex()
                .items_center()
                .justify_center()
                .child(chevron);
            input::expander_events(gutter, self, ix)
        });
        let ring = self.ring(&Cursor::Row(row.key.clone()), px(0.), window, cx);
        let vertical = matches!(self.table.grid_lines, TableViewGridLines::All | TableViewGridLines::Vertical);
        let grid_line = cx.winui().color(keys::TABULAR_SURFACE_GRID_LINE_BRUSH);
        let cells = self.strip(scrolled, true, |i| {
            let lead = if i == 0 { lead } else { 0. };
            self.cell(i, row, item, lead, (vertical && !self.on_border(i)).then_some(grid_line), window, cx)
        });
        // a line right on the table's border would double it
        let last_line = ix + 1 == self.rows.len() && (self.tops[ix + 1] - self.view).abs() < 0.5;
        let element = div()
            .id(id)
            .relative()
            .h(px(self.m.row))
            .text_color(foreground)
            // the line lies on the table's own background, not the row's
            .child(div().absolute().top_0().left_0().right_0().bottom(px(self.m.row_line)).bg(background).children(cells).children(gutter).children(indicator))
            .when(self.m.row_line > 0. && !last_line, |d| {
                d.child(div().absolute().left_0().right_0().bottom_0().h(px(self.m.row_line)).bg(grid_line))
            })
            .children(ring);
        input::row_events(track_pointer(element, &visual), self, ix).into_any_element()
    }

    fn row_colors(&self, ix: usize, common: CommonState, selected: bool, cx: &App) -> (Hsla, Hsla) {
        let t = cx.winui();
        use CommonState::{PointerOver, Pressed};
        let (background, foreground) = match (selected, common) {
            (false, PointerOver) => {
                (keys::TABULAR_SURFACE_ROW_BACKGROUND_POINTER_OVER_BRUSH, keys::TABULAR_SURFACE_ROW_FOREGROUND_POINTER_OVER_BRUSH)
            }
            (false, Pressed) => (keys::TABULAR_SURFACE_ROW_BACKGROUND_PRESSED_BRUSH, keys::TABULAR_SURFACE_ROW_FOREGROUND_PRESSED_BRUSH),
            (false, _) => {
                let second = self.table.alternating_row_background.filter(|_| ix % 2 == 1);
                let own = second.or(self.table.row_background);
                return (
                    own.unwrap_or_else(|| t.color(keys::TABULAR_SURFACE_ROW_BACKGROUND_BRUSH)),
                    t.color(keys::TABULAR_SURFACE_ROW_FOREGROUND_BRUSH),
                );
            }
            (true, PointerOver) => (
                keys::TABULAR_SURFACE_ROW_BACKGROUND_SELECTED_POINTER_OVER_BRUSH,
                keys::TABULAR_SURFACE_ROW_FOREGROUND_SELECTED_POINTER_OVER_BRUSH,
            ),
            (true, Pressed) => {
                (keys::TABULAR_SURFACE_ROW_BACKGROUND_SELECTED_PRESSED_BRUSH, keys::TABULAR_SURFACE_ROW_FOREGROUND_SELECTED_PRESSED_BRUSH)
            }
            (true, _) => (keys::TABULAR_SURFACE_ROW_BACKGROUND_SELECTED_BRUSH, keys::TABULAR_SURFACE_ROW_FOREGROUND_SELECTED_BRUSH),
        };
        (t.color(background), t.color(foreground))
    }

    /// The selected row's pill, which stays at the table's edge while the cells
    /// scroll sideways. It grows in as a ListView's does; WinUI's only appears.
    fn indicator(&self, key: &SharedString, selected: bool, scrolled: f32, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let id = self.table.child_id(format!("pill-{key}"));
        let pill = window.use_keyed_state(id, cx, |_, _| IndicatorAnim::default());
        let now = Instant::now();
        let (scale, opacity, moving) = pill.update(cx, |pill, cx| {
            pill.update(selected, false, now, cx);
            pill.frame(now, cx)
        });
        if moving {
            window.request_animation_frame();
        }
        let [w, h, radius, left] = INDICATOR;
        let color = cx.winui().color(keys::TABULAR_SURFACE_SELECTION_INDICATOR_BRUSH);
        (opacity > 0.).then(|| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(left + scrolled))
                .flex()
                .items_center()
                .child(div().w(px(w)).h(px(h * scale)).rounded(px(radius)).bg(color).opacity(opacity))
                .into_any_element()
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn cell(&self, i: usize, row: &Row, item: usize, lead: f32, line: Option<Hsla>, window: &mut Window, cx: &mut App) -> crate::zoom::Div {
        let column = self.column(i);
        let item = &self.table.items[item];
        let s = self.state.read(cx);
        let editor = s.editing.as_ref().filter(|e| e.key == row.key && e.column == column.id).map(|e| e.input.clone());
        let content = match editor {
            Some(input) => self.editor(&input),
            None => cell_content(column, item, &self.m, window, cx),
        };
        let ring = self.ring(&Cursor::Cell(row.key.clone(), column.id.clone()), px(0.), window, cx);
        let id = self.table.child_id(format!("cell-{}-{}", row.key, column.id));
        div()
            .overflow_hidden()
            .child(
                div()
                    .id(id)
                    .size_full()
                    .flex()
                    .items_center()
                    .pl(px(lead))
                    .child(content)
                    .when_some(column.tooltip.as_ref().map(|text| text(item)), |d, text| d.tooltip(tool_tip(text))),
            )
            .when_some(line, |d, color| d.child(self.vertical_line(color)))
            .children(ring)
    }

    /// TableViewTextColumn's TextBox: as high as the row, its text where the cell's was.
    fn editor(&self, input: &Entity<gpui_kit::base::input::InputState>) -> AnyElement {
        let [l, t, r, b] = self.m.cell_padding.map(|p| (p.as_f32() - 1.).max(0.));
        let text = TextBox::new(input)
            .override_part(None, CONTROL, "Padding", Override::Text(format!("{l},{t},{r},{b}").into()))
            .override_part(None, CONTROL, "MinHeight", Override::Number(self.m.min_row))
            .override_part(None, CONTROL, "MinWidth", Override::Number(0.))
            .w_full();
        input::editor_events(div().flex_1().min_w_0(), self).child(text).into_any_element()
    }
}

/// Fills what its parent gives it and builds its content for that size.
struct Fill {
    natural: Size<Pixels>,
    build: Option<Build>,
}

type Build = Box<dyn FnOnce(Size<Pixels>, &mut Window, &mut App) -> AnyElement>;

impl Element for Fill {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style { flex_grow: 1., flex_shrink: 1., ..Style::default() };
        style.min_size = size(px(0.).into(), px(0.).into());
        let natural = self.natural;
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let limit = |known: Option<Pixels>, available: AvailableSpace, natural: Pixels| {
                known.unwrap_or(match available {
                    AvailableSpace::Definite(space) => natural.min(space),
                    _ => natural,
                })
            };
            size(limit(known.width, available.width, natural.width), limit(known.height, available.height, natural.height))
        });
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
    ) -> Option<AnyElement> {
        let mut element = self.build.take()?(bounds.size, window, cx);
        element.layout_as_root(bounds.size.map(AvailableSpace::Definite), window, cx);
        element.prepaint_at(bounds.origin, window, cx);
        Some(element)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        element: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(element) = element {
            element.paint(window, cx);
        }
    }
}

/// Built when its turn to be laid out comes, after what stands before it.
#[derive(IntoElement)]
struct Late(LateBuild);

type LateBuild = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

impl RenderOnce for Late {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

/// The pointer offset from the table's left edge.
pub(super) fn from_left(state: &TableViewState, x: Pixels) -> f32 {
    (x - state.scroll.bounds().left()).as_f32()
}

