//! WinUI's Pivot: a title, a row of headers and the content of the selected one.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ElementId, Entity, FocusHandle, Font, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels,
    Refineable as _, RenderOnce, ShapedLine, SharedString, StatefulInteractiveElement as _,
    StyleRefinement, Styled, TextRun, Window, canvas, div, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, Spring, VisualState, focus_rect, motion_ms, track_pointer};

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

// PivotAnimator's constants: the old content leaves, then the new one comes in
const FLY_OUT_MS: u32 = 83;
const FLY_OUT_FADE_MS: u32 = 67;
const FLY_OUT_DISTANCE: f32 = 7.;
const FLY_IN_MS: u32 = 767;
const FLY_IN_FADE_MS: u32 = 333;
const FLY_IN_DISTANCE: f32 = 20.;
const FLY_EASE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);
// DefaultPivotHeaderItemStyle's Height, and the SelectedPipe's Height and bottom Margin
const HEADER_HEIGHT: f32 = 48.;
const PIPE_HEIGHT: f32 = 3.;
const PIPE_BOTTOM: f32 = 2.;
// the Previous/NextButton's Width, Height and FontSize
const NAV_WIDTH: f32 = 20.;
const NAV_HEIGHT: f32 = 36.;
const NAV_GLYPH: f32 = 12.;
// Segoe UI's line box at 14px
const TITLE_LINE_HEIGHT: f32 = 19.;
// PivotHeaderItemThemeFontWeight; WinUI declares PivotHeaderItemCharacterSpacing but never applies it
const SEMI_LIGHT: FontWeight = FontWeight(350.);

/// One `PivotItem`: its header text and its content.
pub struct PivotItem {
    header: SharedString,
    children: Vec<AnyElement>,
}

impl PivotItem {
    pub fn new(header: impl Into<SharedString>) -> Self {
        Self {
            header: header.into(),
            children: Vec::new(),
        }
    }
}

impl ParentElement for PivotItem {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// A WinUI 3 Pivot. Give it a height (WinUI Gallery uses a minimum of 400);
/// the selected item's content fills what the headers leave.
#[derive(IntoElement)]
pub struct Pivot {
    id: ElementId,
    title: Option<SharedString>,
    items: Vec<PivotItem>,
    selected_index: Option<usize>,
    on_change: Option<ChangeHandler>,
    left_header: Option<AnyElement>,
    right_header: Option<AnyElement>,
    carousel: bool,
    disabled: bool,
    style: StyleRefinement,
}

impl Pivot {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: None,
            items: Vec::new(),
            selected_index: None,
            on_change: None,
            left_header: None,
            right_header: None,
            carousel: true,
            disabled: false,
            style: StyleRefinement::default(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn item(mut self, item: PivotItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = PivotItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// `SelectedIndex`, held by the caller. Without it the Pivot keeps its own selection.
    pub fn selected_index(mut self, index: usize) -> Self {
        self.selected_index = Some(index);
        self
    }

    /// `SelectionChanged` from a header, button or key: the index picked.
    pub fn on_selected_index_change(
        mut self,
        handler: impl Fn(&usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn left_header(mut self, element: impl IntoElement) -> Self {
        self.left_header = Some(element.into_any_element());
        self
    }

    pub fn right_header(mut self, element: impl IntoElement) -> Self {
        self.right_header = Some(element.into_any_element());
        self
    }

    /// `IsHeaderItemsCarouselEnabled` (default true): headers that don't fit go
    /// round with the selected one first. When false they scroll and don't wrap.
    pub fn header_items_carousel(mut self, enabled: bool) -> Self {
        self.carousel = enabled;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for Pivot {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[derive(Clone, Copy)]
struct Flight {
    from: usize,
    start: Instant,
    forward: bool,
    out: Duration,
    fly_in: Duration,
}

/// What to paint at one moment of a flight.
struct Frame {
    shown: usize,
    content_dx: f32,
    opacity: f32,
}

fn progress(elapsed: Duration, duration: Duration) -> f32 {
    if duration.is_zero() {
        1.
    } else {
        (elapsed.as_secs_f32() / duration.as_secs_f32()).min(1.)
    }
}

impl Flight {
    fn frame(&self, to: usize, now: Instant) -> Option<Frame> {
        let elapsed = now.saturating_duration_since(self.start);
        let side = if self.forward { 1. } else { -1. };
        let scale = |ms: u32| self.out.mul_f32(ms as f32 / FLY_OUT_MS as f32);
        if elapsed < self.out {
            return Some(Frame {
                shown: self.from,
                content_dx: -side * FLY_OUT_DISTANCE * progress(elapsed, self.out),
                opacity: 1. - progress(elapsed, scale(FLY_OUT_FADE_MS)),
            });
        }
        let elapsed = elapsed - self.out;
        (elapsed < self.fly_in).then(|| Frame {
            shown: to,
            content_dx: side
                * FLY_IN_DISTANCE
                * (1. - FLY_EASE.apply(progress(elapsed, self.fly_in))),
            opacity: FLY_EASE.apply(progress(elapsed, scale(FLY_IN_FADE_MS))),
        })
    }
}

/// The header row as last laid out.
#[derive(Clone, Default)]
struct Headers {
    widths: Vec<f32>,
    viewport: Option<f32>,
    /// The carousel: the headers don't fit and go round.
    dynamic: bool,
}

impl Headers {
    fn new(widths: Vec<f32>, viewport: Option<f32>, carousel: bool) -> Self {
        let total: f32 = widths.iter().sum();
        let dynamic = carousel && viewport.is_some_and(|v| total > v + 0.5);
        Self {
            widths,
            viewport,
            dynamic,
        }
    }

    /// `PivotCurveGenerator::GetHeaderShiftOffset`: how far static headers
    /// scroll so what shows before and after the selected one stays in proportion.
    fn scroll(&self, index: usize) -> f32 {
        let Some(v) = self.viewport else { return 0. };
        let a: f32 = self.widths.iter().take(index).sum();
        let b = self.widths.get(index).copied().unwrap_or(0.);
        let c = (self.widths.iter().sum::<f32>() - a - b).max(0.);
        if a + c == 0. {
            0.
        } else {
            (a - a * (v - b.min(v)) / (a + c)).max(0.)
        }
    }

    /// `PivotStateMachine::DetermineDirection`: true when the new content comes from the right.
    fn forward(&self, from: usize, to: usize, tapped: bool) -> bool {
        let n = self.widths.len();
        if tapped {
            self.dynamic || to > from
        } else if n == 2 {
            to > from
        } else {
            (to + 1) % n != from
        }
    }

    fn shift(&self, from: usize, to: usize, forward: bool) -> f32 {
        let n = self.widths.len();
        let (start, end) = if forward { (from, to) } else { (to, from) };
        (0..(end + n - start) % n)
            .map(|k| self.widths[(start + k) % n])
            .sum()
    }
}

/// The header row and its underline in motion. In WinUI the row jumps to its place
/// halfway and the underline isn't animated.
#[derive(Clone, Copy)]
struct Glide {
    row: Spring,
    pipe: (Spring, Spring),
}

struct PivotState {
    focus: FocusHandle,
    selected: usize,
    flight: Option<Flight>,
    glide: Option<Glide>,
    /// The selection moved since the headers were last placed.
    moved: bool,
    headers: Headers,
    pointer_over_headers: bool,
    /// The header picked by a pointer or key, for a caller that holds the index.
    picked: Option<(usize, bool)>,
    /// Selecting a header resets its pointer-over state until the pointer comes back.
    unhovered: Option<usize>,
}

impl PivotState {
    fn select(&mut self, to: usize, tapped: bool, cx: &App) {
        let now = Instant::now();
        let from = self.selected;
        if to == from || to >= self.headers.widths.len() || from >= self.headers.widths.len() {
            self.selected = to;
            return;
        }
        let out = Duration::from_millis(motion_ms(FLY_OUT_MS, cx) as u64);
        // a change while the old content is still leaving jumps straight there
        let leaving = self
            .flight
            .is_some_and(|f| now.saturating_duration_since(f.start) < f.out);
        let forward = self.headers.forward(from, to, tapped);
        self.flight = (!leaving && !out.is_zero()).then(|| Flight {
            from,
            start: now,
            forward,
            out,
            fly_in: Duration::from_millis(motion_ms(FLY_IN_MS, cx) as u64),
        });
        if let Some(glide) = self.glide.as_mut().filter(|_| self.headers.dynamic) {
            // the row now starts at `to`: keep every header where it is, and slide from there
            let shift = self.headers.shift(from, to, forward);
            glide.row = glide.row.moved(if forward { shift } else { -shift }, now);
        }
        self.moved = !out.is_zero();
        self.selected = to;
        self.unhovered = Some(to);
    }
}

/// A pointer, button or key picked `to`.
#[derive(Clone)]
struct Picker {
    state: Entity<PivotState>,
    controlled: bool,
    on_change: Option<ChangeHandler>,
}

impl Picker {
    fn pick(&self, to: usize, tapped: bool, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).selected == to {
            return;
        }
        let controlled = self.controlled;
        self.state.update(cx, |s, cx| {
            if controlled {
                s.picked = Some((to, tapped));
            } else {
                s.select(to, tapped, cx);
            }
            cx.notify();
        });
        if let Some(handler) = self.on_change.as_ref() {
            handler(&to, window, cx);
        }
    }

    /// `MoveToNextItem`/`MoveToPreviousItem`; only the carousel wraps.
    fn step(&self, forward: bool, window: &mut Window, cx: &mut App) -> bool {
        let s = self.state.read(cx);
        let (n, at, wrap) = (s.headers.widths.len(), s.selected, s.headers.dynamic);
        let to = match (forward, at) {
            (true, at) if at + 1 < n => at + 1,
            (true, _) if wrap => 0,
            (false, at) if at > 0 => at - 1,
            (false, _) if wrap => n.saturating_sub(1),
            _ => return false,
        };
        self.pick(to, false, window, cx);
        true
    }
}

/// A header's shaped text, its first glyph's side bearing trimmed (`OpticalMarginAlignment`).
struct Header {
    line: ShapedLine,
    bearing: Pixels,
    /// The text's advance, in whole device pixels.
    text_width: f32,
}

impl Header {
    fn new(text: SharedString, font: Font, size: f32, window: &mut Window) -> Self {
        let first = text.chars().next();
        let run = TextRun {
            len: text.len(),
            font,
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text, px(size), &[run], None);
        let bearing = first
            .zip(line.runs.first())
            .and_then(|(c, run)| window.text_system().typographic_bounds(run.font_id, px(size), c).ok())
            .map_or(px(0.), |b| b.origin.x);
        let scale = window.scale_factor();
        let text_width = (line.width.as_f32() * scale).ceil() / scale;
        Self {
            line,
            bearing,
            text_width,
        }
    }

    fn paint(&self, bounds: Bounds<Pixels>, size: f32, color: Hsla, window: &mut Window) {
        let baseline = bounds.top()
            + (bounds.size.height - self.line.ascent - self.line.descent) / 2.
            + self.line.ascent;
        for run in &self.line.runs {
            for glyph in run.glyphs.iter() {
                let origin = point(
                    bounds.left() + glyph.position.x - self.bearing,
                    baseline + glyph.position.y,
                );
                let painted = if glyph.is_emoji {
                    window.paint_emoji(origin, run.font_id, glyph.id, px(size))
                } else {
                    window.paint_glyph(origin, run.font_id, glyph.id, px(size), color)
                };
                painted.ok();
            }
        }
    }
}

/// The header's foreground, per PivotHeaderItem's `SelectionStates`.
fn foreground_key(common: CommonState, selected: bool) -> &'static str {
    match (common, selected) {
        (CommonState::Disabled, _) => keys::PIVOT_HEADER_ITEM_FOREGROUND_DISABLED,
        (CommonState::Pressed, true) => keys::PIVOT_HEADER_ITEM_FOREGROUND_SELECTED_PRESSED,
        (CommonState::Pressed, false) => keys::PIVOT_HEADER_ITEM_FOREGROUND_UNSELECTED_PRESSED,
        (CommonState::PointerOver, true) => {
            keys::PIVOT_HEADER_ITEM_FOREGROUND_SELECTED_POINTER_OVER
        }
        (CommonState::PointerOver, false) => {
            keys::PIVOT_HEADER_ITEM_FOREGROUND_UNSELECTED_POINTER_OVER
        }
        (CommonState::Normal, true) => keys::PIVOT_HEADER_ITEM_FOREGROUND_SELECTED,
        (CommonState::Normal, false) => keys::PIVOT_HEADER_ITEM_FOREGROUND_UNSELECTED,
    }
}

fn nav_button(
    owner: &ElementId,
    next: bool,
    picker: Picker,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = ElementId::NamedChild(
        Arc::new(owner.clone()),
        if next { "next" } else { "previous" }.into(),
    );
    let visual = VisualState::of(&id, window, cx);
    let common = visual.read(cx).common(false);
    let t = cx.winui();
    let (bg, fg) = match (next, common) {
        (true, CommonState::Pressed) => (
            keys::PIVOT_NEXT_BUTTON_BACKGROUND_PRESSED,
            keys::PIVOT_NEXT_BUTTON_FOREGROUND_PRESSED,
        ),
        (true, CommonState::PointerOver) => (
            keys::PIVOT_NEXT_BUTTON_BACKGROUND_POINTER_OVER,
            keys::PIVOT_NEXT_BUTTON_FOREGROUND_POINTER_OVER,
        ),
        (true, _) => (
            keys::PIVOT_NEXT_BUTTON_BACKGROUND,
            keys::PIVOT_NEXT_BUTTON_FOREGROUND,
        ),
        (false, CommonState::Pressed) => (
            keys::PIVOT_PREVIOUS_BUTTON_BACKGROUND_PRESSED,
            keys::PIVOT_PREVIOUS_BUTTON_FOREGROUND_PRESSED,
        ),
        (false, CommonState::PointerOver) => (
            keys::PIVOT_PREVIOUS_BUTTON_BACKGROUND_POINTER_OVER,
            keys::PIVOT_PREVIOUS_BUTTON_FOREGROUND_POINTER_OVER,
        ),
        (false, _) => (
            keys::PIVOT_PREVIOUS_BUTTON_BACKGROUND,
            keys::PIVOT_PREVIOUS_BUTTON_FOREGROUND,
        ),
    };
    let [_, margin_top, _, _] = t.edges(keys::PIVOT_NAV_BUTTON_MARGIN);
    let button = div()
        .id(id)
        .absolute()
        .top(margin_top)
        .map(|d| if next { d.right_0() } else { d.left_0() })
        .w(px(NAV_WIDTH))
        .h(px(NAV_HEIGHT))
        .bg(t.color(bg))
        .flex()
        .items_center()
        .justify_center()
        .font_family(t.symbol_font())
        .text_size(px(NAV_GLYPH))
        .line_height(px(NAV_GLYPH))
        .text_color(t.color(fg))
        .child(if next { "\u{e76c}" } else { "\u{e76b}" })
        .on_click(move |_, window, cx| {
            // the header under the button isn't clicked too
            cx.stop_propagation();
            picker.step(next, window, cx);
        });
    track_pointer(button, &visual).into_any_element()
}

impl RenderOnce for Pivot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let count = self.items.len();
        let disabled = self.disabled;
        let t = cx.winui();
        let family = t.font_family.clone();
        let header_size = t.number(keys::PIVOT_HEADER_ITEM_FONT_SIZE);
        let [pad_l, _, pad_r, _] = t.edges(keys::PIVOT_HEADER_ITEM_MARGIN);
        let [item_l, item_t, item_r, item_b] = t.edges(keys::PIVOT_ITEM_MARGIN);
        let [title_l, title_t, title_r, title_b] = t.edges(keys::PIVOT_PORTRAIT_THEME_PADDING);
        let title_size = t.number(keys::PIVOT_TITLE_FONT_SIZE);
        let title_color = t.color(keys::TEXT_FILL_COLOR_PRIMARY_BRUSH);
        let pipe_fill = t.color(keys::PIVOT_HEADER_ITEM_SELECTED_PIPE_FILL);
        let pipe_radius = t.radius(keys::PIVOT_HEADER_ITEM_SELECTED_PIPE_CORNER_RADIUS);

        let mut font = gpui_kit::font(family.clone());
        font.weight = SEMI_LIGHT;
        let headers: Vec<Rc<Header>> = self
            .items
            .iter()
            .map(|item| {
                Rc::new(Header::new(
                    item.header.clone(),
                    font.clone(),
                    header_size,
                    window,
                ))
            })
            .collect();
        let widths: Vec<f32> = headers
            .iter()
            .map(|h| h.text_width + pad_l.as_f32() + pad_r.as_f32())
            .collect();
        let total: f32 = widths.iter().sum();

        let external = self.selected_index.filter(|&i| i < count);
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-pivot".into());
        let state = window.use_keyed_state(key, cx, |_, cx| PivotState {
            focus: cx.focus_handle(),
            selected: external.unwrap_or(0),
            flight: None,
            glide: None,
            moved: false,
            headers: Headers::default(),
            pointer_over_headers: false,
            picked: None,
            unhovered: None,
        });
        state.update(cx, |s, cx| {
            s.headers = Headers::new(widths.clone(), s.headers.viewport, self.carousel);
            if s.selected >= count {
                s.selected = count.saturating_sub(1);
                s.flight = None;
            }
            let picked = s.picked.take();
            if let Some(to) = external.filter(|&to| to != s.selected) {
                s.select(to, picked == Some((to, true)), cx);
            }
        });
        let (selected, frame, headers_now, focus, over, unhovered) = {
            let s = state.read(cx);
            let frame = s.flight.and_then(|f| f.frame(s.selected, now));
            (
                s.selected,
                frame,
                s.headers.clone(),
                s.focus.clone().tab_stop(!disabled),
                s.pointer_over_headers,
                s.unhovered,
            )
        };
        if frame.is_some() {
            window.request_animation_frame();
        }
        let frame = frame.unwrap_or(Frame {
            shown: selected,
            content_dx: 0.,
            opacity: 1.,
        });
        let shown = frame.shown.min(count.saturating_sub(1));
        let picker = Picker {
            state: state.clone(),
            controlled: self.selected_index.is_some(),
            on_change: self.on_change,
        };

        // where the row starts (the carousel at the selected header) and the underline sits
        let row_to = if headers_now.dynamic { 0. } else { -headers_now.scroll(selected) };
        let before: f32 = if headers_now.dynamic { 0. } else { widths.iter().take(selected).sum() };
        let pipe_to = (row_to + before + pad_l.as_f32(), headers.get(selected).map_or(0., |h| h.text_width));
        let glide = state.update(cx, |s, _| {
            let at = |to| Spring::at(to, now);
            let animate = std::mem::take(&mut s.moved);
            let glide = s.glide.get_or_insert(Glide { row: at(row_to), pipe: (at(pipe_to.0), at(pipe_to.1)) });
            for (spring, to) in [(&mut glide.row, row_to), (&mut glide.pipe.0, pipe_to.0), (&mut glide.pipe.1, pipe_to.1)] {
                if spring.to != to {
                    *spring = if animate { spring.retarget(to, now) } else { at(to) };
                }
            }
            *glide
        });
        if ![glide.row, glide.pipe.0, glide.pipe.1].iter().all(|s| s.done(now)) {
            window.request_animation_frame();
        }

        // (header, left, copy): sliding, the carousel fills both ends with copies
        let start = glide.row.value(now);
        let mut places = Vec::with_capacity(count + 1);
        let first = if headers_now.dynamic { selected } else { 0 };
        let mut x = start;
        for i in (0..count).map(|k| (first + k) % count) {
            places.push((i, x, None));
            x += widths[i];
        }
        if headers_now.dynamic {
            let mut copies = 0..;
            let viewport = headers_now.viewport.unwrap_or(0.);
            for i in (0..count).map(|k| (first + k) % count) {
                if x >= viewport {
                    break;
                }
                places.push((i, x, copies.next()));
                x += widths[i];
            }
            let mut x = start;
            for i in (1..=count).map(|k| (first + count - k) % count) {
                if x <= 0. {
                    break;
                }
                x -= widths[i];
                places.push((i, x, copies.next()));
            }
        }

        let (previous, next) = if !over || disabled {
            (false, false)
        } else if headers_now.dynamic {
            (true, true)
        } else {
            let clipped = headers_now.viewport.is_some_and(|v| total > v + 0.5) && count > 1;
            (clipped && selected > 0, clipped && selected + 1 < count)
        };
        // a header under a shown button isn't hovered
        let over_button =
            [(previous, "previous"), (next, "next")]
                .into_iter()
                .any(|(shown, name)| {
                    let id = ElementId::NamedChild(Arc::new(self.id.clone()), name.into());
                    shown && VisualState::of(&id, window, cx).read(cx).is_hovered()
                });

        let mut row = Vec::with_capacity(places.len());
        for (i, x, copy) in places {
            let name = match copy {
                Some(n) => format!("copy-{n}").into(),
                None => format!("header-{i}").into(),
            };
            let id = ElementId::NamedChild(Arc::new(self.id.clone()), name);
            let visual = VisualState::of(&id, window, cx);
            let mut common = visual.read(cx).common(disabled);
            if over_button && common != CommonState::Disabled {
                common = CommonState::Normal;
            } else if unhovered == Some(i) && i == selected {
                if common == CommonState::Normal {
                    state.update(cx, |s, _| s.unhovered = None);
                } else if common == CommonState::PointerOver {
                    common = CommonState::Normal;
                }
            }
            let is_selected = i == selected && copy.is_none();
            let color = cx.winui().color(foreground_key(common, is_selected));
            let header = headers[i].clone();
            let text_width = header.text_width;
            let text = canvas(
                |_, _, _| (),
                move |bounds, _, window, _| header.paint(bounds, header_size, color, window),
            )
            .absolute()
            .left(pad_l)
            .top_0()
            .w(px(text_width))
            .h(px(HEADER_HEIGHT));
            let element = div()
                .id(id)
                .absolute()
                .left(px(x))
                .top_0()
                .w(px(widths[i]))
                .h(px(HEADER_HEIGHT))
                .child(text);
            let picker = picker.clone();
            let element = track_pointer(element, &visual).when(!disabled, |d| {
                d.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    picker.pick(i, true, window, cx)
                })
            });
            row.push(element.into_any_element());
        }

        let pipe = (count > 0 && !disabled).then(|| {
            div()
                .absolute()
                .left(px(glide.pipe.0.value(now)))
                .bottom(px(PIPE_BOTTOM))
                .w(px(glide.pipe.1.value(now)))
                .h(px(PIPE_HEIGHT))
                .rounded(pipe_radius)
                .bg(pipe_fill)
        });

        let probe = {
            let state = state.clone();
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let width = bounds.size.width.as_f32();
                    if state.read(cx).headers.viewport != Some(width) {
                        let state = state.clone();
                        window.defer(cx, move |_, cx| {
                            state.update(cx, |s, cx| {
                                s.headers.viewport = Some(width);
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

        let buttons: Vec<AnyElement> = [(previous, false), (next, true)]
            .into_iter()
            .filter(|(show, _)| *show)
            .map(|(_, forward)| nav_button(&self.id, forward, picker.clone(), window, cx))
            .collect();

        let show_focus = !disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let hover_state = state.clone();
        let strip = div()
            .id(ElementId::NamedChild(
                Arc::new(self.id.clone()),
                "headers".into(),
            ))
            .track_focus(&focus)
            .relative()
            .flex_grow(1.)
            .flex_shrink(1.)
            .min_w_0()
            .h(px(HEADER_HEIGHT))
            .on_hover(move |hovered, window, cx| {
                let over = *hovered && !window.last_input_was_touch();
                hover_state.update(cx, |s, cx| {
                    s.pointer_over_headers = over;
                    cx.notify();
                });
            })
            .on_mouse_down(MouseButton::Left, {
                let focus = focus.clone();
                move |_, window, cx| {
                    if !disabled {
                        window.focus(&focus, cx);
                        window.prevent_default();
                    }
                }
            })
            .on_key_down({
                let picker = picker.clone();
                move |event: &KeyDownEvent, window, cx| {
                    let m = event.keystroke.modifiers;
                    if disabled || m.control || m.alt || m.platform {
                        return;
                    }
                    let moved = match event.keystroke.key.as_str() {
                        "left" => picker.step(false, window, cx),
                        "right" => picker.step(true, window, cx),
                        key @ ("home" | "end") => {
                            let to = if key == "home" {
                                0
                            } else {
                                count.saturating_sub(1)
                            };
                            picker.pick(to, false, window, cx);
                            true
                        }
                        _ => false,
                    };
                    if moved {
                        cx.stop_propagation();
                    }
                }
            })
            .child(probe)
            // gives the Pivot the headers' width where nothing else does
            .child(div().w(px(total)).h_0())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .overflow_hidden()
                    .children(row)
                    .children(pipe),
            )
            .children(buttons)
            .when(show_focus, |d| d.child(focus_rect([px(0.); 4], px(0.), cx)));

        let content = self.items.into_iter().nth(shown).map(|item| {
            div()
                .relative()
                .left(px(frame.content_dx))
                .opacity(frame.opacity)
                .flex_1()
                .flex()
                .flex_col()
                .pl(item_l)
                .pt(item_t)
                .pr(item_r)
                .pb(item_b)
                .children(item.children)
        });

        let title = self.title.map(|title| {
            div()
                .pl(title_l)
                .pt(title_t)
                .pr(title_r)
                .pb(title_b)
                .font_family(family)
                .font_weight(FontWeight::BOLD)
                .text_size(px(title_size))
                .line_height(px(TITLE_LINE_HEIGHT))
                .text_color(title_color)
                .child(title)
        });

        let mut root = div()
            .id(self.id)
            .flex()
            .flex_col()
            // narrower than its headers, it's the headers that give
            .max_w_full()
            .overflow_hidden()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let m = event.keystroke.modifiers;
                if disabled || !m.control || m.alt {
                    return;
                }
                let forward = match event.keystroke.key.as_str() {
                    "pagedown" => true,
                    "pageup" => false,
                    "tab" => !m.shift,
                    _ => return,
                };
                picker.step(forward, window, cx);
                cx.stop_propagation();
            })
            .children(title)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .children(self.left_header)
                    .child(strip)
                    .children(self.right_header),
            )
            .children(content);
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(viewport: f32, carousel: bool) -> Headers {
        Headers::new(vec![50., 80., 100., 90.], Some(viewport), carousel)
    }

    #[test]
    fn headers_that_fit_stay_put() {
        let h = headers(400., true);
        assert!(!h.dynamic);
    }

    #[test]
    fn the_carousel_slides_by_the_headers_passed() {
        let h = headers(200., true);
        assert!(h.dynamic);
        assert!(h.forward(3, 0, false));
        assert!(!h.forward(0, 3, false));
        assert_eq!(h.shift(3, 0, true), 90.);
        assert_eq!(h.shift(0, 3, false), 90.);
        assert_eq!(h.shift(0, 2, true), 130.);
    }

    #[test]
    fn scrolling_static_headers_reach_both_ends() {
        let h = headers(200., false);
        assert!(!h.dynamic);
        assert_eq!(h.scroll(0), 0.);
        assert_eq!(h.scroll(3), 320. - 200.);
    }
}
