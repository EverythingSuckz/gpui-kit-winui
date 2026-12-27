use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AbsoluteLength, AnyElement, App, DefiniteLength, ElementId, FocusHandle, Hsla, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    Refineable as _, RenderOnce, ScrollHandle, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::list_view::{SelectionMode, clicked};
use crate::scroll_viewer::ScrollViewer;
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, track_pointer};
use crate::zoom::div;

const SELECTION_BORDER: f32 = 3.;
const CHECK_MARK: &str = "\u{e73e}";
// ItemContainerCheckboxMargin 4,-2 on a box centred in the check box's 32px row
const CHECK_RIGHT: f32 = 4.;
const CHECK_TOP: f32 = 5.;

type SelectionHandler = Rc<dyn Fn(&[usize], &mut Window, &mut App)>;
type ItemHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ItemBuilder = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// The `ItemsView.Layout` that places the items.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemsLayout {
    /// `StackLayout`: one item a row, stretched across.
    Stack { spacing: f32 },
    /// `StackLayout` with `Orientation="Horizontal"`: one row at the items' own
    /// sizes, scrolling sideways.
    HorizontalStack { spacing: f32 },
    /// `UniformGridLayout`: cells the first item's size, in as many columns
    /// as fit (at most `max_columns`).
    UniformGrid { min_row_spacing: f32, min_column_spacing: f32, max_columns: Option<usize> },
    /// `LinedFlowLayout` with `ItemsStretch="Fill"`: lines of equal height,
    /// each item as wide as its aspect ratio asks, the lines (but the last)
    /// stretched or shrunk to fill the width.
    LinedFlow { line_height: f32, line_spacing: f32, min_item_spacing: f32, aspect_ratios: Vec<f32>, min_item_width: f32 },
}

impl Default for ItemsLayout {
    fn default() -> Self {
        ItemsLayout::Stack { spacing: 0. }
    }
}

/// A WinUI 3 ItemsView: a scrolling, swappable layout of items, each in an
/// ItemContainer, with the selection held by the caller.
#[derive(IntoElement)]
pub struct ItemsView {
    id: ElementId,
    items: Vec<AnyElement>,
    lazy: Option<(usize, ItemBuilder)>,
    selected: Vec<usize>,
    mode: SelectionMode,
    layout: ItemsLayout,
    item_size: Option<(f32, f32)>,
    on_selection_change: Option<SelectionHandler>,
    on_item_invoked: Option<ItemHandler>,
    style: StyleRefinement,
}

impl ItemsView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            lazy: None,
            selected: Vec::new(),
            mode: SelectionMode::Single,
            layout: ItemsLayout::default(),
            item_size: None,
            on_selection_change: None,
            on_item_invoked: None,
            style: StyleRefinement::default(),
        }
    }

    /// Each item's content, as its ItemContainer holds it.
    pub fn items<E: IntoElement>(mut self, items: impl IntoIterator<Item = E>) -> Self {
        self.items.extend(items.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// `count` items built only near the visible part, for lists too long to
    /// build whole. They need an [`item_size`](Self::item_size), in a `Stack` or a `UniformGrid`.
    pub fn lazy_items<E: IntoElement>(mut self, count: usize, build: impl Fn(usize, &mut Window, &mut App) -> E + 'static) -> Self {
        self.lazy = Some((count, Rc::new(move |i, window, cx| build(i, window, cx).into_any_element())));
        self
    }

    pub fn selected(mut self, selected: impl IntoIterator<Item = usize>) -> Self {
        self.selected = selected.into_iter().collect();
        self
    }

    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn layout(mut self, layout: ItemsLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The ItemContainers' `Width` and `Height`, left-aligned (the template sizes them).
    pub fn item_size(mut self, width: f32, height: f32) -> Self {
        self.item_size = Some((width, height));
        self
    }

    pub fn on_selection_change(mut self, handler: impl Fn(&[usize], &mut Window, &mut App) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(handler));
        self
    }

    /// `ItemInvoked`, which also sets `IsItemInvokedEnabled`: a double click
    /// or Enter invokes, or a single click when nothing can be selected.
    pub fn on_item_invoked(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_item_invoked = Some(Rc::new(handler));
        self
    }
}

impl Styled for ItemsView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct ViewState {
    focus: FocusHandle,
    current: Option<usize>,
    first: Option<(Pixels, Pixels)>,
    width: Pixels,
    // top and height of the part in view, within the items
    visible: (f32, f32),
    scroll: ScrollHandle,
}

/// The shrink factor that fits `widths` (and the spacing between them) into
/// `available`, items held at `min` once they reach it; 0 when they cannot fit.
fn shrink_factor(widths: &[f32], min: f32, available: f32, spacing: f32) -> f32 {
    let mut room = available - spacing * (widths.len() as f32 - 1.);
    let mut total: f32 = widths.iter().sum();
    let mut held = vec![false; widths.len()];
    loop {
        if room <= 0. || total <= 0. {
            return 0.;
        }
        let scale = room / total;
        match (0..widths.len()).find(|&i| !held[i] && widths[i] * scale < min) {
            Some(i) => {
                held[i] = true;
                room -= min;
                total -= widths[i];
            }
            None => return scale,
        }
    }
}

/// LinedFlowLayout's line breaking: the items' widths, line by line, the
/// breaks the ones with the least drawback as WinUI grades it (a line's overflow
/// cubed, its room to spare squared, the last line only when it overflows).
/// Lines but the last then stretch or shrink to the width.
fn lined_flow(desired: &[f32], min: f32, available: f32, spacing: f32) -> Vec<Vec<f32>> {
    let n = desired.len();
    let width = |i: usize, j: usize| desired[i..j].iter().sum::<f32>() + spacing * (j - i - 1) as f32;
    let drawback = |i: usize, j: usize| {
        let delta = (width(i, j) - available) as f64;
        match (delta > 0., j == n) {
            (true, _) => delta.powi(3),
            (false, false) => delta * delta,
            (false, true) => 0.,
        }
    };
    // from the end, so that ties keep the earlier lines full
    let mut best = vec![f64::INFINITY; n + 1];
    let mut next = vec![n; n + 1];
    best[n] = 0.;
    for i in (0..n).rev() {
        for j in (i + 1..=n).rev() {
            let cost = drawback(i, j) + best[j];
            if cost < best[i] {
                best[i] = cost;
                next[i] = j;
            }
        }
    }
    let mut lines = Vec::new();
    let mut i = 0;
    while i < n {
        let j = next[i];
        let line = &desired[i..j];
        let natural = width(i, j);
        let scale = if j == n && natural <= available {
            1.
        } else if natural > available {
            shrink_factor(line, min, available, spacing)
        } else {
            (available - spacing * (line.len() - 1) as f32) / line.iter().sum::<f32>()
        };
        lines.push(match scale > 0. {
            true => line.iter().map(|w| (w * scale).max(min)).collect(),
            false => line.to_vec(),
        });
        i = j;
    }
    lines
}

struct ItemLook {
    fill: Hsla,
    stroke: Hsla,
    selection: Option<Hsla>,
}

fn item_look(state: CommonState, selected: bool, cx: &App) -> ItemLook {
    let t = cx.winui();
    use CommonState::*;
    let (fill, stroke, selection) = match (selected, state) {
        (false, PointerOver) => (keys::ITEM_CONTAINER_POINTER_OVER_BACKGROUND, keys::ITEM_CONTAINER_POINTER_OVER_BORDER_BRUSH, None),
        (false, Pressed) => (keys::ITEM_CONTAINER_PRESSED_BACKGROUND, keys::ITEM_CONTAINER_PRESSED_BORDER_BRUSH, None),
        (false, _) => (keys::ITEM_CONTAINER_BACKGROUND, keys::ITEM_CONTAINER_BORDER_BRUSH, None),
        (true, PointerOver) => (
            keys::ITEM_CONTAINER_SELECTED_POINTER_OVER_BACKGROUND,
            keys::ITEM_CONTAINER_SELECTED_INNER_BORDER_BRUSH,
            Some(keys::ITEM_CONTAINER_SELECTION_VISUAL_POINTER_OVER_BACKGROUND),
        ),
        (true, Pressed) => (
            keys::ITEM_CONTAINER_SELECTED_PRESSED_BACKGROUND,
            keys::ITEM_CONTAINER_SELECTED_INNER_BORDER_BRUSH,
            Some(keys::ITEM_CONTAINER_SELECTION_VISUAL_PRESSED_BACKGROUND),
        ),
        (true, _) => (
            keys::ITEM_CONTAINER_SELECTED_BACKGROUND,
            keys::ITEM_CONTAINER_SELECTED_INNER_BORDER_BRUSH,
            Some(keys::ITEM_CONTAINER_SELECTION_VISUAL_BACKGROUND),
        ),
    };
    ItemLook { fill: t.color(fill), stroke: t.color(stroke), selection: selection.map(|k| t.color(k)) }
}

impl RenderOnce for ItemsView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.winui();
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let inner_margin = t.edges(keys::ITEM_CONTAINER_SELECTED_INNER_MARGIN)[0].as_f32();
        let inner_width = t.edges(keys::ITEM_CONTAINER_SELECTED_INNER_THICKNESS)[0].as_f32();
        let check_size = t.number(keys::CHECK_BOX_SIZE);
        let glyph_size = t.number(keys::CHECK_BOX_GLYPH_SIZE);
        let check_radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let check_border = px(t.number(keys::CHECK_BOX_BORDER_THICKNESS));
        let (check_off, check_off_border) =
            (t.color(keys::ITEM_CONTAINER_CHECKBOX_BACKGROUND_UNCHECKED), t.color(keys::CHECK_BOX_CHECK_BACKGROUND_STROKE_UNCHECKED));
        let (check_on, check_on_border, check_glyph) = (
            t.color(keys::CHECK_BOX_CHECK_BACKGROUND_FILL_CHECKED),
            t.color(keys::CHECK_BOX_CHECK_BACKGROUND_STROKE_CHECKED),
            t.color(keys::CHECK_BOX_CHECK_GLYPH_FOREGROUND_CHECKED),
        );
        let font_size = t.number(keys::CONTROL_CONTENT_THEME_FONT_SIZE);
        let symbols = t.symbol_font();
        let scale = window.scale_factor();
        // borders cover whole device pixels, as WinUI's layout rounding leaves them
        let ceil = move |w: f32| (w * scale).ceil() / scale;
        let round = move |w: f32| (w * scale).round() / scale;

        let multi = self.mode == SelectionMode::Multiple;
        let selected = Rc::new(self.selected);
        let lazy = self.lazy;
        let count = lazy.as_ref().map_or(self.items.len(), |(count, _)| *count);
        let state_key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "view".into());
        let view = window.use_keyed_state(state_key, cx, |_, cx| ViewState {
            focus: cx.focus_handle(),
            current: None,
            first: None,
            width: px(0.),
            visible: (0., 0.),
            scroll: ScrollHandle::new(),
        });
        let focus = view.read(cx).focus.clone();
        let keyboard_focus = focus.is_focused(window) && window.last_input_was_keyboard();
        let current = view.read(cx).current.filter(|&c| c < count);

        let width = view.read(cx).width.as_f32();
        let first = match self.item_size {
            Some((w, h)) if lazy.is_some() => Some((px(w), px(h))),
            _ => view.read(cx).first,
        };
        let (columns, cell, lines) = match &self.layout {
            ItemsLayout::Stack { .. } | ItemsLayout::HorizontalStack { .. } => (1, None, None),
            ItemsLayout::UniformGrid { min_column_spacing, max_columns, .. } => {
                let fit = first.filter(|_| width > 0.).map(|(w, _)| {
                    let w = w.as_f32();
                    (((width + min_column_spacing) / (w + min_column_spacing)).floor() as usize).max(1)
                });
                let columns = match (fit, max_columns) {
                    (Some(f), Some(m)) => f.min(*m),
                    (Some(f), None) => f,
                    (None, Some(m)) => *m,
                    (None, None) => count.max(1),
                };
                (columns, first, None)
            }
            ItemsLayout::LinedFlow { line_height, min_item_spacing, aspect_ratios, min_item_width, .. } => {
                let desired: Vec<f32> = (0..count)
                    .map(|i| (aspect_ratios.get(i).copied().unwrap_or(1.) * line_height).max(*min_item_width))
                    .collect();
                let lines = (width > 0.).then(|| lined_flow(&desired, *min_item_width, width, *min_item_spacing));
                (1, None, lines)
            }
        };
        let item_widths: Option<Vec<f32>> = lines.as_ref().map(|l| l.iter().flatten().copied().collect());

        let row_spacing = match &self.layout {
            ItemsLayout::Stack { spacing } => *spacing,
            ItemsLayout::UniformGrid { min_row_spacing, .. } => *min_row_spacing,
            _ => 0.,
        };
        let stride = self.item_size.map_or(0., |(_, h)| h) + row_spacing;
        // the rows to build: those in view and half a view more each way
        let (skipped, items): (usize, Vec<(usize, AnyElement)>) = match &lazy {
            None => (0, self.items.into_iter().enumerate().collect()),
            Some(_) if width <= 0. || stride <= 0. => (0, Vec::new()),
            Some((_, build)) => {
                let (top, height) = view.read(cx).visible;
                let from = ((top - height / 2.).max(0.) / stride) as usize;
                let to = ((top + height * 1.5) / stride).ceil() as usize;
                let range = (from * columns).min(count)..(to * columns).min(count);
                (from, range.map(|i| (i, build(i, window, cx))).collect())
            }
        };

        let mut containers: Vec<AnyElement> = Vec::with_capacity(items.len());
        for (index, content) in items {
            let item_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), format!("item-{index}").into());
            let visual = VisualState::of(&item_id, window, cx);
            let state = visual.read(cx).common(false);
            let is_selected = selected.contains(&index) && self.mode != SelectionMode::None;
            let look = item_look(state, is_selected, cx);

            let selection = look.selection.map(|color| {
                div().absolute().inset_0().rounded(radius).border(px(ceil(SELECTION_BORDER))).border_color(color)
            });
            let inset = if is_selected { round(inner_margin) } else { 0. };
            let common = div()
                .absolute()
                .inset(px(inset))
                .rounded(radius)
                .bg(look.fill)
                .border(px(ceil(inner_width)))
                .border_color(look.stroke);
            let check = multi.then(|| {
                div()
                    .absolute()
                    .top(px(CHECK_TOP))
                    .right(px(CHECK_RIGHT))
                    .size(px(check_size))
                    .rounded(check_radius)
                    .border(check_border)
                    .bg(if is_selected { check_on } else { check_off })
                    .border_color(if is_selected { check_on_border } else { check_off_border })
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(symbols.clone())
                    .text_size(px(glyph_size))
                    .text_color(check_glyph)
                    .when(is_selected, |d| d.child(CHECK_MARK))
            });
            let ring = (keyboard_focus && current == Some(index)).then(|| {
                crate::visual::focus_rect([px(3.); 4], radius + px(3.), cx)
            });
            let probe = (index == 0).then(|| {
                let view = view.clone();
                canvas(
                    move |bounds, window, cx| {
                        let size = Some((bounds.size.width, bounds.size.height));
                        if view.read(cx).first != size {
                            view.update(cx, |s, _| s.first = size);
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            });

            let mode = self.mode;
            let selection_now = selected.clone();
            let on_change = self.on_selection_change.clone();
            let on_invoke = self.on_item_invoked.clone();
            let click_view = view.clone();
            let line_height = match &self.layout {
                ItemsLayout::LinedFlow { line_height, .. } => Some(*line_height),
                _ => None,
            };
            let mut container = div()
                .id(item_id)
                .relative()
                .flex_none()
                .rounded(radius)
                .overflow_hidden()
                .text_size(px(font_size))
                .children(probe)
                .child(div().size_full().flex().items_center().justify_center().child(content))
                .children(selection)
                .child(common)
                .children(check)
                .children(ring)
                .on_click(move |event, window, cx| {
                    click_view.update(cx, |s, _| s.current = Some(index));
                    let modifiers = event.modifiers();
                    let double = event.click_count() >= 2;
                    // a double click raises ItemInvoked, the first click having selected
                    if !double
                        && let Some(next) = clicked(mode, &selection_now, index, modifiers.control, modifiers.shift)
                        && let Some(handler) = on_change.as_ref()
                    {
                        handler(&next, window, cx);
                    }
                    let invoke = if mode == SelectionMode::None { !double } else { double };
                    if invoke && let Some(handler) = on_invoke.as_ref() {
                        handler(index, window, cx);
                    }
                });
            container = match (&self.layout, self.item_size, cell, item_widths.as_ref()) {
                (_, Some((w, h)), _, _) => container.w(px(w)).h(px(h)),
                (ItemsLayout::Stack { .. }, None, _, _) => container.w_full(),
                (ItemsLayout::UniformGrid { .. }, None, Some((w, h)), _) if index > 0 => container.w(w).h(h),
                (ItemsLayout::LinedFlow { .. }, None, _, Some(widths)) => {
                    container.w(px(widths.get(index).copied().unwrap_or(0.))).h(px(line_height.unwrap_or(0.)))
                }
                (ItemsLayout::LinedFlow { .. }, None, _, None) => container.h(px(line_height.unwrap_or(0.))),
                _ => container,
            };
            containers.push(track_pointer(container, &visual).into_any_element());
        }

        let horizontal = matches!(self.layout, ItemsLayout::HorizontalStack { .. });
        let body = match &self.layout {
            ItemsLayout::Stack { spacing } => {
                div().flex().flex_col().items_start().gap(px(*spacing)).children(containers).into_any_element()
            }
            ItemsLayout::HorizontalStack { spacing } => {
                div().flex().flex_row().items_start().gap(px(*spacing)).children(containers).into_any_element()
            }
            ItemsLayout::UniformGrid { min_row_spacing, min_column_spacing, .. } => {
                let mut rows = Vec::new();
                let mut it = containers.into_iter().peekable();
                while it.peek().is_some() {
                    let row: Vec<AnyElement> = it.by_ref().take(columns).collect();
                    rows.push(div().flex().gap(px(*min_column_spacing)).children(row));
                }
                div().flex().flex_col().gap(px(*min_row_spacing)).children(rows).into_any_element()
            }
            ItemsLayout::LinedFlow { line_spacing, min_item_spacing, .. } => {
                let mut it = containers.into_iter();
                let rows: Vec<AnyElement> = match &lines {
                    Some(lines) => lines
                        .iter()
                        .map(|line| div().flex().gap(px(*min_item_spacing)).children(it.by_ref().take(line.len())).into_any_element())
                        .collect(),
                    None => vec![div().flex().flex_wrap().gap(px(*min_item_spacing)).children(it).into_any_element()],
                };
                div().flex().flex_col().gap(px(*line_spacing)).children(rows).into_any_element()
            }
        };

        let is_lazy = lazy.is_some();
        let body = match is_lazy {
            true => div()
                .h(px((count.div_ceil(columns.max(1)) as f32 * stride - row_spacing).max(0.)))
                .pt(px(skipped as f32 * stride))
                .child(body)
                .into_any_element(),
            false => body,
        };

        let width_probe = {
            let view = view.clone();
            canvas(
                move |bounds, window, cx| {
                    let part = bounds.intersect(&window.content_mask().bounds);
                    let visible = ((part.origin.y - bounds.origin.y).as_f32(), part.size.height.as_f32().max(0.));
                    let s = view.read(cx);
                    if s.width != bounds.size.width || (is_lazy && s.visible != visible) {
                        view.update(cx, |s, _| (s.width, s.visible) = (bounds.size.width, visible));
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };

        let step = match &self.layout {
            ItemsLayout::UniformGrid { .. } => columns,
            _ => 1,
        };
        let key_view = view.clone();
        let key_selected = selected.clone();
        let mode = self.mode;
        let on_change = self.on_selection_change.clone();
        let on_invoke = self.on_item_invoked.clone();
        // the template scrolls the padding along with the items
        let padding = std::mem::take(&mut self.style.padding);
        let above = match padding.top {
            Some(DefiniteLength::Absolute(AbsoluteLength::Pixels(top))) => top.as_f32(),
            _ => 0.,
        };
        let scroll = view.read(cx).scroll.clone();
        let mut content = div().when(!horizontal, |d| d.w_full()).child(div().relative().child(width_probe).child(body));
        content.style().padding = padding;
        let mut root = div()
            .id(self.id.clone())
            .track_focus(&focus)
            .relative()
            .child(
                ScrollViewer::new(ElementId::NamedChild(std::sync::Arc::new(self.id), "scroll".into()))
                    .size_full()
                    .when(horizontal, |v| v.horizontal(true).vertical(false))
                    .track_scroll(&scroll)
                    .child(content),
            )
            .on_key_down(move |event, window, cx| {
                if count == 0 {
                    return;
                }
                let current = key_view.read(cx).current.unwrap_or(0).min(count - 1);
                let next = match event.keystroke.key.as_str() {
                    "enter" => {
                        if let Some(handler) = on_invoke.as_ref() {
                            handler(current, window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    "space" => {
                        if let Some(next) = clicked(mode, &key_selected, current, true, false)
                            && let Some(handler) = on_change.as_ref()
                        {
                            handler(&next, window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    "left" => current.saturating_sub(1),
                    "right" => (current + 1).min(count - 1),
                    "up" => current.saturating_sub(step),
                    "down" => (current + step).min(count - 1),
                    "home" => 0,
                    "end" => count - 1,
                    _ => return,
                };
                key_view.update(cx, |s, _| s.current = Some(next));
                if is_lazy {
                    let top = above + (next / columns.max(1)) as f32 * stride;
                    let (at, view) = (-scroll.offset().y.as_f32(), scroll.bounds().size.height.as_f32());
                    let to = if top < at { top - above.min(top) } else { at.max(top + stride - row_spacing + above - view) };
                    if to != at {
                        scroll.set_offset(point(scroll.offset().x, px(-to)));
                    }
                }
                // single and extended selection follow the keyboard
                if matches!(mode, SelectionMode::Single | SelectionMode::Extended)
                    && let Some(handler) = on_change.as_ref()
                    && key_selected.as_slice() != [next]
                {
                    handler(&[next], window, cx);
                }
                cx.stop_propagation();
                window.refresh();
            });
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lined_flow_balances_the_lines() {
        let lines = lined_flow(&[240., 240., 240.], 70., 500., 5.);
        assert_eq!(lines.len(), 2);
        assert!((lines[0].iter().sum::<f32>() + 5. - 500.).abs() < 0.01);
        assert_eq!(lines[1], vec![240.]);
        let lines = lined_flow(&[240., 240., 15.], 10., 500., 5.);
        assert_eq!(lines.len(), 1);
        assert!((lines[0].iter().sum::<f32>() + 10. - 500.).abs() < 0.01);
        // the short line goes where it costs least, not wherever greedy filling leaves it
        let lines = lined_flow(&[200., 200., 450., 200., 200.], 70., 500., 5.);
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1, 2]);
    }

    #[test]
    fn shrinking_holds_items_at_their_min_width() {
        let scale = shrink_factor(&[200., 100.], 90., 250., 0.);
        assert!((200. * scale - 160.).abs() < 0.01);
        assert_eq!(shrink_factor(&[100., 100.], 90., 100., 0.), 0.);
    }
}
