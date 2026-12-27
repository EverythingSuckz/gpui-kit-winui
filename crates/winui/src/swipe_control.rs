//! WinUI's SwipeControl.
//!
//! WinUI drives it with an InteractionTracker fed by touch; here a left-button
//! drag does the same, and the thresholds, resting points and closing rules
//! follow SwipeControl.cpp.

use std::rc::Rc;
use std::sync::Arc;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Background, Bounds, DispatchPhase, ElementId, Entity, FontWeight, Global, HitboxBehavior, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point,
    Refineable as _, RenderOnce, ScrollEvent, ScrollSource, SharedString, Size, StatefulInteractiveElement as _, StyleRefinement, Styled,
    Subscription, TouchPhase, WeakEntity, Window, canvas, linear_color_stop, linear_gradient, px, relative,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::touch::{Pan, PanStep, Samples, stop_fling};
use crate::visual::{VisualState, track_pointer};
use crate::zoom::{Div, div};

// SwipeControl.cpp: c_ThresholdValue and c_MinimumCloseVelocity
const THRESHOLD: f32 = 100.;
const CLOSE_VELOCITY: f32 = 31.;
// InteractionTracker's default PositionInertiaDecayRate, 0.95 of the velocity
// lost per second: the natural resting distance is velocity / -ln(0.05)
const INERTIA_SECONDS: f32 = 0.333_808;
// stiffness of the critically damped settle to a resting point (the tracker's own curve isn't published)
const SPRING: f32 = 25.;
const DRAG_SLOP: f32 = 4.;
// SwipeItemStyle: MinWidth 68, MinHeight 40, ContentRoot margin 4,4,4,2, FontSize 12
const ITEM_MIN_WIDTH: f32 = 68.;
const ITEM_MIN_HEIGHT: f32 = 40.;
const ITEM_PADDING: [f32; 4] = [4., 4., 4., 2.];
const LABEL_SIZE: f32 = 12.;
const LABEL_LINE: f32 = 16.;
// the Viewbox (MaxHeight 16) scales the 20px FontIcon with its 2px bottom margin
const ICON_BOX: f32 = 16.;
const ICON_SIZE: f32 = 20. * ICON_BOX / 22.;

/// `SwipeMode`: items revealed to be tapped, or one item executed by the swipe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwipeMode {
    #[default]
    Reveal,
    Execute,
}

/// `SwipeBehaviorOnInvoked`: `Auto` closes, as `Close` does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwipeBehaviorOnInvoked {
    #[default]
    Auto,
    Close,
    RemainOpen,
}

/// A swipe item's `Background`.
#[derive(Clone)]
pub enum SwipeBrush {
    Fill(Background),
    /// A left to right `LinearGradientBrush`: offsets 0 to 1 and their colours.
    Gradient(Vec<(f32, Hsla)>),
}

impl From<Hsla> for SwipeBrush {
    fn from(color: Hsla) -> Self {
        Self::Fill(color.into())
    }
}

impl From<Background> for SwipeBrush {
    fn from(background: Background) -> Self {
        Self::Fill(background)
    }
}

impl SwipeBrush {
    fn layer(&self) -> Div {
        let layer = div().absolute().inset_0();
        match self {
            Self::Fill(background) => layer.bg(*background),
            // gpui gradients have two stops: one strip per pair
            Self::Gradient(stops) => layer.children(stops.windows(2).map(|pair| {
                let ((from, a), (to, b)) = (pair[0], pair[1]);
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(from))
                    .w(relative(to - from))
                    .bg(linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.)))
            })),
        }
    }
}

type InvokedHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type IconBuilder = Rc<dyn Fn(Hsla) -> AnyElement>;

#[derive(Clone)]
enum Icon {
    Glyph(SharedString),
    Element(IconBuilder),
}

/// One command of a [`SwipeItems`].
#[derive(Clone)]
pub struct SwipeItem {
    text: SharedString,
    icon: Option<Icon>,
    background: Option<SwipeBrush>,
    foreground: Option<Hsla>,
    behavior: SwipeBehaviorOnInvoked,
    on_invoked: Option<InvokedHandler>,
}

impl SwipeItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            background: None,
            foreground: None,
            behavior: SwipeBehaviorOnInvoked::default(),
            on_invoked: None,
        }
    }

    /// A `FontIconSource` glyph from the symbol font.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(Icon::Glyph(glyph.into()));
        self
    }

    /// Any other icon, at most 16px high; it is given the item's foreground.
    pub fn icon_element(mut self, icon: impl Fn(Hsla) -> AnyElement + 'static) -> Self {
        self.icon = Some(Icon::Element(Rc::new(icon)));
        self
    }

    pub fn background(mut self, background: impl Into<SwipeBrush>) -> Self {
        self.background = Some(background.into());
        self
    }

    pub fn foreground(mut self, foreground: Hsla) -> Self {
        self.foreground = Some(foreground);
        self
    }

    pub fn behavior_on_invoked(mut self, behavior: SwipeBehaviorOnInvoked) -> Self {
        self.behavior = behavior;
        self
    }

    pub fn on_invoked(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_invoked = Some(Rc::new(handler));
        self
    }
}

/// The items on one side of a [`SwipeControl`]. `Execute` takes one item.
#[derive(Clone)]
pub struct SwipeItems {
    mode: SwipeMode,
    items: Vec<SwipeItem>,
}

impl SwipeItems {
    pub fn new(mode: SwipeMode) -> Self {
        Self { mode, items: Vec::new() }
    }

    pub fn item(mut self, item: SwipeItem) -> Self {
        debug_assert!(self.mode == SwipeMode::Reveal || self.items.is_empty(), "Execute items should only have one item.");
        self.items.push(item);
        self
    }
}

// near sides (left, top) show at a positive content offset
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

impl Side {
    fn index(self) -> usize {
        self as usize
    }

    fn of(horizontal: bool, offset: f32) -> Self {
        match (horizontal, offset > 0.) {
            (true, true) => Self::Left,
            (true, false) => Self::Right,
            (false, true) => Self::Top,
            (false, false) => Self::Bottom,
        }
    }

    fn near(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

#[derive(Clone, Copy)]
struct SideInfo {
    mode: SwipeMode,
    count: usize,
    remain_open: bool,
}

struct Spring {
    from: f32,
    to: f32,
    velocity: f32,
    start: Instant,
}

impl Spring {
    /// The position now, and whether it has arrived.
    fn value(&self, now: Instant) -> (f32, bool) {
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        let a = self.from - self.to;
        let x = (a + (self.velocity + SPRING * a) * t) * (-SPRING * t).exp();
        // never past the resting point
        let done = (t > 0.05 && x.abs() < 0.5) || x * a < 0. || t > 1.;
        (if done { self.to } else { self.to + x }, done)
    }
}

struct Press {
    start: Point<Pixels>,
    base: f32,
    claimed: bool,
}

#[derive(Default)]
struct SwipeState {
    horizontal: bool,
    info: [Option<SideInfo>; 4],
    size: (f32, f32),
    // measured length of each Reveal stack
    stacks: [f32; 4],
    offset: f32,
    spring: Option<Spring>,
    side: Option<Side>,
    open: bool,
    // this drag began on an open control: any movement back closes it
    closing_drag: bool,
    press: Option<Press>,
    samples: Samples,
    pan: Pan,
    // how far a finger has come
    panned: f32,
    viewport: Size<Pixels>,
    keys: Option<Subscription>,
}

impl SwipeState {
    fn offset_at(&self, now: Instant) -> f32 {
        self.spring.as_ref().map_or(self.offset, |s| s.value(now).0)
    }

    fn mode(&self, side: Side) -> Option<SwipeMode> {
        self.info[side.index()].map(|i| i.mode)
    }

    /// The length of a side's content: what it opens to.
    fn extent(&self, side: Side) -> f32 {
        let Some(info) = self.info[side.index()] else { return 0. };
        let horizontal = matches!(side, Side::Left | Side::Right);
        let full = if horizontal { self.size.0 } else { self.size.1 };
        match info.mode {
            SwipeMode::Execute => full,
            SwipeMode::Reveal if self.stacks[side.index()] > 0. => self.stacks[side.index()],
            SwipeMode::Reveal => info.count as f32 * if horizontal { ITEM_MIN_WIDTH } else { ITEM_MIN_HEIGHT },
        }
    }

    /// Open on an Execute item that stays: it takes no further input.
    fn locked(&self) -> bool {
        self.open && self.side.and_then(|s| self.info[s.index()]).is_some_and(|i| i.mode == SwipeMode::Execute && i.remain_open)
    }

    /// Open Reveal items close on a press elsewhere, a key, a scroll or a resize.
    fn dismissable(&self) -> bool {
        self.open && self.side.and_then(|s| self.mode(s)) == Some(SwipeMode::Reveal)
    }

    fn threshold_reached(&self, offset: f32) -> bool {
        let Some(side) = self.side else { return false };
        let size = self.extent(side) - 1.;
        if self.closing_drag { offset.abs() < size } else { offset.abs() > size.min(THRESHOLD) }
    }

    /// The content follows a drag of `delta` from where it was claimed.
    fn drag_to(&mut self, delta: f32) {
        let Some(base) = self.press.as_ref().map(|p| p.base) else { return };
        let (near, far) = (Side::of(self.horizontal, 1.), Side::of(self.horizontal, -1.));
        let (mut lo, mut hi) = (-self.extent(far), self.extent(near));
        // an open control can't be swiped through to the other side
        if self.closing_drag {
            match self.side {
                Some(side) if side.near() => lo = 0.,
                Some(_) => hi = 0.,
                None => {}
            }
        }
        self.offset = (base + delta).clamp(lo, hi);
        if self.offset != 0. {
            self.side = Some(Side::of(self.horizontal, self.offset));
        }
    }

    fn animate_to(&mut self, to: f32, velocity: f32, now: Instant) {
        let from = self.offset_at(now);
        self.offset = to;
        self.spring = Some(Spring { from, to, velocity, start: now });
    }

    fn snap_closed(&mut self) {
        self.offset = 0.;
        self.spring = None;
        self.side = None;
        self.open = false;
        self.closing_drag = false;
    }

    /// The drag was let go at `velocity` (px/s): rest open or closed.
    fn release(&mut self, velocity: f32, now: Instant) {
        self.press = None;
        self.closing_drag = false;
        let offset = self.offset;
        let natural = offset + velocity * INERTIA_SECONDS;
        // flicked across to the other side: closed, without animation
        if natural * offset < 0. {
            self.snap_closed();
            return;
        }
        let side = Side::of(self.horizontal, offset);
        let size = self.extent(side);
        let needed = if self.open { size } else { size.min(THRESHOLD) };
        let opens = offset != 0. && size > 0. && natural.abs() >= needed;
        let to = if opens { size.copysign(offset) } else { 0. };
        self.open = opens;
        self.animate_to(to, velocity, now);
    }

    /// `Close()`.
    fn close(&mut self, now: Instant) {
        let interacting = self.press.as_ref().is_some_and(|p| p.claimed);
        let closing = self.spring.as_ref().is_some_and(|s| s.to == 0.);
        if interacting || closing || (!self.open && self.offset == 0.) {
            return;
        }
        let offset = self.offset_at(now);
        self.open = false;
        self.animate_to(0., -CLOSE_VELOCITY.copysign(offset), now);
    }

    /// `CloseIfNotRemainOpenExecuteItem()`.
    fn dismiss(&mut self, now: Instant) {
        if !self.locked() {
            self.close(now);
        }
    }

    /// Ends a settle that has arrived; returns the side whose Execute item to invoke.
    fn advance(&mut self, now: Instant) -> Option<Side> {
        if !self.spring.as_ref()?.value(now).1 {
            return None;
        }
        self.spring = None;
        if self.offset == 0. {
            self.snap_closed();
            return None;
        }
        self.side.filter(|side| self.open && self.mode(*side) == Some(SwipeMode::Execute))
    }

    /// Whether a drag this way along the control's axis is a swipe.
    fn swipes(&self, along: f32) -> bool {
        !self.locked() && (self.offset != 0. || self.info[Side::of(self.horizontal, along).index()].is_some())
    }

    /// The press has become a swipe.
    fn claim(&mut self, now: Instant) {
        let base = self.offset_at(now);
        self.spring = None;
        self.offset = base;
        self.closing_drag = self.open;
        if let Some(press) = self.press.as_mut() {
            press.claimed = true;
            press.base = base;
        }
    }

    fn drag(&mut self, along: f32, now: Instant) {
        self.samples.push(now, along);
        self.drag_to(along);
    }
}

// only one SwipeControl is open at a time
#[derive(Default)]
struct LastInteracted(Option<WeakEntity<SwipeState>>);

impl Global for LastInteracted {}

/// Closes the control swiped before `state`.
fn dismiss_previous(state: &Entity<SwipeState>, cx: &mut App) {
    let previous = cx.default_global::<LastInteracted>().0.replace(state.downgrade());
    if let Some(previous) = previous.and_then(|p| p.upgrade())
        && previous != *state
    {
        dismiss(&previous, cx);
    }
}

fn dismiss(state: &Entity<SwipeState>, cx: &mut App) {
    state.update(cx, |s, cx| {
        s.dismiss(Instant::now());
        cx.notify();
    });
}

fn invoke(state: &WeakEntity<SwipeState>, item: &SwipeItem, window: &mut Window, cx: &mut App) {
    if let Some(handler) = item.on_invoked.as_ref() {
        handler(window, cx);
    }
    if item.behavior != SwipeBehaviorOnInvoked::RemainOpen {
        state
            .update(cx, |s, cx| {
                s.close(Instant::now());
                cx.notify();
            })
            .ok();
    }
}

/// A WinUI 3 SwipeControl: drag the content aside to reveal commands, or to
/// execute one.
///
/// Items on the left and right are swiped to horizontally, top and bottom ones
/// vertically; one control takes only one of the two. The content is whatever
/// is added as children; a border or background for it (WinUI's
/// `BorderBrush`) belongs on the child, so that it moves with it.
#[derive(IntoElement)]
pub struct SwipeControl {
    id: ElementId,
    // indexed by Side
    sides: [Option<SwipeItems>; 4],
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl SwipeControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), sides: Default::default(), children: Vec::new(), style: StyleRefinement::default() }
    }

    fn side(mut self, side: Side, items: SwipeItems) -> Self {
        self.sides[side.index()] = (!items.items.is_empty()).then_some(items);
        self
    }

    pub fn left_items(self, items: SwipeItems) -> Self {
        self.side(Side::Left, items)
    }

    pub fn right_items(self, items: SwipeItems) -> Self {
        self.side(Side::Right, items)
    }

    pub fn top_items(self, items: SwipeItems) -> Self {
        self.side(Side::Top, items)
    }

    pub fn bottom_items(self, items: SwipeItems) -> Self {
        self.side(Side::Bottom, items)
    }
}

impl ParentElement for SwipeControl {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for SwipeControl {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// The created content of one side, clipped to what the content has uncovered.
fn swipe_content(
    owner: &ElementId,
    state: &Entity<SwipeState>,
    side: Side,
    items: &SwipeItems,
    offset: f32,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let (size, reached) = {
        let s = state.read(cx);
        (s.size, s.threshold_reached(offset))
    };
    let horizontal = matches!(side, Side::Left | Side::Right);
    let execute = items.mode == SwipeMode::Execute;
    let t = cx.winui();
    let symbols = t.symbol_font();
    let (default_bg, default_fg) = match (execute, reached) {
        (false, _) => (keys::SWIPE_ITEM_BACKGROUND, keys::SWIPE_ITEM_FOREGROUND),
        (true, false) => (keys::SWIPE_ITEM_PRE_THRESHOLD_EXECUTE_BACKGROUND, keys::SWIPE_ITEM_PRE_THRESHOLD_EXECUTE_FOREGROUND),
        (true, true) => (keys::SWIPE_ITEM_POST_THRESHOLD_EXECUTE_BACKGROUND, keys::SWIPE_ITEM_POST_THRESHOLD_EXECUTE_FOREGROUND),
    };
    let (default_bg, default_fg) = (SwipeBrush::from(t.color(default_bg)), t.color(default_fg));
    let pressed_bg = t.color(keys::SWIPE_ITEM_BACKGROUND_PRESSED);

    let buttons: Vec<AnyElement> = items
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let id = ElementId::NamedChild(Arc::new(owner.clone()), format!("item-{}-{index}", side.index()).into());
            let visual = VisualState::of(&id, window, cx);
            let pressed = visual.read(cx).is_pressed();
            let foreground = item.foreground.unwrap_or(default_fg);
            // an Execute item is see-through: the panel behind it has the colour
            let background = if pressed {
                Some(SwipeBrush::from(pressed_bg))
            } else if execute {
                None
            } else {
                Some(item.background.clone().unwrap_or_else(|| default_bg.clone()))
            };
            let icon = item.icon.as_ref().map(|icon| {
                let content = match icon {
                    Icon::Glyph(glyph) => div()
                        .font_family(symbols.clone())
                        .text_size(px(ICON_SIZE))
                        .line_height(px(ICON_SIZE))
                        .child(glyph.clone())
                        .into_any_element(),
                    Icon::Element(build) => build(foreground),
                };
                div().relative().h(px(ICON_BOX)).min_w(px(ICON_BOX)).flex().justify_center().items_start().child(content)
            });
            let label = div()
                .relative()
                .text_size(px(LABEL_SIZE))
                .line_height(px(LABEL_LINE))
                .text_center()
                .when(horizontal, |d| d.whitespace_nowrap())
                .child(item.text.clone());
            let [l, top, r, b] = ITEM_PADDING;
            let (click_state, clicked) = (state.downgrade(), item.clone());
            let button = div()
                .id(id)
                .relative()
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .min_w(px(ITEM_MIN_WIDTH))
                .min_h(px(ITEM_MIN_HEIGHT))
                .pl(px(l))
                .pt(px(top))
                .pr(px(r))
                .pb(px(b))
                .font_weight(FontWeight::NORMAL)
                .text_color(foreground)
                .when(horizontal, |d| d.h(px(size.1)).when(execute, |d| d.w(px(size.0))))
                .when(!horizontal, |d| d.w(px(size.0)).when(execute, |d| d.h(px(size.1))))
                .children(background.map(|b| b.layer()))
                .children(icon)
                .child(label)
                .on_click(move |_, window, cx| invoke(&click_state, &clicked, window, cx));
            track_pointer(button, &visual).into_any_element()
        })
        .collect();

    let shown = offset.abs();
    let region = div().absolute().overflow_hidden().map(|d| match side {
        Side::Left => d.left_0().top_0().bottom_0().w(px(shown)),
        Side::Right => d.right_0().top_0().bottom_0().w(px(shown)),
        Side::Top => d.top_0().left_0().right_0().h(px(shown)),
        Side::Bottom => d.bottom_0().left_0().right_0().h(px(shown)),
    });
    let inner = div().absolute().w(px(size.0)).h(px(size.1)).flex().when(!horizontal, |d| d.flex_col()).items_center();
    let stack = div().relative().flex_none().flex().when(!horizontal, |d| d.flex_col());

    if execute {
        // the panel is as large as the control and moves at half the content's speed,
        // which keeps the item in the middle of what is uncovered
        let start = (shown - if horizontal { size.0 } else { size.1 }) / 2.;
        let panel = items.items.first().and_then(|i| i.background.clone()).unwrap_or(default_bg);
        let inner = if horizontal { inner.left(px(start)).top_0() } else { inner.top(px(start)).left_0() };
        region.child(inner.child(stack.child(panel.layer()).children(buttons)))
    } else {
        // the root takes the colour of the item next to the content
        let next = if side.near() { items.items.last() } else { items.items.first() };
        let fill = next.and_then(|i| i.background.clone()).unwrap_or(default_bg);
        let measure = {
            let state = state.clone();
            canvas(
                move |bounds: Bounds<Pixels>, _, cx| {
                    let length = f32::from(if horizontal { bounds.size.width } else { bounds.size.height });
                    if state.read(cx).stacks[side.index()] != length {
                        let state = state.clone();
                        cx.defer(move |cx| {
                            state.update(cx, |s, cx| {
                                s.stacks[side.index()] = length;
                                cx.notify();
                            })
                        });
                    }
                },
                |_, _, _, _| (),
            )
            .absolute()
            .inset_0()
        };
        let inner = match side {
            Side::Left => inner.left_0().top_0().justify_start(),
            Side::Right => inner.right_0().top_0().justify_end(),
            Side::Top => inner.top_0().left_0().justify_start(),
            Side::Bottom => inner.bottom_0().left_0().justify_end(),
        };
        region.child(inner.child(fill.layer()).child(stack.children(buttons).child(measure)))
    }
}

/// Pointer, wheel and size tracking, filling the control behind its content.
fn input(state: Entity<SwipeState>) -> impl IntoElement {
    canvas(
        {
            let state = state.clone();
            move |bounds: Bounds<Pixels>, window, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if state.read(cx).size != size {
                    let state = state.clone();
                    cx.defer(move |cx| {
                        state.update(cx, |s, cx| {
                            s.size = size;
                            cx.notify();
                        })
                    });
                }
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            }
        },
        move |bounds, hitbox, window, _| {
            let down = state.clone();
            let pan_box = hitbox.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                if !bounds.contains(&e.position) {
                    if down.read(cx).dismissable() {
                        dismiss(&down, cx);
                    }
                } else if e.button == MouseButton::Left && hitbox.is_hovered(window) {
                    down.update(cx, |s, _| {
                        if !s.locked() {
                            s.press = Some(Press { start: e.position, base: 0., claimed: false });
                            s.samples.clear();
                        }
                    });
                }
            });
            let drag = state.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || !e.dragging() {
                    return;
                }
                let s = drag.read(cx);
                let Some(press) = s.press.as_ref() else { return };
                let (dx, dy) = (f32::from(e.position.x - press.start.x), f32::from(e.position.y - press.start.y));
                let (along, across) = if s.horizontal { (dx, dy) } else { (dy, dx) };
                let claimed = press.claimed;
                if !claimed {
                    if across.abs() >= DRAG_SLOP && across.abs() > along.abs() {
                        // the other axis: a scroll or a click, not ours
                        drag.update(cx, |s, _| s.press = None);
                        return;
                    }
                    if along.abs() < DRAG_SLOP || !s.swipes(along) {
                        return;
                    }
                    dismiss_previous(&drag, cx);
                }
                let now = Instant::now();
                drag.update(cx, |s, cx| {
                    if !claimed {
                        s.claim(now);
                    }
                    s.drag(along, now);
                    cx.notify();
                });
                cx.stop_propagation();
            });
            let up = state.clone();
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                // capture, so a swipe's release never clicks what it ends over
                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                let Some(claimed) = up.read(cx).press.as_ref().map(|p| p.claimed) else { return };
                up.update(cx, |s, cx| {
                    if claimed {
                        let now = Instant::now();
                        s.release(s.samples.velocity(now), now);
                        cx.notify();
                    } else {
                        s.press = None;
                    }
                });
                if claimed {
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                let over = pan_box.is_hovered(window);
                if phase == DispatchPhase::Capture {
                    state.update(cx, |s, _| s.pan.renew(e));
                }
                let s = state.read(cx);
                let horizontal = s.horizontal;
                let ours = |d: Point<Pixels>| if horizontal { d.x } else { d.y }.as_f32();
                if phase == DispatchPhase::Capture {
                    // a finger on its way along this control isn't scrolling
                    let d = e.delta.pixel_delta(px(1.));
                    let swiping = e.source == ScrollSource::Touch && (s.pan.active() || d == Point::default() || (over && ours(d) != 0.));
                    if s.dismissable() && !swiping {
                        dismiss(&state, cx);
                    }
                    return;
                }
                let now = Instant::now();
                let began = !s.pan.active();
                let step = state.update(cx, |s, _| {
                    let mut pan = s.pan;
                    let step = pan.follow(e, over, |d| ours(d) != 0. && s.swipes(ours(d)));
                    s.pan = pan;
                    step
                });
                let Some(step) = step else { return };
                cx.stop_propagation();
                if began || e.touch_phase == TouchPhase::Started {
                    dismiss_previous(&state, cx);
                    state.update(cx, |s, _| {
                        s.press = Some(Press { start: e.position, base: 0., claimed: true });
                        s.samples.clear();
                        s.samples.push(now, 0.);
                        s.panned = 0.;
                        s.claim(now);
                    });
                }
                if matches!(step, PanStep::Release(_)) {
                    stop_fling(window, cx);
                }
                state.update(cx, |s, cx| {
                    match step {
                        PanStep::Drag(d) => {
                            s.panned += ours(d);
                            s.drag(s.panned, now);
                        }
                        PanStep::Release(d) => {
                            s.panned += ours(d);
                            s.drag_to(s.panned);
                            s.release(s.samples.velocity(now), now);
                        }
                        PanStep::Cancel => s.release(0., now),
                        PanStep::Coast(_) => return,
                    }
                    cx.notify();
                });
            });
        },
    )
    .absolute()
    .inset_0()
}

impl RenderOnce for SwipeControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-swipe".into());
        let state = window.use_keyed_state(key, cx, |_, _| SwipeState::default());
        let has = |side: Side| self.sides[side.index()].is_some();
        let horizontal = has(Side::Left) || has(Side::Right) || !(has(Side::Top) || has(Side::Bottom));
        debug_assert!(
            !(horizontal && (has(Side::Top) || has(Side::Bottom))),
            "SwipeControl can't have both horizontal items and vertical items set at the same time."
        );
        let info = std::array::from_fn(|i| {
            self.sides[i].as_ref().map(|s| SideInfo {
                mode: s.mode,
                count: s.items.len(),
                remain_open: s.items.first().is_some_and(|i| i.behavior == SwipeBehaviorOnInvoked::RemainOpen),
            })
        });
        let now = Instant::now();
        let viewport = window.viewport_size();
        let execute = state.update(cx, |s, cx| {
            s.horizontal = horizontal;
            s.info = info;
            if s.viewport != viewport {
                s.viewport = viewport;
                s.dismiss(now);
            }
            let execute = s.advance(now);
            // any key closes open Reveal items
            if !s.dismissable() {
                s.keys = None;
            } else if s.keys.is_none() {
                let handle = window.window_handle();
                s.keys = Some(cx.observe_keystrokes(move |s, _, window, cx| {
                    if window.window_handle() == handle {
                        s.dismiss(Instant::now());
                        cx.notify();
                    }
                }));
            }
            execute
        });
        if let Some(item) = execute.and_then(|side| self.sides[side.index()].as_ref()).and_then(|s| s.items.first()) {
            let (item, state) = (item.clone(), state.downgrade());
            window.defer(cx, move |window, cx| invoke(&state, &item, window, cx));
        }
        let (offset, side, moving) = {
            let s = state.read(cx);
            (s.offset_at(now), s.side, s.spring.is_some())
        };
        if moving {
            window.request_animation_frame();
        }
        let items = side.filter(|_| offset != 0.).and_then(|side| Some((side, self.sides[side.index()].as_ref()?)));
        let under = items.map(|(side, items)| swipe_content(&self.id, &state, side, items, offset, window, cx));

        let t = cx.winui();
        let (min_width, min_height) = (t.number(keys::LIST_VIEW_ITEM_MIN_WIDTH), t.number(keys::LIST_VIEW_ITEM_MIN_HEIGHT));
        let content = div()
            .relative()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .when(horizontal, |d| d.left(px(offset)))
            .when(!horizontal, |d| d.top(px(offset)))
            .children(self.children);
        let mut root = div()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .min_w(px(min_width))
            .min_h(px(min_height))
            .child(input(state.clone()))
            .children(under)
            .child(content);
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn state(mode: SwipeMode) -> SwipeState {
        let info = Some(SideInfo { mode, count: 2, remain_open: false });
        SwipeState { horizontal: true, info: [info, None, None, None], size: (500., 68.), ..Default::default() }
    }

    fn drag(s: &mut SwipeState, delta: f32) {
        s.closing_drag = s.open;
        s.press = Some(Press { start: Point::default(), base: s.offset, claimed: true });
        s.drag_to(delta);
    }

    #[test]
    fn reveal_opens_past_its_items_or_the_threshold() {
        let now = Instant::now();
        let mut s = state(SwipeMode::Reveal);
        drag(&mut s, 90.);
        s.release(0., now);
        assert!(!s.open);
        drag(&mut s, 110.);
        s.release(0., now);
        assert!(s.open);
        assert_eq!(s.offset, 100f32.max(s.extent(Side::Left)));
        drag(&mut s, -1.);
        s.release(0., now);
        assert!(!s.open, "any swipe back closes");
    }

    #[test]
    fn execute_opens_to_the_full_width_and_invokes_once_settled() {
        let now = Instant::now();
        let mut s = state(SwipeMode::Execute);
        drag(&mut s, 101.);
        assert!(s.threshold_reached(s.offset));
        s.release(0., now);
        assert_eq!(s.offset, 500.);
        assert_eq!(s.advance(now), None);
        assert_eq!(s.advance(now + Duration::from_secs(2)), Some(Side::Left));
    }

    #[test]
    fn a_flick_opens_and_an_empty_side_does_not_move() {
        let now = Instant::now();
        let mut s = state(SwipeMode::Reveal);
        drag(&mut s, -50.);
        assert_eq!(s.offset, 0.);
        drag(&mut s, 30.);
        s.release(600., now);
        assert!(s.open);
    }
}
