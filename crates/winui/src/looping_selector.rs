//! The looping wheels and flyout DatePicker and TimePicker share, and the
//! segmented field that opens them.
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::base;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, BoxShadow, DispatchPhase, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, ScrollDelta, ScrollEvent,
    SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, anchored, canvas, deferred, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::flyout::device_border;
use crate::tokens::keys;
use crate::visual::{Chrome, Ease, POPUP, VisualState, focus_rect, motion_ms, on_deactivate, track_pointer};
use crate::zoom::{Div, div};

// {Date,Time}PickerFlyoutPresenterItemHeight and ...HighlightHeight
const ITEM: f32 = 40.;
// {Date,Time}PickerFlyoutPresenterAcceptDismissHostGridHeight
const ACCEPT_ROW: f32 = 41.;
// the presenters' MaxHeight
const MAX_HEIGHT: f32 = 398.;
// DateTimeFlyoutBorderThickness, from the system's generic.xaml
const BORDER: f32 = 1.;
// FlyoutBase::FlyoutMargin, kept from the window's edges
const MARGIN: f32 = 4.;
// PickerFlyoutThemeTransition_Partial.h
const OPEN_MS: u32 = 250;
const CLOSE_MS: u32 = 167;
const FADE_MS: u32 = 83;
const OPEN_RATIO: f32 = 0.5;
const CLOSE_RATIO: f32 = 0.15;
const EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
// ScrollViewer's own view change animation has no published timing
const SCROLL_MS: u32 = 250;
// RepeatButton's defaults
const REPEAT_DELAY: Duration = Duration::from_millis(500);
const REPEAT_INTERVAL: Duration = Duration::from_millis(33);
const DRAG_THRESHOLD: f32 = 4.;
const LINE: f32 = 19.;

type Label = Rc<dyn Fn(usize) -> SharedString>;
type Select = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
type Accept = Rc<dyn Fn(&mut Window, &mut App)>;

/// One wheel, in the order the columns show.
#[derive(Clone)]
pub(crate) struct Column {
    /// The column's star width.
    pub weight: f32,
    /// The month: left aligned, with the wider left padding.
    pub month: bool,
    pub count: usize,
    pub selected: usize,
    pub looping: bool,
    pub label: Label,
}

struct Drag {
    start_y: Pixels,
    start: f32,
    moved: bool,
}

struct Wheel {
    /// The item scrolled to; past `count` in a looping wheel.
    target: i64,
    from: f32,
    start: Instant,
    duration: u32,
    count: usize,
    looping: bool,
    drag: Option<Drag>,
    pos: f32,
    hovered: bool,
    press: u64,
    scrolled: f32,
    focus: FocusHandle,
}

impl Wheel {
    fn new(focus: FocusHandle) -> Self {
        Self {
            target: 0,
            from: 0.,
            start: Instant::now(),
            duration: 0,
            count: 0,
            looping: false,
            drag: None,
            pos: 0.,
            hovered: false,
            press: 0,
            scrolled: 0.,
            focus,
        }
    }

    fn t(&self, now: Instant) -> f32 {
        if self.duration == 0 {
            return 1.;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() * 1000. / self.duration as f32).min(1.)
    }

    /// Where the wheel is, in items.
    fn at(&self, now: Instant) -> f32 {
        if self.drag.as_ref().is_some_and(|d| d.moved) {
            return self.pos;
        }
        self.from + (self.target as f32 - self.from) * EASE.apply(self.t(now))
    }

    fn clamp(&self, item: i64) -> i64 {
        if self.looping {
            item
        } else {
            item.clamp(0, self.count.saturating_sub(1) as i64)
        }
    }

    fn index(&self) -> usize {
        self.target.rem_euclid(self.count.max(1) as i64) as usize
    }

    fn scroll_to(&mut self, item: i64, ms: u32) {
        let now = Instant::now();
        self.from = self.at(now);
        self.target = self.clamp(item);
        self.start = now;
        self.duration = ms;
        self.drag = None;
    }

    fn sync(&mut self, column: &Column) {
        if self.count != column.count || self.looping != column.looping || self.index() != column.selected {
            self.count = column.count;
            self.looping = column.looping;
            self.target = column.selected as i64;
            self.from = self.target as f32;
            self.duration = 0;
            self.drag = None;
        }
    }
}

/// The open flyout of one picker.
pub(crate) struct PickerFlyout {
    open: bool,
    opened_at: Instant,
    closed_at: Option<Instant>,
    anchor: Bounds<Pixels>,
    /// The field's button.
    pub button: FocusHandle,
    accept: FocusHandle,
    dismiss: FocusHandle,
    wheels: Vec<Wheel>,
}

pub(crate) fn state(owner: &ElementId, window: &mut Window, cx: &mut App) -> Entity<PickerFlyout> {
    let key = ElementId::NamedChild(Arc::new(owner.clone()), "winui-picker-flyout".into());
    window.use_keyed_state(key, cx, |_, cx| PickerFlyout {
        open: false,
        opened_at: Instant::now(),
        closed_at: None,
        anchor: Bounds::default(),
        button: cx.focus_handle(),
        accept: cx.focus_handle(),
        dismiss: cx.focus_handle(),
        wheels: (0..3).map(|_| Wheel::new(cx.focus_handle())).collect(),
    })
}

/// Opens the flyout with the first wheel focused.
pub(crate) fn open(state: &Entity<PickerFlyout>, window: &mut Window, cx: &mut App) {
    let focus = state.update(cx, |s, cx| {
        s.open = true;
        s.opened_at = Instant::now();
        s.closed_at = None;
        // makes every wheel jump to its column's selection
        s.wheels.iter_mut().for_each(|w| w.count = 0);
        cx.notify();
        s.wheels[0].focus.clone()
    });
    focus.focus(window, cx);
}

fn close(state: &Entity<PickerFlyout>, cx: &mut App) {
    state.update(cx, |s, cx| {
        if s.open {
            s.open = false;
            s.closed_at = Some(Instant::now());
            s.wheels.iter_mut().for_each(|w| {
                w.press += 1;
                w.drag = None;
                w.hovered = false;
            });
            cx.notify();
        }
    });
}

fn close_to_button(state: &Entity<PickerFlyout>, window: &mut Window, cx: &mut App) {
    close(state, cx);
    let button = state.read(cx).button.clone();
    button.focus(window, cx);
}

/// Scrolls wheel `column` by `delta` items, or to the item `to`, and reports the selection.
fn scroll(
    state: &Entity<PickerFlyout>,
    column: usize,
    to: impl FnOnce(i64, usize) -> i64,
    on_select: &Select,
    window: &mut Window,
    cx: &mut App,
) {
    let ms = motion_ms(SCROLL_MS, cx);
    let index = state.update(cx, |s, cx| {
        let wheel = &mut s.wheels[column];
        let item = to(wheel.target, wheel.index());
        wheel.scroll_to(item, ms);
        cx.notify();
        wheel.index()
    });
    on_select(column, index, window, cx);
}

fn brush(cx: &App, key: &'static str) -> Hsla {
    cx.winui().color(key)
}

fn shadow(cx: &App) -> Vec<BoxShadow> {
    let a = if cx.winui().is_dark() { 0.26 } else { 0.14 };
    vec![BoxShadow {
        color: Hsla { h: 0., s: 0., l: 0., a },
        offset: point(px(0.), px(8.)),
        blur_radius: px(16.),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// The flyout over the field, while it's open or closing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn flyout(
    owner: &ElementId,
    state: &Entity<PickerFlyout>,
    columns: Vec<Column>,
    // TimePicker's template gives its accept button the dismiss margin
    accept_margin: [f32; 4],
    on_select: Select,
    on_accept: Accept,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let now = Instant::now();
    let (open, opened_at, closed_at, anchor) = {
        let s = state.read(cx);
        (s.open, s.opened_at, s.closed_at, s.anchor)
    };
    let (open_ms, close_ms) = (motion_ms(OPEN_MS, cx), motion_ms(CLOSE_MS, cx));
    let since = |at: Instant| now.saturating_duration_since(at).as_secs_f32() * 1000.;
    let closing = closed_at.filter(|at| !open && since(*at) < close_ms as f32);
    if !open && closing.is_none() {
        return None;
    }
    if open {
        let deactivated = state.clone();
        on_deactivate(owner, window, cx, move |_, cx| close(&deactivated, cx));
        state.update(cx, |s, _| {
            for (wheel, column) in s.wheels.iter_mut().zip(&columns) {
                wheel.sync(column);
            }
        });
    }

    // DateTimePickerFlyoutHelper::CalculatePlacementPosition: the highlight sits on the field
    let viewport = window.viewport_size();
    let (vw, vh) = (viewport.width.as_f32(), viewport.height.as_f32());
    let width = anchor.size.width.as_f32();
    let height = MAX_HEIGHT.min(vh - 2. * MARGIN);
    let picker = height - 2. * BORDER - ACCEPT_ROW;
    let center = anchor.center().y.as_f32();
    let scale = window.scale_factor();
    let snap = |v: f32| (v * scale).round() / scale;
    let top = snap((center - BORDER - picker / 2.).min(vh - height - MARGIN).max(MARGIN));
    let left = snap(anchor.left().as_f32().min(vw - width - MARGIN).max(MARGIN));

    // PickerFlyoutThemeTransition::CreateStoryboardImpl: a clip growing from the field
    let offset = center - (top + height / 2.);
    let ratio = |closed: f32| {
        let max_offset = height * (1. - closed) / 2.;
        if offset.abs() > max_offset {
            (height * closed / 2. - (height / 2. - offset.abs())) / height * 2. + closed
        } else {
            closed
        }
    };
    let whole = (0.5 + (offset / height).abs()) * 2.;
    let (clip_scale, opacity, animating) = match closing {
        None => {
            let t = if open_ms == 0 {
                1.
            } else {
                (since(opened_at) / open_ms as f32).min(1.)
            };
            let from = ratio(OPEN_RATIO);
            (from + (whole - from) * EASE.apply(t), 1., t < 1.)
        }
        Some(at) => {
            let elapsed = since(at);
            let t = (elapsed / close_ms as f32).min(1.);
            let fade_from = (CLOSE_MS - FADE_MS) as f32 / CLOSE_MS as f32;
            let fade = 1. - ((t - fade_from) / (1. - fade_from)).clamp(0., 1.);
            (whole + (ratio(CLOSE_RATIO) - whole) * EASE.apply(t), fade, true)
        }
    };
    let clip_top = (center - height * clip_scale / 2.).max(top);
    let clip_bottom = (center + height * clip_scale / 2.).min(top + height);

    let moving = state.read(cx).wheels.iter().take(columns.len()).any(|w| w.t(now) < 1.);
    if animating || moving {
        window.request_animation_frame();
    }

    let radius = cx.winui().radius(keys::CONTROL_CORNER_RADIUS);
    let highlight = brush(cx, keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
    let line = brush(cx, keys::DIVIDER_STROKE_COLOR_DEFAULT_BRUSH);
    let band_top = (picker - ITEM) / 2.;
    let [border, ..] = device_border([px(BORDER); 4], window);

    let mut row = div().flex().w_full().h(px(picker));
    let count = columns.len();
    for (i, column) in columns.iter().enumerate() {
        if i > 0 {
            row = row.child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(1.))
                    .h_full()
                    .child(div().absolute().top(px(band_top)).left_0().w_full().h(px(ITEM)).bg(highlight))
                    .child(div().absolute().top_0().left_0().size_full().bg(line)),
            );
        }
        let element = wheel(owner, state, i, count, column, picker, &on_select, window, cx);
        row = row.child(element);
    }

    let accept_focus = state.read(cx).accept.clone();
    let dismiss_focus = state.read(cx).dismiss.clone();
    let accept = flyout_button("winui-picker-accept", "\u{e8fb}", accept_margin, &accept_focus, window, cx).on_click({
        let state = state.clone();
        let on_accept = on_accept.clone();
        move |_, window, cx| {
            close_to_button(&state, window, cx);
            on_accept(window, cx);
        }
    });
    let dismiss = flyout_button("winui-picker-dismiss", "\u{e711}", [2., 4., 4., 4.], &dismiss_focus, window, cx).on_click({
        let state = state.clone();
        move |_, window, cx| close_to_button(&state, window, cx)
    });
    let buttons = div()
        .relative()
        .flex()
        .w_full()
        .h(px(ACCEPT_ROW))
        .child(div().flex_1().h_full().flex().child(accept))
        .child(div().flex_1().h_full().flex().child(dismiss))
        .child(div().absolute().top_0().left_0().w_full().h(px(1.)).bg(line));

    let keys_state = state.clone();
    let out = state.clone();
    let surface = div()
        .id("winui-picker-surface")
        .absolute()
        .left_0()
        .top(px(top - clip_top))
        .w(px(width))
        .h(px(height))
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(radius)
        .bg(brush(cx, keys::DATE_PICKER_FLYOUT_PRESENTER_BACKGROUND))
        .border(border)
        .border_color(brush(cx, keys::DATE_PICKER_FLYOUT_PRESENTER_BORDER_BRUSH))
        .font_family(cx.winui().font_family.clone())
        .text_size(px(14.))
        .line_height(px(LINE))
        .on_key_down(move |e, window, cx| {
            if key_down(&keys_state, e, count, picker, &on_select, &on_accept, window, cx) {
                cx.stop_propagation();
            }
        })
        .child(row)
        .child(buttons);
    let clip = div()
        .id(ElementId::NamedChild(Arc::new(owner.clone()), "winui-picker-clip".into()))
        .relative()
        .w(px(width))
        .h(px((clip_bottom - clip_top).max(0.)))
        .occlude()
        .overflow_hidden()
        .rounded(radius)
        .opacity(opacity)
        .shadow(shadow(cx))
        .when(open, |this| this.on_mouse_down_out(move |_, _, cx| close(&out, cx)))
        .child(surface);
    let anchored = anchored().position(point(px(left), px(clip_top))).child(clip);
    Some(deferred(anchored).with_priority(POPUP).into_any_element())
}

#[allow(clippy::too_many_arguments)]
fn key_down(
    state: &Entity<PickerFlyout>,
    event: &KeyDownEvent,
    columns: usize,
    picker: f32,
    on_select: &Select,
    on_accept: &Accept,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let (mut order, open) = {
        let s = state.read(cx);
        let order: Vec<FocusHandle> = s.wheels.iter().take(columns).map(|w| w.focus.clone()).collect();
        (order, s.open)
    };
    if !open {
        return false;
    }
    let column = order.iter().position(|f| f.is_focused(window));
    order.extend([state.read(cx).accept.clone(), state.read(cx).dismiss.clone()]);
    let dismissing = state.read(cx).dismiss.is_focused(window);
    let key = event.keystroke.key.as_str();
    let alt = event.keystroke.modifiers.alt;
    // half the viewport, landing on a snap point
    let page = (picker / 2. / ITEM).round() as i64;
    let mut accept = false;
    match key {
        "up" | "down" if alt => accept = true,
        "enter" | "space" if dismissing => close_to_button(state, window, cx),
        "enter" | "space" => accept = true,
        "escape" => close_to_button(state, window, cx),
        "tab" => {
            let back = event.keystroke.modifiers.shift;
            let at = order.iter().position(|f| f.is_focused(window)).unwrap_or(0);
            let next = (at + if back { order.len() - 1 } else { 1 }) % order.len();
            order[next].focus(window, cx);
            state.update(cx, |_, cx| cx.notify());
        }
        "left" | "right" => {
            let Some(at) = column else { return false };
            let next = if key == "left" {
                at.checked_sub(1)
            } else {
                Some(at + 1).filter(|n| *n < columns)
            };
            let Some(next) = next else { return false };
            order[next].focus(window, cx);
            state.update(cx, |_, cx| cx.notify());
        }
        "up" | "down" | "pageup" | "pagedown" | "home" | "end" => {
            let Some(at) = column else { return false };
            let count = state.read(cx).wheels[at].count as i64;
            let to = |target: i64, index: usize| match key {
                "up" => target - 1,
                "down" => target + 1,
                "pageup" => target - page,
                "pagedown" => target + page,
                "home" => target - index as i64,
                _ => target + count - 1 - index as i64,
            };
            scroll(state, at, to, on_select, window, cx);
        }
        _ => return false,
    }
    if accept {
        close_to_button(state, window, cx);
        on_accept(window, cx);
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn wheel(
    owner: &ElementId,
    state: &Entity<PickerFlyout>,
    index: usize,
    columns: usize,
    column: &Column,
    picker: f32,
    on_select: &Select,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let now = Instant::now();
    let (pos, hovered, focus) = {
        let w = &state.read(cx).wheels[index];
        (w.at(now), w.hovered, w.focus.clone())
    };
    let radius = cx.winui().radius(keys::CONTROL_CORNER_RADIUS);
    let center = (picker - ITEM) / 2.;
    let id = |part: &str| ElementId::NamedChild(Arc::new(owner.clone()), format!("winui-wheel-{index}-{part}").into());

    // only the rows in view
    let (mut first, mut last) = ((pos - center / ITEM).floor() as i64, (pos + (picker - center) / ITEM).ceil() as i64);
    if !column.looping {
        first = first.max(0);
        last = last.min(column.count as i64 - 1);
    }
    let text = |item: i64| (column.label)(item.rem_euclid(column.count.max(1) as i64) as usize);
    // LoopingSelectorItem: ContentPresenter Margin 2,0 and the presenter's item padding
    let content = |label: SharedString| {
        div()
            .flex()
            .items_center()
            .size_full()
            .pt(px(3.))
            .pb(px(6.))
            .whitespace_nowrap()
            .overflow_hidden()
            .map(|this| {
                if column.month {
                    this.pl(px(11.)).pr(px(2.))
                } else {
                    this.px(px(2.)).justify_center()
                }
            })
            .child(label)
    };
    let (normal, pressed) = (
        brush(cx, keys::LOOPING_SELECTOR_ITEM_FOREGROUND),
        brush(cx, keys::LOOPING_SELECTOR_ITEM_FOREGROUND_PRESSED),
    );
    let (over, down) = (
        brush(cx, keys::LOOPING_SELECTOR_ITEM_BACKGROUND_POINTER_OVER),
        brush(cx, keys::LOOPING_SELECTOR_ITEM_BACKGROUND_PRESSED),
    );
    let items = (first..=last).map(|item| {
        // LoopingSelectorItemMargin 4,2
        div()
            .absolute()
            .left_0()
            .w_full()
            .top(px(center + (item as f32 - pos) * ITEM))
            .h(px(ITEM))
            .px(px(4.))
            .py(px(2.))
            .child(
                div()
                    .id(("item", (item + (1 << 30)) as usize))
                    .size_full()
                    .rounded(radius)
                    .text_color(normal)
                    .hover(|s| s.bg(over))
                    .active(|s| s.bg(down).text_color(pressed))
                    .child(content(text(item))),
            )
    });

    // MonochromaticOverlayPresenter: the same rows again, clipped to the band
    let band = {
        let near = pos.floor() as i64;
        let rows = (near - 1..=near + 2)
            .filter(|i| column.looping || (0..column.count as i64).contains(i))
            .map(|item| {
                div()
                    .absolute()
                    .left_0()
                    .w_full()
                    .top(px((item as f32 - pos) * ITEM))
                    .h(px(ITEM))
                    .px(px(4.))
                    .py(px(2.))
                    .child(content(text(item)))
            });
        // HighlightRect: Margin 4,2 across all the columns
        let (l, r) = (if index == 0 { 4. } else { 0. }, if index + 1 == columns { 4. } else { 0. });
        let fill = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(l))
            .right(px(r))
            .bg(brush(cx, keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH))
            .when(index == 0, |this| this.rounded_l(radius))
            .when(index + 1 == columns, |this| this.rounded_r(radius));
        div()
            .absolute()
            .top(px(center))
            .left_0()
            .w_full()
            .h(px(ITEM))
            .overflow_hidden()
            .text_color(brush(cx, keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY_BRUSH))
            .child(fill)
            .children(rows)
    };

    let buttons = hovered
        .then(|| [(true, "\u{eddb}"), (false, "\u{eddc}")].map(|(up, glyph)| arrow(&id(glyph), state, index, up, glyph, on_select, cx)));

    let hover = state.clone();
    let press = state.clone();
    let wheel = state.clone();
    let wheel_select = on_select.clone();
    // always listening: a press and release can both arrive before the next frame
    let watch = drag_watch(state, index, picker, on_select);
    let ring = (focus.is_focused(window) && window.last_input_was_keyboard()).then(|| focus_rect([px(0.); 4], radius, cx));
    let body = div()
        .id(id("body"))
        .track_focus(&focus)
        .relative()
        .size_full()
        .overflow_hidden()
        .on_hover(move |hovered, window, cx| {
            let hovered = *hovered && !window.last_input_was_touch();
            hover.update(cx, |s, cx| {
                s.wheels[index].hovered = hovered;
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
            let focus = press.update(cx, |s, cx| {
                let wheel = &mut s.wheels[index];
                let at = wheel.at(Instant::now());
                wheel.drag = Some(Drag {
                    start_y: e.position.y,
                    start: at,
                    moved: false,
                });
                wheel.pos = at;
                cx.notify();
                wheel.focus.clone()
            });
            focus.focus(window, cx);
            window.prevent_default();
        })
        .on_scroll(move |e: &ScrollEvent, window, cx| {
            cx.stop_propagation();
            // a notch moves one item whatever the system's line count; touchpads add up to an item
            let steps = match e.delta {
                ScrollDelta::Pixels(delta) => wheel.update(cx, |s, _| {
                    let w = &mut s.wheels[index];
                    w.scrolled += delta.y.as_f32();
                    let steps = (w.scrolled / ITEM).trunc();
                    w.scrolled -= steps * ITEM;
                    -steps as i64
                }),
                // lines, and the pages of gpui-fast
                notch => {
                    let y = notch.pixel_delta(px(1.)).y.as_f32();
                    -(y.signum() as i64) * i64::from(y != 0.)
                }
            };
            if steps != 0 {
                scroll(&wheel, index, |target, _| target + steps, &wheel_select, window, cx);
            }
        })
        .children(items)
        .child(band)
        .children(buttons.into_iter().flatten())
        .children(ring)
        .child(watch);
    let mut cell = div().h_full().min_w_0().flex_basis(px(0.)).child(body);
    cell.style().flex_grow = Some(column.weight);
    cell
}

/// Follows a drag on a wheel anywhere in the window.
fn drag_watch(state: &Entity<PickerFlyout>, index: usize, picker: f32, on_select: &Select) -> impl IntoElement + use<> {
    let state = state.clone();
    let on_select = on_select.clone();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let moving = state.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                moving.update(cx, |s, cx| {
                    let wheel = &mut s.wheels[index];
                    let Some(drag) = wheel.drag.as_mut() else {
                        return;
                    };
                    let dy = (e.position.y - drag.start_y).as_f32();
                    if drag.moved || dy.abs() > DRAG_THRESHOLD {
                        drag.moved = true;
                        let mut pos = drag.start - dy / ITEM;
                        if !wheel.looping {
                            pos = pos.clamp(0., wheel.count.saturating_sub(1) as f32);
                        }
                        wheel.pos = pos;
                        cx.notify();
                    }
                });
            });
            let up = state.clone();
            window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                let ms = motion_ms(SCROLL_MS, cx);
                let selected = up.update(cx, |s, cx| {
                    let wheel = &mut s.wheels[index];
                    let drag = wheel.drag.as_ref()?;
                    let now = Instant::now();
                    let item = if drag.moved {
                        wheel.pos.round() as i64
                    } else {
                        // a click brings the item under the pointer to the middle
                        let y = (e.position.y - bounds.top()).as_f32() - (picker - ITEM) / 2.;
                        (wheel.at(now) + y / ITEM).floor() as i64
                    };
                    let in_range = wheel.looping || (0..wheel.count as i64).contains(&item);
                    let item = if in_range || drag.moved { item } else { wheel.target };
                    wheel.scroll_to(item, ms);
                    cx.notify();
                    Some(wheel.index())
                });
                if let Some(selected) = selected {
                    on_select(index, selected, window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// LoopingSelector's up or down RepeatButton, shown while the pointer is over the wheel.
fn arrow(
    id: &ElementId,
    state: &Entity<PickerFlyout>,
    column: usize,
    up: bool,
    glyph: &'static str,
    on_select: &Select,
    cx: &App,
) -> AnyElement {
    let t = cx.winui();
    let font = t.symbol_font();
    let fg = brush(cx, keys::LOOPING_SELECTOR_UP_DOWN_BUTTON_FOREGROUND);
    let over = brush(cx, keys::LOOPING_SELECTOR_UP_DOWN_BUTTON_FOREGROUND_POINTER_OVER);
    let pressed = brush(cx, keys::LOOPING_SELECTOR_UP_DOWN_BUTTON_FOREGROUND_PRESSED);
    let background = brush(cx, keys::LOOPING_SELECTOR_UP_DOWN_BUTTON_BACKGROUND);
    let state_down = state.clone();
    let release = state.clone();
    let release_out = state.clone();
    let on_select = on_select.clone();
    let step = if up { -1 } else { 1 };
    let held = move |state: &Entity<PickerFlyout>, cx: &mut App| {
        state.update(cx, |s, cx| {
            s.wheels[column].press += 1;
            cx.notify();
        });
    };
    // the template scales the glyph to 0.875 while pressed
    let group: SharedString = format!("{id}").into();
    let glyph = div()
        .id("glyph")
        .font_family(font)
        .text_size(px(8.))
        .line_height(px(8.))
        .group_active(group.clone(), |s| s.text_size(px(7.)).line_height(px(7.)))
        .child(glyph);
    let button = div()
        .id(id.clone())
        .group(group)
        .absolute()
        .left_0()
        .w_full()
        // LoopingSelectorUpDownButtonHeight
        .h(px(34.))
        .flex()
        .items_center()
        .justify_center()
        .bg(background)
        .text_color(fg)
        .hover(|s| s.text_color(over))
        .active(|s| s.text_color(pressed))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.prevent_default();
            scroll(&state_down, column, |target, _| target + step, &on_select, window, cx);
            let press = state_down.update(cx, |s, _| {
                s.wheels[column].press += 1;
                s.wheels[column].press
            });
            let state = state_down.clone();
            let on_select = on_select.clone();
            window
                .spawn(cx, async move |cx| {
                    let mut wait = REPEAT_DELAY;
                    loop {
                        cx.background_executor().timer(wait).await;
                        wait = REPEAT_INTERVAL;
                        let go = cx.update(|window, cx| {
                            let go = state.read(cx).wheels[column].press == press;
                            if go {
                                scroll(&state, column, |target, _| target + step, &on_select, window, cx);
                            }
                            go
                        });
                        if !matches!(go, Ok(true)) {
                            break;
                        }
                    }
                })
                .detach();
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| held(&release, cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| held(&release_out, cx))
        .child(glyph);
    if up { button.top_0() } else { button.bottom_0() }.into_any_element()
}

/// The accept or dismiss button (`DateTimePickerFlyoutButtonStyle`).
fn flyout_button(
    id: &'static str,
    glyph: &'static str,
    [l, t, r, b]: [f32; 4],
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<Div> {
    let radius = cx.winui().radius(keys::CONTROL_CORNER_RADIUS);
    let over = brush(cx, keys::DATE_TIME_PICKER_FLYOUT_BUTTON_BACKGROUND_POINTER_OVER);
    let down = brush(cx, keys::DATE_TIME_PICKER_FLYOUT_BUTTON_BACKGROUND_PRESSED);
    let over_fg = brush(cx, keys::DATE_TIME_PICKER_FLYOUT_BUTTON_FOREGROUND_POINTER_OVER);
    let down_fg = brush(cx, keys::DATE_TIME_PICKER_FLYOUT_BUTTON_FOREGROUND_PRESSED);
    let ring = (focus.is_focused(window) && window.last_input_was_keyboard()).then(|| focus_rect([px(0.); 4], radius, cx));
    div()
        .id(id)
        .track_focus(focus)
        .relative()
        .flex_1()
        .ml(px(l))
        .mt(px(t))
        .mr(px(r))
        .mb(px(b))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .text_color(brush(cx, keys::TEXT_FILL_COLOR_PRIMARY))
        .font_family(cx.winui().symbol_font())
        .text_size(px(16.))
        .line_height(px(16.))
        .hover(move |s| s.bg(over).text_color(over_fg))
        .active(move |s| s.bg(down).text_color(down_fg))
        .child(glyph)
        .children(ring)
}

/// The resources that differ between the two pickers' fields.
pub(crate) struct FieldKeys {
    pub header: &'static str,
    pub header_disabled: &'static str,
    pub spacer: &'static str,
    pub spacer_disabled: &'static str,
    /// Foreground: normal, pointer over, pressed, disabled, nothing chosen.
    pub foreground: [&'static str; 5],
}

/// One text of the field.
pub(crate) struct FieldText {
    pub weight: f32,
    pub month: bool,
    pub text: SharedString,
}

/// What a picker hands [`field`] to draw.
pub(crate) struct Field {
    pub id: ElementId,
    pub keys: FieldKeys,
    pub header: Option<SharedString>,
    pub texts: Vec<FieldText>,
    pub has_value: bool,
    pub disabled: bool,
    pub min_width: f32,
    pub style: StyleRefinement,
}

/// The header and segmented button. `popup` is the flyout, when it shows.
pub(crate) fn field(
    field: Field,
    state: &Entity<PickerFlyout>,
    on_open: Accept,
    popup: Option<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Field {
        id,
        keys: k,
        header,
        texts,
        has_value,
        disabled,
        min_width,
        style,
    } = field;
    let visual = VisualState::of(&id, window, cx);
    let (hovered, pressed) = {
        let v = visual.read(cx);
        (v.is_hovered(), v.is_held())
    };
    let button = state.read(cx).button.clone();
    let t = cx.winui();
    // {Date,Time}PickerThemeMaxWidth
    let max_width = px(456.);
    let (background, border_brush, foreground) = if disabled {
        (
            keys::DATE_PICKER_BUTTON_BACKGROUND_DISABLED,
            keys::DATE_PICKER_BUTTON_BORDER_BRUSH_DISABLED,
            k.foreground[3],
        )
    } else if pressed {
        (
            keys::DATE_PICKER_BUTTON_BACKGROUND_PRESSED,
            keys::DATE_PICKER_BUTTON_BORDER_BRUSH_PRESSED,
            k.foreground[2],
        )
    } else if hovered {
        (
            keys::DATE_PICKER_BUTTON_BACKGROUND_POINTER_OVER,
            keys::DATE_PICKER_BUTTON_BORDER_BRUSH_POINTER_OVER,
            k.foreground[1],
        )
    } else {
        let fg = if has_value { k.foreground[0] } else { k.foreground[4] };
        (keys::DATE_PICKER_BUTTON_BACKGROUND, keys::DATE_PICKER_BUTTON_BORDER_BRUSH, fg)
    };
    let widths = device_border(t.edges(keys::DATE_PICKER_BORDER_THEME_THICKNESS), window);
    let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
    let chrome = Chrome {
        fill: t.color(background),
        stroke: t.stroke(border_brush),
        widths,
        radius,
        inner_fill: false,
    };
    let spacer = t.color(if disabled { k.spacer_disabled } else { k.spacer });
    let header_color = t.color(if disabled { k.header_disabled } else { k.header });
    let font = t.font_family.clone();

    let mut row = div().relative().flex().w_full();
    for (i, column) in texts.into_iter().enumerate() {
        if i > 0 {
            row = row.child(div().flex_none().w(px(1.)).bg(spacer));
        }
        // {Date,Time}PickerHostPadding 0,3,0,6; the month adds 9 and its Margin of 1
        let text = div()
            .pt(px(3.))
            .pb(px(6.))
            .whitespace_nowrap()
            .overflow_hidden()
            .map(|this| {
                if column.month {
                    this.pl(px(10.))
                } else {
                    this.flex().justify_center()
                }
            })
            .child(column.text);
        let mut cell = div().min_w_0().flex_basis(px(0.)).child(text);
        cell.style().flex_grow = Some(column.weight);
        row = row.child(cell);
    }

    let open = on_open.clone();
    let [bl, bt, br, bb] = widths;
    let ring = (button.is_focused(window) && window.last_input_was_keyboard()).then(|| focus_rect([px(3.); 4], radius + px(3.), cx));
    let base = base::Button::new(ElementId::NamedChild(Arc::new(id.clone()), "winui-picker-button".into()))
        .disabled(disabled)
        .track_focus(&button)
        .when_some(header.clone(), |b, header| b.accessibility_label(header))
        .on_click(move |_, window, cx| open(window, cx))
        .relative()
        .flex()
        .w_full()
        .pl(bl)
        .pt(bt)
        .pr(br)
        .pb(bb)
        .rounded(radius)
        .text_color(cx.winui().color(foreground))
        .font_family(font.clone())
        .text_size(px(14.))
        .line_height(px(LINE))
        .children(chrome.layers())
        .child(row)
        .children(ring);
    let measure = {
        let state = state.clone();
        canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                if state.read(cx).anchor != bounds {
                    state.update(cx, |s, cx| {
                        s.anchor = bounds;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    };
    // Alt+Up and Alt+Down open the flyout
    let holder = div()
        .relative()
        .min_w(px(min_width))
        .max_w(max_width)
        .on_key_down(move |e, window, cx| {
            if !disabled && e.keystroke.modifiers.alt && matches!(e.keystroke.key.as_str(), "up" | "down") {
                on_open(window, cx);
                cx.stop_propagation();
            }
        })
        .child(if disabled {
            base.into_any_element()
        } else {
            track_pointer(base, &visual).into_any_element()
        })
        .child(measure);
    let header = header.map(|header| {
        div()
            .mb(px(4.))
            .max_w(max_width)
            .text_color(header_color)
            .font_family(font)
            .text_size(px(14.))
            .line_height(px(LINE))
            .child(header)
    });
    let mut root = div()
        .flex()
        .flex_col()
        .flex_none()
        .self_start()
        .children(header)
        .child(holder)
        .children(popup);
    gpui_kit::Refineable::refine(root.style(), &style);
    root.into_any_element()
}
