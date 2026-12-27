//! WinUI 3's `SemanticZoom`: grouped items zoomed in, the list of groups zoomed out.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, Entity, FocusHandle, FontWeight, HitboxBehavior, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, ParentElement, Pixels, Refineable as _, RenderOnce, ScrollEvent,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Override};
use crate::tokens::keys;
use crate::visual::{Ease, focus_rect, motion_ms};
use crate::{Button, GridView, ListView, ScrollViewer, SelectionMode};
use crate::zoom::div;

// FadeInThemeAnimation / FadeOutThemeAnimation
const FADE_MS: u32 = 167;
// _zoomMin: the zoomed-in view shrinks to half its size, while the list of
// groups starts at twice its own
const ZOOM_MIN: f32 = 0.5;
// ScrollViewer's BringIntoViewport, fitted to frames of WinUI
const ZOOM_MS: u32 = 430;
const ZOOM_EASE: Ease = Ease::Bezier([0.224, 0.121, 0.028, 0.909]);
const FADE_DELAY_MS: f32 = 33.;
// ListViewItem: MinHeight 40, padding 16
const ROW_HEIGHT: f32 = 40.;
const ROW_PADDING: f32 = 16.;
// ZoomOutButtonVisible to Hidden: BeginTime 0:0:3
const BUTTON_LINGER: Duration = Duration::from_secs(3);
// the zoom-out button in generic.xaml
const BUTTON_GLYPH: &str = "\u{e0b8}";
const BUTTON_SIZE: f32 = 12.;
const BUTTON_FONT: f32 = 4.;
const BUTTON_MARGIN: f32 = 19.;
// GridViewHeaderItem: MinHeight 44 and a bottom margin of 4, padding 12,8,12,0
const HEADER_HEIGHT: f32 = 48.;
const HEADER_MIN_HEIGHT: f32 = 44.;
const HEADER_PADDING: f32 = 12.;
const HEADER_PADDING_TOP: f32 = 8.;
// SubtitleTextBlockStyle
const HEADER_FONT: f32 = 20.;
const HEADER_LINE: f32 = 28.;
// GridViewItem's margin, right and bottom
const ITEM_GAP: f32 = 4.;

type ItemBuilder = Rc<dyn Fn(usize, usize, f32, &mut Window, &mut App) -> AnyElement>;

/// A group: its header and how many items it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct SemanticZoomGroup {
    pub title: SharedString,
    pub len: usize,
}

impl SemanticZoomGroup {
    pub fn new(title: impl Into<SharedString>, len: usize) -> Self {
        Self { title: title.into(), len }
    }
}

/// A WinUI 3 `SemanticZoom` over grouped items: a wrapping grid under group
/// headers, and zoomed out, a list of the groups. Clicking a header, ctrl+wheel
/// or ctrl with plus and minus change views; picking a group jumps to it.
#[derive(IntoElement)]
pub struct SemanticZoom {
    id: ElementId,
    groups: Vec<SemanticZoomGroup>,
    item: ItemBuilder,
    item_size: (f32, f32),
    zoom_out_button: bool,
    style: StyleRefinement,
}

impl SemanticZoom {
    /// `item` builds item `index` of group `group`, each `item_size` large, at
    /// the scale it is given: gpui can't scale elements, so while the views
    /// change items lay themselves out smaller. It is 1 the rest of the time.
    pub fn new(
        id: impl Into<ElementId>,
        groups: impl IntoIterator<Item = SemanticZoomGroup>,
        item_size: (f32, f32),
        item: impl Fn(usize, usize, f32, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            groups: groups.into_iter().collect(),
            item: Rc::new(item),
            item_size,
            zoom_out_button: false,
            style: StyleRefinement::default(),
        }
    }

    /// `IsZoomOutButtonEnabled` (off in WinUI's default style).
    pub fn zoom_out_button(mut self, enabled: bool) -> Self {
        self.zoom_out_button = enabled;
        self
    }
}

impl Styled for SemanticZoom {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// A change of views in progress.
#[derive(Clone, Copy)]
struct Change {
    at: Instant,
    /// The zoom factor and the zoomed-in view's opacity it set out from.
    from: (f32, f32),
}

impl Change {
    /// The zoom factor and the zoomed-in view's opacity, and whether they have
    /// arrived.
    fn frame(&self, zoomed_in: bool, elapsed_ms: f32) -> (f32, f32, bool) {
        let (zoom, fade) = if zoomed_in { (1., 1.) } else { (ZOOM_MIN, 0.) };
        let moved = ZOOM_EASE.apply((elapsed_ms / ZOOM_MS as f32).clamp(0., 1.));
        let faded = ((elapsed_ms - FADE_DELAY_MS) / FADE_MS as f32).clamp(0., 1.);
        let between = |from: f32, to: f32, t: f32| from + (to - from) * t;
        (between(self.from.0, zoom, moved), between(self.from.1, fade, faded), elapsed_ms >= ZOOM_MS as f32)
    }
}

struct ZoomState {
    zoomed_in: bool,
    change: Option<Change>,
    /// The zoomed-in view's scrolling.
    handle: ScrollHandle,
    /// The list of groups' scrolling.
    list: ScrollHandle,
    bounds: Bounds<Pixels>,
    /// When the zoom-out button came up, and the pointer last moved.
    button: Option<(Instant, Instant)>,
    wake_at: Option<Instant>,
    focus: FocusHandle,
    headers: Vec<FocusHandle>,
}

impl ZoomState {
    /// Changes views; true when that changed anything.
    fn show(&mut self, zoomed_in: bool) -> bool {
        if self.zoomed_in == zoomed_in {
            return false;
        }
        let now = Instant::now();
        // turned round halfway, it goes back from where it had got to
        let from = match &self.change {
            Some(change) => {
                let (zoom, fade, _) = change.frame(self.zoomed_in, now.saturating_duration_since(change.at).as_secs_f32() * 1000.);
                (zoom, fade)
            }
            None if self.zoomed_in => (1., 1.),
            None => (ZOOM_MIN, 0.),
        };
        if !zoomed_in && self.change.is_none() {
            self.list.set_offset(point(px(0.), px(0.)));
        }
        self.zoomed_in = zoomed_in;
        self.change = Some(Change { at: now, from });
        self.button = None;
        true
    }
}

fn columns(width: f32, item_width: f32) -> usize {
    ((width / (item_width + ITEM_GAP)) as usize).max(1)
}

fn group_height(len: usize, columns: usize, item_height: f32) -> f32 {
    HEADER_HEIGHT + len.div_ceil(columns) as f32 * (item_height + ITEM_GAP)
}

/// Where group `group` starts in the zoomed-in view.
fn group_top(groups: &[SemanticZoomGroup], group: usize, columns: usize, item_height: f32) -> f32 {
    groups[..group].iter().map(|g| group_height(g.len, columns, item_height)).sum()
}

/// The header stuck to the top at `offset`, and how far up the next one has
/// pushed it.
fn stuck_header(groups: &[SemanticZoomGroup], columns: usize, item_height: f32, offset: f32) -> Option<(usize, f32)> {
    if offset <= 0. {
        return None;
    }
    let mut top = 0.;
    for (g, group) in groups.iter().enumerate() {
        let next = top + group_height(group.len, columns, item_height);
        if offset < next {
            return Some((g, (next - offset - HEADER_HEIGHT).min(0.)));
        }
        top = next;
    }
    None
}

fn set_view(state: &Entity<ZoomState>, zoomed_in: bool, window: &mut Window, cx: &mut App) {
    if state.update(cx, |s, _| s.show(zoomed_in)) {
        let focus = state.read(cx).focus.clone();
        window.focus(&focus, cx);
        window.refresh();
    }
}

impl RenderOnce for SemanticZoom {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-semantic-zoom".into());
        let state: Entity<ZoomState> = window.use_keyed_state(key, cx, |_, cx| ZoomState {
            zoomed_in: true,
            change: None,
            handle: ScrollHandle::new(),
            list: ScrollHandle::new(),
            bounds: Bounds::default(),
            button: None,
            wake_at: None,
            focus: cx.focus_handle(),
            headers: Vec::new(),
        });
        let missing = self.groups.len().saturating_sub(state.read(cx).headers.len());
        if missing > 0 {
            let new: Vec<FocusHandle> = (0..missing).map(|_| cx.focus_handle().tab_stop(true)).collect();
            state.update(cx, |s, _| s.headers.extend(new));
        }

        let (zoomed_in, change, focus) = {
            let s = state.read(cx);
            (s.zoomed_in, s.change, s.focus.clone())
        };
        let changing = change
            .filter(|_| motion_ms(ZOOM_MS, cx) > 0)
            .map(|change| change.frame(zoomed_in, change.at.elapsed().as_secs_f32() * 1000.))
            .filter(|(.., done)| !done);
        let views: Vec<AnyElement> = match changing {
            Some((zoom, fade, _)) => {
                window.request_animation_frame();
                let size = state.read(cx).bounds.size;
                [(false, zoom / ZOOM_MIN, 1. - fade), (true, zoom, fade)]
                    .into_iter()
                    .filter(|(.., opacity)| *opacity > 0.)
                    .map(|(view, scale, opacity)| {
                        let content = if view { self.items_at(&state, scale, window, cx) } else { self.groups_at(&state, scale, cx) };
                        // about the middle of the control
                        div()
                            .absolute()
                            .left(size.width * (1. - scale) / 2.)
                            .top(size.height * (1. - scale) / 2.)
                            .w(size.width * scale)
                            .h(size.height * scale)
                            .overflow_hidden()
                            .opacity(opacity)
                            .children(content)
                            .into_any_element()
                    })
                    .collect()
            }
            None => {
                if change.is_some() {
                    state.update(cx, |s, _| s.change = None);
                }
                let content = if zoomed_in { self.zoomed_in(&state, window, cx) } else { self.zoomed_out(&state, cx) };
                vec![div().absolute().inset_0().child(content).into_any_element()]
            }
        };
        let button = (self.zoom_out_button && zoomed_in).then(|| self.button(&state, window, cx)).flatten();

        let keys_state = state.clone();
        let mut root = div().id(self.id.clone()).relative().overflow_hidden();
        root.style().refine(&self.style);
        root.track_focus(&focus)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if !event.keystroke.modifiers.control {
                    return;
                }
                let zoomed_in = match event.keystroke.key.as_str() {
                    "-" | "subtract" => false,
                    "+" | "=" | "add" => true,
                    _ => return,
                };
                if keys_state.read(cx).zoomed_in != zoomed_in {
                    set_view(&keys_state, zoomed_in, window, cx);
                    cx.stop_propagation();
                }
            })
            .child(input_canvas(state.clone(), self.zoom_out_button))
            .children(views)
            .children(button)
    }
}

impl SemanticZoom {
    /// The grouped GridView, headers sticking as in an `ItemsWrapGrid`. Groups
    /// out of sight keep their room without being built.
    fn zoomed_in(&self, state: &Entity<ZoomState>, window: &mut Window, cx: &mut App) -> AnyElement {
        let (handle, bounds, headers) = {
            let s = state.read(cx);
            (s.handle.clone(), s.bounds, s.headers.clone())
        };
        let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
        let columns = columns(width, self.item_size.0);
        let offset = -handle.offset().y.as_f32();
        let seen = offset - height..offset + 2. * height;
        // gpui clamps the offset only as it lays out
        let total = group_top(&self.groups, self.groups.len(), columns, self.item_size.1);
        let stuck = stuck_header(&self.groups, columns, self.item_size.1, offset.min(total - height));
        let item_width = if width > 0. { self.item_size.0.min(width - ITEM_GAP) } else { self.item_size.0 };
        let mut top = 0.;
        let groups: Vec<AnyElement> = self
            .groups
            .iter()
            .enumerate()
            .map(|(g, group)| {
                let tall = group_height(group.len, columns, self.item_size.1);
                let shown = top < seen.end && top + tall > seen.start;
                top += tall;
                if !shown {
                    return div().flex_none().h(px(tall)).into_any_element();
                }
                let size = (px(item_width), px(self.item_size.1));
                let items: Vec<_> = (0..group.len)
                    .map(|i| div().w(size.0).h(size.1).overflow_hidden().child((self.item)(g, i, 1., window, cx)))
                    .collect();
                let id = ElementId::NamedChild(Arc::new(self.id.clone()), format!("group-{g}").into());
                div()
                    .flex_none()
                    .h(px(tall))
                    .flex()
                    .flex_col()
                    .child(match stuck {
                        // the stuck copy stands in for it
                        Some((s, _)) if s == g => div().flex_none().h(px(HEADER_HEIGHT)).into_any_element(),
                        _ => header(state, g, group.title.clone(), &headers[g], window, cx),
                    })
                    .child(GridView::new(id).selection_mode(SelectionMode::None).max_columns(columns).items(items))
                    .into_any_element()
            })
            .collect();
        let id = ElementId::NamedChild(Arc::new(self.id.clone()), "zoomed-in".into());
        let viewer = ScrollViewer::new(id).track_scroll(&handle).children(groups);
        let clip = stuck.map_or(0., |(_, y)| y + HEADER_HEIGHT);
        let overlay = stuck.map(|(g, y)| {
            let copy = header(state, g, self.groups[g].title.clone(), &headers[g], window, cx);
            let slot = div().absolute().top(px(y)).left_0().right_0().child(copy);
            div().absolute().top_0().left_0().right_0().h(px(clip)).overflow_hidden().child(slot)
        });
        // items scrolling under the stuck header are hidden: the viewer keeps
        // its size inside a clip that starts below it
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(clip))
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .overflow_hidden()
                    .child(viewer.absolute().top(px(-clip)).bottom_0().left_0().right_0()),
            )
            .children(overlay)
            .into_any_element()
    }

    /// What shows of the zoomed-in view at `scale`, without its controls.
    fn items_at(&self, state: &Entity<ZoomState>, scale: f32, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let (handle, bounds) = {
            let s = state.read(cx);
            (s.handle.clone(), s.bounds)
        };
        let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
        let columns = columns(width, self.item_size.0);
        let total = group_top(&self.groups, self.groups.len(), columns, self.item_size.1);
        let offset = (-handle.offset().y.as_f32()).min(total - height).max(0.);
        let stuck = stuck_header(&self.groups, columns, self.item_size.1, offset);
        let clip = stuck.map_or(0., |(_, y)| y + HEADER_HEIGHT);
        let (item_width, item_height) = (self.item_size.0.min(width - ITEM_GAP), self.item_size.1);
        let mut top = -offset;
        let mut shown = Vec::new();
        for (g, group) in self.groups.iter().enumerate() {
            let tall = group_height(group.len, columns, item_height);
            if top < height && top + tall > 0. {
                if stuck.is_none_or(|(s, _)| s != g) {
                    shown.push(group_title(group.title.clone(), HEADER_PADDING, top + HEADER_PADDING_TOP - clip, scale, cx));
                }
                for i in 0..group.len {
                    let y = top + HEADER_HEIGHT + (i / columns) as f32 * (item_height + ITEM_GAP);
                    if y >= height || y + item_height <= clip {
                        continue;
                    }
                    let item = div()
                        .absolute()
                        .left(px((i % columns) as f32 * (item_width + ITEM_GAP) * scale))
                        .top(px((y - clip) * scale))
                        .w(px(item_width * scale))
                        .h(px(item_height * scale))
                        .overflow_hidden()
                        .child((self.item)(g, i, scale, window, cx));
                    shown.push(item.into_any_element());
                }
            }
            top += tall;
        }
        let items = div().absolute().top(px(clip * scale)).bottom_0().left_0().right_0().overflow_hidden().children(shown);
        let header = stuck.map(|(g, y)| group_title(self.groups[g].title.clone(), HEADER_PADDING, y + HEADER_PADDING_TOP, scale, cx));
        std::iter::once(items.into_any_element()).chain(header).collect()
    }

    /// What shows of the list of groups at `scale`.
    fn groups_at(&self, state: &Entity<ZoomState>, scale: f32, cx: &App) -> Vec<AnyElement> {
        let s = state.read(cx);
        let (offset, height) = (s.list.offset().y.as_f32(), s.bounds.size.height.as_f32());
        let rows = self.groups.iter().enumerate().filter_map(|(i, group)| {
            let y = i as f32 * ROW_HEIGHT + offset;
            (y < height && y + ROW_HEIGHT > 0.)
                .then(|| group_title(group.title.clone(), ROW_PADDING, y + (ROW_HEIGHT - HEADER_LINE) / 2., scale, cx))
        });
        rows.collect()
    }

    /// The ListView of groups. Picking one scrolls the grid so that its header
    /// comes up where the group was picked.
    fn zoomed_out(&self, state: &Entity<ZoomState>, cx: &mut App) -> AnyElement {
        let text = cx.winui().color(keys::TEXT_FILL_COLOR_PRIMARY_BRUSH);
        let items = self.groups.iter().map(|group| {
            div()
                .text_size(px(HEADER_FONT))
                .line_height(px(HEADER_LINE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text)
                .child(group.title.clone())
        });
        let list = state.read(cx).list.clone();
        let (groups, item_size, state) = (self.groups.clone(), self.item_size, state.clone());
        let id = ElementId::NamedChild(Arc::new(self.id.clone()), "zoomed-out".into());
        ListView::new(id)
            .track_scroll(&list)
            .selection_mode(SelectionMode::None)
            .items(items)
            .on_item_click(move |group, window, cx| {
                let s = state.read(cx);
                let columns = columns(s.bounds.size.width.as_f32(), item_size.0);
                let picked = if window.last_input_was_keyboard() {
                    0.
                } else {
                    (window.mouse_position().y - s.bounds.top()).as_f32() - HEADER_HEIGHT / 2.
                };
                // gpui holds this to the content as it lays out
                let to = (group_top(&groups, group, columns, item_size.1) - picked.max(0.)).max(0.);
                s.handle.set_offset(point(px(0.), px(-to)));
                set_view(&state, true, window, cx);
            })
            .size_full()
            .into_any_element()
    }

    /// The zoom-out button: up while the pointer moves, gone 3s after.
    fn button(&self, state: &Entity<ZoomState>, window: &mut Window, cx: &mut App) -> Option<crate::zoom::Div> {
        let (shown, moved) = state.read(cx).button?;
        let now = Instant::now();
        let fade = Duration::from_millis(motion_ms(FADE_MS, cx) as u64);
        let ramp = |since: Instant| {
            if fade.is_zero() {
                1.
            } else {
                (now.saturating_duration_since(since).as_secs_f32() / fade.as_secs_f32()).min(1.)
            }
        };
        let leaving = moved + BUTTON_LINGER;
        let opacity = if now < leaving { ramp(shown) } else { 1. - ramp(leaving) };
        if now >= leaving + fade {
            state.update(cx, |s, _| s.button = None);
            return None;
        }
        if opacity < 1. {
            window.request_animation_frame();
        } else if state.read(cx).wake_at.is_none_or(|at| at <= now) {
            state.update(cx, |s, _| s.wake_at = Some(leaving));
            let view = window.current_view();
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor().timer(leaving.saturating_duration_since(Instant::now())).await;
                    cx.update(|_, cx| cx.notify(view)).ok();
                })
                .detach();
        }
        let click = state.clone();
        let id = ElementId::NamedChild(Arc::new(self.id.clone()), "zoom-out".into());
        let button = Button::new(id)
            .override_part(None, CONTROL, "Padding", Override::Number(0.))
            .w(px(BUTTON_SIZE))
            .h(px(BUTTON_SIZE))
            .min_w_0()
            .min_h_0()
            .on_click(move |_, window, cx| set_view(&click, false, window, cx))
            .child(
                div()
                    .font_family(cx.winui().symbol_font())
                    .text_size(px(BUTTON_FONT))
                    .line_height(px(BUTTON_FONT))
                    .child(BUTTON_GLYPH),
            );
        Some(div().absolute().right(px(BUTTON_MARGIN)).bottom(px(BUTTON_MARGIN)).opacity(opacity).occlude().child(button))
    }
}

/// A group's title on its own, its place and size scaled.
fn group_title(title: SharedString, x: f32, y: f32, scale: f32, cx: &App) -> AnyElement {
    div()
        .absolute()
        .left(px(x * scale))
        .top(px(y * scale))
        .whitespace_nowrap()
        .text_size(px(HEADER_FONT * scale))
        .line_height(px(HEADER_LINE * scale))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.winui().color(keys::TEXT_FILL_COLOR_PRIMARY_BRUSH))
        .child(title)
        .into_any_element()
}

/// A group's header: clicking it, or Enter and Space on it, zooms out.
fn header(state: &Entity<ZoomState>, group: usize, title: SharedString, focus: &FocusHandle, window: &Window, cx: &App) -> AnyElement {
    let ring = focus.is_focused(window) && window.last_input_was_keyboard();
    let text = cx.winui().color(keys::TEXT_FILL_COLOR_PRIMARY_BRUSH);
    let (click, press) = (state.clone(), state.clone());
    div()
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .child(
            div()
                .id(("winui-semantic-zoom-header", group))
                .relative()
                .h(px(HEADER_MIN_HEIGHT))
                .px(px(HEADER_PADDING))
                .pt(px(HEADER_PADDING_TOP))
                .track_focus(focus)
                .text_size(px(HEADER_FONT))
                .line_height(px(HEADER_LINE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text)
                .child(title)
                .when(ring, |d| d.child(focus_rect([px(0.); 4], px(0.), cx)))
                .on_click(move |_, window, cx| set_view(&click, false, window, cx))
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    // gpui's own click covers Enter; Space toggles too
                    if event.keystroke.key == "space" {
                        set_view(&press, false, window, cx);
                        cx.stop_propagation();
                    }
                }),
        )
        .into_any_element()
}

/// Measures the control, and takes ctrl+wheel, presses and pointer movement.
fn input_canvas(state: Entity<ZoomState>, has_button: bool) -> impl IntoElement {
    let measured = state.clone();
    canvas(
        move |bounds, window, cx| {
            if measured.read(cx).bounds != bounds {
                measured.update(cx, |s, _| s.bounds = bounds);
                window.request_animation_frame();
            }
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        },
        move |_: Bounds<Pixels>, hitbox, window, _| {
            let (wheel_state, wheel_box) = (state.clone(), hitbox.clone());
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                let lines = event.delta.pixel_delta(px(1.)).y.as_f32();
                if phase == DispatchPhase::Capture && wheel_box.is_hovered(window) && event.modifiers.control && lines != 0. {
                    set_view(&wheel_state, lines > 0., window, cx);
                    cx.stop_propagation();
                }
            });
            let (down_state, down_box) = (state.clone(), hitbox.clone());
            window.on_mouse_event(move |event: &gpui_kit::MouseDownEvent, phase, window, cx| {
                // focus inside is what ctrl+plus and minus need
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left && down_box.is_hovered(window) {
                    let focus = down_state.read(cx).focus.clone();
                    if !focus.contains_focused(window, cx) {
                        window.focus(&focus, cx);
                    }
                }
            });
            if !has_button {
                return;
            }
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) || !state.read(cx).zoomed_in {
                    return;
                }
                let now = Instant::now();
                let up = state.read(cx).button.is_some_and(|(_, moved)| now < moved + BUTTON_LINGER);
                state.update(cx, |s, _| s.button = Some((s.button.filter(|_| up).map_or(now, |b| b.0), now)));
                if !up {
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_stack_as_the_gallery_shows() {
        // 1117 wide holds three 324 items with their margin
        assert_eq!(columns(1117., 324.), 3);
        assert_eq!(columns(200., 324.), 1);
        let groups = [SemanticZoomGroup::new("Fundamentals", 7), SemanticZoomGroup::new("Design", 5)];
        // the header and three rows of 73
        assert_eq!(group_top(&groups, 1, 3, 69.), 48. + 3. * 73.);
        assert_eq!(group_height(5, 3, 69.), 48. + 2. * 73.);
    }

    #[test]
    fn views_change_as_winui_does() {
        let zooming_out = Change { at: Instant::now(), from: (1., 1.) };
        // the zoom factors read off WinUI's frames, from when it starts moving
        for (ms, zoom) in [(61., 0.858), (93., 0.748), (123., 0.679), (186., 0.603), (279., 0.536), (372., 0.508)] {
            assert!((zooming_out.frame(false, ms).0 - zoom).abs() < 0.015, "{ms}: {}", zooming_out.frame(false, ms).0);
        }
        assert_eq!(zooming_out.frame(false, 500.), (ZOOM_MIN, 0., true));
        // turned round, it starts where it was
        let back = Change { at: Instant::now(), from: (0.7, 0.4) };
        assert_eq!(back.frame(true, 0.), (0.7, 0.4, false));
        assert_eq!(back.frame(true, 500.), (1., 1., true));
    }

    #[test]
    fn the_next_header_pushes_the_stuck_one() {
        let groups = [SemanticZoomGroup::new("Fundamentals", 7), SemanticZoomGroup::new("Design", 5)];
        assert_eq!(stuck_header(&groups, 3, 69., 0.), None);
        assert_eq!(stuck_header(&groups, 3, 69., 10.), Some((0, 0.)));
        // the first group is 267 tall
        assert_eq!(stuck_header(&groups, 3, 69., 250.), Some((0, -31.)));
        assert_eq!(stuck_header(&groups, 3, 69., 267.), Some((1, 0.)));
    }
}
