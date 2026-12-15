use std::rc::Rc;
use std::time::Instant;

use gpui_kit::base::{self, Disableable, Selectable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    Refineable as _, RenderOnce, SharedString, StyleRefinement, Styled, Window, div, px,
};

use crate::button::focus_ring;
use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::visual::{VisualState, motion_ms, track_pointer};

type SelectHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A WinUI 3 radio button: gpui-base's radio for behaviour and accessibility,
/// `DefaultRadioButtonStyle` for the look, including its growing glyph.
///
/// The application owns which option is selected: render every option with
/// `checked` and update it from `on_click`.
#[derive(IntoElement)]
pub struct RadioButton {
    id: ElementId,
    label: Option<SharedString>,
    checked: bool,
    disabled: bool,
    style_name: &'static str,
    overrides: Overrides,
    on_click: Option<SelectHandler>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

/// gpui-component's name for [`RadioButton`].
pub type Radio = RadioButton;

impl RadioButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            checked: false,
            disabled: false,
            style_name: styles::DEFAULT_RADIO_BUTTON_STYLE,
            overrides: Overrides::default(),
            on_click: None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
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

    /// Called when the user selects this option.
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn template(mut self, style: &'static str) -> Self {
        self.style_name = style;
        self
    }

    /// Overrides one property of a template part (`RootGrid`, `OuterEllipse`,
    /// `CheckOuterEllipse`, `CheckGlyph`, `PressedCheckGlyph`,
    /// `ContentPresenter`, or [`CONTROL`]), in one state or all.
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl Disableable for RadioButton {
    fn disabled(self, disabled: bool) -> Self {
        RadioButton::disabled(self, disabled)
    }
}

impl Selectable for RadioButton {
    fn selected(self, selected: bool) -> Self {
        self.checked(selected)
    }

    fn is_selected(&self) -> bool {
        self.checked
    }
}

impl Styled for RadioButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for RadioButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// One of the template's ellipses, centred in the 20px glyph column.
fn ellipse(size: Pixels, fill: Hsla, stroke: Hsla, stroke_w: Pixels, opacity: f32) -> Div {
    div().absolute().inset_0().flex().items_center().justify_center().opacity(opacity).child(
        div().size(size).rounded_full().bg(fill).border(stroke_w).border_color(stroke),
    )
}

impl RenderOnce for RadioButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let template = Template::get(self.style_name).expect("unknown radio button template");
        let visual = VisualState::of(&self.id, window, cx);
        let common = visual.read(cx).common(self.disabled);
        let check = if self.checked { "Checked" } else { "Unchecked" };
        let overrides = (!self.overrides.is_empty()).then_some(&self.overrides);
        let look = Look::new(template, &[common.name(), check], overrides, cx);

        let root_bg = look.color("RootGrid", "Background");
        let root_border = look.color("RootGrid", "BorderBrush");
        let radius = look.px("RootGrid", "CornerRadius");
        let min_w = look.px(CONTROL, "MinWidth");
        let outer_size = look.px("OuterEllipse", "Width");
        let stroke_w = look.px("OuterEllipse", "StrokeThickness");
        let row_h = look.px("Grid#1", "Height");
        let fg = look.color("ContentPresenter", "Foreground");
        let [pad_l, pad_t, pad_r, pad_b] = look.edges("ContentPresenter", "Margin");
        let font_size = look.px(CONTROL, "FontSize");
        let theme = &look.theme;
        let ring = focus_ring(
            theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_OUTER),
            theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_INNER),
        );
        let font = theme.font_family.clone();

        let now = Instant::now();
        let target = |part: &str| {
            let (ms, ease) = look.timing(part, "Width");
            (look.number(part, "Width").unwrap_or(0.), motion_ms(ms, cx), ease)
        };
        let (glyph_w, glyph_ms, glyph_ease) = target("CheckGlyph");
        let (pressed_w, pressed_ms, pressed_ease) = target("PressedCheckGlyph");
        let (glyph_w, pressed_w, animating) = visual.update(cx, |v, _| {
            let glyph = v.scalar_to("glyph", glyph_w, glyph_ms, glyph_ease, now);
            let pressed = v.scalar_to("pressed-glyph", pressed_w, pressed_ms, pressed_ease, now);
            (glyph, pressed, v.animating(now))
        });
        if animating {
            window.request_animation_frame();
        }

        let glyphs = div()
            .relative()
            .flex_none()
            .w(outer_size)
            .h(row_h)
            .child(ellipse(
                outer_size,
                look.color("OuterEllipse", "Fill"),
                look.color("OuterEllipse", "Stroke"),
                stroke_w,
                look.opacity("OuterEllipse"),
            ))
            .child(ellipse(
                outer_size,
                look.color("CheckOuterEllipse", "Fill"),
                look.color("CheckOuterEllipse", "Stroke"),
                stroke_w,
                look.opacity("CheckOuterEllipse"),
            ))
            .child(ellipse(
                px(glyph_w),
                look.color("CheckGlyph", "Fill"),
                look.color("CheckGlyph", "Stroke"),
                // a Shape's StrokeThickness defaults to 1
                px(look.number("CheckGlyph", "StrokeThickness").unwrap_or(1.)),
                look.opacity("CheckGlyph"),
            ))
            .child(ellipse(
                px(pressed_w),
                look.color("PressedCheckGlyph", "Background"),
                Hsla::transparent_black(),
                px(0.),
                look.opacity("PressedCheckGlyph"),
            ));

        let on_click = self.on_click;
        let radio = base::Radio::new(self.id.clone())
            .checked(self.checked)
            .disabled(self.disabled)
            .when_some(self.label.clone(), |r, label| r.accessibility_label(label))
            .when_some(on_click, |r, on_click| {
                r.on_change(move |checked, _, w, cx| {
                    if checked {
                        on_click(w, cx)
                    }
                })
            })
            .flex()
            .min_w(min_w)
            .rounded(radius)
            .bg(root_bg)
            .border_color(root_border)
            .font_family(font)
            .text_size(font_size)
            .line_height(px(19.))
            .focus_visible(|s| s.shadow(ring))
            .child(glyphs)
            .child(
                div()
                    .flex_1()
                    .pl(pad_l)
                    .pt(pad_t)
                    .pr(pad_r)
                    .pb(pad_b)
                    .text_color(fg)
                    .when_some(self.label, |d, label| d.child(label))
                    .children(self.children),
            );
        let mut radio = track_pointer(radio, &visual);
        radio.style().refine(&self.style);
        radio
    }
}
