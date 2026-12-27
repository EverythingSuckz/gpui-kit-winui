use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, Entity, Hitbox, HitboxBehavior, InteractiveElement as _,
    IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Refineable as _, RenderOnce,
    ScrollEvent, ScrollHandle, ScrollSource, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, Point, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::touch::{Pan, PanStep, stop_fling};
use crate::visual::{Ease, ScalarTrack, motion_ms};
use crate::zoom::div;

// measured from WinUI Gallery (DirectManipulation): a wheel notch of 3 lines
// scrolls 15% of the viewport, easing out over 220ms
const VIEWPORT_PER_LINE: f32 = 0.05;
const WHEEL_MS: u32 = 220;
const WHEEL_EASE: Ease = Ease::Bezier([0.1, 0.3, 0.5, 0.9]);
// WinUI animates on the compositor; gpui shows the first step a frame later
const HEAD_START: Duration = Duration::from_millis(10);

// ScrollBar_themeresources: the conscious scrollbar
const BAR: f32 = 12.; // ScrollBarSize
const THUMB_INSET: f32 = 3.; // half the transparent ScrollBarThumbStrokeThickness
const THUMB_THIN: f32 = 8.; // ScrollBarVerticalThumbMinWidth
const THUMB_MIN_LENGTH: f32 = 30.; // ScrollBarVerticalThumbMinHeight
const EXPAND_DELAY: Duration = Duration::from_millis(400); // ScrollBarExpandBeginTime
const CONTRACT_DELAY: Duration = Duration::from_millis(500); // ScrollBarContractBeginTime
const RESIZE_MS: u32 = 167; // ScrollBarExpandDuration / ScrollBarContractDuration
const RESIZE_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
const FADE_MS: u32 = 83; // ScrollBarOpacityChangeDuration
const INDICATOR_LINGER: Duration = Duration::from_secs(2); // ScrollBarContractDelay
const ARROW_UP: &str = "\u{eddb}";
const ARROW_DOWN: &str = "\u{eddc}";
const ARROW_LEFT: &str = "\u{edd9}";
const ARROW_RIGHT: &str = "\u{edda}";
const LINE: f32 = 16.;

/// A vertically scrolling container with WinUI's wheel glide and overlay scrollbar.
/// Precise (touchpad) scrolling passes straight through.
#[derive(IntoElement)]
pub struct ScrollViewer {
    id: ElementId,
    style: StyleRefinement,
    children: Vec<AnyElement>,
    keep_end: bool,
    horizontal: bool,
    vertical: bool,
    h_bar: ScrollBarVisibility,
    v_bar: ScrollBarVisibility,
    handle: Option<ScrollHandle>,
}

/// `ScrollBarVisibility`. `Disabled` turns scrolling off along that axis;
/// `Hidden` scrolls without a bar; `Visible` keeps the bar even when the
/// content fits.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ScrollBarVisibility {
    #[default]
    Auto,
    Visible,
    Hidden,
    Disabled,
}

impl ScrollViewer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            children: Vec::new(),
            keep_end: false,
            horizontal: false,
            vertical: true,
            h_bar: ScrollBarVisibility::Auto,
            v_bar: ScrollBarVisibility::Auto,
            handle: None,
        }
    }

    /// Follows the end as the content grows, while the view is at the end
    /// (`ItemsUpdatingScrollMode.KeepLastItemInView`).
    pub fn keep_last_in_view(mut self, keep: bool) -> Self {
        self.keep_end = keep;
        self
    }

    /// `HorizontalScrollMode="Enabled"`: wide content also scrolls sideways
    /// (shift+wheel, touchpad, the horizontal bar).
    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// `VerticalScrollMode` (on by default).
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    /// `HorizontalScrollBarVisibility`, for a viewer that scrolls sideways.
    pub fn horizontal_bar(mut self, visibility: ScrollBarVisibility) -> Self {
        self.h_bar = visibility;
        self
    }

    /// `VerticalScrollBarVisibility`.
    pub fn vertical_bar(mut self, visibility: ScrollBarVisibility) -> Self {
        self.v_bar = visibility;
        self
    }

    /// Scrolls through the caller's handle, whose items are this viewer's
    /// children (`ScrollIntoView`, saving and restoring the position).
    pub fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

impl Styled for ScrollViewer {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ScrollViewer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

#[derive(Default)]
struct Glide {
    from: f32,
    to: f32,
    start: Option<Instant>,
    duration: Duration,
}

impl Glide {
    fn value(&self, now: Instant) -> Option<f32> {
        let start = self.start?;
        let t = if self.duration.is_zero() {
            1.
        } else {
            (now.saturating_duration_since(start).as_secs_f32() / self.duration.as_secs_f32()).min(1.)
        };
        Some(self.from + (self.to - self.from) * WHEEL_EASE.apply(t))
    }
}

struct ScrollState {
    handle: ScrollHandle,
    glide: Glide,
    // sideways wheel scrolling
    glide_x: Glide,
    /// The scrollbar shows until then (pointer movement or scrolling extends it).
    active_until: Option<Instant>,
    bar_hovered: Option<Instant>,
    bar_left: Option<Instant>,
    expanded: bool,
    /// (vertical, pointer at the press, offset at the press)
    drag: Option<(bool, Pixels, f32)>,
    thumb: Option<ScalarTrack>,
    chrome: Option<ScalarTrack>,
    indicator: Option<ScalarTrack>,
    wake_at: Option<Instant>,
    last_max: f32,
    /// The corner both bars leave free, when both show.
    corner: f32,
    pan: Pan,
    // the offset before gpui's own scrolling of this event
    before: Option<Point<Pixels>>,
}

impl ScrollState {
    fn glide_by(&mut self, delta: f32, duration: Duration, now: Instant) {
        let max = self.handle.max_offset().y.as_f32();
        let current = self.glide.value(now).unwrap_or(self.handle.offset().y.as_f32());
        let base = if self.glide.start.is_some() { self.glide.to } else { current };
        let to = (base + delta).clamp(-max, 0.);
        self.glide = Glide { from: current, to, start: now.checked_sub(HEAD_START), duration };
        self.touch(now);
    }

    fn glide_x_by(&mut self, delta: f32, duration: Duration, now: Instant) {
        let max = self.handle.max_offset().x.as_f32();
        let current = self.glide_x.value(now).unwrap_or(self.handle.offset().x.as_f32());
        let base = if self.glide_x.start.is_some() { self.glide_x.to } else { current };
        let to = (base + delta).clamp(-max, 0.);
        self.glide_x = Glide { from: current, to, start: now.checked_sub(HEAD_START), duration };
        self.touch(now);
    }

    fn touch(&mut self, now: Instant) {
        self.active_until = Some(now + INDICATOR_LINGER);
    }
}

fn retarget(track: &mut Option<ScalarTrack>, to: f32, ms: u32, ease: Ease, now: Instant) -> f32 {
    match track {
        Some(t) if t.to == to => {}
        Some(t) => *t = ScalarTrack { from: t.value(now), to, start: now, duration: Duration::from_millis(ms as u64), ease },
        None => *track = Some(ScalarTrack { from: to, to, start: now, duration: Duration::ZERO, ease }),
    }
    track.as_ref().map_or(to, |t| t.value(now))
}

fn split_style(style: &mut StyleRefinement) -> StyleRefinement {
    StyleRefinement {
        position: style.position.take(),
        inset: std::mem::take(&mut style.inset),
        size: std::mem::take(&mut style.size),
        min_size: std::mem::take(&mut style.min_size),
        max_size: std::mem::take(&mut style.max_size),
        aspect_ratio: style.aspect_ratio.take(),
        margin: std::mem::take(&mut style.margin),
        align_self: style.align_self.take(),
        flex_basis: style.flex_basis.take(),
        flex_grow: style.flex_grow.take(),
        flex_shrink: style.flex_shrink.take(),
        ..Default::default()
    }
}

impl RenderOnce for ScrollViewer {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state: Entity<ScrollState> = window.use_keyed_state(self.id.clone(), cx, |_, _| ScrollState {
            handle: ScrollHandle::new(),
            glide: Glide::default(),
            glide_x: Glide::default(),
            active_until: None,
            bar_hovered: None,
            bar_left: None,
            expanded: false,
            drag: None,
            thumb: None,
            chrome: None,
            indicator: None,
            wake_at: None,
            last_max: 0.,
            corner: 0.,
            pan: Pan::Free,
            before: None,
        });
        if let Some(handle) = self.handle.take() {
            state.update(cx, |s, _| s.handle = handle);
        }
        let handle = state.read(cx).handle.clone();
        let now = Instant::now();
        let mut animating = false;

        if let Some(y) = state.read(cx).glide.value(now) {
            handle.set_offset(point(handle.offset().x, px(y)));
            if y == state.read(cx).glide.to {
                state.update(cx, |s, _| s.glide.start = None);
            } else {
                animating = true;
            }
        }
        if let Some(x) = state.read(cx).glide_x.value(now) {
            handle.set_offset(point(px(x), handle.offset().y));
            if x == state.read(cx).glide_x.to {
                state.update(cx, |s, _| s.glide_x.start = None);
            } else {
                animating = true;
            }
        }

        let wheel_ms = Duration::from_millis(motion_ms(WHEEL_MS, cx) as u64);
        let resize_ms = motion_ms(RESIZE_MS, cx);
        let fade_ms = motion_ms(FADE_MS, cx);

        let mut wake: Option<Instant> = None;
        let (thumb_w, chrome, indicator) = state.update(cx, |s, _| {
            let mut expanded = s.expanded;
            if s.drag.is_some() {
                expanded = true;
            } else if let Some(since) = s.bar_hovered {
                if now >= since + EXPAND_DELAY {
                    expanded = true;
                } else if !expanded {
                    wake = Some(since + EXPAND_DELAY);
                }
            } else if expanded {
                match s.bar_left {
                    Some(left) if now < left + CONTRACT_DELAY => wake = Some(left + CONTRACT_DELAY),
                    _ => expanded = false,
                }
            }
            s.expanded = expanded;
            let active = s.active_until.is_some_and(|t| now < t);
            if let Some(t) = s.active_until.filter(|_| active && !expanded) {
                wake = Some(wake.map_or(t, |w| w.min(t)));
            }
            let visible = active || expanded || s.bar_hovered.is_some();
            let thumb_w = retarget(&mut s.thumb, if expanded { BAR } else { THUMB_THIN }, resize_ms, RESIZE_EASE, now);
            let chrome = retarget(&mut s.chrome, if expanded { 1. } else { 0. }, fade_ms, Ease::Linear, now);
            let indicator = retarget(&mut s.indicator, if visible { 1. } else { 0. }, fade_ms, Ease::Linear, now);
            (thumb_w, chrome, indicator)
        });
        {
            let s = state.read(cx);
            animating |= [&s.thumb, &s.chrome, &s.indicator].iter().any(|t| t.as_ref().is_some_and(|t| !t.done(now)));
        }
        if animating {
            window.request_animation_frame();
        }
        if let Some(at) = wake {
            let pending = state.read(cx).wake_at.is_some_and(|w| w <= at && w > now);
            if !pending {
                state.update(cx, |s, _| s.wake_at = Some(at));
                let entity = window.current_view();
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor().timer(at.saturating_duration_since(Instant::now())).await;
                        cx.update(|_, cx| cx.notify(entity)).ok();
                    })
                    .detach();
            }
        }

        // hitbox before the content, listeners after, so inner controls see the wheel first in capture
        let wheel_vertical = self.vertical && self.v_bar != ScrollBarVisibility::Disabled;
        let wheel_horizontal = self.horizontal && self.h_bar != ScrollBarVisibility::Disabled;
        let slot: Rc<RefCell<Option<Hitbox>>> = Rc::default();
        let wheel_hitbox = {
            let slot = slot.clone();
            let state = state.clone();
            canvas(
                move |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_: Bounds<Pixels>, hitbox, window, _| {
                    scroll_by_pixels(state, hitbox.clone(), (wheel_horizontal, wheel_vertical), window);
                    *slot.borrow_mut() = Some(hitbox);
                },
            )
            .absolute()
            .inset_0()
        };
        let wheel = {
            let state = state.clone();
            canvas(
                |_, _, _| (),
                move |_: Bounds<Pixels>, _: (), window, _| {
                    let Some(hitbox) = slot.borrow_mut().take() else { return };
                    let scroll_state = state.clone();
                    let wheel_hitbox = hitbox.clone();
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        if event.delta.precise() {
                            scroll_state.update(cx, |s, _| {
                                s.pan.renew(event);
                                s.before = Some(s.handle.offset());
                            });
                            return;
                        }
                        if !wheel_hitbox.is_hovered(window) {
                            return;
                        }
                        // shift+wheel and a tilting wheel scroll sideways: gpui reports shift+wheel on Windows
                        // as a sideways delta already, a browser may not
                        let d = event.delta.pixel_delta(px(1.));
                        let sideways = d.x.as_f32() != 0. || event.modifiers.shift;
                        if wheel_horizontal && sideways {
                            let lines = if d.x.as_f32() != 0. { d.x } else { d.y }.as_f32();
                            let s = scroll_state.read(cx);
                            let max = s.handle.max_offset().x.as_f32();
                            let at = if s.glide_x.start.is_some() { s.glide_x.to } else { s.handle.offset().x.as_f32() };
                            if lines == 0. || max <= 0. {
                                return;
                            }
                            if (lines > 0. && at >= 0.) || (lines < 0. && at <= -max) {
                                cx.stop_propagation();
                                return;
                            }
                            scroll_state.update(cx, |s, _| {
                                let viewport = s.handle.bounds().size.width.as_f32();
                                s.glide_x_by(lines * VIEWPORT_PER_LINE * viewport, wheel_ms, Instant::now());
                            });
                            cx.stop_propagation();
                            window.refresh();
                            return;
                        }
                        if !wheel_vertical {
                            return;
                        }
                        let now = Instant::now();
                        let lines = event.delta.pixel_delta(px(1.)).y.as_f32();
                        if lines == 0. {
                            return;
                        }
                        // with nothing to scroll the wheel goes on to the parent; at an end WinUI keeps it
                        let s = scroll_state.read(cx);
                        let max = s.handle.max_offset().y.as_f32();
                        let at = if s.glide.start.is_some() { s.glide.to } else { s.handle.offset().y.as_f32() };
                        if max <= 0. {
                            return;
                        }
                        if (lines > 0. && at >= 0.) || (lines < 0. && at <= -max) {
                            cx.stop_propagation();
                            return;
                        }
                        scroll_state.update(cx, |s, _| {
                            let viewport = s.handle.bounds().size.height.as_f32();
                            s.glide_by(lines * VIEWPORT_PER_LINE * viewport, wheel_ms, now);
                        });
                        cx.stop_propagation();
                        window.refresh();
                    });
                    let move_state = state.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let dragging = move_state.read(cx).drag;
                        if let Some((vertical, start, start_offset)) = dragging {
                            move_state.update(cx, |s, _| {
                                let (track, length) = thumb_geometry(&s.handle, vertical, s.corner);
                                let max = axis(s.handle.max_offset(), vertical).as_f32();
                                let travel = (track - length).max(1.);
                                let d = (axis(event.position, vertical) - start).as_f32();
                                let to = (start_offset - d * max / travel).clamp(-max, 0.);
                                s.glide.start = None;
                                s.handle.set_offset(with_axis(s.handle.offset(), vertical, px(to)));
                                s.touch(Instant::now());
                            });
                            window.refresh();
                        } else if hitbox.is_hovered(window) {
                            let was = move_state.read(cx).active_until.is_some_and(|t| t > Instant::now());
                            move_state.update(cx, |s, _| s.touch(Instant::now()));
                            if !was {
                                window.refresh();
                            }
                        }
                    });
                    let up_state = state.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && up_state.read(cx).drag.is_some() {
                            up_state.update(cx, |s, _| s.drag = None);
                            window.refresh();
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        };

        let theme = cx.winui();
        let fill = theme.color(if chrome > 0.5 { keys::SCROLL_BAR_THUMB_BACKGROUND } else { keys::SCROLL_BAR_PANNING_THUMB_BACKGROUND });
        let track_fill = theme.color(keys::SCROLL_BAR_TRACK_FILL);
        let arrow_fg = theme.color(keys::SCROLL_BAR_BUTTON_ARROW_FOREGROUND);
        let arrow_size = theme.number(keys::SCROLL_BAR_BUTTON_ARROW_ICON_FONT_SIZE);
        let symbols = theme.symbol_font();
        let pill = (thumb_w - 2. * THUMB_INSET).max(0.);

        let h_on = self.horizontal && self.h_bar != ScrollBarVisibility::Disabled;
        let v_on = self.vertical && self.v_bar != ScrollBarVisibility::Disabled;
        let shows = |on: bool, visibility: ScrollBarVisibility, vertical: bool| {
            on && match visibility {
                ScrollBarVisibility::Visible => true,
                ScrollBarVisibility::Auto => axis(handle.max_offset(), vertical).as_f32() > 0.5,
                _ => false,
            }
        };
        let (show_v, show_h) = (shows(v_on, self.v_bar, true), shows(h_on, self.h_bar, false));
        let corner = if show_v && show_h { BAR } else { 0. };
        if state.read(cx).corner != corner {
            state.update(cx, |s, _| s.corner = corner);
        }

        let make_bar = |vertical: bool| {
            let (track, length) = thumb_geometry(&handle, vertical, corner);
            let max = axis(handle.max_offset(), vertical).as_f32();
            let offset = -axis(handle.offset(), vertical).as_f32();
            let thumb_at = BAR + if max > 0. { (track - length) * (offset / max).clamp(0., 1.) } else { 0. };
            let step = move |s: &mut ScrollState, delta: f32| {
                if vertical {
                    s.glide_by(delta, wheel_ms, Instant::now());
                } else {
                    let max = s.handle.max_offset().x.as_f32();
                    let to = (s.handle.offset().x.as_f32() + delta).clamp(-max, 0.);
                    s.handle.set_offset(point(px(to), s.handle.offset().y));
                    s.touch(Instant::now());
                }
            };
            let arrow = |glyph: &'static str, id: &'static str, delta: f32| {
                let state = state.clone();
                div()
                    .id(id)
                    .absolute()
                    .w(px(BAR))
                    .h(px(BAR))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(chrome)
                    .font_family(symbols.clone())
                    .text_size(px(arrow_size))
                    .line_height(px(arrow_size))
                    .text_color(arrow_fg)
                    .child(glyph)
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if window.last_input_was_touch() {
                            return;
                        }
                        cx.stop_propagation();
                        state.update(cx, |s, _| step(s, delta));
                        window.refresh();
                    })
            };
            let hover_state = state.clone();
            let track_state = state.clone();
            let thumb_state = state.clone();
            let (back, forward) = if vertical {
                (arrow(ARROW_UP, "winui-scroll-up", LINE).top_0().left_0(), arrow(ARROW_DOWN, "winui-scroll-down", -LINE).bottom_0().left_0())
            } else {
                (arrow(ARROW_LEFT, "winui-scroll-left", LINE).left_0().top_0(), arrow(ARROW_RIGHT, "winui-scroll-right", -LINE).right_0().top_0())
            };
            let thumb = div()
                .id(if vertical { "winui-scroll-thumb" } else { "winui-scroll-hthumb" })
                .absolute()
                .flex()
                .justify_center()
                .items_center()
                .map(|d| {
                    if vertical {
                        d.top(px(thumb_at)).left_0().w(px(BAR)).h(px(length)).py(px(THUMB_INSET))
                            .child(div().w(px(pill)).h_full().rounded(px(pill / 2.)).bg(fill))
                    } else {
                        d.left(px(thumb_at)).top_0().h(px(BAR)).w(px(length)).px(px(THUMB_INSET))
                            .child(div().h(px(pill)).w_full().rounded(px(pill / 2.)).bg(fill))
                    }
                })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    // under a finger it only shows where the view is, as WinUI's panning indicator
                    if window.last_input_was_touch() {
                        return;
                    }
                    cx.stop_propagation();
                    thumb_state.update(cx, |s, _| {
                        s.glide.start = None;
                        s.drag = Some((vertical, axis(event.position, vertical), axis(s.handle.offset(), vertical).as_f32()));
                    });
                    window.refresh();
                });
            div()
                .id(if vertical { "winui-scroll-bar" } else { "winui-scroll-hbar" })
                .absolute()
                .map(|d| {
                    if vertical {
                        d.top_0().right_0().bottom(px(corner)).w(px(BAR))
                    } else {
                        d.left_0().bottom_0().right(px(corner)).h(px(BAR))
                    }
                })
                .opacity(indicator)
                .on_hover(move |hovered, window, cx| {
                    let now = Instant::now();
                    let hovered = *hovered && !window.last_input_was_touch();
                    hover_state.update(cx, |s, _| {
                        if hovered {
                            s.bar_hovered = Some(now);
                        } else {
                            s.bar_hovered = None;
                            s.bar_left = Some(now);
                        }
                        s.touch(now);
                    });
                    window.refresh();
                })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    if window.last_input_was_touch() {
                        return;
                    }
                    cx.stop_propagation();
                    track_state.update(cx, |s, _| {
                        let bounds = s.handle.bounds();
                        let viewport = if vertical { bounds.size.height } else { bounds.size.width }.as_f32();
                        let start = axis(bounds.origin, vertical);
                        let (track, length) = thumb_geometry(&s.handle, vertical, s.corner);
                        let max = axis(s.handle.max_offset(), vertical).as_f32();
                        let offset = -axis(s.handle.offset(), vertical).as_f32();
                        let thumb_at = BAR + if max > 0. { (track - length) * (offset / max) } else { 0. };
                        let at = (axis(event.position, vertical) - start).as_f32();
                        step(s, if at < thumb_at { viewport } else { -viewport });
                    });
                    window.refresh();
                })
                .child(div().absolute().inset_0().rounded(px(BAR / 2.)).bg(track_fill).opacity(chrome))
                .child(back)
                .child(forward)
                .child(thumb)
        };
        let v_bar = show_v.then(|| make_bar(true));
        let h_bar = show_h.then(|| make_bar(false));

        let follow = self.keep_end.then(|| {
            let state = state.clone();
            let handle = handle.clone();
            canvas(
                move |_, window, cx| {
                    let max = handle.max_offset().y.as_f32();
                    let last = state.read(cx).last_max;
                    if max != last {
                        let at_end = -handle.offset().y.as_f32() >= last - 0.5;
                        state.update(cx, |s, _| s.last_max = max);
                        if at_end && max > last {
                            handle.set_offset(point(handle.offset().x, px(-max)));
                            window.request_animation_frame();
                        }
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        });
        let outer_style = split_style(&mut self.style);
        let content = div().id(self.id).size_full();
        let content = if h_on { content.overflow_x_scroll() } else { content.overflow_x_hidden() };
        let content = if v_on { content.overflow_y_scroll() } else { content.overflow_y_hidden() }.track_scroll(&handle);
        // gpui turns the wheel onto a single-axis viewer's one axis; WinUI scrolls only the axis it was given
        let mut content = if h_on != v_on { content.restrict_scroll_to_axis() } else { content };
        content.style().refine(&self.style);
        let mut outer = div().relative();
        outer.style().refine(&outer_style);
        outer
            .child(wheel_hitbox)
            .child(content.children(self.children))
            .child(wheel)
            .children(follow)
            .children(v_bar)
            .children(h_bar)
    }
}

/// Touch and touchpads, once everything inside the viewer has had the event.
/// gpui scrolls every viewer under the pointer at once; here one keeps it.
fn scroll_by_pixels(state: Entity<ScrollState>, hitbox: Hitbox, (horizontal, vertical): (bool, bool), window: &mut Window) {
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !event.delta.precise() {
            return;
        }
        let over = hitbox.is_hovered(window);
        let taken = state.update(cx, |s, _| {
            // what gpui made of it
            if let Some(before) = s.before.take() {
                s.handle.set_offset(before);
            }
            let (at, max) = (s.handle.offset(), s.handle.max_offset());
            let axis_of = |d: Point<Pixels>| {
                let vertically = d.y.abs() >= d.x.abs();
                (if vertically { vertical } else { horizontal }).then_some(vertically)
            };
            let mut coasting = false;
            let step = if event.source == ScrollSource::Touch {
                // from an end a finger moves whatever is around the viewer
                let step = s.pan.follow(event, over, |d| {
                    axis_of(d).is_some_and(|v| {
                        let (d, at, max) = (axis(d, v).as_f32(), axis(at, v).as_f32(), axis(max, v).as_f32());
                        if d > 0. { at < -0.5 } else { at > 0.5 - max }
                    })
                });
                match step? {
                    PanStep::Coast(d) => {
                        coasting = d != Point::default();
                        d
                    }
                    PanStep::Drag(d) | PanStep::Release(d) => d,
                    PanStep::Cancel => Point::default(),
                }
            } else {
                // at an end WinUI keeps the wheel
                let d = event.delta.pixel_delta(px(1.));
                if !over || !axis_of(d).is_some_and(|v| axis(max, v).as_f32() > 0.5) {
                    return None;
                }
                d
            };
            let to = |on: bool, at: Pixels, by: Pixels, max: Pixels| if on { (at + by).clamp(-max, px(0.)) } else { at };
            s.handle.set_offset(point(to(horizontal, at.x, step.x, max.x), to(vertical, at.y, step.y, max.y)));
            s.glide.start = None;
            s.glide_x.start = None;
            s.touch(Instant::now());
            Some(coasting && s.handle.offset() == at)
        });
        if let Some(ran_out) = taken {
            cx.stop_propagation();
            if ran_out {
                stop_fling(window, cx);
            }
            window.refresh();
        }
    });
}

/// The thumb's track length and its own length, in pixels.
fn thumb_geometry(handle: &ScrollHandle, vertical: bool, corner: f32) -> (f32, f32) {
    let viewport = if vertical { handle.bounds().size.height } else { handle.bounds().size.width }.as_f32();
    let max = axis(handle.max_offset(), vertical).as_f32();
    let track = (viewport - corner - 2. * BAR).max(0.);
    let length = if viewport + max > 0. { track * viewport / (viewport + max) } else { track };
    (track, length.max(THUMB_MIN_LENGTH).min(track))
}

fn axis(p: Point<Pixels>, vertical: bool) -> Pixels {
    if vertical { p.y } else { p.x }
}

fn with_axis(p: Point<Pixels>, vertical: bool, v: Pixels) -> Point<Pixels> {
    if vertical { point(p.x, v) } else { point(v, p.y) }
}
