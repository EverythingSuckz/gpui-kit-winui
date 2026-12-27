use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use web_time::Instant;

use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, BoxShadow, Bounds, ElementId, Entity, Focusable as _, Hsla, InteractiveElement as _, IntoElement, ParentElement, Pixels, Refineable as _,
    RenderOnce, ScrollHandle, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Subscription, Window, anchored,
    canvas, deferred, point, px,
};

use crate::list_view::{ListView, SelectionMode};
use crate::templates::{CONTROL, Override};
use crate::text_box::TextBox;
use crate::tokens::{ActiveWinUiTheme as _, keys};
use crate::visual::{CommonState, VisualState, cubic_bezier, motion_ms, track_pointer};
use crate::zoom::div;

// AutoSuggestListMaxHeight, AutoSuggestListMargin (top/bottom), AutoSuggestListBorderThemeThickness
const LIST_MAX_HEIGHT: f32 = 374.;
const LIST_MARGIN: f32 = 2.;
const LIST_BORDER: f32 = 1.;
// QueryButton / DeleteButton: Width 32, Height 28, AutoSuggestBoxInnerButtonMargin 1,3
const BUTTON_W: f32 = 32.;
const BUTTON_H: f32 = 28.;
const INNER_MARGIN: [f32; 2] = [1., 3.];
// AutoSuggestBoxIconFontSize; the DeleteButton glyph follows the text size
const ICON_SIZE: f32 = 12.;
const DELETE_GLYPH: &str = "\u{e894}";
// FlyoutBase's margin to the window edge
const POPUP_MARGIN: f32 = 8.;
// the Windows animation library's list add (as WinJS has it): rows that stay
// slide to their new place, new rows fade in once the others have moved
const MOVE_MS: u32 = 400;
const MOVE_CURVE: [f32; 4] = [0.1, 0.9, 0.2, 1.];
const ADD_MS: u32 = 120;
const ADD_DELAY_MS: u32 = 240;

/// `AutoSuggestionBoxTextChangeReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextChangeReason {
    UserInput,
    ProgrammaticChange,
    SuggestionChosen,
}

/// `QuerySubmitted`: the text, and the suggestion picked to submit it, if any.
#[derive(Clone, Debug)]
pub struct QuerySubmitted {
    pub query: SharedString,
    pub chosen: Option<usize>,
}

type TextHandler = Rc<dyn Fn(&SharedString, TextChangeReason, &mut Window, &mut App)>;
type ChosenHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type SubmitHandler = Rc<dyn Fn(&QuerySubmitted, &mut Window, &mut App)>;

/// A WinUI 3 auto-suggest box: a text box whose suggestions the application
/// supplies as the user types (`TextChanged` with `UserInput`). Up and Down
/// walk the list, writing each suggestion into the box; Enter, the query
/// button or a click submits; Escape restores what was typed.
///
/// ```ignore
/// AutoSuggestBox::new("search", &input)
///     .suggestions(hits)
///     .query_icon("\u{e721}")
///     .on_text_changed(|text, reason, _, cx| { /* refill hits */ })
///     .on_query_submitted(|q, _, cx| { /* q.query, q.chosen */ })
/// ```
#[derive(IntoElement)]
pub struct AutoSuggestBox {
    id: ElementId,
    input: Entity<InputState>,
    suggestions: Vec<SharedString>,
    query_icon: Option<SharedString>,
    header: Option<SharedString>,
    disabled: bool,
    on_text_changed: Option<TextHandler>,
    on_suggestion_chosen: Option<ChosenHandler>,
    on_query_submitted: Option<SubmitHandler>,
    style: StyleRefinement,
}

impl AutoSuggestBox {
    pub fn new(id: impl Into<ElementId>, input: &Entity<InputState>) -> Self {
        Self {
            id: id.into(),
            input: input.clone(),
            suggestions: Vec::new(),
            query_icon: None,
            header: None,
            disabled: false,
            on_text_changed: None,
            on_suggestion_chosen: None,
            on_query_submitted: None,
            style: StyleRefinement::default(),
        }
    }

    /// The suggestions to show (`ItemsSource`, as text).
    pub fn suggestions<T: Into<SharedString>>(mut self, items: impl IntoIterator<Item = T>) -> Self {
        self.suggestions = items.into_iter().map(Into::into).collect();
        self
    }

    /// `QueryIcon`: a Segoe Fluent Icons glyph for the query button
    /// (`"\u{e721}"` is `Symbol.Find`). Without one there is no button.
    pub fn query_icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.query_icon = Some(glyph.into());
        self
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `TextChanged`. Refill the suggestions on [`TextChangeReason::UserInput`].
    pub fn on_text_changed(mut self, handler: impl Fn(&SharedString, TextChangeReason, &mut Window, &mut App) + 'static) -> Self {
        self.on_text_changed = Some(Rc::new(handler));
        self
    }

    /// `SuggestionChosen`: the keyboard or a click moved onto a suggestion.
    pub fn on_suggestion_chosen(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_suggestion_chosen = Some(Rc::new(handler));
        self
    }

    /// `QuerySubmitted`: Enter, the query button, or a clicked suggestion.
    pub fn on_query_submitted(mut self, handler: impl Fn(&QuerySubmitted, &mut Window, &mut App) + 'static) -> Self {
        self.on_query_submitted = Some(Rc::new(handler));
        self
    }
}

impl Styled for AutoSuggestBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct SuggestState {
    open: bool,
    selected: Option<usize>,
    /// What the user typed; Up/Down past the ends and Escape bring it back.
    typed: SharedString,
    box_bounds: Bounds<Pixels>,
    popup_bounds: Bounds<Pixels>,
    scroll: ScrollHandle,
    on_text_changed: Option<TextHandler>,
    /// The rows last shown, and the ones still moving or fading in.
    shown: Vec<SharedString>,
    motion: HashMap<SharedString, RowMotion>,
    _input: Subscription,
}

#[derive(Clone, Copy)]
enum RowMotion {
    Move { from: f32, start: Instant },
    Add { start: Instant, delay: u32 },
}

impl RowMotion {
    /// The row's offset and opacity at `now`, or None once it has landed.
    fn at(self, now: Instant, cx: &App) -> Option<(f32, f32)> {
        match self {
            RowMotion::Move { from, start } => {
                let ms = motion_ms(MOVE_MS, cx).max(1) as f32;
                let t = now.duration_since(start).as_secs_f32() * 1000. / ms;
                let [x1, y1, x2, y2] = MOVE_CURVE;
                (t < 1.).then(|| (from * (1. - cubic_bezier(x1, y1, x2, y2, t)), 1.))
            }
            RowMotion::Add { start, delay } => {
                let (delay, ms) = (motion_ms(delay, cx) as f32, motion_ms(ADD_MS, cx).max(1) as f32);
                let t = (now.duration_since(start).as_secs_f32() * 1000. - delay) / ms;
                (t < 1.).then(|| (0., t.clamp(0., 1.)))
            }
        }
    }
}

fn notify_text(handler: &Option<TextHandler>, text: &SharedString, reason: TextChangeReason, window: &mut Window, cx: &mut App) {
    if let Some(handler) = handler {
        handler(text, reason, window, cx);
    }
}

/// `SelectionChanged` on the list: the suggestion's text goes into the box.
fn choose(
    state: &Entity<SuggestState>,
    input: &Entity<InputState>,
    labels: &[SharedString],
    index: Option<usize>,
    on_chosen: &Option<ChosenHandler>,
    window: &mut Window,
    cx: &mut App,
) {
    state.update(cx, |s, _| s.selected = index);
    let (text, reason) = match index {
        Some(i) => (labels[i].clone(), TextChangeReason::SuggestionChosen),
        None => (state.read(cx).typed.clone(), TextChangeReason::ProgrammaticChange),
    };
    input.update(cx, |s, cx| s.set_value(text.clone(), window, cx));
    if let Some(i) = index {
        state.read(cx).scroll.scroll_to_item(i);
        if let Some(handler) = on_chosen {
            handler(i, window, cx);
        }
    }
    let handler = state.read(cx).on_text_changed.clone();
    notify_text(&handler, &text, reason, window, cx);
}

fn submit(state: &Entity<SuggestState>, input: &Entity<InputState>, chosen: Option<usize>, on_submit: &Option<SubmitHandler>, window: &mut Window, cx: &mut App) {
    let query = input.read(cx).value();
    state.update(cx, |s, cx| {
        s.open = false;
        s.selected = None;
        cx.notify();
    });
    if let Some(handler) = on_submit {
        handler(&QuerySubmitted { query, chosen }, window, cx);
    }
}

/// QueryButton / DeleteButton: `TextControlButton*` brushes, the inner margin
/// leaving a 30x22 face in the 32x28 button.
fn inner_button(id: ElementId, glyph: SharedString, size: f32, window: &mut Window, cx: &mut App) -> gpui_kit::Stateful<crate::zoom::Div> {
    let visual = VisualState::of(&id, window, cx);
    let t = cx.winui();
    let (bg, border, fg) = match visual.read(cx).common(false) {
        CommonState::Pressed => (
            keys::TEXT_CONTROL_BUTTON_BACKGROUND_PRESSED,
            keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH_PRESSED,
            keys::TEXT_CONTROL_BUTTON_FOREGROUND_PRESSED,
        ),
        CommonState::PointerOver => (
            keys::TEXT_CONTROL_BUTTON_BACKGROUND_POINTER_OVER,
            keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH_POINTER_OVER,
            keys::TEXT_CONTROL_BUTTON_FOREGROUND_POINTER_OVER,
        ),
        _ => (keys::TEXT_CONTROL_BUTTON_BACKGROUND, keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH, keys::TEXT_CONTROL_BUTTON_FOREGROUND),
    };
    let button = div()
        .id(id)
        .flex_none()
        .w(px(BUTTON_W))
        .h(px(BUTTON_H))
        .px(px(INNER_MARGIN[0]))
        .py(px(INNER_MARGIN[1]))
        .cursor_default()
        .child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
                .bg(t.color(bg))
                .border_1()
                .border_color(t.color(border))
                .font_family(t.symbol_font())
                .text_size(px(size))
                .line_height(px(size))
                .text_color(t.color(fg))
                .child(glyph),
        );
    track_pointer(button, &visual)
}

impl RenderOnce for AutoSuggestBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-suggest".into());
        let input = self.input.clone();
        let state = window.use_keyed_state(key, cx, |window, cx| {
            let input_for_events = input.clone();
            let sub = cx.subscribe_in(&input, window, move |s: &mut SuggestState, _, event: &InputEvent, window, cx| {
                // set_value emits no Change, so every Change is the user's
                if matches!(event, InputEvent::Change) {
                    let text = input_for_events.read(cx).value();
                    s.typed = text.clone();
                    s.selected = None;
                    s.open = true;
                    let handler = s.on_text_changed.clone();
                    cx.notify();
                    cx.defer_in(window, move |_, window, cx| notify_text(&handler, &text, TextChangeReason::UserInput, window, cx));
                }
            });
            SuggestState {
                open: false,
                selected: None,
                typed: SharedString::default(),
                box_bounds: Bounds::default(),
                popup_bounds: Bounds::default(),
                scroll: ScrollHandle::new(),
                on_text_changed: None,
                shown: Vec::new(),
                motion: HashMap::new(),
                _input: sub,
            }
        });
        state.update(cx, |s, _| s.on_text_changed = self.on_text_changed.clone());

        let t = cx.winui();
        let [pad_l, pad_t, pad_r, pad_b] = t.edges(keys::TEXT_CONTROL_THEME_PADDING);
        let border_r = f32::from(t.edges(keys::TEXT_CONTROL_BORDER_THEME_THICKNESS)[2]);
        let row_h = t.number(keys::LIST_VIEW_ITEM_MIN_HEIGHT);
        let radius = t.radius(keys::OVERLAY_CORNER_RADIUS);
        let shadow_a = if t.is_dark() { 0.26 } else { 0.14 };
        let popup_bg = t.color(keys::ACRYLIC_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH);
        let popup_border = t.color(keys::SURFACE_STROKE_COLOR_FLYOUT_BRUSH);
        let labels: Rc<[SharedString]> = self.suggestions.into();
        let count = labels.len();
        let focused = input.focus_handle(cx).is_focused(window);
        let has_text = !input.read(cx).value().is_empty();
        let (open, selected, box_bounds) = {
            let s = state.read(cx);
            (s.open && count > 0 && !self.disabled, s.selected.filter(|&i| i < count), s.box_bounds)
        };

        let delete = (focused && has_text && !self.disabled).then(|| {
            let (state, input) = (state.clone(), input.clone());
            inner_button(ElementId::NamedChild(Arc::new(self.id.clone()), "delete".into()), DELETE_GLYPH.into(), 12., window, cx)
                .on_click(move |_, window, cx| {
                    // DeleteButton clears the text as typing would
                    input.update(cx, |s, cx| {
                        s.set_value("", window, cx);
                        s.focus(window, cx);
                    });
                    let handler = state.update(cx, |s, _| {
                        s.typed = SharedString::default();
                        s.selected = None;
                        s.open = true;
                        s.on_text_changed.clone()
                    });
                    notify_text(&handler, &SharedString::default(), TextChangeReason::UserInput, window, cx);
                })
        });
        let query = self.query_icon.clone().map(|glyph| {
            let (state, input, on_submit) = (state.clone(), input.clone(), self.on_query_submitted.clone());
            inner_button(ElementId::NamedChild(Arc::new(self.id.clone()), "query".into()), glyph, ICON_SIZE, window, cx)
                .ml(px(2.))
                .on_click(move |_, window, cx| submit(&state, &input, None, &on_submit, window, cx))
        });
        // TextControlThemePadding's right edge sits before the buttons; the last column is AutoSuggestBoxRightButtonMargin
        let buttons = delete.is_some() || query.is_some();
        let text_box = TextBox::new(&input)
            .disabled(self.disabled)
            .square_bottom(open)
            .when_some(self.header, |b, h| b.header(h))
            .when(buttons, |b| {
                b.override_part(
                    None,
                    CONTROL,
                    "Padding",
                    Override::Text(format!("{},{},{},{}", f32::from(pad_l), f32::from(pad_t), 4. - border_r, f32::from(pad_b)).into()),
                )
                // the buttons share the text's row but not its vertical padding
                .trailing(
                    div().flex().flex_none().items_center().ml(pad_r).mt(-pad_t).mb(-pad_b).children(delete).children(query),
                )
            });

        // rows keep their container across a refill, so one that stays slides from its old row
        let now = Instant::now();
        let row_motion: Vec<(f32, f32)> = state.update(cx, |s, cx| {
            if !open {
                s.shown.clear();
                s.motion.clear();
                return Vec::new();
            }
            if s.shown.as_slice() != &labels[..] {
                let old: HashMap<&SharedString, usize> = s.shown.iter().enumerate().map(|(i, l)| (l, i)).collect();
                let moving = |l: &SharedString| s.motion.get(l).and_then(|m| m.at(now, cx)).map_or(0., |m| m.0);
                // only rows that were in view had a container to move; the rest come in as new
                let (scroll_y, view_h) = (s.scroll.offset().y.as_f32(), s.scroll.bounds().size.height.as_f32());
                let in_view = |i: usize| {
                    let top = i as f32 * row_h + scroll_y;
                    top + row_h > 0. && top < view_h
                };
                let mut moves: HashMap<SharedString, RowMotion> = HashMap::new();
                let mut added = Vec::new();
                let mut lands_in_view = false;
                for (j, label) in labels.iter().enumerate() {
                    match old.get(label) {
                        Some(&i) if in_view(i) => {
                            let from = moving(label) + (i as f32 - j as f32) * row_h;
                            if from.abs() > 0.5 {
                                lands_in_view |= in_view(j);
                                moves.insert(label.clone(), RowMotion::Move { from, start: now });
                            }
                        }
                        // the list just opened: nothing to slide from
                        _ if !s.shown.is_empty() => added.push(label.clone()),
                        _ => {}
                    }
                }
                // new rows wait for rows moving into the view, not for ones leaving it
                let delay = if lands_in_view { ADD_DELAY_MS } else { 0 };
                moves.extend(added.into_iter().map(|l| (l, RowMotion::Add { start: now, delay })));
                s.shown = labels.to_vec();
                s.motion = moves;
            }
            s.motion.retain(|_, m| m.at(now, cx).is_some());
            labels.iter().map(|l| s.motion.get(l).and_then(|m| m.at(now, cx)).unwrap_or((0., 1.))).collect()
        });
        if row_motion.iter().any(|&m| m != (0., 1.)) {
            window.request_animation_frame();
        }

        let popup = open.then(|| {
            let list_h = (row_h * count as f32).min(LIST_MAX_HEIGHT);
            let window_h = window.viewport_size().height.as_f32();
            let room = (window_h - POPUP_MARGIN - box_bounds.bottom().as_f32() - 2. * (LIST_MARGIN + LIST_BORDER)).max(row_h);
            let list_h = list_h.min(room);
            let list = {
                let (state, input, labels) = (state.clone(), input.clone(), labels.clone());
                let (on_chosen, on_submit) = (self.on_suggestion_chosen.clone(), self.on_query_submitted.clone());
                let scroll = state.read(cx).scroll.clone();
                ListView::new(ElementId::NamedChild(Arc::new(self.id.clone()), "list".into()))
                    .items(labels.iter().cloned())
                    .selection_mode(SelectionMode::Single)
                    .selected(selected)
                    .track_scroll(&scroll)
                    .row_motion(row_motion)
                    .h(px(list_h))
                    // AutoSuggestListPadding: the list runs under the side borders
                    .mx(px(-LIST_BORDER))
                    .on_item_click(move |i, window, cx| {
                        choose(&state, &input, &labels, Some(i), &on_chosen, window, cx);
                        submit(&state, &input, Some(i), &on_submit, window, cx);
                    })
            };
            {
                let state = state.clone();
                crate::visual::on_deactivate(&self.id, window, cx, move |_, cx| {
                    state.update(cx, |s, cx| {
                        s.open = false;
                        s.selected = None;
                        cx.notify();
                    })
                });
            }
            let measure = {
                let state = state.clone();
                canvas(move |bounds, _, cx| state.update(cx, |s, _| s.popup_bounds = bounds), |_, _, _, _| {}).absolute().size_full()
            };
            deferred(
                anchored().position(point(box_bounds.left(), box_bounds.bottom())).child(
                    div()
                        .id("winui-suggest-popup")
                        .occlude()
                        .relative()
                        .w(box_bounds.size.width)
                        .py(px(LIST_MARGIN))
                        .bg(popup_bg)
                        .border(px(LIST_BORDER))
                        .border_color(popup_border)
                        // KeepInteriorCornersSquare: the corners against the box stay square
                        .rounded_b(radius)
                        .shadow(vec![BoxShadow {
                            color: Hsla { h: 0., s: 0., l: 0., a: shadow_a },
                            offset: point(px(0.), px(8.)),
                            blur_radius: px(16.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                        .child(measure)
                        .child(list),
                ),
            )
            .with_priority(crate::visual::POPUP)
        });

        let keys_state = state.clone();
        let keys_input = input.clone();
        let keys_labels = labels.clone();
        let keys_chosen = self.on_suggestion_chosen.clone();
        let keys_submit = self.on_query_submitted.clone();
        let close = state.clone();
        let measure = {
            let state = state.clone();
            canvas(move |bounds, _, cx| state.update(cx, |s, _| s.box_bounds = bounds), |_, _, _, _| {}).absolute().size_full()
        };
        let mut root = div()
            .id(self.id.clone())
            .relative()
            .child(measure)
            .child(text_box.w_full())
            .children(popup)
            // AutoSuggestBox::OnKeyDown, ahead of the text box's own keys
            .capture_key_down(move |event, window, cx| {
                let (state, input, labels) = (&keys_state, &keys_input, &keys_labels);
                let s = state.read(cx);
                let open = s.open && count > 0;
                let selected = s.selected.filter(|&i| i < count);
                let typed = s.typed.clone();
                match event.keystroke.key.as_str() {
                    "up" | "down" if open => {
                        let forward = event.keystroke.key == "down";
                        let last = count - 1;
                        let next = match selected {
                            None if forward => Some(0),
                            None => Some(last),
                            Some(0) if !forward => None,
                            Some(i) if forward && i == last => None,
                            Some(i) if forward => Some(i + 1),
                            Some(i) => Some(i - 1),
                        };
                        if count > 1 || selected.is_none() {
                            choose(state, input, labels, next, &keys_chosen, window, cx);
                        }
                        cx.stop_propagation();
                    }
                    "enter" => {
                        submit(state, input, selected, &keys_submit, window, cx);
                        cx.stop_propagation();
                    }
                    "escape" | "tab" if open => {
                        let tab = event.keystroke.key == "tab";
                        if selected.is_some() {
                            input.update(cx, |i, cx| i.set_value(typed.clone(), window, cx));
                            let handler = state.read(cx).on_text_changed.clone();
                            notify_text(&handler, &typed, TextChangeReason::ProgrammaticChange, window, cx);
                        }
                        state.update(cx, |s, cx| {
                            s.open = false;
                            s.selected = None;
                            cx.notify();
                        });
                        if !tab {
                            cx.stop_propagation();
                        }
                    }
                    _ => {}
                }
            })
            .on_mouse_down_out(move |event, _, cx| {
                close.update(cx, |s, cx| {
                    if s.open && !s.popup_bounds.contains(&event.position) {
                        s.open = false;
                        s.selected = None;
                        cx.notify();
                    }
                })
            });
        root.style().refine(&self.style);
        root
    }
}
