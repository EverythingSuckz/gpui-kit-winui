use std::rc::Rc;
use std::time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, Corners, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, motion_ms, track_pointer};

type ToggleHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

const EXPAND_MS: u32 = 333;
const EXPAND_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
const COLLAPSE_MS: u32 = 167;
const COLLAPSE_EASE: Ease = Ease::Bezier([1., 1., 0., 1.]);

/// A header that shows or hides its content, sliding it down from under the header.
#[derive(IntoElement)]
pub struct Expander {
    id: ElementId,
    header: Option<AnyElement>,
    content: Vec<AnyElement>,
    default_expanded: bool,
    disabled: bool,
    corners: Option<Corners<Pixels>>,
    content_background: Option<Hsla>,
    content_padding: Option<Pixels>,
    up: bool,
    on_toggle: Option<ToggleHandler>,
}

impl Expander {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            content: Vec::new(),
            default_expanded: false,
            disabled: false,
            corners: None,
            content_background: None,
            content_padding: None,
            up: false,
            on_toggle: None,
        }
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    /// `ExpandDirection="Up"`: the content opens above the header.
    pub fn expand_up(mut self, up: bool) -> Self {
        self.up = up;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Outer corner radii; the default is ControlCornerRadius all round.
    pub fn corners(mut self, corners: Corners<Pixels>) -> Self {
        self.corners = Some(corners);
        self
    }

    /// The content area's background (the control's Background in XAML).
    pub fn content_background(mut self, color: Hsla) -> Self {
        self.content_background = Some(color);
        self
    }

    pub fn content_padding(mut self, padding: Pixels) -> Self {
        self.content_padding = Some(padding);
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Expander {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements)
    }
}

struct ExpandState {
    expanded: bool,
    slide: Option<ScalarTrack>,
    content_height: Option<f32>,
}

impl RenderOnce for Expander {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let default_expanded = self.default_expanded;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| ExpandState {
            expanded: default_expanded,
            slide: None,
            content_height: None,
        });
        let visual = VisualState::of(&self.id, window, cx);
        let common = visual.read(cx).common(self.disabled);
        let now = Instant::now();

        let theme = cx.winui();
        let expanded = state.read(cx).expanded;
        let (tuck, sliding) = match &state.read(cx).slide {
            Some(track) => (track.value(now), !track.done(now)),
            None => (if expanded { 0. } else { 1. }, false),
        };
        if sliding {
            window.request_animation_frame();
        }
        let show_content = expanded || sliding;
        let height = state.read(cx).content_height;

        let radius = theme.radius(keys::CONTROL_CORNER_RADIUS);
        let corners = self.corners.unwrap_or(Corners::all(radius));
        let up = self.up;
        let header_corners = match (show_content, up) {
            (false, _) => corners,
            (true, false) => Corners { bottom_left: px(0.), bottom_right: px(0.), ..corners },
            (true, true) => Corners { top_left: px(0.), top_right: px(0.), ..corners },
        };
        let content_corners = if up {
            Corners { bottom_left: px(0.), bottom_right: px(0.), ..corners }
        } else {
            Corners { top_left: px(0.), top_right: px(0.), ..corners }
        };

        let (fg, border, chevron_fg, chevron_bg, chevron_border) = match common {
            CommonState::Disabled => (
                keys::EXPANDER_HEADER_DISABLED_FOREGROUND,
                keys::EXPANDER_HEADER_DISABLED_BORDER_BRUSH,
                keys::EXPANDER_HEADER_DISABLED_FOREGROUND,
                keys::EXPANDER_CHEVRON_BACKGROUND,
                keys::EXPANDER_HEADER_DISABLED_BORDER_BRUSH,
            ),
            CommonState::Pressed => (
                keys::EXPANDER_HEADER_FOREGROUND_PRESSED,
                keys::EXPANDER_HEADER_BORDER_PRESSED_BRUSH,
                keys::EXPANDER_CHEVRON_PRESSED_FOREGROUND,
                keys::EXPANDER_CHEVRON_PRESSED_BACKGROUND,
                keys::EXPANDER_CHEVRON_BORDER_PRESSED_BRUSH,
            ),
            CommonState::PointerOver => (
                keys::EXPANDER_HEADER_FOREGROUND_POINTER_OVER,
                keys::EXPANDER_HEADER_BORDER_POINTER_OVER_BRUSH,
                keys::EXPANDER_CHEVRON_POINTER_OVER_FOREGROUND,
                keys::EXPANDER_CHEVRON_POINTER_OVER_BACKGROUND,
                keys::EXPANDER_CHEVRON_BORDER_POINTER_OVER_BRUSH,
            ),
            CommonState::Normal => (
                keys::EXPANDER_HEADER_FOREGROUND,
                keys::EXPANDER_HEADER_BORDER_BRUSH,
                keys::EXPANDER_CHEVRON_FOREGROUND,
                keys::EXPANDER_CHEVRON_BACKGROUND,
                keys::EXPANDER_CHEVRON_BORDER_BRUSH,
            ),
        };
        let [pad_left, ..] = theme.edges(keys::EXPANDER_HEADER_PADDING);
        let [chev_l, _, chev_r, _] = theme.edges(keys::EXPANDER_CHEVRON_MARGIN);
        let chevron_size = px(theme.number(keys::EXPANDER_CHEVRON_BUTTON_SIZE));
        let glyph_size = px(theme.number(keys::EXPANDER_CHEVRON_GLYPH_SIZE));
        let [hb_l, hb_t, hb_r, hb_b] = theme.edges(keys::EXPANDER_HEADER_BORDER_THICKNESS);
        let [cb_l, cb_t, cb_r, cb_b] = theme.edges(if up {
            keys::EXPANDER_CONTENT_UP_BORDER_THICKNESS
        } else {
            keys::EXPANDER_CONTENT_DOWN_BORDER_THICKNESS
        });
        let content_padding = self.content_padding.unwrap_or(theme.edges(keys::EXPANDER_CONTENT_PADDING)[0]);
        let glyph: SharedString = if expanded != up { "\u{e70e}".into() } else { "\u{e70d}".into() };

        let header = {
            let state = state.clone();
            let on_toggle = self.on_toggle.clone();
            let disabled = self.disabled;
            let expand_ms = motion_ms(EXPAND_MS, cx);
            let collapse_ms = motion_ms(COLLAPSE_MS, cx);
            track_pointer(
                div()
                    .id(ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "winui-expander-header".into()))
                    .flex()
                    .items_center()
                    .min_h(px(theme.number(keys::EXPANDER_MIN_HEIGHT)))
                    .pl(pad_left)
                    .bg(theme.color(keys::EXPANDER_HEADER_BACKGROUND))
                    .border_color(theme.color(border))
                    .border_l(hb_l)
                    .border_t(hb_t)
                    .border_r(hb_r)
                    .border_b(hb_b)
                    .rounded_tl(header_corners.top_left)
                    .rounded_tr(header_corners.top_right)
                    .rounded_bl(header_corners.bottom_left)
                    .rounded_br(header_corners.bottom_right)
                    .text_color(theme.color(fg))
                    .child(div().flex_1().min_w_0().children(self.header))
                    .child(
                        div()
                            .flex_none()
                            .size(chevron_size)
                            .ml(chev_l)
                            .mr(chev_r)
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(radius)
                            .bg(theme.color(chevron_bg))
                            .border_color(theme.color(chevron_border))
                            .font_family(theme.symbol_font())
                            .text_size(glyph_size)
                            .line_height(glyph_size)
                            .text_color(theme.color(chevron_fg))
                            .child(glyph),
                    )
                    .when(!disabled, |this| {
                        this.on_click(move |_, window, cx| {
                            let now = Instant::now();
                            let expanded = state.update(cx, |s, _| {
                                s.expanded = !s.expanded;
                                let from = s.slide.as_ref().map_or(if s.expanded { 1. } else { 0. }, |t| t.value(now));
                                let (to, ms, ease) =
                                    if s.expanded { (0., expand_ms, EXPAND_EASE) } else { (1., collapse_ms, COLLAPSE_EASE) };
                                s.slide = Some(ScalarTrack {
                                    from,
                                    to,
                                    start: now,
                                    duration: std::time::Duration::from_millis(ms as u64),
                                    ease,
                                });
                                s.expanded
                            });
                            if let Some(handler) = &on_toggle {
                                handler(&expanded, window, cx);
                            }
                            window.refresh();
                        })
                    }),
                &visual,
            )
        };

        let content = show_content.then(|| {
            let measure = {
                let state = state.clone();
                canvas(
                    move |bounds: Bounds<Pixels>, _, cx| {
                        let h = bounds.size.height.as_f32();
                        if state.read(cx).content_height != Some(h) {
                            state.update(cx, |s, _| s.content_height = Some(h));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            };
            let shift = height.map_or(0., |h| if up { h * tuck } else { -h * tuck });
            div().overflow_hidden().child(
                div()
                    .relative()
                    .top(px(shift))
                    .when(height.is_none() && tuck > 0., |this| this.opacity(0.))
                    .p(content_padding)
                    .bg(self.content_background.unwrap_or(theme.color(keys::EXPANDER_CONTENT_BACKGROUND)))
                    .border_color(theme.color(keys::EXPANDER_CONTENT_BORDER_BRUSH))
                    .border_l(cb_l)
                    .border_t(cb_t)
                    .border_r(cb_r)
                    .border_b(cb_b)
                    .rounded_tl(content_corners.top_left)
                    .rounded_tr(content_corners.top_right)
                    .rounded_bl(content_corners.bottom_left)
                    .rounded_br(content_corners.bottom_right)
                    .child(measure)
                    .children(self.content),
            )
        });

        if up {
            div().id(self.id).flex().flex_col().children(content).child(header)
        } else {
            div().id(self.id).flex().flex_col().child(header).children(content)
        }
    }
}
