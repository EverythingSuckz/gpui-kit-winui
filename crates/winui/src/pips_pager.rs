use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Axis, ElementId, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, ParentElement, Pixels,
    Refineable as _, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, div, px,
};

use crate::ActiveWinUiTheme as _;
use crate::button::focus_ring;
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, motion_ms, track_pointer};

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

/// When a navigation button is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PipsPagerButtonVisibility {
    Visible,
    /// Shown while the pointer is over the control.
    VisibleOnPointerOver,
    #[default]
    Collapsed,
}

/// Whether the navigation buttons wrap around past the first and last page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PipsPagerWrapMode {
    #[default]
    None,
    Wrap,
}

// PipsPagerNormalGlyphFontSize / PipsPagerSelectedGlyphFontSize are strings in the
// theme, so they live here. The pip glyph is the same for both states.
const GLYPH_NORMAL: f32 = 4.;
const GLYPH_SELECTED: f32 = 6.;
const PIP_GLYPH: &str = "\u{ea3b}";
// the horizontal buttons are the vertical chevrons rotated by -90, so the
// horizontal ones use the left and right glyphs directly
const PREVIOUS_HORIZONTAL: &str = "\u{edd9}";
const NEXT_HORIZONTAL: &str = "\u{edda}";
const PREVIOUS_VERTICAL: &str = "\u{eddb}";
const NEXT_VERTICAL: &str = "\u{eddc}";
// BringIntoView's centring scroll: the duration and curve are not in the
// template, this is a guess at the ScrollViewer's default.
const SCROLL_MS: u32 = 300;
const SCROLL_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);

/// A WinUI 3 PipsPager: a row (or column) of pips, one per page, with the
/// selected page drawn larger. The pips scroll so the selected one stays in
/// the middle, and optional previous/next buttons step through the pages.
#[derive(IntoElement)]
pub struct PipsPager {
    id: ElementId,
    number_of_pages: usize,
    selected_index: usize,
    max_visible_pips: usize,
    orientation: Axis,
    previous_visibility: PipsPagerButtonVisibility,
    next_visibility: PipsPagerButtonVisibility,
    wrap: PipsPagerWrapMode,
    on_change: Option<ChangeHandler>,
    style: StyleRefinement,
}

impl PipsPager {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            number_of_pages: 0,
            selected_index: 0,
            max_visible_pips: 5,
            orientation: Axis::Horizontal,
            previous_visibility: PipsPagerButtonVisibility::Collapsed,
            next_visibility: PipsPagerButtonVisibility::Collapsed,
            wrap: PipsPagerWrapMode::None,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn number_of_pages(mut self, pages: usize) -> Self {
        self.number_of_pages = pages;
        self
    }

    /// The selected page, from 0; clamped to the last page.
    pub fn selected_index(mut self, index: usize) -> Self {
        self.selected_index = index;
        self
    }

    /// How many pips are visible at once before the row scrolls; 5 by default.
    pub fn max_visible_pips(mut self, max: usize) -> Self {
        self.max_visible_pips = max;
        self
    }

    /// The pips' orientation: horizontal (the default) or vertical.
    pub fn vertical(mut self) -> Self {
        self.orientation = Axis::Vertical;
        self
    }

    pub fn previous_button_visibility(mut self, visibility: PipsPagerButtonVisibility) -> Self {
        self.previous_visibility = visibility;
        self
    }

    pub fn next_button_visibility(mut self, visibility: PipsPagerButtonVisibility) -> Self {
        self.next_visibility = visibility;
        self
    }

    pub fn wrap_mode(mut self, mode: PipsPagerWrapMode) -> Self {
        self.wrap = mode;
        self
    }

    /// Called with the new page when the user picks one, never with the page already selected.
    pub fn on_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Styled for PipsPager {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[derive(Default)]
struct PipsState {
    hovered: bool,
    // the pip the keyboard is on, when it differs from the selected one
    cursor: Option<usize>,
    scroll: f32,
    scroll_target: Option<f32>,
    scroll_track: Option<ScalarTrack>,
}

/// Theme values the pips and navigation buttons paint with.
struct Palette {
    pip_w: f32,
    pip_h: f32,
    nav: f32,
    nav_font: f32,
    nav_scale: f32,
    radius: Pixels,
    border: f32,
    symbol: SharedString,
    pip_fg: gpui_kit::Hsla,
    pip_fg_over: gpui_kit::Hsla,
    pip_fg_pressed: gpui_kit::Hsla,
    pip_fg_selected: gpui_kit::Hsla,
    pip_bg: gpui_kit::Hsla,
    pip_bg_over: gpui_kit::Hsla,
    pip_bg_pressed: gpui_kit::Hsla,
    pip_bg_selected: gpui_kit::Hsla,
    pip_border: gpui_kit::Hsla,
    pip_border_over: gpui_kit::Hsla,
    pip_border_pressed: gpui_kit::Hsla,
    pip_border_selected: gpui_kit::Hsla,
    nav_fg: gpui_kit::Hsla,
    nav_fg_over: gpui_kit::Hsla,
    nav_fg_pressed: gpui_kit::Hsla,
    nav_fg_disabled: gpui_kit::Hsla,
    nav_bg: gpui_kit::Hsla,
    nav_bg_over: gpui_kit::Hsla,
    nav_bg_pressed: gpui_kit::Hsla,
    nav_bg_disabled: gpui_kit::Hsla,
    focus_outer: gpui_kit::Hsla,
    focus_inner: gpui_kit::Hsla,
}

fn palette(cx: &App, vertical: bool) -> Palette {
    let t = cx.winui();
    let (pip_w, pip_h) = if vertical {
        (keys::PIPS_PAGER_VERTICAL_ORIENTATION_BUTTON_WIDTH, keys::PIPS_PAGER_VERTICAL_ORIENTATION_BUTTON_HEIGHT)
    } else {
        (keys::PIPS_PAGER_HORIZONTAL_ORIENTATION_BUTTON_WIDTH, keys::PIPS_PAGER_HORIZONTAL_ORIENTATION_BUTTON_HEIGHT)
    };
    Palette {
        pip_w: t.number(pip_w),
        pip_h: t.number(pip_h),
        nav: t.number(keys::PIPS_PAGER_NAVIGATION_BUTTON_WIDTH),
        nav_font: t.number(keys::PIPS_PAGER_NAVIGATION_BUTTON_FONT_SIZE),
        nav_scale: t.number(keys::PIPS_PAGER_NAVIGATION_BUTTON_SCALE_PRESSED),
        radius: t.radius(keys::CONTROL_CORNER_RADIUS),
        border: t.edges(keys::PIPS_PAGER_BUTTON_BORDER_THICKNESS)[0].as_f32(),
        symbol: t.symbol_font(),
        pip_fg: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_FOREGROUND),
        pip_fg_over: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_FOREGROUND_POINTER_OVER),
        pip_fg_pressed: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_FOREGROUND_PRESSED),
        pip_fg_selected: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_FOREGROUND_SELECTED),
        pip_bg: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BACKGROUND),
        pip_bg_over: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BACKGROUND_POINTER_OVER),
        pip_bg_pressed: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BACKGROUND_PRESSED),
        pip_bg_selected: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BACKGROUND_SELECTED),
        pip_border: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BORDER_BRUSH),
        pip_border_over: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BORDER_BRUSH_POINTER_OVER),
        pip_border_pressed: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BORDER_BRUSH_PRESSED),
        pip_border_selected: t.color(keys::PIPS_PAGER_SELECTION_INDICATOR_BORDER_BRUSH_SELECTED),
        nav_fg: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_FOREGROUND),
        nav_fg_over: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_FOREGROUND_POINTER_OVER),
        nav_fg_pressed: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_FOREGROUND_PRESSED),
        nav_fg_disabled: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_FOREGROUND_DISABLED),
        nav_bg: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_BACKGROUND),
        nav_bg_over: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_BACKGROUND_POINTER_OVER),
        nav_bg_pressed: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_BACKGROUND_PRESSED),
        nav_bg_disabled: t.color(keys::PIPS_PAGER_NAVIGATION_BUTTON_BACKGROUND_DISABLED),
        focus_outer: t.color(keys::FOCUS_STROKE_COLOR_OUTER),
        focus_inner: t.color(keys::FOCUS_STROKE_COLOR_INNER),
    }
}

/// One navigation button; disabled ones take no clicks.
fn nav_button(id: ElementId, glyph: &'static str, enabled: bool, p: &Palette, window: &mut Window, cx: &mut App) -> gpui_kit::Stateful<gpui_kit::Div> {
    let visual = VisualState::of(&id, window, cx);
    let state = visual.read(cx).common(!enabled);
    let (bg, fg) = match state {
        CommonState::Pressed => (p.nav_bg_pressed, p.nav_fg_pressed),
        CommonState::PointerOver => (p.nav_bg_over, p.nav_fg_over),
        CommonState::Disabled => (p.nav_bg_disabled, p.nav_fg_disabled),
        CommonState::Normal => (p.nav_bg, p.nav_fg),
    };
    let scale = if state == CommonState::Pressed { p.nav_scale } else { 1. };
    let button = div()
        .id(id)
        .w(px(p.nav))
        .h(px(p.nav))
        .rounded(p.radius)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .font_family(p.symbol.clone())
        .text_size(px(p.nav_font * scale))
        .text_color(fg)
        .child(glyph);
    track_pointer(button, &visual)
}

impl RenderOnce for PipsPager {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let pages = self.number_of_pages;
        let selected = if pages == 0 { 0 } else { self.selected_index.min(pages - 1) };
        let vertical = self.orientation == Axis::Vertical;
        let max_visible = self.max_visible_pips;
        let wrap = self.wrap == PipsPagerWrapMode::Wrap;
        let p = palette(cx, vertical);
        let scroll_ms = motion_ms(SCROLL_MS, cx);

        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-pips".into());
        let state = window.use_keyed_state(key, cx, |_, _| PipsState::default());
        let focus: FocusHandle = window.use_keyed_state(ElementId::NamedChild(Arc::new(self.id.clone()), "winui-pips-focus".into()), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        // the ring is for keyboard focus only, as WinUI shows focus visuals
        let focused = focus.is_focused(window) && window.last_input_was_keyboard();
        let (hovered, cursor) = {
            let s = state.read(cx);
            (s.hovered, s.cursor)
        };
        let effective = cursor.filter(|c| *c < pages).unwrap_or(selected);

        // L: the length of one pip along the row; every pip is the same size
        // here, since the selected glyph changes but not the pip's box.
        let pip_len = if vertical { p.pip_h } else { p.pip_w };
        let shown = max_visible.min(pages);
        let viewport_len = pip_len * shown as f32;
        let content_len = pip_len * pages as f32;
        let target = if pages == 0 {
            0.
        } else {
            (selected as f32 * pip_len + pip_len / 2. - viewport_len / 2.).clamp(0., (content_len - viewport_len).max(0.))
        };
        state.update(cx, |s, _| {
            if s.scroll_target != Some(target) {
                let from = s.scroll_track.as_ref().map_or(s.scroll, |t| t.value(now));
                s.scroll_track = Some(ScalarTrack {
                    from,
                    to: target,
                    start: now,
                    duration: Duration::from_millis(scroll_ms as u64),
                    ease: SCROLL_EASE,
                });
                s.scroll_target = Some(target);
            }
            if let Some(track) = s.scroll_track.as_ref()
                && track.done(now)
            {
                s.scroll = target;
                s.scroll_track = None;
            }
        });
        let scroll = {
            let s = state.read(cx);
            s.scroll_track.as_ref().map_or(s.scroll, |t| t.value(now))
        };
        if state.read(cx).scroll_track.is_some() {
            window.request_animation_frame();
        }

        // the navigation buttons: one more wrap case and the edges, as PipsPager's UpdateNavigationButtonVisualStates
        let generally = |hidden_on_edge: bool| (!hidden_on_edge || (wrap && pages > 1)) && pages != 0 && max_visible > 0;
        let nav_enabled = |visibility: PipsPagerButtonVisibility, hidden_on_edge: bool| {
            let general = generally(hidden_on_edge);
            let shown = general && (visibility == PipsPagerButtonVisibility::Visible || hovered);
            (shown, general)
        };
        let previous_hidden_on_edge = selected == 0;
        let next_hidden_on_edge = selected + 1 == pages;

        let select = {
            let on_change = self.on_change.clone();
            Rc::new(move |to: usize, window: &mut Window, cx: &mut App| {
                if to != selected
                    && let Some(handler) = on_change.as_ref()
                {
                    handler(&to, window, cx);
                }
            })
        };

        let mut pips = Vec::new();
        if pages > 0 {
            let first = (scroll / pip_len).floor().max(0.) as usize;
            let last = (((scroll + viewport_len) / pip_len).ceil() as usize).min(pages);
            for i in first..last {
                let pip_id = ElementId::NamedChild(Arc::new(self.id.clone()), format!("pip-{i}").into());
                let visual = VisualState::of(&pip_id, window, cx);
                let common = visual.read(cx).common(false);
                let is_selected = i == selected;
                let glyph_size = match (common, is_selected) {
                    (CommonState::Pressed, _) => GLYPH_NORMAL,
                    (CommonState::PointerOver, _) => GLYPH_SELECTED,
                    (_, true) => GLYPH_SELECTED,
                    _ => GLYPH_NORMAL,
                };
                let (bg, border, fg) = match common {
                    CommonState::Pressed => (p.pip_bg_pressed, p.pip_border_pressed, p.pip_fg_pressed),
                    CommonState::PointerOver => (p.pip_bg_over, p.pip_border_over, p.pip_fg_over),
                    _ if is_selected => (p.pip_bg_selected, p.pip_border_selected, p.pip_fg_selected),
                    _ => (p.pip_bg, p.pip_border, p.pip_fg),
                };
                let (x, y) = if vertical { (0., i as f32 * pip_len - scroll) } else { (i as f32 * pip_len - scroll, 0.) };
                let pip = div()
                    .id(pip_id.clone())
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(p.pip_w))
                    .h(px(p.pip_h))
                    .rounded(p.radius)
                    .bg(bg)
                    .border(px(p.border))
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(p.symbol.clone())
                    .text_size(px(glyph_size))
                    .text_color(fg)
                    .child(PIP_GLYPH)
                    .when(focused && effective == i, |pip| pip.shadow(focus_ring(p.focus_outer, p.focus_inner)));
                let select = select.clone();
                let state = state.clone();
                let pip = track_pointer(pip, &visual).on_click(move |_, window, cx| {
                    state.update(cx, |s, _| s.cursor = None);
                    select(i, window, cx);
                });
                pips.push(pip.into_any_element());
            }
        }

        let viewport = div()
            .relative()
            .overflow_hidden()
            .flex_none()
            .w(px(if vertical { p.pip_w } else { viewport_len }))
            .h(px(if vertical { viewport_len } else { p.pip_h }))
            .children(pips);

        let (prev_glyph, next_glyph) = if vertical { (PREVIOUS_VERTICAL, NEXT_VERTICAL) } else { (PREVIOUS_HORIZONTAL, NEXT_HORIZONTAL) };
        let mut prev_nav = None;
        if self.previous_visibility != PipsPagerButtonVisibility::Collapsed {
            let (shown, enabled) = nav_enabled(self.previous_visibility, previous_hidden_on_edge);
            let id = ElementId::NamedChild(Arc::new(self.id.clone()), "previous".into());
            let button = nav_button(id, prev_glyph, enabled, &p, window, cx);
            let button = button.when(!shown, |b| b.opacity(0.));
            let select = select.clone();
            let back = move |window: &mut Window, cx: &mut App| {
                if pages <= 1 {
                    return;
                }
                let mut to = selected.saturating_sub(1);
                if wrap && selected == 0 {
                    to = pages - 1;
                }
                select(to, window, cx);
            };
            let button = if enabled { button.on_click(move |_, window, cx| back(window, cx)) } else { button };
            prev_nav = Some(button.flex_none().into_any_element());
        }
        let mut next_nav = None;
        if self.next_visibility != PipsPagerButtonVisibility::Collapsed {
            let (shown, enabled) = nav_enabled(self.next_visibility, next_hidden_on_edge);
            let id = ElementId::NamedChild(Arc::new(self.id.clone()), "next".into());
            let button = nav_button(id, next_glyph, enabled, &p, window, cx);
            let button = button.when(!shown, |b| b.opacity(0.));
            let select = select.clone();
            let forward = move |window: &mut Window, cx: &mut App| {
                if pages <= 1 {
                    return;
                }
                let mut to = (selected + 1).min(pages - 1);
                if wrap && selected == pages - 1 {
                    to = 0;
                }
                select(to, window, cx);
            };
            let button = if enabled { button.on_click(move |_, window, cx| forward(window, cx)) } else { button };
            next_nav = Some(button.flex_none().into_any_element());
        }

        let key_state = state.clone();
        let key_select = select.clone();
        let focus_for_down = focus.clone();
        let mut root = div()
            .id(self.id.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .when(vertical, |r| r.flex_col())
            .when_some(prev_nav, |r, b| r.child(b))
            .child(viewport)
            .when_some(next_nav, |r, b| r.child(b))
            .on_hover({
                let state = state.clone();
                move |over, window, cx| {
                    let over = *over && !window.last_input_was_touch();
                    state.update(cx, |s, cx| {
                        s.hovered = over;
                        cx.notify();
                    });
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| window.focus(&focus_for_down, cx))
            .on_key_down(move |event, window, cx| {
                if pages == 0 {
                    return;
                }
                let (back, forward) = if vertical { ("up", "down") } else { ("left", "right") };
                let at = key_state.read(cx).cursor.filter(|c| *c < pages).unwrap_or(selected);
                let to = match event.keystroke.key.as_str() {
                    k if k == back => at.saturating_sub(1),
                    k if k == forward => (at + 1).min(pages - 1),
                    "enter" | "space" => {
                        cx.stop_propagation();
                        key_state.update(cx, |s, _| s.cursor = None);
                        key_select(at, window, cx);
                        return;
                    }
                    _ => return,
                };
                cx.stop_propagation();
                key_state.update(cx, |s, cx| {
                    s.cursor = Some(to);
                    cx.notify();
                });
            });
        root.style().refine(&self.style);
        root
    }
}
