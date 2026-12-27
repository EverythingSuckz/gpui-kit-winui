use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, Point, Refineable as _, RenderOnce, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, px,
};

use crate::ActiveWinUiTheme as _;
use crate::list_view::{SelectionMode, clicked};
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, track_pointer};
use crate::zoom::div;

// DefaultGridViewItemStyle and ListViewBaseItemChrome.cpp's rounded GridViewItem
const ITEM_MARGIN: [f32; 4] = [0., 0., 4., 4.];
const ITEM_MIN: f32 = 44.;
const PADDING_BOTTOM: f32 = 10.;
const POINTER_OVER_BORDER: f32 = 1.;
const INNER_BORDER: f32 = 1.;
const INNER_RADIUS: f32 = 3.;
const CHECK_SQUARE: f32 = 20.;
const CHECK_OVERLAY_MARGIN: f32 = 2.;
const CHECK_MARK: &str = "\u{e73e}";

type SelectionHandler = Rc<dyn Fn(&[usize], &mut Window, &mut App)>;
type ItemHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ReorderHandler = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
type PreviewBuilder = Rc<dyn Fn(usize) -> AnyElement>;

/// A WinUI 3 GridView: items in rows that wrap (an `ItemsWrapGrid`), each in
/// the rounded GridViewItem chrome, with the selection held by the caller.
#[derive(IntoElement)]
pub struct GridView {
    id: ElementId,
    items: Vec<AnyElement>,
    selected: Vec<usize>,
    mode: SelectionMode,
    on_selection_change: Option<SelectionHandler>,
    on_item_click: Option<ItemHandler>,
    item_margin: [f32; 4],
    max_columns: Option<usize>,
    right_to_left: bool,
    reorder: Option<PreviewBuilder>,
    on_reorder: Option<ReorderHandler>,
    style: StyleRefinement,
}

impl GridView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            selected: Vec::new(),
            mode: SelectionMode::default(),
            on_selection_change: None,
            on_item_click: None,
            item_margin: ITEM_MARGIN,
            max_columns: None,
            right_to_left: false,
            reorder: None,
            on_reorder: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn items<E: IntoElement>(mut self, items: impl IntoIterator<Item = E>) -> Self {
        self.items.extend(items.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// `SelectedItems`, as indices.
    pub fn selected(mut self, selected: impl IntoIterator<Item = usize>) -> Self {
        self.selected = selected.into_iter().collect();
        self
    }

    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn on_selection_change(mut self, handler: impl Fn(&[usize], &mut Window, &mut App) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(handler));
        self
    }

    /// `ItemClick` (with `IsItemClickEnabled`).
    pub fn on_item_click(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_item_click = Some(Rc::new(handler));
        self
    }

    /// The item containers' margin, left, top, right, bottom (0,0,4,4 by default).
    pub fn item_margin(mut self, margin: [f32; 4]) -> Self {
        self.item_margin = margin;
        self
    }

    /// `ItemsWrapGrid.MaximumRowsOrColumns`: at most this many items a row.
    pub fn max_columns(mut self, columns: usize) -> Self {
        self.max_columns = Some(columns.max(1));
        self
    }

    /// `FlowDirection="RightToLeft"`: rows fill from the right.
    pub fn right_to_left(mut self, rtl: bool) -> Self {
        self.right_to_left = rtl;
        self
    }

    /// `CanDragItems`, `CanReorderItems` and `AllowDrop`: items drag to a new
    /// place, the others moving aside; `preview` draws item `i` under the pointer.
    pub fn reorder_items<E: IntoElement>(mut self, preview: impl Fn(usize) -> E + 'static) -> Self {
        self.reorder = Some(Rc::new(move |i| preview(i).into_any_element()));
        self
    }

    /// The reorder to apply: the item at `from` goes to `to` (counted without it).
    pub fn on_reorder(mut self, handler: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_reorder = Some(Rc::new(handler));
        self
    }
}

impl Styled for GridView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[derive(Default)]
struct GridState {
    bounds: Vec<Bounds<Pixels>>,
    dragging: Option<usize>,
    over: Option<usize>,
    width: Pixels,
}

/// The drag payload; only its own grid takes it.
#[derive(Clone)]
pub struct GridViewDrag {
    state: Entity<GridState>,
    index: usize,
}

struct GridDragPreview {
    content: Rc<dyn Fn() -> AnyElement>,
    size: gpui_kit::Size<Pixels>,
    radius: Pixels,
    opacity: f32,
}

impl gpui_kit::Render for GridDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        // drag previews are their own root: nothing above sets the font
        div()
            .font_family(cx.winui().font_family.clone())
            .w(self.size.width)
            .h(self.size.height)
            .opacity(self.opacity)
            .rounded(self.radius)
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .child((self.content)())
    }
}

/// Where a drop at `pointer` puts the item `from` (counted without it), from
/// the items' bounds before the drag: before the nearest item, or after it
/// past its middle in the flow direction.
fn drop_slot(bounds: &[Bounds<Pixels>], from: usize, pointer: Point<Pixels>, rtl: bool) -> usize {
    let Some((nearest, b)) = bounds.iter().enumerate().min_by(|(_, a), (_, b)| {
        let d = |r: &Bounds<Pixels>| {
            let c = r.center();
            let (dx, dy) = ((c.x - pointer.x).as_f32(), (c.y - pointer.y).as_f32());
            dx * dx + dy * dy
        };
        d(a).total_cmp(&d(b))
    }) else {
        return 0;
    };
    let past = if rtl { pointer.x < b.center().x } else { pointer.x > b.center().x };
    let slot = nearest + past as usize;
    if slot > from { slot - 1 } else { slot }
}

struct ItemLook {
    background: Hsla,
    foreground: Hsla,
    border: Option<(f32, Hsla)>,
    inner: Option<Hsla>,
    check_fill: Hsla,
    check_border: Hsla,
    check_mark: Hsla,
}

fn item_look(state: CommonState, selected: bool, cx: &App) -> ItemLook {
    let t = cx.winui();
    use CommonState::*;
    let background = match (selected, state) {
        (false, PointerOver) => keys::GRID_VIEW_ITEM_BACKGROUND_POINTER_OVER,
        (false, Pressed) => keys::GRID_VIEW_ITEM_BACKGROUND_PRESSED,
        (false, _) => keys::GRID_VIEW_ITEM_BACKGROUND,
        (true, Normal) => keys::GRID_VIEW_ITEM_BACKGROUND_SELECTED,
        (true, PointerOver) => keys::GRID_VIEW_ITEM_BACKGROUND_SELECTED_POINTER_OVER,
        (true, Pressed) => keys::GRID_VIEW_ITEM_BACKGROUND_SELECTED_PRESSED,
        (true, Disabled) => keys::GRID_VIEW_ITEM_BACKGROUND_SELECTED_DISABLED,
    };
    let foreground = match (selected, state) {
        (false, PointerOver) => keys::GRID_VIEW_ITEM_FOREGROUND_POINTER_OVER,
        (true, _) => keys::GRID_VIEW_ITEM_FOREGROUND_SELECTED,
        (false, _) => keys::GRID_VIEW_ITEM_FOREGROUND,
    };
    let border = match (selected, state) {
        (true, Disabled) => Some(keys::GRID_VIEW_ITEM_SELECTED_DISABLED_BORDER_BRUSH),
        (true, Pressed) => Some(keys::GRID_VIEW_ITEM_SELECTED_PRESSED_BORDER_BRUSH),
        (true, PointerOver) => Some(keys::GRID_VIEW_ITEM_SELECTED_POINTER_OVER_BORDER_BRUSH),
        (true, Normal) => Some(keys::GRID_VIEW_ITEM_SELECTED_BORDER_BRUSH),
        (false, PointerOver) => Some(keys::GRID_VIEW_ITEM_POINTER_OVER_BORDER_BRUSH),
        (false, _) => None,
    };
    let width = if selected { t.edges(keys::GRID_VIEW_ITEM_SELECTED_BORDER_THICKNESS)[0].as_f32() } else { POINTER_OVER_BORDER };
    let check_fill = match (selected, state) {
        (false, Normal) => keys::GRID_VIEW_ITEM_CHECK_BOX_BRUSH,
        (false, PointerOver) => keys::GRID_VIEW_ITEM_CHECK_BOX_POINTER_OVER_BRUSH,
        (false, Pressed) => keys::GRID_VIEW_ITEM_CHECK_BOX_PRESSED_BRUSH,
        (false, Disabled) => keys::GRID_VIEW_ITEM_CHECK_BOX_DISABLED_BRUSH,
        (true, Normal) => keys::GRID_VIEW_ITEM_CHECK_BOX_SELECTED_BRUSH,
        (true, PointerOver) => keys::GRID_VIEW_ITEM_CHECK_BOX_SELECTED_POINTER_OVER_BRUSH,
        (true, Pressed) => keys::GRID_VIEW_ITEM_CHECK_BOX_SELECTED_PRESSED_BRUSH,
        (true, Disabled) => keys::GRID_VIEW_ITEM_CHECK_BOX_SELECTED_DISABLED_BRUSH,
    };
    let check_border = match (selected, state) {
        (true, _) => None,
        (false, PointerOver) => Some(keys::GRID_VIEW_ITEM_CHECK_BOX_POINTER_OVER_BORDER_BRUSH),
        (false, Pressed) => Some(keys::GRID_VIEW_ITEM_CHECK_BOX_PRESSED_BORDER_BRUSH),
        (false, Disabled) => Some(keys::GRID_VIEW_ITEM_CHECK_BOX_DISABLED_BORDER_BRUSH),
        (false, Normal) => Some(keys::GRID_VIEW_ITEM_CHECK_BOX_BORDER_BRUSH),
    };
    let check_mark = match state {
        Pressed => keys::GRID_VIEW_ITEM_CHECK_PRESSED_BRUSH,
        Disabled => keys::GRID_VIEW_ITEM_CHECK_DISABLED_BRUSH,
        _ => keys::GRID_VIEW_ITEM_CHECK_BRUSH,
    };
    let check_fill = t.color(check_fill);
    ItemLook {
        background: t.color(background),
        foreground: t.color(foreground),
        border: border.map(|k| (width, t.color(k))),
        inner: selected.then(|| t.color(keys::GRID_VIEW_ITEM_SELECTED_INNER_BORDER_BRUSH)),
        check_fill,
        check_border: check_border.map_or(check_fill, |k| t.color(k)),
        check_mark: t.color(check_mark),
    }
}

impl RenderOnce for GridView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.winui();
        let radius = t.radius(keys::GRID_VIEW_ITEM_CORNER_RADIUS);
        let check_radius = t.radius(keys::GRID_VIEW_ITEM_CHECK_BOX_CORNER_RADIUS);
        let disabled_opacity = t.number(keys::LIST_VIEW_ITEM_DISABLED_THEME_OPACITY);
        let drag_opacity = t.number(keys::LIST_VIEW_ITEM_DRAG_THEME_OPACITY);
        let font_size = t.number(keys::CONTROL_CONTENT_THEME_FONT_SIZE);
        let symbols = t.symbol_font();
        let multi = self.mode == SelectionMode::Multiple;
        let selected = Rc::new(self.selected);
        let rtl = self.right_to_left;
        // FlowDirection mirrors the margins too
        let [ml, mt, mr, mb] = self.item_margin;
        let (ml, mr) = if rtl { (mr, ml) } else { (ml, mr) };
        // the chrome's borders cover whole device pixels, rounded up as WinUI lays them out
        let scale = window.scale_factor();
        let snap = move |w: f32| (w * scale).ceil() / scale;

        let state_key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "grid".into());
        let grid = window.use_keyed_state(state_key, cx, |_, _| GridState::default());
        if !cx.has_active_drag() && grid.read(cx).dragging.is_some() {
            grid.update(cx, |s, _| {
                s.dragging = None;
                s.over = None;
            });
        }
        let (dragging, over) = (grid.read(cx).dragging, grid.read(cx).over);
        let count = self.items.len();
        // WinUI's read-only mode: nothing to select or click, so no hover or press either
        let read_only = self.mode == SelectionMode::None && self.on_item_click.is_none();

        let cells: Vec<AnyElement> = self
            .items
            .into_iter()
            .enumerate()
            .map(|(index, content)| {
                let item_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), format!("item-{index}").into());
                let visual = VisualState::of(&item_id, window, cx);
                let state = if read_only { CommonState::Normal } else { visual.read(cx).common(false) };
                let is_selected = selected.contains(&index);
                let look = item_look(state, is_selected, cx);

                let outer = look.border.map(|(width, color)| {
                    div().absolute().inset_0().rounded(radius).border(px(snap(width))).border_color(color)
                });
                let inner = look.inner.zip(look.border).map(|(color, (width, _))| {
                    div()
                        .absolute()
                        .inset(px(snap(width)))
                        .rounded(px(INNER_RADIUS))
                        .border(px(snap(INNER_BORDER)))
                        .border_color(color)
                });
                let check = multi.then(|| {
                    div()
                        .absolute()
                        .top(px(CHECK_OVERLAY_MARGIN))
                        .right(px(CHECK_OVERLAY_MARGIN))
                        .size(px(CHECK_SQUARE))
                        .rounded(check_radius)
                        .bg(look.check_fill)
                        .border_1()
                        .border_color(look.check_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(symbols.clone())
                        .text_size(px(12.))
                        .text_color(look.check_mark)
                        .when(is_selected, |d| d.child(CHECK_MARK))
                });
                let probe = {
                    let grid = grid.clone();
                    canvas(
                        move |bounds, _, cx| {
                            grid.update(cx, |s, _| {
                                if s.dragging.is_none() {
                                    if s.bounds.len() != count {
                                        s.bounds.resize(count, Bounds::default());
                                    }
                                    s.bounds[index] = bounds;
                                }
                            })
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0()
                };

                let selection = selected.clone();
                let on_change = self.on_selection_change.clone();
                let on_click = self.on_item_click.clone();
                let mode = self.mode;
                let cell = div()
                    .id(item_id)
                    .relative()
                    .ml(px(ml))
                    .mt(px(mt))
                    .mr(px(mr))
                    .mb(px(mb))
                    .min_w(px(ITEM_MIN))
                    .min_h(px(ITEM_MIN))
                    .rounded(radius)
                    .bg(look.background)
                    .text_color(look.foreground)
                    .when(state == CommonState::Disabled, |d| d.opacity(disabled_opacity))
                    .child(probe)
                    .child(div().rounded(radius).overflow_hidden().flex().items_center().justify_center().child(content))
                    .children(outer)
                    .children(inner)
                    .children(check)
                    .on_click(move |event, window, cx| {
                        let modifiers = event.modifiers();
                        if let Some(next) = clicked(mode, &selection, index, modifiers.control, modifiers.shift)
                            && let Some(handler) = on_change.as_ref()
                        {
                            handler(&next, window, cx);
                        }
                        if let Some(handler) = on_click.as_ref() {
                            handler(index, window, cx);
                        }
                    });
                let cell = match self.reorder.clone() {
                    Some(preview) => cell.on_drag(GridViewDrag { state: grid.clone(), index }, move |drag, _, _, cx| {
                        let size = drag.state.read(cx).bounds.get(drag.index).map(|b| b.size).unwrap_or_default();
                        drag.state.update(cx, |s, _| {
                            s.dragging = Some(drag.index);
                            s.over = Some(drag.index);
                        });
                        let preview = preview.clone();
                        let index = drag.index;
                        cx.new(|_| GridDragPreview { content: Rc::new(move || preview(index)), size, radius, opacity: drag_opacity })
                    }),
                    None => cell,
                };
                track_pointer(cell, &visual).into_any_element()
            })
            .collect();

        // while dragging, the items show in the order a drop would leave them,
        // the dragged one an empty slot
        let mut order: Vec<usize> = (0..count).collect();
        let mut hidden = None;
        if let (Some(from), Some(to)) = (dragging, over) {
            order.remove(from);
            order.insert(to.min(order.len()), from);
            hidden = Some(from);
        }
        let mut cells: Vec<Option<AnyElement>> = cells.into_iter().map(Some).collect();
        let ordered: Vec<AnyElement> = order
            .into_iter()
            .map(|i| {
                let cell = cells[i].take().unwrap_or_else(|| div().into_any_element());
                match hidden == Some(i) {
                    true => div().invisible().child(cell).into_any_element(),
                    false => cell,
                }
            })
            .collect();

        let columns = self.max_columns.or_else(|| {
            let state = grid.read(cx);
            let cell = state.bounds.first()?.size.width.as_f32() + ml + mr;
            let width = state.width.as_f32();
            (width > 0. && cell > 0.).then(|| ((width / cell).floor() as usize).max(1))
        });
        let body = match columns {
            Some(columns) => {
                let mut rows = Vec::new();
                let mut it = ordered.into_iter().peekable();
                while it.peek().is_some() {
                    let row: Vec<AnyElement> = it.by_ref().take(columns).collect();
                    rows.push(div().flex().when(rtl, |d| d.flex_row_reverse()).children(row));
                }
                div().flex().flex_col().when(rtl, |d| d.items_end()).children(rows)
            }
            None => div().flex().flex_wrap().when(rtl, |d| d.flex_row_reverse()).children(ordered),
        };

        let width_probe = {
            let grid = grid.clone();
            canvas(
                move |bounds, window, cx| {
                    if grid.read(cx).width != bounds.size.width {
                        grid.update(cx, |s, _| s.width = bounds.size.width);
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        let mut root = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .pb(px(PADDING_BOTTOM))
            .text_size(px(font_size))
            .child(width_probe)
            .child(body);
        if self.reorder.is_some() {
            let move_grid = grid.clone();
            let drop_grid = grid.clone();
            let on_reorder = self.on_reorder.clone();
            root = root
                .on_drag_move(move |event: &gpui_kit::DragMoveEvent<GridViewDrag>, window, cx| {
                    let drag = event.drag(cx).clone();
                    if drag.state != move_grid || !event.bounds.contains(&event.event.position) {
                        return;
                    }
                    let state = move_grid.read(cx);
                    let next = drop_slot(&state.bounds, drag.index, event.event.position, rtl);
                    if state.over != Some(next) {
                        move_grid.update(cx, |s, _| s.over = Some(next));
                        window.refresh();
                    }
                })
                .on_drop(move |drag: &GridViewDrag, window, cx| {
                    if drag.state != drop_grid {
                        return;
                    }
                    let to = drop_grid.read(cx).over;
                    drop_grid.update(cx, |s, _| {
                        s.dragging = None;
                        s.over = None;
                    });
                    if let (Some(to), Some(handler)) = (to, on_reorder.as_ref())
                        && to != drag.index
                    {
                        handler(drag.index, to, window, cx);
                    }
                });
        }
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{point, size};

    fn cell(x: f32, y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(100.), px(100.)))
    }

    #[test]
    fn drop_slot_follows_the_nearest_item() {
        let cells = [cell(0., 0.), cell(100., 0.), cell(200., 0.), cell(0., 100.)];
        assert_eq!(drop_slot(&cells, 0, point(px(220.), px(50.)), false), 1);
        assert_eq!(drop_slot(&cells, 0, point(px(280.), px(50.)), false), 2);
        assert_eq!(drop_slot(&cells, 3, point(px(10.), px(50.)), false), 0);
        assert_eq!(drop_slot(&cells, 3, point(px(80.), px(50.)), true), 0);
    }
}
