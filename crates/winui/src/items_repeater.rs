use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Bounds, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels, Refineable as _, RenderOnce,
    Size, StyleRefinement, Styled, Window, canvas, point, px, size,
};
use crate::zoom::div;

type ItemBuilder = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;
type ItemSize = Rc<dyn Fn(usize, &mut Window, &mut App) -> Size<f32>>;
type CustomLayout = Rc<dyn Fn(Size<f32>, usize, &mut dyn FnMut(usize) -> Size<f32>) -> Arranged>;
type RealizedHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

/// Where a [`RepeaterLayout::Flow`] line's leftover space goes
/// (`FlowLayoutLineAlignment`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FlowAlignment {
    #[default]
    Start,
    Center,
    End,
    SpaceAround,
    SpaceBetween,
    SpaceEvenly,
}

/// Every item's rectangle and the whole extent, from a layout.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arranged {
    pub rects: Vec<Bounds<f32>>,
    pub extent: Size<f32>,
}

/// How an [`ItemsRepeater`] places its items.
#[derive(Clone)]
pub enum RepeaterLayout {
    /// `StackLayout`: items in a row or column. Without
    /// [`ItemsRepeater::item_size`] every item is built at its own size.
    Stack { vertical: bool, spacing: f32 },
    /// `UniformGridLayout` (start justified, no stretch): cells the size of
    /// `min_item`, or of the first item when that is `None`.
    UniformGrid { min_item: Option<Size<f32>>, min_row_spacing: f32, min_column_spacing: f32 },
    /// `FlowLayout`: items wrap into lines across the available width
    /// (height, when vertical).
    Flow { vertical: bool, min_item_spacing: f32, line_spacing: f32, alignment: FlowAlignment },
    /// A `VirtualizingLayout` of the caller's: given the available size, the
    /// item count and each item's size, every item's rectangle.
    Custom(CustomLayout),
}

impl RepeaterLayout {
    pub fn custom(layout: impl Fn(Size<f32>, usize, &mut dyn FnMut(usize) -> Size<f32>) -> Arranged + 'static) -> Self {
        Self::Custom(Rc::new(layout))
    }

    /// `available` is infinite where there's no limit.
    pub(crate) fn arrange(&self, count: usize, available: Size<f32>, size_of: &mut dyn FnMut(usize) -> Size<f32>) -> Arranged {
        match self {
            Self::Stack { vertical, spacing } => stack(count, *vertical, *spacing, available, size_of),
            Self::UniformGrid { min_item, min_row_spacing, min_column_spacing } => {
                let cell = min_item.unwrap_or_else(|| if count > 0 { size_of(0) } else { size(0., 0.) });
                uniform_grid(count, cell, *min_row_spacing, *min_column_spacing, available)
            }
            Self::Flow { vertical, min_item_spacing, line_spacing, alignment } => {
                flow(count, *vertical, *min_item_spacing, *line_spacing, *alignment, available, size_of)
            }
            Self::Custom(layout) => layout(available, count, size_of),
        }
    }
}

/// A WinUI 3 ItemsRepeater: no chrome or selection, just items laid out by a
/// [`RepeaterLayout`] and built only near the visible area.
#[derive(IntoElement)]
pub struct ItemsRepeater {
    id: ElementId,
    count: usize,
    build: ItemBuilder,
    item_size: Option<ItemSize>,
    layout: RepeaterLayout,
    cache_length: f32,
    on_realized: Option<RealizedHandler>,
    style: StyleRefinement,
}

impl ItemsRepeater {
    pub fn new(id: impl Into<ElementId>, count: usize, build: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self {
            id: id.into(),
            count,
            build: Rc::new(build),
            item_size: None,
            layout: RepeaterLayout::Stack { vertical: true, spacing: 0. },
            cache_length: 2.,
            on_realized: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn layout(mut self, layout: RepeaterLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Each item's desired size, which the layouts arrange by.
    pub fn item_size(mut self, item_size: impl Fn(usize, &mut Window, &mut App) -> Size<f32> + 'static) -> Self {
        self.item_size = Some(Rc::new(item_size));
        self
    }

    /// `HorizontalCacheLength` / `VerticalCacheLength`: viewports realized
    /// beyond the visible one, half on each side (2 by default).
    pub fn cache_length(mut self, viewports: f32) -> Self {
        self.cache_length = viewports;
        self
    }

    /// Called after a render that realized a different number of items.
    pub fn on_realized(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_realized = Some(Rc::new(handler));
        self
    }
}

impl Styled for ItemsRepeater {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

fn stack(count: usize, vertical: bool, spacing: f32, available: Size<f32>, size_of: &mut dyn FnMut(usize) -> Size<f32>) -> Arranged {
    let available = available.map(|s| if s.is_finite() { s } else { 0. });
    let mut rects = Vec::with_capacity(count);
    let mut at = 0f32;
    let mut cross = 0f32;
    for i in 0..count {
        let s = size_of(i);
        let rect = if vertical {
            Bounds::new(point(0., at), size(s.width.max(available.width), s.height))
        } else {
            Bounds::new(point(at, 0.), size(s.width, s.height.max(available.height)))
        };
        cross = cross.max(if vertical { s.width } else { s.height });
        at += if vertical { s.height } else { s.width } + spacing;
        rects.push(rect);
    }
    let main = (at - spacing).max(0.);
    let extent = if vertical { size(cross, main) } else { size(main, cross) };
    Arranged { rects, extent }
}

fn uniform_grid(count: usize, cell: Size<f32>, row_spacing: f32, column_spacing: f32, available: Size<f32>) -> Arranged {
    let columns = (((available.width + column_spacing) / (cell.width + column_spacing)).floor() as usize).max(1);
    let rects = (0..count)
        .map(|i| {
            let (row, col) = (i / columns, i % columns);
            Bounds::new(point(col as f32 * (cell.width + column_spacing), row as f32 * (cell.height + row_spacing)), cell)
        })
        .collect();
    let rows = count.div_ceil(columns);
    let used = columns.min(count);
    let extent = size(
        (used as f32 * (cell.width + column_spacing) - column_spacing).max(0.),
        (rows as f32 * (cell.height + row_spacing) - row_spacing).max(0.),
    );
    Arranged { rects, extent }
}

/// Lines across `available` (its width, or height when vertical); each line's
/// leftover space placed by `alignment`.
fn flow(
    count: usize,
    vertical: bool,
    item_spacing: f32,
    line_spacing: f32,
    alignment: FlowAlignment,
    available: Size<f32>,
    size_of: &mut dyn FnMut(usize) -> Size<f32>,
) -> Arranged {
    let limit = if vertical { available.height } else { available.width };
    let sizes: Vec<(f32, f32)> = (0..count)
        .map(|i| {
            let s = size_of(i);
            if vertical { (s.height, s.width) } else { (s.width, s.height) }
        })
        .collect();
    let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0;
    let mut used = 0f32;
    for (i, (main, _)) in sizes.iter().enumerate() {
        let next = if i == start { *main } else { used + item_spacing + main };
        if i > start && next > limit {
            lines.push(start..i);
            start = i;
            used = *main;
        } else {
            used = next;
        }
    }
    if start < count {
        lines.push(start..count);
    }
    let mut rects = vec![Bounds::default(); count];
    let mut cross_at = 0f32;
    let mut extent_main = 0f32;
    for line in &lines {
        let n = line.len() as f32;
        let natural: f32 = sizes[line.clone()].iter().map(|s| s.0).sum::<f32>() + item_spacing * (n - 1.);
        let free = if limit.is_finite() { (limit - natural).max(0.) } else { 0. };
        let (lead, gap) = match alignment {
            FlowAlignment::Start => (0., item_spacing),
            FlowAlignment::Center => (free / 2., item_spacing),
            FlowAlignment::End => (free, item_spacing),
            FlowAlignment::SpaceAround => (free / n / 2., item_spacing + free / n),
            FlowAlignment::SpaceBetween if n > 1. => (0., item_spacing + free / (n - 1.)),
            FlowAlignment::SpaceBetween => (0., item_spacing),
            FlowAlignment::SpaceEvenly => (free / (n + 1.), item_spacing + free / (n + 1.)),
        };
        let thickness = sizes[line.clone()].iter().map(|s| s.1).fold(0., f32::max);
        let mut main_at = lead;
        for i in line.clone() {
            let (main, cross) = sizes[i];
            rects[i] = if vertical {
                Bounds::new(point(cross_at, main_at), size(cross, main))
            } else {
                Bounds::new(point(main_at, cross_at), size(main, cross))
            };
            main_at += main + gap;
        }
        extent_main = extent_main.max(main_at - gap);
        cross_at += thickness + line_spacing;
    }
    let cross = (cross_at - line_spacing).max(0.);
    let extent = if vertical { size(cross, extent_main) } else { size(extent_main, cross) };
    Arranged { rects, extent }
}

#[derive(Default)]
struct RepeaterState {
    bounds: Option<Bounds<Pixels>>,
    visible: Option<Bounds<Pixels>>,
    realized: Option<usize>,
}

fn intersects(a: &Bounds<f32>, b: &Bounds<f32>) -> bool {
    a.size.width > 0.
        && a.size.height > 0.
        && a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

impl RenderOnce for ItemsRepeater {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "repeater".into());
        let state = window.use_keyed_state(key, cx, |_, _| RepeaterState::default());
        let (bounds, visible) = {
            let s = state.read(cx);
            (s.bounds, s.visible)
        };
        let available = bounds.map_or(size(0., 0.), |b| size(b.size.width.as_f32(), b.size.height.as_f32()));
        let count = self.count;

        let sized = self.item_size.clone();
        let mut size_of = |i: usize| sized.as_ref().map_or(size(0., 0.), |f| f(i, window, cx));
        let arranged = match &self.layout {
            RepeaterLayout::Stack { .. } | RepeaterLayout::Flow { .. } if self.item_size.is_none() => None,
            layout => Some(layout.arrange(count, available, &mut size_of)),
        };

        let probe = {
            let state = state.clone();
            canvas(
                move |bounds, window, cx| {
                    let mask = window.content_mask().bounds;
                    let visible = bounds.intersect(&mask);
                    let changed = state.update(cx, |s, _| {
                        let changed = s.bounds != Some(bounds) || s.visible != Some(visible);
                        s.bounds = Some(bounds);
                        s.visible = Some(visible);
                        changed
                    });
                    if changed {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };

        let mut root = div().id(self.id.clone()).relative();
        let realized = match arranged {
            None => {
                let (vertical, spacing) = match self.layout {
                    RepeaterLayout::Stack { vertical, spacing } => (vertical, spacing),
                    RepeaterLayout::Flow { vertical, min_item_spacing, .. } => (vertical, min_item_spacing),
                    _ => (true, 0.),
                };
                root = root.flex().gap(px(spacing));
                root = if vertical { root.flex_col() } else { root.flex_row().items_start() };
                if matches!(self.layout, RepeaterLayout::Flow { .. }) {
                    root = root.flex_wrap();
                }
                root = root.children((0..count).map(|i| (self.build)(i, window, cx)));
                count
            }
            Some(arranged) => {
                let window_rect = match (bounds, visible) {
                    (Some(b), Some(v)) if v.size.width > px(0.) && v.size.height > px(0.) => {
                        let (w, h) = (v.size.width.as_f32(), v.size.height.as_f32());
                        let extra = self.cache_length / 2.;
                        Some(Bounds::new(
                            point((v.origin.x - b.origin.x).as_f32() - w * extra, (v.origin.y - b.origin.y).as_f32() - h * extra),
                            size(w * (1. + 2. * extra), h * (1. + 2. * extra)),
                        ))
                    }
                    _ => None,
                };
                let shown: Vec<usize> = match window_rect {
                    Some(r) => (0..count).filter(|i| intersects(&arranged.rects[*i], &r)).collect(),
                    None => Vec::new(),
                };
                root = root.min_w(px(arranged.extent.width)).min_h(px(arranged.extent.height));
                let n = shown.len();
                for i in shown {
                    let r = arranged.rects[i];
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(r.origin.x))
                            .top(px(r.origin.y))
                            .w(px(r.size.width))
                            .h(px(r.size.height))
                            .child((self.build)(i, window, cx)),
                    );
                }
                n
            }
        };
        if state.read(cx).realized != Some(realized) {
            state.update(cx, |s, _| s.realized = Some(realized));
            if let Some(handler) = self.on_realized.clone() {
                window.defer(cx, move |window, cx| handler(&realized, window, cx));
            }
        }
        root = root.child(probe);
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_wraps_and_aligns_each_line() {
        let mut fixed = |_| size(96., 64.);
        let a = flow(5, false, 8., 8., FlowAlignment::Start, size(320., 0.), &mut fixed);
        assert_eq!(a.rects[2].origin, point(208., 0.));
        assert_eq!(a.rects[3].origin, point(0., 72.));
        assert_eq!(a.extent, size(304., 136.));
        let b = flow(5, false, 8., 8., FlowAlignment::SpaceBetween, size(320., 0.), &mut fixed);
        assert_eq!(b.rects[2].origin.x, 224.);
    }

    #[test]
    fn uniform_grid_fits_columns_with_spacing() {
        let a = uniform_grid(7, size(108., 108.), 12., 12., size(500., 0.));
        assert_eq!(a.rects[4].origin, point(0., 120.));
        assert_eq!(a.extent, size(468., 228.));
    }
}
