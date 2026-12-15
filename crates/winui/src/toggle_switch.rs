use std::rc::Rc;
use std::time::Instant;

use gpui_kit::base::{self, Disableable, Selectable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels, Refineable as _,
    RenderOnce, SharedString, StyleRefinement, Styled, Window, div, px,
};

use crate::button::focus_ring;
use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::visual::{Ease, VisualState, motion_ms, track_pointer};

type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

// the template's RepositionThemeAnimation: WinUI's reposition curve and
// duration (ThemeAnimationTests' Reposition master, at 10x)
const KNOB_SLIDE_MS: u32 = 367;
const KNOB_SLIDE_EASE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);

/// A WinUI 3 toggle switch: gpui-base's switch for behaviour and
/// accessibility, `DefaultToggleSwitchStyle` for the look and motion.
///
/// Like WinUI, it shows "On"/"Off" beside the switch unless given other content.
#[derive(IntoElement)]
pub struct ToggleSwitch {
    id: ElementId,
    header: Option<SharedString>,
    on_content: SharedString,
    off_content: SharedString,
    checked: bool,
    disabled: bool,
    style_name: &'static str,
    overrides: Overrides,
    on_click: Option<ChangeHandler>,
    style: StyleRefinement,
}

/// gpui-component's name for [`ToggleSwitch`].
pub type Switch = ToggleSwitch;

impl ToggleSwitch {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            on_content: "On".into(),
            off_content: "Off".into(),
            checked: false,
            disabled: false,
            style_name: styles::DEFAULT_TOGGLE_SWITCH_STYLE,
            overrides: Overrides::default(),
            on_click: None,
            style: StyleRefinement::default(),
        }
    }

    /// Text above the switch.
    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// Text beside the switch in both states, for gpui-component's `label`.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        self.on_content = label.clone();
        self.off_content = label;
        self
    }

    pub fn on_content(mut self, content: impl Into<SharedString>) -> Self {
        self.on_content = content.into();
        self
    }

    pub fn off_content(mut self, content: impl Into<SharedString>) -> Self {
        self.off_content = content.into();
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the new value when the user flips the switch.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn template(mut self, style: &'static str) -> Self {
        self.style_name = style;
        self
    }

    /// Overrides one property of a template part (`OuterBorder`,
    /// `SwitchKnobBounds`, `SwitchKnobOn`, `SwitchKnobOff`, `SwitchAreaGrid`,
    /// `OnContentPresenter`, ..., or [`CONTROL`]), in one state or all.
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl Disableable for ToggleSwitch {
    fn disabled(self, disabled: bool) -> Self {
        ToggleSwitch::disabled(self, disabled)
    }
}

impl Selectable for ToggleSwitch {
    fn selected(self, selected: bool) -> Self {
        self.checked(selected)
    }

    fn is_selected(&self) -> bool {
        self.checked
    }
}

impl Styled for ToggleSwitch {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Where a knob of width `w` sits in the 20px knob grid.
fn knob_x(look: &Look, part: &str, w: f32) -> f32 {
    let [l, _, r, _] = look.edges(part, "Margin").map(f32::from);
    match look.text(part, "HorizontalAlignment").as_deref() {
        Some("Left") => l,
        Some("Right") => KNOB_GRID - r - w,
        _ => l + (KNOB_GRID - l - r - w) / 2.,
    }
}

const KNOB_GRID: f32 = 20.;

impl RenderOnce for ToggleSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let template = Template::get(self.style_name).expect("unknown toggle switch template");
        let visual = VisualState::of(&self.id, window, cx);
        let common = visual.read(cx).common(self.disabled);
        let toggle = if self.checked { "On" } else { "Off" };
        let content = if self.checked { "OnContent" } else { "OffContent" };
        let overrides = (!self.overrides.is_empty()).then_some(&self.overrides);
        let look = Look::new(template, &[common.name(), toggle, content], overrides, cx);

        let track_w = look.px("OuterBorder", "Width");
        let track_h = look.px("OuterBorder", "Height");
        let track_radius = look.px("OuterBorder", "RadiusX");
        let font_size = look.px(CONTROL, "FontSize");
        let min_w = look.px(CONTROL, "MinWidth");
        let theme = &look.theme;
        let ring = focus_ring(
            theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_OUTER),
            theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_INNER),
        );
        let font = theme.font_family.clone();
        let pre = px(theme.number(crate::tokens::keys::TOGGLE_SWITCH_PRE_CONTENT_MARGIN));
        let content_presenter = if self.checked { "OnContentPresenter" } else { "OffContentPresenter" };
        let fg = look.color(content_presenter, "Foreground");
        let header_fg = look.color("HeaderContentPresenter", "Foreground");
        let [_, header_top, _, header_bottom] = look.edges("HeaderContentPresenter", "Margin");

        // knob size and colours animate with the states' storyboards; the knob
        // slides with the template's reposition animation
        let now = Instant::now();
        let anim = |part: &'static str, prop: &'static str| {
            let (ms, ease) = look.timing(part, prop);
            (look.number(part, prop).unwrap_or(0.), motion_ms(ms, cx), ease)
        };
        let knob_on = (anim("SwitchKnobOn", "Width"), anim("SwitchKnobOn", "Height"));
        let knob_off = (anim("SwitchKnobOff", "Width"), anim("SwitchKnobOff", "Height"));
        let opacity = |part: &'static str| {
            let (ms, ease) = look.timing(part, "Opacity");
            (look.opacity(part), motion_ms(ms, cx), ease)
        };
        let fades = [opacity("OuterBorder"), opacity("SwitchKnobBounds"), opacity("SwitchKnobOn"), opacity("SwitchKnobOff")];
        let colour = |part: &'static str, prop: &'static str| {
            (look.color(part, prop), motion_ms(look.timing(part, prop).0, cx))
        };
        let outer_fill = colour("OuterBorder", "Fill");
        let outer_stroke = colour("OuterBorder", "Stroke");
        let area_bg = colour("SwitchAreaGrid", "Background");
        let shift = if self.checked { look.number("KnobTranslateTransform", "X").unwrap_or(KNOB_GRID) } else { 0. };
        let slide_ms = motion_ms(KNOB_SLIDE_MS, cx);

        let (sizes, fades, colours, shift, animating) = visual.update(cx, |v, _| {
            let size = |v: &mut VisualState, key, (value, ms, ease)| v.scalar_to(key, value, ms, ease, now);
            let sizes = [
                size(v, "on-w", knob_on.0),
                size(v, "on-h", knob_on.1),
                size(v, "off-w", knob_off.0),
                size(v, "off-h", knob_off.1),
            ];
            let keys = ["outer-opacity", "bounds-opacity", "on-opacity", "off-opacity"];
            let fades = [0, 1, 2, 3].map(|i| size(v, keys[i], fades[i]));
            let colours = [
                v.color("outer-fill", outer_fill.0, outer_fill.1, now),
                v.color("outer-stroke", outer_stroke.0, outer_stroke.1, now),
                v.color("area", area_bg.0, area_bg.1, now),
            ];
            let shift = v.scalar_to("shift", shift, slide_ms, KNOB_SLIDE_EASE, now);
            (sizes, fades, colours, shift, v.animating(now))
        });
        if animating {
            window.request_animation_frame();
        }
        let [on_w, on_h, off_w, off_h] = sizes;
        let [outer_a, bounds_a, on_a, off_a] = fades;
        let [outer_fill, outer_stroke, area_bg] = colours;

        let rect = |w: Pixels, h: Pixels| div().absolute().w(w).h(h);
        let knob = |part: &str, w: f32, h: f32, fill, opacity: f32| {
            let x = knob_x(&look, part, w);
            rect(px(w), px(h))
                .left(px(shift + x))
                .top(px((KNOB_GRID - h) / 2.))
                .rounded(px(w.min(h) / 2.))
                .bg(fill)
                .opacity(opacity)
        };

        let switch_area = div()
            .relative()
            .flex_none()
            .w(track_w)
            .h(track_h)
            .child(
                rect(track_w, track_h)
                    .rounded(track_radius)
                    .bg(outer_fill)
                    .border(look.px("OuterBorder", "StrokeThickness"))
                    .border_color(outer_stroke)
                    .opacity(outer_a),
            )
            .child(
                rect(track_w, track_h)
                    .rounded(track_radius)
                    .bg(look.color("SwitchKnobBounds", "Fill"))
                    .border(look.px("SwitchKnobBounds", "StrokeThickness"))
                    .border_color(look.color("SwitchKnobBounds", "Stroke"))
                    .opacity(bounds_a),
            )
            .child(knob("SwitchKnobOff", off_w, off_h, look.color("SwitchKnobOff", "Fill"), off_a))
            .child(knob("SwitchKnobOn", on_w, on_h, look.color("SwitchKnobOn", "Background"), on_a));

        let on_click = self.on_click;
        let label = if self.checked { self.on_content.clone() } else { self.off_content.clone() };
        let switch = base::Switch::new(self.id.clone())
            .checked(self.checked)
            .disabled(self.disabled)
            .accessibility_label(self.header.clone().unwrap_or_else(|| label.clone()))
            .when_some(on_click, |s, on_click| s.on_change(move |next, _, w, cx| on_click(&next, w, cx)))
            .flex()
            .flex_col()
            .items_start()
            .min_w(min_w)
            .rounded(look.px(CONTROL, "CornerRadius"))
            .focus_visible(|s| s.shadow(ring))
            .font_family(font)
            .text_size(font_size)
            .line_height(px(19.))
            .when_some(self.header, |s, header| {
                s.child(div().pt(header_top).pb(header_bottom).text_color(header_fg).child(header))
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .py(pre)
                    .child(div().absolute().left_0().right_0().top(px(5.)).bottom(px(5.)).bg(area_bg))
                    .child(switch_area)
                    .child(div().relative().w(px(12.)))
                    .child(div().relative().text_color(fg).child(label)),
            );
        let mut switch = track_pointer(switch, &visual);
        switch.style().refine(&self.style);
        switch
    }
}
