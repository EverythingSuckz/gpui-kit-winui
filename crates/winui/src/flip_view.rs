use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::{
    AnyElement, App, Axis, Bounds, DispatchPhase, ElementId, FocusHandle, Hitbox, HitboxBehavior, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement, Pixels, Point, Refineable as _, RenderOnce, ScrollEvent, ScrollSource,
    StatefulInteractiveElement as _, StyleRefinement, Styled, TouchPhase, Window, canvas, px, relative,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::touch::{Pan, PanStep, Samples, stop_fling};
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, motion_ms, track_pointer};
use crate::zoom::div;

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

const FLIP_MS: u32 = 300;
const FLIP_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
// FLIP_VIEW_BUTTONS_SHOW_DURATION_MS and FLIP_VIEW_DISTINCT_SCROLL_WHEEL_DELAY_MS
const BUTTONS_SHOW: Duration = Duration::from_millis(3000);
const WHEEL_DELAY: Duration = Duration::from_millis(200);
// the navigation buttons: 16 x 38 (38 x 16 vertical), margin 1, an 8px arrow
const BUTTON_THIN: f32 = 16.;
const BUTTON_LONG: f32 = 38.;
const BUTTON_MARGIN: f32 = 1.;
const PRESSED_SCALE: f32 = 0.875;
// how fast a finger has to lift to flip, in pixels per second
const FLICK: f32 = 300.;

/// A WinUI 3 FlipView: one item at a time, flipped with the navigation
/// buttons that appear on hover, the wheel or the arrow keys.
#[derive(IntoElement)]
pub struct FlipView {
    id: ElementId,
    items: Vec<AnyElement>,
    orientation: Axis,
    on_selection_change: Option<ChangeHandler>,
    selected_index: Option<usize>,
    style: StyleRefinement,
}

impl FlipView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            orientation: Axis::Horizontal,
            on_selection_change: None,
            selected_index: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn items(mut self, items: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.items.extend(items.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// The items panel's orientation: horizontal (the default) or vertical.
    pub fn vertical(mut self) -> Self {
        self.orientation = Axis::Vertical;
        self
    }

    /// `SelectedIndex` set from outside: the view flips there when it changes.
    pub fn selected_index(mut self, index: usize) -> Self {
        self.selected_index = Some(index);
        self
    }

    pub fn on_selection_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(handler));
        self
    }
}

impl Styled for FlipView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct FlipState {
    focus: FocusHandle,
    selected: usize,
    track: Option<ScalarTrack>,
    buttons_until: Option<Instant>,
    on_button: bool,
    wake_at: Option<Instant>,
    last_wheel: Option<(Instant, bool)>,
    /// Where a finger holds the view, in items.
    dragged: Option<f32>,
    pan: Pan,
    samples: Samples,
}

impl FlipState {
    fn position(&self, now: Instant) -> f32 {
        self.dragged.unwrap_or_else(|| self.track.as_ref().map_or(self.selected as f32, |t| t.value(now)))
    }

    /// A finger lets go: on to the neighbour it was flicked at or pulled halfway to, or back.
    fn settle(&mut self, velocity: f32, ms: u32, now: Instant) -> usize {
        let from = self.position(now);
        let moved = from - self.selected as f32;
        let flicked = velocity.abs() > FLICK && velocity * moved > 0.;
        if flicked || moved.abs() > 0.5 {
            self.selected = if moved > 0. { self.selected + 1 } else { self.selected.saturating_sub(1) };
        }
        self.dragged = None;
        self.track = Some(ScalarTrack {
            from,
            to: self.selected as f32,
            start: now,
            duration: Duration::from_millis(ms as u64),
            ease: FLIP_EASE,
        });
        self.selected
    }

    fn flip_to(&mut self, to: usize, ms: u32, now: Instant) {
        // FlipView::OnSelectedIndexChanged animates a move to a neighbour only; longer jumps snap
        let adjacent = self.selected.abs_diff(to) == 1;
        let from = self.position(now);
        self.selected = to;
        self.track = adjacent
            .then(|| ScalarTrack { from, to: to as f32, start: now, duration: Duration::from_millis(ms as u64), ease: FLIP_EASE });
    }
}

fn nav_button(
    id: ElementId,
    glyph: &'static str,
    size: (f32, f32),
    cx: &mut App,
    window: &mut Window,
) -> (gpui_kit::Stateful<crate::zoom::Div>, gpui_kit::Entity<VisualState>) {
    let visual = VisualState::of(&id, window, cx);
    let state = visual.read(cx).common(false);
    let t = cx.winui();
    let (bg, border, fg) = match state {
        CommonState::Pressed => (
            keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BACKGROUND_PRESSED,
            keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BORDER_BRUSH_PRESSED,
            keys::FLIP_VIEW_NEXT_PREVIOUS_ARROW_FOREGROUND_PRESSED,
        ),
        CommonState::PointerOver => (
            keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BACKGROUND_POINTER_OVER,
            keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BORDER_BRUSH_POINTER_OVER,
            keys::FLIP_VIEW_NEXT_PREVIOUS_ARROW_FOREGROUND_POINTER_OVER,
        ),
        _ => (
            keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BACKGROUND,
            keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BORDER_BRUSH,
            keys::FLIP_VIEW_NEXT_PREVIOUS_ARROW_FOREGROUND,
        ),
    };
    let font = t.number(keys::FLIP_VIEW_BUTTON_FONT_SIZE) * if state == CommonState::Pressed { PRESSED_SCALE } else { 1. };
    let button = div()
        .id(id)
        .w(px(size.0))
        .h(px(size.1))
        .m(px(BUTTON_MARGIN))
        .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
        .bg(t.color(bg))
        .border(t.edges(keys::FLIP_VIEW_BUTTON_BORDER_THEME_THICKNESS)[0])
        .border_color(t.color(border))
        .flex()
        .items_center()
        .justify_center()
        .font_family(t.symbol_font())
        .text_size(px(font))
        .text_color(t.color(fg))
        .child(glyph);
    (button, visual)
}

impl RenderOnce for FlipView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let count = self.items.len();
        let vertical = self.orientation == Axis::Vertical;
        let flip_ms = motion_ms(FLIP_MS, cx);
        let t = cx.winui();
        let background = t.color(keys::FLIP_VIEW_BACKGROUND);
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);

        let key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "flip".into());
        let state = window.use_keyed_state(key, cx, |_, cx| FlipState {
            focus: cx.focus_handle(),
            selected: 0,
            track: None,
            buttons_until: None,
            on_button: false,
            wake_at: None,
            last_wheel: None,
            dragged: None,
            pan: Pan::Free,
            samples: Samples::default(),
        });
        if let Some(to) = self.selected_index.filter(|&i| i < count && i != state.read(cx).selected) {
            state.update(cx, |s, _| s.flip_to(to, flip_ms, now));
        }
        if count > 0 && state.read(cx).selected >= count {
            state.update(cx, |s, _| {
                s.selected = count - 1;
                s.track = None;
            });
        }
        let (position, selected, animating, show_buttons, hide_at) = {
            let s = state.read(cx);
            let animating = s.track.as_ref().is_some_and(|t| !t.done(now));
            let until = s.buttons_until.filter(|u| *u > now);
            (s.position(now), s.selected, animating, s.on_button || until.is_some(), until)
        };
        if animating {
            window.request_animation_frame();
        }
        if let Some(at) = hide_at.filter(|_| !state.read(cx).on_button)
            && state.read(cx).wake_at != Some(at)
        {
            state.update(cx, |s, _| s.wake_at = Some(at));
            let entity = window.current_view();
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor().timer(at.saturating_duration_since(Instant::now())).await;
                    cx.update(|_, cx| cx.notify(entity)).ok();
                })
                .detach();
        }

        let on_change = self.on_selection_change.clone();
        let go = {
            let state = state.clone();
            let on_change = on_change.clone();
            Rc::new(move |to: usize, window: &mut Window, cx: &mut App| {
                state.update(cx, |s, _| s.flip_to(to, flip_ms, Instant::now()));
                if let Some(handler) = on_change.as_ref() {
                    handler(&to, window, cx);
                }
                window.refresh();
            })
        };

        let items = self.items.into_iter().enumerate().filter_map(|(i, item)| {
            let offset = i as f32 - position;
            (offset.abs() < 1.).then(|| {
                let slot = div().absolute().size_full().overflow_hidden();
                let slot = if vertical { slot.left_0().top(relative(offset)) } else { slot.top_0().left(relative(offset)) };
                slot.child(item)
            })
        });

        let buttons = show_buttons.then(|| {
            let (prev_glyph, next_glyph, size) =
                if vertical { ("\u{eddb}", "\u{eddc}", (BUTTON_LONG, BUTTON_THIN)) } else { ("\u{edd9}", "\u{edda}", (BUTTON_THIN, BUTTON_LONG)) };
            let mut out = Vec::new();
            let parts = [
                (selected > 0, "previous", prev_glyph, selected.saturating_sub(1)),
                (selected + 1 < count, "next", next_glyph, selected + 1),
            ];
            for (show, name, glyph, to) in parts {
                if !show {
                    continue;
                }
                let id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), name.into());
                let (button, visual) = nav_button(id, glyph, size, cx, window);
                let go = go.clone();
                let hover_state = state.clone();
                let button = button.on_click(move |_, window, cx| go(to, window, cx));
                let button = track_pointer(button, &visual);
                let hold = div()
                    .id(ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), format!("{name}-hold").into()))
                    .on_hover(move |hovered, window, cx| {
                        let hovered = *hovered && !window.last_input_was_touch();
                        hover_state.update(cx, |s, _| {
                            s.on_button = hovered;
                            if !hovered {
                                s.buttons_until = Some(Instant::now() + BUTTONS_SHOW);
                            }
                        });
                        window.refresh();
                    })
                    .child(button);
                let place = div().absolute().flex();
                let place = match (vertical, name) {
                    (false, "previous") => place.left_0().top_0().bottom_0().items_center(),
                    (false, _) => place.right_0().top_0().bottom_0().items_center(),
                    (true, "previous") => place.top_0().left_0().right_0().justify_center(),
                    (true, _) => place.bottom_0().left_0().right_0().justify_center(),
                };
                out.push(place.child(hold));
            }
            out
        });

        // the wheel flips in the capture phase, ahead of the page's ScrollViewer
        let pan = {
            let state = state.clone();
            let on_change = on_change.clone();
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds: Bounds<Pixels>, hitbox, window, _| {
                    let along = move |p: Point<Pixels>| if vertical { p.y } else { p.x }.as_f32();
                    let length = if vertical { bounds.size.height } else { bounds.size.width }.as_f32().max(1.);
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let now = Instant::now();
                        let over = hitbox.is_hovered(window);
                        let change = state.update(cx, |s, _| {
                            let mut pan = s.pan;
                            let began = event.touch_phase == TouchPhase::Started || !pan.active();
                            let selected = s.selected;
                            let step = pan.follow(event, over, |d| {
                                let d = along(d);
                                (d < 0. && selected + 1 < count) || (d > 0. && selected > 0)
                            });
                            s.pan = pan;
                            let step = step?;
                            if began {
                                s.dragged = Some(s.position(now));
                                s.samples.clear();
                            }
                            let drag = |s: &mut FlipState, d| {
                                let ends = (selected.saturating_sub(1) as f32, (selected + 1).min(count.saturating_sub(1)) as f32);
                                s.dragged = s.dragged.map(|at| (at - along(d) / length).clamp(ends.0, ends.1));
                                s.samples.push(now, s.position(now) * length);
                            };
                            match step {
                                PanStep::Drag(d) => drag(s, d),
                                PanStep::Release(_) | PanStep::Cancel => {
                                    let velocity = s.samples.velocity(now);
                                    let to = s.settle(velocity, flip_ms, now);
                                    return Some((to != selected).then_some(to));
                                }
                                PanStep::Coast(_) => {}
                            }
                            Some(None)
                        });
                        let Some(change) = change else { return };
                        cx.stop_propagation();
                        if event.touch_phase == TouchPhase::Ended {
                            stop_fling(window, cx);
                        }
                        if let (Some(to), Some(handler)) = (change, on_change.as_ref()) {
                            handler(&to, window, cx);
                        }
                        window.refresh();
                    });
                },
            )
            .absolute()
            .inset_0()
        };
        let slot: Rc<RefCell<Option<Hitbox>>> = Rc::default();
        let hitbox = {
            let slot = slot.clone();
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, _, _| *slot.borrow_mut() = Some(hitbox),
            )
            .absolute()
            .inset_0()
        };
        let wheel = {
            let state = state.clone();
            let go = go.clone();
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let Some(hitbox) = slot.borrow_mut().take() else { return };
                    let state = state.clone();
                    let go = go.clone();
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        let touch = event.source == ScrollSource::Touch;
                        if phase != DispatchPhase::Capture || touch || !hitbox.is_hovered(window) || event.modifiers.control {
                            return;
                        }
                        let delta = event.delta.pixel_delta(px(1.));
                        let dy = if delta.y.as_f32() != 0. { delta.y.as_f32() } else { delta.x.as_f32() };
                        if dy == 0. {
                            return;
                        }
                        let now = Instant::now();
                        let forward = dy < 0.;
                        let (can_flip, selected) = {
                            let s = state.read(cx);
                            let can = match s.last_wheel {
                                Some((at, dir)) => dir != forward || now.duration_since(at) > WHEEL_DELAY,
                                None => true,
                            };
                            (can, s.selected)
                        };
                        state.update(cx, |s, _| s.last_wheel = Some((now, s.last_wheel.map_or(forward, |(_, d)| d))));
                        if can_flip {
                            let to = if forward { (selected + 1 < count).then_some(selected + 1) } else { selected.checked_sub(1) };
                            // at either end the wheel chains to the page
                            let Some(to) = to else { return };
                            state.update(cx, |s, _| s.last_wheel = Some((now, forward)));
                            go(to, window, cx);
                        }
                        cx.stop_propagation();
                    });
                },
            )
            .absolute()
            .inset_0()
        };

        let move_state = state.clone();
        let key_go = go.clone();
        let mut root = div()
            .id(self.id.clone())
            .track_focus(&state.read(cx).focus.clone())
            .relative()
            .overflow_hidden()
            .rounded(radius)
            .bg(background)
            .child(hitbox)
            .child(pan)
            .children(items)
            .children(buttons.into_iter().flatten())
            .child(wheel)
            .on_mouse_move(move |_, window, cx| {
                let until = Instant::now() + BUTTONS_SHOW;
                let was_hidden = move_state.read(cx).buttons_until.is_none_or(|u| u <= Instant::now());
                move_state.update(cx, |s, _| s.buttons_until = Some(until));
                if was_hidden {
                    window.refresh();
                }
            })
            .on_mouse_down(MouseButton::Left, {
                let focus = state.read(cx).focus.clone();
                move |_, window, cx| window.focus(&focus, cx)
            })
            .on_key_down(move |event, window, cx| {
                if count == 0 {
                    return;
                }
                let (back, forward) = if vertical { ("up", "down") } else { ("left", "right") };
                let at = selected;
                let to = match event.keystroke.key.as_str() {
                    k if k == back || k == "pageup" => at.saturating_sub(1),
                    k if k == forward || k == "pagedown" => (at + 1).min(count - 1),
                    "home" => 0,
                    "end" => count - 1,
                    _ => return,
                };
                cx.stop_propagation();
                if to != at {
                    key_go(to, window, cx);
                }
            });
        root.style().refine(&self.style);
        root
    }
}
