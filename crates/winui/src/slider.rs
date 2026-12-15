use std::time::Instant;

use gpui_kit::base::Disableable;
use gpui_kit::base::slider::{Slider as BaseSlider, SliderIndicator, SliderState, SliderThumb, SliderTrack};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Axis, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Refineable as _, RenderOnce, SharedString, StyleRefinement, Styled, Window,
    deferred, div, px, relative,
};

use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::tokens::keys;
use crate::visual::{Chrome, Ease, VisualState, motion_ms, track_pointer, track_press};

const TIP_IN_MS: u32 = 167;
const TIP_OUT_MS: u32 = 83;
/// Where a [`Slider`] draws its tick marks (WinUI's `TickPlacement`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TickPlacement {
    #[default]
    None,
    /// Above a horizontal slider, left of a vertical one.
    TopLeft,
    /// Below a horizontal slider, right of a vertical one.
    BottomRight,
    /// Both sides.
    Outside,
    /// On the track.
    Inline,
}

/// A WinUI 3 slider: gpui-base's slider for behaviour (pointer, keys,
/// accessibility), `DefaultSliderStyle` for the look. The value lives in a
/// [`SliderState`], as in gpui-base.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    state: Entity<SliderState>,
    axis: Axis,
    header: Option<SharedString>,
    tick_frequency: Option<f32>,
    tick_placement: TickPlacement,
    thumb_tool_tip: bool,
    disabled: bool,
    accessibility_label: Option<SharedString>,
    overrides: Overrides,
    style: StyleRefinement,
    /// ColorPickerSliderStyle: drawn over this element instead of a track
    picker_track: Option<AnyElement>,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, state: &Entity<SliderState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            axis: Axis::Horizontal,
            header: None,
            tick_frequency: None,
            tick_placement: TickPlacement::None,
            thumb_tool_tip: true,
            disabled: false,
            accessibility_label: None,
            overrides: Overrides::default(),
            style: StyleRefinement::default(),
            picker_track: None,
        }
    }

    /// ColorPicker's channel sliders: `ColorPickerSliderStyle` (no track, a
    /// fixed inner thumb) over `track`, which spans the whole slider.
    pub(crate) fn picker(mut self, track: impl IntoElement) -> Self {
        self.picker_track = Some(track.into_any_element());
        self.thumb_tool_tip = false;
        self
    }

    pub fn vertical(mut self) -> Self {
        self.axis = Axis::Vertical;
        self
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// A tick every `frequency` units of value, drawn where `placement` says.
    pub fn ticks(mut self, frequency: f32, placement: TickPlacement) -> Self {
        self.tick_frequency = Some(frequency);
        self.tick_placement = placement;
        self
    }

    /// The value tool tip over the thumb while it is dragged; on by default.
    pub fn thumb_tool_tip(mut self, enabled: bool) -> Self {
        self.thumb_tool_tip = enabled;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// Overrides one property of a template part (`HorizontalTrackRect`,
    /// `HorizontalDecreaseRect`, `HorizontalThumb`, ...).
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl Disableable for Slider {
    fn disabled(self, disabled: bool) -> Self {
        Slider::disabled(self, disabled)
    }
}

impl Styled for Slider {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// `value` as the thumb tool tip shows it: no trailing zeros.
fn format_value(value: f32) -> String {
    let s = format!("{:.2}", value);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let vertical = self.axis == Axis::Vertical;
        let visual = VisualState::of(&self.id, window, cx);
        let thumb_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "thumb".into());
        let thumb_visual = VisualState::of(&thumb_id, window, cx);
        let (hovered, held) = {
            let v = visual.read(cx);
            (v.is_hovered(), v.is_held())
        };
        let state_name = if self.disabled {
            "Disabled"
        } else if held {
            "Pressed"
        } else if hovered {
            "PointerOver"
        } else {
            "Normal"
        };
        let picker = self.picker_track.is_some();
        let style_name = if picker { styles::COLOR_PICKER_SLIDER_STYLE } else { styles::DEFAULT_SLIDER_STYLE };
        let template = Template::get(style_name).expect("slider template");
        let overrides = (!self.overrides.is_empty()).then_some(&self.overrides);
        let look = Look::new(template, &[state_name], overrides, cx);
        let theme = &look.theme;
        let (track_part, decrease_part, thumb_part) = if vertical {
            ("VerticalTrackRect", "VerticalDecreaseRect", "VerticalThumb")
        } else {
            ("HorizontalTrackRect", "HorizontalDecreaseRect", "HorizontalThumb")
        };
        let track_fill = look.color(track_part, "Fill");
        let value_fill = look.color(decrease_part, "Fill");
        let thumb_fill = match look.value(thumb_part, "Background") {
            Some(_) => look.color(thumb_part, "Background"),
            // the thumb style's own Background setter lives in Grid.Resources
            None if picker => theme.color(keys::COLOR_PICKER_SLIDER_THUMB_BACKGROUND),
            None => theme.color(keys::SLIDER_THUMB_BACKGROUND),
        };
        let track_h = px(theme.number(keys::SLIDER_TRACK_THEME_HEIGHT));
        let track_radius = look.px(CONTROL, "CornerRadius");
        let pre = px(theme.number(keys::SLIDER_PRE_CONTENT_MARGIN));
        let thumb = px(theme.number(if vertical { keys::SLIDER_VERTICAL_THUMB_WIDTH } else { keys::SLIDER_HORIZONTAL_THUMB_WIDTH }));
        let half = thumb / 2.;
        let cross = px(theme.number(if vertical { keys::SLIDER_VERTICAL_WIDTH } else { keys::SLIDER_HORIZONTAL_HEIGHT }));
        let tick_len = px(theme.number(keys::SLIDER_OUTSIDE_TICK_BAR_THEME_HEIGHT));
        let tick_fill = look.color(if vertical { "LeftTickBar" } else { "TopTickBar" }, "Fill");
        let inline_tick_fill = theme.color(keys::SLIDER_INLINE_TICK_BAR_FILL);

        let thumb_state = {
            let t = thumb_visual.read(cx);
            if self.disabled {
                ("Disabled", 1.167, 167)
            } else if held {
                ("Pressed", 0.71, 250)
            } else if t.is_hovered() {
                ("PointerOver", 1.167, 250)
            } else {
                ("Normal", 0.86, 167)
            }
        };
        let now = Instant::now();
        let ease = Ease::Bezier([0., 0., 0., 1.]);
        let ms = motion_ms(thumb_state.2, cx);
        let (scale, animating) = thumb_visual.update(cx, |v, _| (v.scalar_to("inner", thumb_state.1, ms, ease, now), v.animating(now)));
        if animating {
            window.request_animation_frame();
        }
        let inner = if picker {
            px(theme.number(keys::COLOR_PICKER_SLIDER_INNER_THUMB_WIDTH))
        } else {
            px(theme.number(keys::SLIDER_INNER_THUMB_WIDTH)) * scale
        };
        let outer = Chrome {
            fill: theme.color(keys::SLIDER_OUTER_THUMB_BACKGROUND),
            stroke: theme.stroke(keys::SLIDER_THUMB_BORDER_BRUSH),
            widths: [px(1.); 4],
            radius: theme.radius(keys::SLIDER_THUMB_CORNER_RADIUS),
            inner_fill: false,
        };

        let s = self.state.read(cx);
        let (min, max, value) = (s.min_value(), s.max_value(), s.value().end());
        let pct = s.percentage().end;

        let thumb_el = SliderThumb::new(&self.state)
            .axis(self.axis)
            .disabled(self.disabled)
            .absolute()
            .size(thumb)
            .when(vertical, |t| t.top(relative(1. - pct)).mt(-half).left((cross - thumb) / 2.))
            .when(!vertical, |t| t.left(relative(pct)).ml(-half).top((cross - thumb) / 2.))
            .child(div().absolute().top(px(-2.)).left(px(-2.)).size(thumb + px(4.)).children(outer.layers()))
            .child(track_pointer(
                div()
                    .id(thumb_id)
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(inner).rounded_full().bg(thumb_fill)),
                &thumb_visual,
            ));

        let ticks: Vec<AnyElement> = match self.tick_frequency.filter(|f| *f > 0. && max > min) {
            Some(freq) if self.tick_placement != TickPlacement::None => {
                let n = ((max - min) / freq).floor() as usize;
                let sides: &[(Pixels, Pixels, bool)] = match self.tick_placement {
                    TickPlacement::TopLeft => &[(pre - px(4.) - tick_len, tick_len, false)],
                    TickPlacement::BottomRight => &[(pre + track_h + px(4.), tick_len, false)],
                    TickPlacement::Outside => {
                        &[(pre - px(4.) - tick_len, tick_len, false), (pre + track_h + px(4.), tick_len, false)]
                    }
                    TickPlacement::Inline => &[((cross - track_h) / 2., track_h, true)],
                    TickPlacement::None => &[],
                };
                let mut out = Vec::new();
                for i in 0..=n {
                    let at = (i as f32 * freq) / (max - min);
                    for &(offset, len, inline) in sides {
                        let color = if inline { inline_tick_fill } else { tick_fill };
                        let mark = div().absolute().bg(color);
                        let mark = if vertical {
                            mark.top(relative(1. - at)).h(px(1.)).w(len).left(offset)
                        } else {
                            mark.left(relative(at)).ml(px(-0.5)).w(px(1.)).h(len).top(offset)
                        };
                        out.push(mark.into_any_element());
                    }
                }
                out
            }
            _ => Vec::new(),
        };

        let track_rect = |fill| {
            let r = div().absolute().rounded(track_radius).bg(fill);
            if vertical {
                r.w(track_h).left((cross - track_h) / 2.)
            } else {
                r.h(track_h).top((cross - track_h) / 2.)
            }
        };
        let track = track_rect(track_fill).when(vertical, |r| r.top(-half).bottom(-half)).when(!vertical, |r| r.left(-half).right(-half));
        let decrease = if vertical {
            track_rect(value_fill).bottom(-half).h(relative(pct))
        } else {
            track_rect(value_fill).left(-half).w(relative(pct))
        };

        let shown = self.thumb_tool_tip && held && !self.disabled;
        let (tip_ms, tip_now) = (motion_ms(if shown { TIP_IN_MS } else { TIP_OUT_MS }, cx), Instant::now());
        let (tip_a, tip_moving) = visual.update(cx, |v, _| {
            let a = v.scalar_to("tool-tip", if shown { 1. } else { 0. }, tip_ms, Ease::Linear, tip_now);
            (a, v.scalar("tool-tip").is_some_and(|t| !t.done(tip_now)))
        });
        if tip_moving {
            window.request_animation_frame();
        }
        let tool_tip = (tip_a > 0.).then(|| {
            let bubble = tool_tip_bubble(format_value(value), cx).opacity(tip_a);
            let anchor = div().absolute().w(px(0.)).flex().justify_center();
            let anchor = if vertical {
                anchor.top(relative(1. - pct)).left(px(-8.)).h(px(0.)).items_center().justify_end().flex_row()
            } else {
                anchor.left(relative(pct)).bottom(cross - (cross - thumb) / 2. + px(8.)).items_end()
            };
            deferred(anchor.child(bubble)).with_priority(2)
        });

        let travel = SliderIndicator::new(&self.state)
            .absolute()
            .when(vertical, |t| t.top(half).bottom(half).left_0().right_0())
            .when(!vertical, |t| t.left(half).right(half).top_0().bottom_0())
            .when(!picker, |t| t.child(track).child(decrease))
            .children(ticks)
            .child(thumb_el)
            .children(tool_tip);

        let container = SliderTrack::new(&self.state)
            .axis(self.axis)
            .disabled(self.disabled)
            .relative()
            .when(vertical, |c| c.w(cross).flex_1())
            .when(!vertical, |c| c.w_full().h(cross))
            .children(self.picker_track)
            .child(travel)
            .child(track_press(&visual));

        let focus_key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "focus".into());
        let focus = window.use_keyed_state(focus_key, cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let ring = (focus.is_focused(window) && window.last_input_was_keyboard()).then(|| {
            let ring = crate::button::focus_ring(
                theme.color(keys::FOCUS_STROKE_COLOR_OUTER),
                theme.color(keys::FOCUS_STROKE_COLOR_INNER),
            );
            // FocusVisualMargin -7,0,-7,0 around the track's 32px row
            let r = div().absolute().rounded(px(4.)).shadow(ring);
            if vertical { r.top(px(-7.)).bottom(px(-7.)).left_0().right_0() } else { r.left(px(-7.)).right(px(-7.)).top_0().bottom_0() }
        });
        let slider = BaseSlider::new(&self.state)
            .axis(self.axis)
            .disabled(self.disabled)
            .track_focus(&focus)
            .when_some(self.accessibility_label.or_else(|| self.header.clone()), |s, l| s.accessibility_label(l))
            .relative()
            .flex()
            .when(vertical, |s| s.flex_1().flex_col())
            .children(ring)
            .child(container);

        let header_fg = look.color("HeaderContentPresenter", "Foreground");
        let [_, _, _, header_mb] = theme.edges(keys::SLIDER_HEADER_THEME_MARGIN);
        let mut root = div()
            .id(self.id)
            .flex()
            .flex_col()
            .text_size(look.px(CONTROL, "FontSize"))
            .line_height(px(20.))
            .when_some(self.header, |r, h| r.child(div().mb(header_mb).text_color(header_fg).child(h)))
            .child(slider);
        root = track_pointer(root, &visual);
        root.style().refine(&self.style);
        root
    }
}

/// A `DefaultToolTipStyle` bubble around `text`.
pub(crate) fn tool_tip_bubble(text: impl Into<SharedString>, cx: &App) -> gpui_kit::Div {
    let tip = Template::get(styles::DEFAULT_TOOL_TIP_STYLE).expect("tool tip template");
    let tip = Look::new(tip, &[], None, cx);
    let [pl, pt, pr, pb] = tip.edges(CONTROL, "Padding");
    let [bl, bt, br, bb] = tip.edges(CONTROL, "BorderThickness");
    div()
        .flex_none()
        .whitespace_nowrap()
        .pl(pl)
        .pt(pt)
        .pr(pr)
        .pb(pb)
        .rounded(tip.px(CONTROL, "CornerRadius"))
        .bg(tip.color(CONTROL, "Background"))
        .border_color(tip.color(CONTROL, "BorderBrush"))
        .border_l(bl)
        .border_t(bt)
        .border_r(br)
        .border_b(bb)
        .text_color(tip.color(CONTROL, "Foreground"))
        .text_size(tip.px(CONTROL, "FontSize"))
        .line_height(px(16.))
        .child(text.into())
}
