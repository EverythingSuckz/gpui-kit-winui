use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ElementId, Entity, Pixels, ScrollHandle, SharedString, Hsla, MouseButton, InteractiveElement as _, IntoElement, ParentElement, Refineable as _, RenderOnce, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, px,
};

use crate::ActiveWinUiTheme as _;
use crate::{MenuFlyout, ScrollViewer};
use crate::tokens::keys;
use crate::visual::{CommonState, Spring, VisualState, cubic_bezier, motion_ms, track_pointer};
use crate::zoom::{Pen, div};

const BACKPLATE_MARGIN: [f32; 4] = [4., 2., 4., 2.];
const INDICATOR_SIZE: (f32, f32) = (3., 16.);
const INDICATOR_LEFT: f32 = 4.;
const INDICATOR_V_MARGIN: f32 = 20.;
const INDICATOR_SHRINK: f32 = 6.;
const INDICATOR_RADIUS: f32 = 1.5;
// ListViewBaseItemPresenter: the indicator fades in or out over 83ms and grows from its
// centre over 167ms; a press shrinks or restores it over 167ms on (0,0,0,1)
const INDICATOR_FADE_MS: u32 = 83;
const INDICATOR_SCALE_MS: u32 = 167;
const INDICATOR_SELECT_CURVE: [f32; 4] = [0.167, 0.167, 0., 1.];
const INDICATOR_PRESS_CURVE: [f32; 4] = [0., 0., 0., 1.];
const CHECK_SQUARE: f32 = 20.;
const CHECK_SQUARE_LEFT: f32 = 14.;
const CHECK_SQUARE_RADIUS: f32 = 3.;
const CHECK_CONTENT_OFFSET: f32 = 28.;
const CONTENT_PADDING: [f32; 4] = [16., 0., 12., 0.];
const CHECK_MARK: &str = "\u{e73e}";
const HEADER_MARGIN_BOTTOM: f32 = 4.;
const HEADER_PADDING: [f32; 3] = [12., 8., 12.];
const HEADER_MIN_HEIGHT: f32 = 44.;

/// `ListViewSelectionMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionMode {
    None,
    #[default]
    Single,
    Multiple,
    Extended,
}

type SelectionHandler = Rc<dyn Fn(&[usize], &mut Window, &mut App)>;
type HeaderBuilder = Rc<dyn Fn() -> AnyElement>;
type ItemHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ItemBuilder = Rc<dyn Fn(usize) -> AnyElement>;
type PreviewBuilder = Rc<dyn Fn(usize) -> AnyElement>;
type DropHandler = Rc<dyn Fn(&ListViewDrop, &mut Window, &mut App)>;
// pointer distance from an edge that scrolls the list while dragging, and the speed there
const DRAG_SCROLL_EDGE: f32 = 40.;
const DRAG_SCROLL_STEP: f32 = 8.;

/// A dropped item: `from` in the source list, `to` its index in the target
/// once moved (for a reorder, counted without the item itself).
#[derive(Clone, Debug, PartialEq)]
pub struct ListViewDrop {
    pub source: ElementId,
    pub target: ElementId,
    pub from: usize,
    pub to: usize,
}

/// The drag payload between ListViews of one group.
#[derive(Clone)]
pub struct ListViewDrag {
    group: SharedString,
    source: ElementId,
    state: Entity<DragState>,
    index: usize,
}

#[derive(Default)]
struct DragState {
    dragging: Option<(usize, Pixels)>,
    over: Option<(usize, Pixels)>,
    edge: f32,
}

/// The rows of a list with `keyed_items`, as last drawn.
#[derive(Default)]
struct KeyedRows {
    keys: Vec<ElementId>,
    build: Option<ItemBuilder>,
    /// Each item's row in the scroll handle.
    rows: Rc<Vec<usize>>,
    gone: Vec<GoneRow>,
    new: Vec<NewRow>,
}

/// An added row on its way in, its slot opening. One that takes a removed one's
/// place opens as fast as that closes, so the list keeps its height.
struct NewRow {
    key: ElementId,
    start: Instant,
    slot: Option<(Spring, f32)>,
}

impl NewRow {
    // AddDeleteThemeTransition's, without the wait before it
    const MS: f32 = 333.;

    fn t(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.start).as_secs_f32() * 1000. / Self::MS
    }
}

/// A removed row on its way out, its slot closing under the rows below.
struct GoneRow {
    key: ElementId,
    index: usize,
    build: ItemBuilder,
    slot: Spring,
    full: f32,
    /// The row it comes after.
    after: Option<ElementId>,
}

impl KeyedRows {
    /// Takes the new items; `height` is a row's as last laid out, if it was in view.
    fn follow(&mut self, keys: Vec<ElementId>, build: ItemBuilder, height: impl Fn(usize) -> Option<f32>, now: Instant) {
        self.gone.retain(|g| !g.slot.done(now));
        self.new.retain(|n| n.t(now) < 1. || n.slot.is_some_and(|(slot, _)| !slot.done(now)));
        if self.keys != keys {
            if self.build.is_some() {
                let known: HashSet<&ElementId> = self.keys.iter().collect();
                // the rows laid out so far say how tall a new one will be
                let full = self.rows.iter().find_map(|row| height(*row));
                for key in keys.iter().filter(|key| !known.contains(key)) {
                    let slot = full.map(|full| (Spring::at(0., now).retarget(full, now), full));
                    self.new.push(NewRow { key: key.clone(), start: now, slot });
                }
                self.new.retain(|n| keys.contains(&n.key));
            }
            let here: HashSet<&ElementId> = keys.iter().collect();
            let mut earlier = std::mem::take(&mut self.gone);
            earlier.retain(|g| !here.contains(&g.key));
            let mut gone = Vec::new();
            let mut last: Option<ElementId> = None;
            let mut follow_on = |at: Option<&ElementId>, last: &Option<ElementId>, gone: &mut Vec<GoneRow>| {
                let (next, rest) = std::mem::take(&mut earlier).into_iter().partition(|g: &GoneRow| g.after.as_ref() == at);
                earlier = rest;
                gone.extend(Vec::into_iter(next).map(|g| GoneRow { after: last.clone(), ..g }));
            };
            follow_on(None, &last, &mut gone);
            for (index, key) in self.keys.iter().enumerate() {
                if here.contains(key) {
                    last = Some(key.clone());
                } else if let Some(full) = self.rows.get(index).and_then(|row| height(*row))
                    && let Some(build) = self.build.clone()
                {
                    let slot = Spring::at(full, now).retarget(0., now);
                    gone.push(GoneRow { key: key.clone(), index, build, slot, full, after: last.clone() });
                }
                follow_on(Some(key), &last, &mut gone);
            }
            self.gone = gone;
            self.keys = keys;
        }
        self.build = Some(build);
    }
}

struct DragPreview {
    content: Rc<dyn Fn() -> AnyElement>,
    width: Pixels,
    padding: (f32, f32),
    background: Hsla,
    foreground: Hsla,
    radius: Pixels,
    font_size: f32,
}

impl gpui_kit::Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        // drag previews are their own root: nothing above sets the font
        div()
            .font_family(cx.winui().font_family.clone())
            .w(self.width)
            .opacity(0.8)
            .text_size(px(self.font_size))
            .text_color(self.foreground)
            .child(
                div()
                    .mx(px(BACKPLATE_MARGIN[0]))
                    .my(px(BACKPLATE_MARGIN[1]))
                    .pl(px(self.padding.0 - BACKPLATE_MARGIN[0]))
                    .pr(px(self.padding.1 - BACKPLATE_MARGIN[2]))
                    .rounded(self.radius)
                    .bg(self.background)
                    .child((self.content)()),
            )
    }
}

/// A WinUI 3 ListView: a vertically scrolling list of items in the rounded
/// ListViewItem chrome, with the selection held by the caller.
#[derive(IntoElement)]
pub struct ListView {
    id: ElementId,
    items: Vec<AnyElement>,
    keyed: Option<(Vec<ElementId>, ItemBuilder)>,
    disabled: Vec<bool>,
    selected: Vec<usize>,
    mode: SelectionMode,
    on_selection_change: Option<SelectionHandler>,
    on_item_click: Option<ItemHandler>,
    context_flyout: Option<Rc<dyn Fn(usize) -> MenuFlyout>>,
    bottom_up: bool,
    scroll: Option<ScrollHandle>,
    header: Option<AnyElement>,
    groups: Vec<(usize, HeaderBuilder)>,
    sticky: bool,
    drag: Option<(SharedString, PreviewBuilder)>,
    on_drop: Option<DropHandler>,
    motion: Vec<(f32, f32)>,
    style: StyleRefinement,
}

impl ListView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            keyed: None,
            disabled: Vec::new(),
            selected: Vec::new(),
            mode: SelectionMode::default(),
            on_selection_change: None,
            on_item_click: None,
            context_flyout: None,
            bottom_up: false,
            scroll: None,
            header: None,
            groups: Vec::new(),
            sticky: false,
            drag: None,
            on_drop: None,
            motion: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    /// The item contents, each laid out in a ListViewItem.
    pub fn items<E: IntoElement>(mut self, items: impl IntoIterator<Item = E>) -> Self {
        self.items.extend(items.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// The items by name instead of place, `build` drawing item `i`. When one is
    /// removed it fades out while the rows below glide up, and one that is added
    /// makes room and grows in. A removed one is still drawn
    /// then, by the `build` it was last there for, so that needs its own copy
    /// of the data.
    pub fn keyed_items<K: Into<ElementId>, E: IntoElement>(
        mut self,
        keys: impl IntoIterator<Item = K>,
        build: impl Fn(usize) -> E + 'static,
    ) -> Self {
        self.keyed = Some((keys.into_iter().map(Into::into).collect(), Rc::new(move |i| build(i).into_any_element())));
        self
    }

    /// Each row's vertical offset from its slot and its opacity, for a
    /// container sliding or fading to its place (rows past the end stay put).
    pub(crate) fn row_motion(mut self, motion: Vec<(f32, f32)>) -> Self {
        self.motion = motion;
        self
    }

    /// Adds one item, disabled or not.
    pub fn item(mut self, item: impl IntoElement, disabled: bool) -> Self {
        self.disabled.resize(self.items.len(), false);
        self.items.push(item.into_any_element());
        self.disabled.push(disabled);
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

    /// `SelectionChanged`, with the new selection.
    pub fn on_selection_change(mut self, handler: impl Fn(&[usize], &mut Window, &mut App) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(handler));
        self
    }

    /// `ItemClick` (with `IsItemClickEnabled`).
    pub fn on_item_click(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_item_click = Some(Rc::new(handler));
        self
    }
}

impl ListView {
    /// Each item's `ContextFlyout`, opened by a right click at the pointer.
    pub fn context_flyout(mut self, menu: impl Fn(usize) -> MenuFlyout + 'static) -> Self {
        self.context_flyout = Some(Rc::new(menu));
        self
    }
}

impl ListView {
    /// Items stack from the bottom and the view follows new ones, like an
    /// `ItemsStackPanel` with `VerticalAlignment="Bottom"` and
    /// `ItemsUpdatingScrollMode="KeepLastItemInView"`: a log or a chat.
    pub fn bottom_up(mut self) -> Self {
        self.bottom_up = true;
        self
    }

    /// Scrolls through the caller's handle; its item `i` is row `i`, so
    /// `scroll_to_item`, `logical_scroll_top` and `bounds_for_item` address rows
    /// (not with `bottom_up`).
    pub fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// `ListView.Header`: sits over the items and scrolls away with them. Its
    /// row counts as the first one for [`ListView::track_scroll`].
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    /// Starts a group: a ListViewHeaderItem with `header`'s content goes before
    /// the items added after this (`GroupStyle.HeaderTemplate`). Headers are rows
    /// of the scroll handle too; item indices count items only.
    pub fn group_header<E: IntoElement>(mut self, header: impl Fn() -> E + 'static) -> Self {
        self.groups.push((self.items.len(), Rc::new(move || header().into_any_element())));
        self
    }

    /// `ItemsStackPanel.AreStickyGroupHeadersEnabled`: the current group's
    /// header stays at the top while its items scroll under it.
    pub fn sticky_headers(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }

    /// `CanDragItems`, `CanReorderItems` and `AllowDrop`: items drag within the
    /// list and between lists of the same `group`, a gap opening where they
    /// would land. `preview` draws item `i` under the pointer. Moving the data
    /// is the target's `on_drop`.
    pub fn drag_items<E: IntoElement>(mut self, group: impl Into<SharedString>, preview: impl Fn(usize) -> E + 'static) -> Self {
        self.drag = Some((group.into(), Rc::new(move |i| preview(i).into_any_element())));
        self
    }

    /// `Drop`: an item of the group was dropped here.
    pub fn on_drop(mut self, handler: impl Fn(&ListViewDrop, &mut Window, &mut App) + 'static) -> Self {
        self.on_drop = Some(Rc::new(handler));
        self
    }
}

/// Where a drop at `y` inserts, from the items' tops and bottoms as laid out
/// with the gap open before `gap_at` (the gap itself is not an item).
fn drop_index(items: &[(f32, f32)], y: f32, gap_at: Option<(usize, f32)>) -> usize {
    items
        .iter()
        .enumerate()
        .filter(|(i, (top, bottom))| {
            let shift = match gap_at {
                Some((at, gap)) if *i >= at => gap,
                _ => 0.,
            };
            (top + bottom) / 2. - shift < y
        })
        .count()
}

fn item_id(list: &ElementId, key: &ElementId) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(list.clone()), format!("item-{key}").into())
}

/// The ListViewHeaderItem: content at 20px in its padding, a divider below.
fn header_item(content: AnyElement, divider: Hsla) -> crate::zoom::Div {
    let [left, top, right] = HEADER_PADDING;
    div()
        .min_h(px(HEADER_MIN_HEIGHT))
        .flex()
        .flex_col()
        .child(div().pl(px(left)).pt(px(top)).pr(px(right)).text_size(px(20.)).child(content))
        // a 1px rectangle stroked 0.5 all round: a full 1px line
        .child(div().mx(px(left)).mt(px(top)).h(px(1.)).bg(divider))
}

/// Which group's header sticks and where (it is pushed up by the next one),
/// from the headers' tops and height relative to the viewport.
fn sticky_header(tops: &[f32], height: f32) -> Option<(usize, f32)> {
    let group = tops.iter().rposition(|top| *top < 0.)?;
    let y = match tops.get(group + 1) {
        Some(next) if *next < height => next - height,
        _ => 0.,
    };
    Some((group, y))
}

impl Styled for ListView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// The selection after a click on `index`, the way ListViewBase treats
/// clicks in each mode.
pub(crate) fn clicked(mode: SelectionMode, selected: &[usize], index: usize, ctrl: bool, shift: bool) -> Option<Vec<usize>> {
    let has = selected.contains(&index);
    let toggled = || {
        let mut s: Vec<usize> = selected.iter().copied().filter(|&i| i != index).collect();
        if !has {
            s.push(index);
        }
        s
    };
    let next = match mode {
        SelectionMode::None => return None,
        SelectionMode::Single if ctrl && has => Vec::new(),
        SelectionMode::Single => vec![index],
        SelectionMode::Multiple => toggled(),
        SelectionMode::Extended if shift => {
            let anchor = selected.last().copied().unwrap_or(index);
            (anchor.min(index)..=anchor.max(index)).collect()
        }
        SelectionMode::Extended if ctrl => toggled(),
        SelectionMode::Extended => vec![index],
    };
    (next != selected).then_some(next)
}

struct ItemLook {
    background: Hsla,
    foreground: Hsla,
    indicator: Hsla,
    check_fill: Hsla,
    check_border: Hsla,
    check_mark: Hsla,
}

fn item_look(state: CommonState, selected: bool, cx: &App) -> ItemLook {
    let t = cx.winui();
    use CommonState::*;
    let background = match (selected, state) {
        (false, Normal) => keys::LIST_VIEW_ITEM_BACKGROUND,
        (false, PointerOver) => keys::LIST_VIEW_ITEM_BACKGROUND_POINTER_OVER,
        (false, Pressed) => keys::LIST_VIEW_ITEM_BACKGROUND_PRESSED,
        (false, Disabled) => keys::LIST_VIEW_ITEM_BACKGROUND,
        (true, Normal) => keys::LIST_VIEW_ITEM_BACKGROUND_SELECTED,
        (true, PointerOver) => keys::LIST_VIEW_ITEM_BACKGROUND_SELECTED_POINTER_OVER,
        (true, Pressed) => keys::LIST_VIEW_ITEM_BACKGROUND_SELECTED_PRESSED,
        (true, Disabled) => keys::LIST_VIEW_ITEM_BACKGROUND_SELECTED_DISABLED,
    };
    let foreground = match (selected, state) {
        (false, PointerOver) => keys::LIST_VIEW_ITEM_FOREGROUND_POINTER_OVER,
        (false, Pressed) => keys::LIST_VIEW_ITEM_FOREGROUND_PRESSED,
        (true, PointerOver) => keys::LIST_VIEW_ITEM_FOREGROUND_SELECTED_POINTER_OVER,
        (true, Pressed) => keys::LIST_VIEW_ITEM_FOREGROUND_SELECTED_PRESSED,
        (true, _) => keys::LIST_VIEW_ITEM_FOREGROUND_SELECTED,
        (false, _) => keys::LIST_VIEW_ITEM_FOREGROUND,
    };
    let indicator = match state {
        PointerOver => keys::LIST_VIEW_ITEM_SELECTION_INDICATOR_POINTER_OVER_BRUSH,
        Pressed => keys::LIST_VIEW_ITEM_SELECTION_INDICATOR_PRESSED_BRUSH,
        Disabled => keys::LIST_VIEW_ITEM_SELECTION_INDICATOR_DISABLED_BRUSH,
        Normal => keys::LIST_VIEW_ITEM_SELECTION_INDICATOR_BRUSH,
    };
    let check_fill = match (selected, state) {
        (false, Normal) => keys::LIST_VIEW_ITEM_CHECK_BOX_BRUSH,
        (false, PointerOver) => keys::LIST_VIEW_ITEM_CHECK_BOX_POINTER_OVER_BRUSH,
        (false, Pressed) => keys::LIST_VIEW_ITEM_CHECK_BOX_PRESSED_BRUSH,
        (false, Disabled) => keys::LIST_VIEW_ITEM_CHECK_BOX_DISABLED_BRUSH,
        (true, Normal) => keys::LIST_VIEW_ITEM_CHECK_BOX_SELECTED_BRUSH,
        (true, PointerOver) => keys::LIST_VIEW_ITEM_CHECK_BOX_SELECTED_POINTER_OVER_BRUSH,
        (true, Pressed) => keys::LIST_VIEW_ITEM_CHECK_BOX_SELECTED_PRESSED_BRUSH,
        (true, Disabled) => keys::LIST_VIEW_ITEM_CHECK_BOX_SELECTED_DISABLED_BRUSH,
    };
    let check_border = match state {
        PointerOver => keys::LIST_VIEW_ITEM_CHECK_BOX_POINTER_OVER_BORDER_BRUSH,
        Pressed => keys::LIST_VIEW_ITEM_CHECK_BOX_PRESSED_BORDER_BRUSH,
        Disabled => keys::LIST_VIEW_ITEM_CHECK_BOX_DISABLED_BORDER_BRUSH,
        Normal => keys::LIST_VIEW_ITEM_CHECK_BOX_BORDER_BRUSH,
    };
    let check_mark = match state {
        Pressed => keys::LIST_VIEW_ITEM_CHECK_PRESSED_BRUSH,
        Disabled => keys::LIST_VIEW_ITEM_CHECK_DISABLED_BRUSH,
        _ => keys::LIST_VIEW_ITEM_CHECK_BRUSH,
    };
    ItemLook {
        background: t.color(background),
        foreground: t.color(foreground),
        indicator: t.color(indicator),
        check_fill: t.color(check_fill),
        check_border: if selected { t.color(check_fill) } else { t.color(check_border) },
        check_mark: t.color(check_mark),
    }
}

/// One row's selection indicator over time.
#[derive(Default)]
pub(crate) struct IndicatorAnim {
    seeded: bool,
    shown: bool,
    pressed: bool,
    opacity_from: f32,
    fade_at: Option<Instant>,
    grow: Option<(Grow, Instant)>,
}

#[derive(Clone, Copy)]
enum Grow {
    /// scaling in from `from` of its height
    Select { from: f32 },
    /// from the height it had pressed (or not)
    Press { was_pressed: bool },
}

impl IndicatorAnim {
    /// How much of its height an indicator that doesn't shrink when pressed has
    /// grown to, its opacity, and whether either is still changing.
    pub(crate) fn frame(&self, now: Instant, cx: &App) -> (f32, f32, bool) {
        let opacity = self.opacity(now, cx);
        let grow = self.grow(now, cx);
        let scale = match grow {
            Some((Grow::Select { from }, e)) => from + (1. - from) * e,
            _ => 1.,
        };
        (scale, opacity, grow.is_some() || (opacity > 0. && opacity < 1.))
    }

    fn opacity(&self, now: Instant, cx: &App) -> f32 {
        let target = if self.shown { 1. } else { 0. };
        match self.fade_at {
            Some(at) => {
                let t = progress(at, now, INDICATOR_FADE_MS, cx);
                self.opacity_from + (target - self.opacity_from) * t
            }
            None => target,
        }
    }

    /// The height motion and its eased progress, while it runs.
    fn grow(&self, now: Instant, cx: &App) -> Option<(Grow, f32)> {
        let (grow, at) = self.grow?;
        let t = progress(at, now, INDICATOR_SCALE_MS, cx);
        let [x1, y1, x2, y2] = match grow {
            Grow::Select { .. } => INDICATOR_SELECT_CURVE,
            Grow::Press { .. } => INDICATOR_PRESS_CURVE,
        };
        (t < 1.).then(|| (grow, cubic_bezier(x1, y1, x2, y2, t)))
    }

    pub(crate) fn update(&mut self, shown: bool, pressed: bool, now: Instant, cx: &App) {
        if !self.seeded {
            *self = IndicatorAnim { seeded: true, shown, pressed, ..Default::default() };
            return;
        }
        if shown != self.shown {
            self.opacity_from = self.opacity(now, cx);
            self.fade_at = Some(now);
            if shown {
                // an indicator still growing keeps its scale
                let from = match self.grow(now, cx) {
                    Some((Grow::Select { from }, e)) => from + (1. - from) * e,
                    _ => 0.,
                };
                self.grow = Some((Grow::Select { from }, now));
            }
        } else if shown && pressed != self.pressed {
            self.grow = Some((Grow::Press { was_pressed: self.pressed }, now));
        }
        self.shown = shown;
        self.pressed = pressed;
    }
}

fn progress(at: Instant, now: Instant, ms: u32, cx: &App) -> f32 {
    let ms = motion_ms(ms, cx);
    if ms == 0 {
        return 1.;
    }
    (now.duration_since(at).as_secs_f32() * 1000. / ms as f32).min(1.)
}

/// `GetSelectionIndicatorHeightFromAvailableHeight`.
fn indicator_height(available: f32) -> f32 {
    if available <= INDICATOR_SIZE.1 {
        available
    } else {
        INDICATOR_SIZE.1.max(available - 2. * INDICATOR_V_MARGIN)
    }
}

impl RenderOnce for ListView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.winui();
        let min_height = t.number(keys::LIST_VIEW_ITEM_MIN_HEIGHT);
        let min_width = t.number(keys::LIST_VIEW_ITEM_MIN_WIDTH);
        let radius = t.radius(keys::LIST_VIEW_ITEM_CORNER_RADIUS);
        let disabled_opacity = t.number(keys::LIST_VIEW_ITEM_DISABLED_THEME_OPACITY);
        let symbols = t.symbol_font();
        let font_size = t.number(keys::CONTROL_CONTENT_THEME_FONT_SIZE);
        let divider = t.color(keys::SYSTEM_CONTROL_FOREGROUND_BASE_LOW_BRUSH);
        let pressed_bg = t.color(keys::LIST_VIEW_ITEM_BACKGROUND_PRESSED);
        let item_fg = t.color(keys::LIST_VIEW_ITEM_FOREGROUND);
        let multi = self.mode == SelectionMode::Multiple;
        let selected = Rc::new(self.selected);

        let handle = match self.scroll.clone() {
            Some(handle) => handle,
            None => {
                let key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "scroll-handle".into());
                window.use_keyed_state(key, cx, |_, _| ScrollHandle::new()).read(cx).clone()
            }
        };
        let drag_key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "drag".into());
        let drag_state = window.use_keyed_state(drag_key, cx, |_, _| DragState::default());
        // a drag that ended anywhere but a drop leaves nothing behind
        if !cx.has_active_drag() && (drag_state.read(cx).dragging.is_some() || drag_state.read(cx).over.is_some()) {
            drag_state.update(cx, |s, _| *s = DragState::default());
        }
        let dragging = drag_state.read(cx).dragging.map(|(i, _)| i);
        let over = drag_state.read(cx).over;
        let keyed_key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "keyed".into());
        let keyed_state = self.keyed.is_some().then(|| window.use_keyed_state(keyed_key, cx, |_, _| KeyedRows::default()));
        let mut item_keys = Vec::new();
        // how far added rows are, and their slots
        let mut new: HashMap<ElementId, (f32, Option<f32>)> = HashMap::new();
        // removed rows by the index they come before
        let mut gone: Vec<(usize, AnyElement)> = Vec::new();
        if let Some(((keys, build), state)) = self.keyed.take().zip(keyed_state.as_ref()) {
            self.items = (0..keys.len()).map(|i| build(i)).collect();
            item_keys = keys.clone();
            let now = Instant::now();
            let still = motion_ms(1, cx) == 0;
            let view = handle.bounds();
            let scroll_y = handle.offset().y;
            let height = |row: usize| {
                let b = handle.bounds_for_item(row).filter(|b| !still && b.bottom() + scroll_y > view.top() && b.top() + scroll_y < view.bottom())?;
                Some(b.size.height.as_f32()).filter(|h| *h > 0.)
            };
            gone = state.update(cx, |s, _| {
                s.follow(keys, build, height, now);
                let draw = |g: &GoneRow| {
                    let at = g.after.as_ref().and_then(|after| s.keys.iter().position(|k| k == after)).map_or(0, |i| i + 1);
                    let slot = g.slot.value(now).clamp(0., g.full);
                    let row = div()
                        // the row's own id: what is in it keeps its state
                        .id(item_id(&self.id, &g.key))
                        .h(px(g.full))
                        .flex()
                        .items_center()
                        .pl(px(CONTENT_PADDING[0]))
                        .pr(px(CONTENT_PADDING[2]))
                        .text_color(item_fg)
                        .child(div().relative().flex_1().min_w_0().child((g.build)(g.index)));
                    let slot = div()
                        .flex_none()
                        .relative()
                        .h(px(slot))
                        .overflow_hidden()
                        .opacity(slot / g.full)
                        .child(row)
                        .child(div().absolute().inset_0().occlude());
                    (at, slot.into_any_element())
                };
                new = s
                    .new
                    .iter()
                    .filter(|_| !still)
                    .map(|n| {
                        let slot = n.slot.filter(|(slot, _)| !slot.done(now)).map(|(slot, full)| slot.value(now).clamp(0., full));
                        (n.key.clone(), (n.t(now).min(1.), slot))
                    })
                    .collect();
                s.gone.iter().map(draw).collect()
            });
            if !gone.is_empty() || !new.is_empty() {
                window.request_animation_frame();
            }
        }
        let item_rows: Rc<Vec<usize>> = Rc::new({
            let mut rows = Vec::with_capacity(self.items.len());
            let mut headers = self.groups.iter().peekable();
            let mut row = 0;
            for index in 0..self.items.len() {
                row += gone.iter().filter(|(at, _)| *at == index).count();
                while headers.next_if(|(at, _)| *at <= index).is_some() {
                    row += 1;
                }
                rows.push(row);
                row += 1;
            }
            rows
        });

        if let Some(state) = &keyed_state {
            state.update(cx, |s, _| s.rows = item_rows.clone());
        }

        // like ItemsStackPanel, only rows near the viewport are realized; the rest keep last frame's slot
        let skip: Vec<Option<(Pixels, Pixels)>> = {
            let view = handle.bounds();
            // item bounds are laid out unscrolled
            let scroll_y = handle.offset().y;
            let virtualize = !self.bottom_up && dragging.is_none() && over.is_none() && view.size.height > px(0.);
            let margin = view.size.height.max(px(200.));
            let (lo, hi) = (view.top().max(px(0.)) - margin, view.bottom().min(window.viewport_size().height) + margin);
            item_rows
                .iter()
                .map(|&row| {
                    let b = handle.bounds_for_item(row).filter(|_| virtualize)?;
                    if b.bottom() + scroll_y >= lo && b.top() + scroll_y <= hi {
                        return None;
                    }
                    // the gap to the next row keeps any margin inside the slot
                    let h = handle.bounds_for_item(row + 1).map_or(b.size.height, |n| n.top() - b.top());
                    Some((b.size.width, h))
                })
                .collect()
        };
        // a jump may bring rows into view that this frame left out
        let settled = skip.iter().any(Option::is_some).then(|| {
            let (handle, seen) = (handle.clone(), handle.bounds());
            canvas(
                move |_, window, _| {
                    let view = handle.bounds();
                    if (view.top() - seen.top()).abs() > px(100.) || (view.bottom() - seen.bottom()).abs() > px(100.) {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        });
        // WinUI's read-only mode: nothing to select or click, so no hover or press either
        let read_only = self.mode == SelectionMode::None && self.on_item_click.is_none();
        let rows = self.items.into_iter().enumerate().map(|(index, content)| {
            if let Some((w, h)) = skip[index] {
                return div().flex_none().w(w).h(h).into_any_element();
            }
            let disabled = self.disabled.get(index).copied().unwrap_or(false);
            let key = item_keys.get(index).cloned().unwrap_or(ElementId::Integer(index as u64));
            let item_id = item_id(&self.id, &key);
            let visual = VisualState::of(&item_id, window, cx);
            let state = if read_only && !disabled { CommonState::Normal } else { visual.read(cx).common(disabled) };
            let is_selected = selected.contains(&index);
            let look = item_look(state, is_selected, cx);
            let indicator_shown = is_selected && !multi && self.mode != SelectionMode::None;
            let pressed = state == CommonState::Pressed;

            let backplate = div()
                .absolute()
                .left(px(BACKPLATE_MARGIN[0]))
                .top(px(BACKPLATE_MARGIN[1]))
                .right(px(BACKPLATE_MARGIN[2]))
                .bottom(px(BACKPLATE_MARGIN[3]))
                .rounded(radius)
                .bg(look.background);
            let anim_key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), format!("indicator-{key}").into());
            let anim = window.use_keyed_state(anim_key, cx, |_, _| IndicatorAnim::default());
            let now = Instant::now();
            let (opacity, grow) = anim.update(cx, |a, cx| {
                a.update(indicator_shown, pressed, now, cx);
                (a.opacity(now, cx), a.grow(now, cx))
            });
            if (opacity > 0. && opacity < 1.) || grow.is_some() {
                window.request_animation_frame();
            }
            let indicator = (opacity > 0.).then(|| {
                let fill = look.indicator.opacity(opacity);
                gpui_kit::canvas(
                    |_, _, _| Pen::new(),
                    move |bounds, pen, window, _| {
                        let available = f32::from(bounds.size.height);
                        let full = indicator_height(available);
                        let shrunk = |pressed: bool| if pressed { full - INDICATOR_SHRINK } else { full };
                        let target = shrunk(pressed);
                        let height = match grow {
                            Some((Grow::Select { from }, e)) => target * (from + (1. - from) * e),
                            Some((Grow::Press { was_pressed }, e)) => shrunk(was_pressed) + (target - shrunk(was_pressed)) * e,
                            None => target,
                        };
                        let top = bounds.origin.y + px((available - height).max(0.) / 2.);
                        let quad = gpui_kit::Bounds::new(
                            gpui_kit::point(bounds.origin.x + px(INDICATOR_LEFT), top),
                            gpui_kit::size(px(INDICATOR_SIZE.0), px(height)),
                        );
                        pen.quad(gpui_kit::fill(quad, fill).corner_radii(px(INDICATOR_RADIUS)), window);
                    },
                )
                .absolute()
                .inset_0()
            });
            let check = multi.then(|| {
                div()
                    .absolute()
                    .left(px(CHECK_SQUARE_LEFT))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .size(px(CHECK_SQUARE))
                            .rounded(px(CHECK_SQUARE_RADIUS))
                            .bg(look.check_fill)
                            .border_1()
                            .border_color(look.check_border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(symbols.clone())
                            .text_size(px(12.))
                            .text_color(look.check_mark)
                            .when(is_selected, |d| d.child(CHECK_MARK)),
                    )
            });
            let prefix = if multi { CHECK_CONTENT_OFFSET } else { 0. };

            let selection = selected.clone();
            let on_change = self.on_selection_change.clone();
            let on_click = self.on_item_click.clone();
            let mode = self.mode;
            let (dy, opacity) = self.motion.get(index).copied().unwrap_or((0., 1.));
            let (arrived, slot) = new.get(&key).copied().unwrap_or((1., None));
            // it grows in from 0.9 of its size, about its middle
            let grown = 0.9 + 0.1 * cubic_bezier(0.1, 0.9, 0.2, 1., arrived);
            let side = (1. - grown) / 2. * handle.bounds().size.width.as_f32();
            let row = div()
                .id(item_id)
                .relative()
                .when(arrived < 1., |d| d.text_size(px(font_size * grown)))
                .when(dy != 0., |d| d.top(px(dy)))
                .when(opacity * arrived < 1., |d| d.opacity(opacity * arrived))
                .flex()
                .items_center()
                .min_h(px(min_height))
                .min_w(px(min_width))
                .pl(px((CONTENT_PADDING[0] + prefix) * grown + side))
                .pr(px(CONTENT_PADDING[2] * grown + side))
                .text_color(look.foreground)
                .when(disabled, |d| d.opacity(disabled_opacity))
                .child(backplate)
                .children(indicator)
                .children(check)
                .child(div().relative().flex_1().min_w_0().child(content))
                .when(!disabled, |d| {
                    d.on_click(move |event, window, cx| {
                        let modifiers = event.modifiers();
                        if let Some(next) = clicked(mode, &selection, index, modifiers.control, modifiers.shift)
                            && let Some(handler) = on_change.as_ref()
                        {
                            handler(&next, window, cx);
                        }
                        if let Some(handler) = on_click.as_ref() {
                            handler(index, window, cx);
                        }
                    })
                });
            let row = match self.drag.clone() {
                Some((group, preview)) if !disabled => {
                    let payload = ListViewDrag { group, source: self.id.clone(), state: drag_state.clone(), index };
                    let handle = handle.clone();
                    let item_rows = item_rows.clone();
                    row.on_drag(payload, move |drag, _, _, cx| {
                        let bounds = handle.bounds_for_item(item_rows[drag.index]).unwrap_or_default();
                        drag.state.update(cx, |s, _| {
                            s.dragging = Some((drag.index, bounds.size.height));
                            s.over = Some((drag.index, bounds.size.height));
                        });
                        let preview = preview.clone();
                        let index = drag.index;
                        cx.new(|_| DragPreview {
                            content: Rc::new(move || preview(index)),
                            width: bounds.size.width,
                            padding: (CONTENT_PADDING[0] + prefix, CONTENT_PADDING[2]),
                            background: pressed_bg,
                            foreground: item_fg,
                            radius,
                            font_size,
                        })
                    })
                }
                _ => row,
            };
            let row = if disabled { row } else { track_pointer(row, &visual) };
            let row = match self.context_flyout.clone() {
                Some(menu) if !disabled => {
                    let owner = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), format!("context-{index}").into());
                    let state = crate::flyout::state(&owner, window, cx);
                    let opener = state.clone();
                    let row = row
                        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            crate::flyout::open_at(&opener, event.position, window, cx)
                        })
                        .into_any_element();
                    if crate::flyout::is_visible(&state, cx) {
                        crate::flyout::context_host(row, &owner, menu(index).into(), state, window, cx)
                    } else {
                        row
                    }
                }
                _ => row.into_any_element(),
            };
            match slot {
                Some(slot) => div().h(px(slot)).overflow_hidden().child(row).into_any_element(),
                None => row,
            }
        });

        let rows: Vec<AnyElement> = rows.collect();
        let mut header_rows = Vec::with_capacity(self.groups.len());
        enum Row {
            Top,
            Header(usize),
            Item,
            Gone,
        }
        let mut all: Vec<(Row, AnyElement)> = self.header.map(|header| (Row::Top, header)).into_iter().collect();
        let mut gone = gone.into_iter().peekable();
        let mut groups = self.groups.iter().enumerate().peekable();
        for (index, row) in rows.into_iter().enumerate() {
            while let Some((_, row)) = gone.next_if(|(at, _)| *at <= index) {
                all.push((Row::Gone, row));
            }
            while let Some((g, (_, header))) = groups.next_if(|(_, (at, _))| *at <= index) {
                header_rows.push(all.len());
                all.push((Row::Header(g), header()));
            }
            all.push((Row::Item, row));
        }
        all.extend(gone.map(|(_, row)| (Row::Gone, row)));
        for (g, (_, header)) in groups {
            header_rows.push(all.len());
            all.push((Row::Header(g), header()));
        }

        let measure = {
            let handle = handle.clone();
            let header_rows = header_rows.clone();
            move || -> Option<(usize, f32, f32)> {
                let view_top = handle.bounds().top();
                let offset = handle.offset().y;
                let mut height = 0.;
                let mut tops = Vec::with_capacity(header_rows.len());
                for &row in &header_rows {
                    let b = handle.bounds_for_item(row)?;
                    tops.push((b.top() + offset - view_top).as_f32());
                    height = b.size.height.as_f32();
                }
                sticky_header(&tops, height).map(|(group, y)| (group, y, height))
            }
        };
        let stuck = if self.sticky && !self.bottom_up && !header_rows.is_empty() { measure() } else { None };
        let overlay = stuck.map(|(group, y, _)| {
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .child(div().absolute().top(px(y)).left_0().right_0().child(header_item((self.groups[group].1)(), divider)))
        });
        let probe = (self.sticky && !self.bottom_up).then(|| {
            canvas(
                move |_, window, _| {
                    if measure() != stuck {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        });

        let item_count = item_rows.len();
        let mut item = 0;
        // while dragging, the dragged slot collapses and a gap opens where it would land
        let mut rows: Vec<AnyElement> = all
            .into_iter()
            .map(|(kind, row)| match kind {
                Row::Top => div().flex_none().child(row).into_any_element(),
                Row::Gone => row,
                Row::Header(g) => header_item(row, divider)
                    .flex_none()
                    .mb(px(HEADER_MARGIN_BOTTOM))
                    // the sticky copy stands in for it
                    .when(stuck.is_some_and(|(s, _, _)| s == g), |h| h.invisible())
                    .into_any_element(),
                Row::Item => {
                    let index = item;
                    item += 1;
                    let shown = match dragging {
                        Some(d) if index > d => index - 1,
                        _ => index,
                    };
                    let gap = over.filter(|(at, _)| *at == shown && dragging != Some(index)).map(|(_, h)| h);
                    match dragging == Some(index) {
                        true => div().flex_none().into_any_element(),
                        false => div().flex_none().when_some(gap, |d, gap| d.pt(gap)).child(row).into_any_element(),
                    }
                }
            })
            .collect();
        let shown_count = item_count - dragging.map_or(0, |_| 1);
        if let Some((at, gap)) = over
            && at >= shown_count
        {
            rows.push(div().flex_none().h(gap).into_any_element());
        }

        let viewer = ScrollViewer::new(ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "scroll".into()))
                .keep_last_in_view(self.bottom_up)
                .track_scroll(&handle)
                .map(|v| match self.bottom_up {
                    true => v.child(div().flex().flex_col().min_h_full().justify_end().children(rows)),
                    false => v.flex().flex_col().children(rows),
                });
        let mut root = div().relative().flex().flex_col().text_size(px(font_size));
        root = match stuck {
            // items scrolling under the stuck header are hidden: the viewer keeps
            // its place but shows only below the header
            Some((_, y, height)) => {
                let clip = (y + height + HEADER_MARGIN_BOTTOM).max(0.);
                root.child(
                    div()
                        .absolute()
                        .top(px(clip))
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .overflow_hidden()
                        .child(viewer.absolute().top(px(-clip)).bottom_0().left_0().right_0()),
                )
            }
            None => root.child(viewer.size_full()),
        };
        if let Some((group, _)) = self.drag.clone() {
            let move_state = drag_state.clone();
            let move_handle = handle.clone();
            let move_rows = item_rows.clone();
            let move_group = group.clone();
            let drop_state = drag_state.clone();
            let target = self.id.clone();
            let on_drop = self.on_drop.clone();
            root = root
                .on_drag_move(move |event: &gpui_kit::DragMoveEvent<ListViewDrag>, window, cx| {
                    let drag = event.drag(cx).clone();
                    let y = event.event.position.y;
                    let inside = event.bounds.contains(&event.event.position) && drag.group == move_group;
                    let state = move_state.read(cx);
                    let next = inside.then(|| {
                        let height = drag.state.read(cx).dragging.map_or(px(0.), |(_, h)| h);
                        let own = drag.state == move_state;
                        let offset = move_handle.offset().y;
                        let items: Vec<(f32, f32)> = move_rows
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| !(own && Some(*i) == state.dragging.map(|(d, _)| d)))
                            .filter_map(|(_, row)| move_handle.bounds_for_item(*row))
                            .map(|b| ((b.top() + offset).as_f32(), (b.bottom() + offset).as_f32()))
                            .collect();
                        let gap = state.over.map(|(at, gap)| (at, gap.as_f32()));
                        let items: Vec<(f32, f32)> = items
                            .into_iter()
                            .enumerate()
                            .map(|(i, (top, bottom))| match gap {
                                Some((at, gap)) if i == at => (top + gap, bottom),
                                _ => (top, bottom),
                            })
                            .collect();
                        (drop_index(&items, y.as_f32(), gap), height)
                    });
                    let view = move_handle.bounds();
                    let edge = match inside {
                        true if y < view.top() + px(DRAG_SCROLL_EDGE) => -1.,
                        true if y > view.bottom() - px(DRAG_SCROLL_EDGE) => 1.,
                        _ => 0.,
                    };
                    if next != state.over || edge != state.edge {
                        move_state.update(cx, |s, _| {
                            s.over = next;
                            s.edge = edge;
                        });
                        window.refresh();
                    }
                })
                .on_drop(move |drag: &ListViewDrag, window, cx| {
                    let Some((to, _)) = drop_state.read(cx).over else { return };
                    if drag.group != group {
                        return;
                    }
                    let event = ListViewDrop { source: drag.source.clone(), target: target.clone(), from: drag.index, to };
                    drag.state.update(cx, |s, _| *s = DragState::default());
                    drop_state.update(cx, |s, _| *s = DragState::default());
                    if let Some(handler) = on_drop.as_ref() {
                        handler(&event, window, cx);
                    }
                });
        }
        let edge = drag_state.read(cx).edge;
        if edge != 0. && cx.has_active_drag() {
            let max = handle.max_offset().y;
            let y = (handle.offset().y - px(edge * DRAG_SCROLL_STEP)).clamp(-max, px(0.));
            if y != handle.offset().y {
                handle.set_offset(gpui_kit::point(handle.offset().x, y));
                window.request_animation_frame();
            }
        }
        root.style().refine(&self.style);
        root.children(overlay).children(probe).children(settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_selects_the_clicked_item() {
        assert_eq!(clicked(SelectionMode::Single, &[1], 3, false, false), Some(vec![3]));
        assert_eq!(clicked(SelectionMode::Single, &[3], 3, false, false), None);
        assert_eq!(clicked(SelectionMode::Single, &[3], 3, true, false), Some(vec![]));
    }

    #[test]
    fn multiple_toggles() {
        assert_eq!(clicked(SelectionMode::Multiple, &[1], 3, false, false), Some(vec![1, 3]));
        assert_eq!(clicked(SelectionMode::Multiple, &[1, 3], 1, false, false), Some(vec![3]));
    }

    #[test]
    fn extended_ranges_from_the_anchor() {
        assert_eq!(clicked(SelectionMode::Extended, &[2], 5, false, true), Some(vec![2, 3, 4, 5]));
        assert_eq!(clicked(SelectionMode::Extended, &[2, 4], 3, true, false), Some(vec![2, 4, 3]));
        assert_eq!(clicked(SelectionMode::None, &[], 3, false, false), None);
    }

    #[test]
    fn a_row_for_a_row_keeps_the_list_its_height() {
        let keys = |range: std::ops::Range<usize>| range.map(ElementId::from).collect::<Vec<_>>();
        let build: ItemBuilder = Rc::new(|_| div().into_any_element());
        let start = Instant::now();
        let mut rows = KeyedRows::default();
        rows.follow(keys(0..3), build.clone(), |_| Some(40.), start);
        rows.rows = Rc::new(vec![0, 1, 2]);
        rows.follow(keys(1..4), build, |_| Some(40.), start);
        assert_eq!((rows.gone.len(), rows.new.len()), (1, 1));
        for ms in [0, 50, 100, 200, 400] {
            let now = start + std::time::Duration::from_millis(ms);
            let slots = rows.gone[0].slot.value(now) + rows.new[0].slot.expect("a slot").0.value(now);
            assert!((slots - 40.).abs() < 0.01, "{slots} at {ms}ms");
        }
    }

    #[test]
    fn drop_index_halves_items() {
        let items = [(0., 40.), (40., 80.), (80., 120.)];
        assert_eq!(drop_index(&items, 10., None), 0);
        assert_eq!(drop_index(&items, 30., None), 1);
        assert_eq!(drop_index(&items, 200., None), 3);
        let gapped = [(0., 40.), (80., 120.), (120., 160.)];
        assert_eq!(drop_index(&gapped, 50., Some((1, 40.))), 1);
        assert_eq!(drop_index(&gapped, 70., Some((1, 40.))), 2);
    }

    #[test]
    fn sticky_header_is_pushed_up_by_the_next() {
        assert_eq!(sticky_header(&[10., 200.], 50.), None);
        assert_eq!(sticky_header(&[-10., 200.], 50.), Some((0, 0.)));
        assert_eq!(sticky_header(&[-100., 30.], 50.), Some((0, -20.)));
        assert_eq!(sticky_header(&[-100., -5.], 50.), Some((1, 0.)));
    }

    #[test]
    fn indicator_trims_to_the_item() {
        assert_eq!(indicator_height(40.), 16.);
        assert_eq!(indicator_height(70.), 30.);
        assert_eq!(indicator_height(12.), 12.);
    }
}
