//! WinUI 3's `AnnotatedScrollBar`: a rail of labels beside a [`crate::ScrollView`].

use std::rc::Rc;
use std::sync::Arc;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, App, Bounds, DispatchPhase, ElementId, Entity, FontWeight, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Refineable as _, RenderOnce, SharedString, StyleRefinement, Styled, TextRun, TouchPhase,
    Window, anchored, canvas, deferred, font, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::Override;
use crate::tokens::keys;
use crate::touch::on_touch_drag;
use crate::visual::{POPUP, motion_ms};
use crate::{RepeatButton, ScrollViewState, ScrollingAnimation};
use crate::zoom::div;

// AnnotatedScrollBar_themeresources
const THUMB_W: f32 = 30.;
const THUMB_H: f32 = 3.;
const MIN_WIDTH: f32 = 44.; // LabelsGridMinWidth
const TIP_MAX_WIDTH: f32 = 360.;
const TIP_MIN_HEIGHT: f32 = 40.;
const ARROW_UP: &str = "\u{eddb}";
const ARROW_DOWN: &str = "\u{eddc}";
// the repeat buttons: DefaultRepeatButtonStyle's padding round an 8px glyph
const BUTTON_W: f32 = 30.;
const BUTTON_H: f32 = 19.;
// LabelTemplate: a BodyTextBlockStyle line with margins -5 and -2
const LINE: f32 = 20.;
const LABEL_RISE: f32 = 5.;
const LABEL_HEIGHT: f32 = LINE - LABEL_RISE - 2.;
// s_defaultViewportToSmallChangeRatio
const VIEWPORT_PER_SMALL_CHANGE: f32 = 8.;
// the ToolTip's open fade (FadeInThemeAnimation)
const TIP_FADE_MS: u32 = 167;

/// A marker on the rail: `content` shown level with `scroll_offset`.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotatedScrollBarLabel {
    pub content: SharedString,
    pub scroll_offset: f32,
}

impl AnnotatedScrollBarLabel {
    pub fn new(content: impl Into<SharedString>, scroll_offset: f32) -> Self {
        Self { content: content.into(), scroll_offset }
    }
}

type DetailLabel = Rc<dyn Fn(f32) -> SharedString>;

/// A WinUI 3 `AnnotatedScrollBar`, driving the view whose state it is given.
#[derive(IntoElement)]
pub struct AnnotatedScrollBar {
    id: ElementId,
    view: Entity<ScrollViewState>,
    labels: Vec<AnnotatedScrollBarLabel>,
    detail_label: Option<DetailLabel>,
    style: StyleRefinement,
}

impl AnnotatedScrollBar {
    pub fn new(id: impl Into<ElementId>, view: &Entity<ScrollViewState>) -> Self {
        Self { id: id.into(), view: view.clone(), labels: Vec::new(), detail_label: None, style: StyleRefinement::default() }
    }

    pub fn labels(mut self, labels: impl IntoIterator<Item = AnnotatedScrollBarLabel>) -> Self {
        self.labels = labels.into_iter().collect();
        self
    }

    /// `DetailLabelRequested`: the tip's text for the offset under the pointer.
    pub fn detail_label(mut self, label: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.detail_label = Some(Rc::new(label));
        self
    }
}

impl Styled for AnnotatedScrollBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[derive(Default)]
struct RailState {
    /// The rail's bounds, the scrollable height and the viewport as last laid out.
    layout: (Bounds<Pixels>, f32, f32),
    hover: Option<f32>,
    dragging: bool,
    shown: Option<Instant>,
}

/// Rail pixels per pixel of scroll offset (`UpdateScrollOffsetToLabelOffsetFactor`).
fn rail_factor(rail: f32, scrollable: f32, viewport: f32) -> f32 {
    let scrollable = if scrollable == 0. { 1. } else { scrollable };
    (rail - THUMB_H) / scrollable * (1. - viewport / (viewport + scrollable))
}

/// Which labels show (`CollapseCollidingAndOutOfBoundsLabels`): the last wins
/// a collision, except against the first.
fn visible_labels(tops: &[f32], height: f32, rail: f32) -> Vec<bool> {
    let mut visible = vec![true; tops.len()];
    let (mut previous_top, mut previous) = (-1f32, tops.len());
    for i in (0..tops.len()).rev() {
        let (top, bottom) = (tops[i], tops[i] + height);
        if top < 0. || bottom > rail {
            visible[i] = false;
        } else if previous_top >= 0. && previous_top <= bottom {
            let collapse = if i == 0 && previous + 1 < tops.len() { previous } else { i };
            visible[collapse] = false;
        } else {
            (previous_top, previous) = (top, i);
        }
    }
    visible
}

impl RenderOnce for AnnotatedScrollBar {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-annotated-scroll-bar".into());
        let state: Entity<RailState> = window.use_keyed_state(key, cx, |_, _| RailState::default());
        let (bounds, scrollable, viewport) = state.read(cx).layout;
        let rail = bounds.size.height.as_f32();
        let factor = rail_factor(rail, scrollable, viewport);
        let offset = self.view.read(cx).offset().1;
        let width = self.width(window, cx);

        let tops: Vec<f32> = self.labels.iter().map(|l| l.scroll_offset * factor).collect();
        let visible = visible_labels(&tops, LABEL_HEIGHT, rail);
        let theme = cx.winui();
        let text = theme.color(keys::TEXT_FILL_COLOR_PRIMARY_BRUSH);
        let accent = theme.color(keys::VERTICAL_THUMB_BRUSH);
        let ghost = theme.color(keys::ACCENT_FILL_COLOR_DISABLED_BRUSH);
        let labels = std::mem::take(&mut self.labels).into_iter().zip(tops).zip(visible).filter(|(_, shows)| *shows).map(
            |((label, top), _)| {
                div()
                    .absolute()
                    .right_0()
                    .top(px(top - LABEL_RISE))
                    .whitespace_nowrap()
                    .text_size(px(14.))
                    .line_height(px(LINE))
                    .text_color(text)
                    .child(label.content)
            },
        );
        let thumb = |top: f32, color| div().absolute().right_0().top(px(top)).w(px(THUMB_W)).h(px(THUMB_H)).rounded(px(1.5)).bg(color);
        let hover = state.read(cx).hover;
        let tip = hover.and_then(|y| {
            let label = self.detail_label.as_ref()?;
            let value = (y / factor).min(scrollable + viewport);
            (rail > 0.).then(|| detail_tip(label(value), point(bounds.right() + px(1.), bounds.top() + px(y)), &state, window, cx))
        });

        let grid = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .children(labels)
            .children(hover.map(|y| thumb(y, ghost)))
            .when(rail > 0., |d| d.child(thumb(offset * factor, accent)))
            .child(rail_input(state.clone(), self.view.clone()))
            .children(tip);
        let mut bar = div().flex().flex_col().items_end().w(px(width));
        bar.style().refine(&self.style);
        bar.child(self.button("winui-annotated-up", ARROW_UP, -1., cx))
            .child(grid)
            .child(self.button("winui-annotated-down", ARROW_DOWN, 1., cx))
    }
}

impl AnnotatedScrollBar {
    /// The widest label, at least `LabelsGridMinWidth`.
    fn width(&self, window: &Window, cx: &App) -> f32 {
        let family = cx.winui().font_family.clone();
        self.labels.iter().fold(MIN_WIDTH, |width, label| {
            let run = TextRun {
                len: label.content.len(),
                font: font(family.clone()),
                color: gpui_kit::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(label.content.clone(), px(14.), &[run], None);
            width.max(line.width.as_f32().ceil())
        })
    }

    /// An arrow: scrolls an eighth of the view, by `direction`.
    fn button(&self, name: &'static str, glyph: &'static str, direction: f32, cx: &App) -> RepeatButton {
        let id = ElementId::NamedChild(Arc::new(self.id.clone()), name.into());
        let view = self.view.clone();
        let theme = cx.winui();
        let part = "ContentPresenter";
        let mut button = RepeatButton::new(id)
            .override_part(None, part, "BorderThickness", Override::Number(0.))
            .override_part(None, crate::templates::CONTROL, "Padding", Override::Number(0.))
            .w(px(BUTTON_W))
            .h(px(BUTTON_H))
            .min_h(px(16.));
        for (state, foreground) in [
            (None, keys::SCROLL_BUTTON_FOREGROUND),
            (Some("PointerOver"), keys::SCROLL_BUTTON_FOREGROUND_POINTER_OVER),
            (Some("Pressed"), keys::SCROLL_BUTTON_FOREGROUND_PRESSED),
        ] {
            button = button
                .override_part(state, part, "Background", Override::Resource(keys::SCROLL_BUTTON_BACKGROUND.into()))
                .override_part(state, part, "BorderBrush", Override::Resource(keys::SCROLL_BUTTON_BORDER_BRUSH.into()))
                .override_part(state, part, "Foreground", Override::Resource(foreground.into()));
        }
        button
            .on_click(move |_, cx| {
                view.update(cx, |view, cx| {
                    let change = direction * view.viewport().1 / VIEWPORT_PER_SMALL_CHANGE;
                    view.glide_by(0., change, cx);
                })
            })
            .child(div().font_family(theme.symbol_font()).text_size(px(8.)).line_height(px(8.)).child(glyph))
    }
}

/// The detail label's tool tip, above the pointer and left of the thumb.
fn detail_tip(
    text: SharedString,
    corner: gpui_kit::Point<Pixels>,
    state: &Entity<RailState>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let shown = state.read(cx).shown.unwrap_or_else(Instant::now);
    let ms = motion_ms(TIP_FADE_MS, cx);
    let t = if ms == 0 { 1. } else { (shown.elapsed().as_secs_f32() * 1000. / ms as f32).min(1.) };
    if t < 1. {
        window.request_animation_frame();
    }
    let bubble = crate::tool_tip::bubble(text, cx)
        .flex()
        .items_center()
        .min_h(px(TIP_MIN_HEIGHT))
        .max_w(px(TIP_MAX_WIDTH))
        .whitespace_normal()
        .text_size(px(14.))
        .line_height(px(LINE))
        .font_weight(FontWeight::SEMIBOLD)
        .opacity(t);
    deferred(anchored().anchor(Anchor::BottomRight).position(corner).snap_to_window().child(bubble)).with_priority(POPUP + 1)
}

/// Measures the rail and takes the pointer: hover, press and drag.
fn rail_input(state: Entity<RailState>, view: Entity<ScrollViewState>) -> impl IntoElement {
    canvas(
        {
            let (state, view) = (state.clone(), view.clone());
            move |bounds, window, cx| {
                let v = view.read(cx);
                let layout = (bounds, v.scrollable().1, v.viewport().1);
                if state.read(cx).layout != layout {
                    state.update(cx, |s, _| s.layout = layout);
                    window.refresh();
                }
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            }
        },
        move |bounds: Bounds<Pixels>, hitbox, window, _| {
            let at = move |y: Pixels| (y - bounds.top()).as_f32().clamp(0., bounds.size.height.as_f32());
            let (down_state, down_view, down_box) = (state.clone(), view.clone(), hitbox.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && down_box.is_hovered(window) {
                    down_state.update(cx, |s, _| s.dragging = true);
                    scroll_to_rail(&down_state, &down_view, at(event.position.y), cx);
                    window.refresh();
                }
            });
            let (touch_state, touch_view) = (state.clone(), view.clone());
            on_touch_drag(&hitbox, window, move |phase, position, window, cx| {
                if phase != TouchPhase::Started && !touch_state.read(cx).dragging {
                    return false;
                }
                let y = matches!(phase, TouchPhase::Started | TouchPhase::Moved).then(|| at(position.y));
                touch_state.update(cx, |s, _| {
                    s.dragging = y.is_some();
                    s.shown = y.map(|_| s.shown.unwrap_or_else(Instant::now));
                    s.hover = y;
                });
                if let Some(y) = y {
                    scroll_to_rail(&touch_state, &touch_view, y, cx);
                }
                window.refresh();
                true
            });
            let (move_state, move_view) = (state.clone(), view.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let dragging = move_state.read(cx).dragging;
                let hover = (dragging || hitbox.is_hovered(window)).then(|| at(event.position.y));
                if move_state.read(cx).hover == hover {
                    return;
                }
                move_state.update(cx, |s, _| {
                    s.shown = hover.map(|_| s.shown.unwrap_or_else(Instant::now));
                    s.hover = hover;
                });
                if let Some(y) = hover.filter(|_| dragging) {
                    scroll_to_rail(&move_state, &move_view, y, cx);
                }
                window.refresh();
            });
            let up_state = state.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && up_state.read(cx).dragging {
                    up_state.update(cx, |s, _| s.dragging = false);
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// A click or drag at `y` on the rail: there at once, with the thumb's top.
fn scroll_to_rail(state: &Entity<RailState>, view: &Entity<ScrollViewState>, y: f32, cx: &mut App) {
    let (bounds, scrollable, viewport) = state.read(cx).layout;
    let factor = rail_factor(bounds.size.height.as_f32(), scrollable, viewport);
    if factor > 0. {
        view.update(cx, |view, cx| view.scroll_to(view.offset().0, y / factor, ScrollingAnimation::Disabled, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gallery_labels_sit_where_winui_puts_them() {
        // 500 tall less two buttons; 250 swatches, four a row, 90 each
        let factor = rail_factor(462., 5174., 500.);
        assert!((factor - 459. / 5674.).abs() < 1e-6);
        let tops = [0., 720., 1800., 1980., 3600.].map(|offset| offset * factor);
        assert!((tops[4] - 291.2).abs() < 0.1);
        assert_eq!(visible_labels(&tops, LABEL_HEIGHT, 462.), [true; 5]);
    }

    #[test]
    fn collisions_keep_the_last_and_the_first() {
        assert_eq!(visible_labels(&[0., 100., 105.], 13., 400.), [true, false, true]);
        // the first beats the one below it, unless that is the last
        assert_eq!(visible_labels(&[0., 5., 100.], 13., 400.), [true, false, true]);
        assert_eq!(visible_labels(&[0., 5.], 13., 400.), [false, true]);
        assert_eq!(visible_labels(&[0., 395.], 13., 400.), [true, false]);
    }
}
