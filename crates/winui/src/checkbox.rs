use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::base::{self, CheckboxState, Disableable, Selectable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, BoxShadow, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement, LineCap, LineJoin, ParentElement,
    PathBuilder, PathStyle, Pixels, Point, Refineable as _, RenderOnce, SharedString, StrokeOptions, StyleRefinement,
    Styled, Window, canvas, div, point, px,
};

use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::visual::{Ease, ScalarTrack, VisualState, motion_ms, track_pointer};

type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A WinUI 3 check box: gpui-base's checkbox for behaviour and accessibility,
/// `DefaultCheckBoxStyle` for the look, and WinUI's animated checkmark.
///
/// Named like gpui-component's `Checkbox`; [`CheckBox`] is WinUI's spelling.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: Option<SharedString>,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    style_name: &'static str,
    overrides: Overrides,
    on_click: Option<ChangeHandler>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

/// WinUI's name for [`Checkbox`].
pub type CheckBox = Checkbox;

impl Checkbox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            checked: false,
            indeterminate: false,
            disabled: false,
            style_name: styles::DEFAULT_CHECK_BOX_STYLE,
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

    /// The third state. An indeterminate box becomes checked when clicked.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the new checked value when the user toggles the box.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn template(mut self, style: &'static str) -> Self {
        self.style_name = style;
        self
    }

    /// Overrides one property of a template part (`RootGrid`, `NormalRectangle`,
    /// `CheckGlyph`, `ContentPresenter`, or [`CONTROL`]), in one state or all.
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }

    fn check_state(&self) -> CheckboxState {
        if self.indeterminate {
            CheckboxState::Indeterminate
        } else if self.checked {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        }
    }
}

impl Disableable for Checkbox {
    fn disabled(self, disabled: bool) -> Self {
        Checkbox::disabled(self, disabled)
    }
}

impl Selectable for Checkbox {
    fn selected(self, selected: bool) -> Self {
        self.checked(selected)
    }

    fn is_selected(&self) -> bool {
        self.checked
    }
}

impl Styled for Checkbox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Checkbox {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let template = Template::get(self.style_name).expect("unknown check box template");
        let visual = VisualState::of(&self.id, window, cx);
        let common = visual.read(cx).common(self.disabled);
        let check = self.check_state();
        let check_name = match check {
            CheckboxState::Unchecked => "Unchecked",
            CheckboxState::Checked => "Checked",
            CheckboxState::Indeterminate => "Indeterminate",
        };
        // WinUI's check box template combines both groups into one state name
        let state = format!("{check_name}{}", common.name());
        let overrides = (!self.overrides.is_empty()).then_some(&self.overrides);
        let look = Look::new(template, &[&state], overrides, cx);

        let root_bg = look.color("RootGrid", "Background");
        let root_border = look.color("RootGrid", "BorderBrush");
        let root_border_w = look.edges("RootGrid", "BorderThickness");
        let radius = look.px("RootGrid", "CornerRadius");
        let min_w = look.px(CONTROL, "MinWidth");
        let min_h = look.px(CONTROL, "MinHeight");
        let box_size = look.px("NormalRectangle", "Width");
        let box_fill = look.color("NormalRectangle", "Fill");
        let box_stroke = look.color("NormalRectangle", "Stroke");
        let box_stroke_w = look.px("NormalRectangle", "StrokeThickness");
        let box_radius = look.px("NormalRectangle", "RadiusX");
        let glyph_color = look.color("CheckGlyph", "Foreground");
        let [_, glyph_top, _, _] = look.edges("CheckGlyph", "Margin");
        let fg = look.color("ContentPresenter", "Foreground");
        let [pad_l, pad_t, pad_r, pad_b] = look.edges("ContentPresenter", "Margin");
        let font_size = look.px(CONTROL, "FontSize");
        let theme = &look.theme;
        let focus_outer = theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_OUTER);
        let focus_inner = theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_INNER);
        let font = theme.font_family.clone();

        let now = Instant::now();
        let draw_ms = motion_ms(CHECK_DRAW_MS, cx);
        let erase_ms = motion_ms(CHECK_ERASE_MS, cx);
        let (glyph, animating) = visual.update(cx, |v, _| {
            let glyph = checkmark_progress(v, check, now, draw_ms, erase_ms);
            (glyph, v.animating(now))
        });
        if animating {
            window.request_animation_frame();
        }

        let ring = |spread: f32, color| BoxShadow {
            color,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(spread),
            inset: false,
        };
        let focus_ring = vec![ring(3., focus_outer), ring(1., focus_inner)];

        let on_click = self.on_click;
        let checkbox = base::Checkbox::new(self.id.clone())
            .state(check)
            .disabled(self.disabled)
            .when_some(self.label.clone(), |c, label| c.accessibility_label(label))
            .when_some(on_click, |c, on_click| {
                c.on_change(move |next, _: &ClickEvent, w, cx| on_click(&(next == CheckboxState::Checked), w, cx))
            })
            .flex()
            .min_w(min_w)
            .min_h(min_h)
            .rounded(radius)
            .bg(root_bg)
            .border_color(root_border)
            .border_l(root_border_w[0])
            .border_t(root_border_w[1])
            .border_r(root_border_w[2])
            .border_b(root_border_w[3])
            .font_family(font)
            .text_size(font_size)
            .line_height(px(19.))
            .focus_visible(|s| s.shadow(focus_ring))
            .child(
                div().flex().items_center().child(
                    div()
                        .relative()
                        .size(box_size)
                        .rounded(box_radius)
                        .bg(box_fill)
                        .border(box_stroke_w)
                        .border_color(box_stroke)
                        .child(
                            div()
                                .absolute()
                                .left(-box_stroke_w)
                                .top(glyph_top - box_stroke_w)
                                .size(box_size)
                                .child(checkmark(glyph, glyph_color, box_size)),
                        ),
                ),
            )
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
        let mut checkbox = track_pointer(checkbox, &visual);
        checkbox.style().refine(&self.style);
        checkbox
    }
}

// AnimatedAcceptVisualSource: a 48x48 Lottie; the stroke draws over 0.11875 of its 2.667s, erases over 0.025
const CHECK_DRAW_MS: u32 = 317;
const CHECK_ERASE_MS: u32 = 67;
const LOTTIE_SIZE: f32 = 48.;
const CHECK_PATH: [(f32, f32); 3] = [(-15.172, 0.016), (-5.0, 10.188), (15.337, -10.337)];
const CHECK_OFFSET_Y: f32 = 23.;
const DASH_PATH: [(f32, f32); 2] = [(-11.75, -0.125), (11.875, -0.125)];
const DASH_OFFSET_Y: f32 = 24.;
const SHAPE_SCALE: f32 = 0.7;
const ROOT_SCALE: f32 = 1.05;
const STROKE: f32 = 4.;

/// Which mark to draw, trimmed to `start..end` of its length.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Glyph {
    None,
    Check { start: f32, end: f32 },
    Dash,
}

fn checkmark_progress(v: &mut VisualState, check: CheckboxState, now: Instant, draw_ms: u32, erase_ms: u32) -> Glyph {
    let checked = check == CheckboxState::Checked;
    match v.scalar("check").map(|t| t.to) {
        None => v.set_scalar(
            "check",
            ScalarTrack { from: 1., to: checked as u8 as f32, start: now, duration: Duration::ZERO, ease: Ease::Linear },
        ),
        Some(to) if (to == 1.) != checked => v.set_scalar(
            "check",
            ScalarTrack {
                from: 0.,
                to: checked as u8 as f32,
                start: now,
                duration: Duration::from_millis(if checked { draw_ms } else { erase_ms } as u64),
                ease: Ease::Bezier(if checked { [0.55, 0., 0., 1.] } else { [0.167, 0.167, 0.833, 0.833] }),
            },
        ),
        Some(_) => {}
    }
    if check == CheckboxState::Indeterminate {
        return Glyph::Dash;
    }
    let track = v.scalar("check").unwrap();
    let t = track.ease_at(now);
    if checked {
        Glyph::Check { start: 0., end: if track.from == 0. { t } else { 1. } }
    } else if track.from == 0. && t < 1. {
        Glyph::Check { start: t, end: 1. }
    } else {
        Glyph::None
    }
}

impl ScalarTrack {
    fn ease_at(&self, now: Instant) -> f32 {
        self.ease.apply(self.t(now))
    }
}

fn checkmark(glyph: Glyph, color: Hsla, size: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (path, offset_y, start, end): (&[(f32, f32)], f32, f32, f32) = match glyph {
                Glyph::None => return,
                Glyph::Check { start, end } => (&CHECK_PATH, CHECK_OFFSET_Y, start, end),
                Glyph::Dash => (&DASH_PATH, DASH_OFFSET_Y, 0., 1.),
            };
            if end <= start {
                return;
            }
            let fit = f32::from(size) / LOTTIE_SIZE;
            let to_px = |(x, y): (f32, f32)| -> Point<Pixels> {
                let shape = (x * SHAPE_SCALE + 24., y * SHAPE_SCALE + offset_y);
                let root = ((shape.0 - 24.) * ROOT_SCALE + 24., (shape.1 - 24.) * ROOT_SCALE + 24.);
                point(bounds.origin.x + px(root.0 * fit), bounds.origin.y + px(root.1 * fit))
            };
            let points: Vec<Point<Pixels>> = path.iter().copied().map(to_px).collect();
            let Some(trimmed) = trim(&points, start, end) else { return };

            let mut builder = PathBuilder::stroke(px(STROKE * SHAPE_SCALE * ROOT_SCALE * fit)).with_style(
                PathStyle::Stroke(StrokeOptions {
                    line_width: STROKE * SHAPE_SCALE * ROOT_SCALE * fit,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    miter_limit: 2.,
                }),
            );
            builder.move_to(trimmed[0]);
            for p in &trimmed[1..] {
                builder.line_to(*p);
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size_full()
}

/// The part of a polyline between fractions `start` and `end` of its length,
/// like Composition's TrimStart/TrimEnd.
fn trim(points: &[Point<Pixels>], start: f32, end: f32) -> Option<Vec<Point<Pixels>>> {
    let lens: Vec<f32> = points
        .windows(2)
        .map(|w| {
            let d = w[1] - w[0];
            (f32::from(d.x).powi(2) + f32::from(d.y).powi(2)).sqrt()
        })
        .collect();
    let total: f32 = lens.iter().sum();
    if total == 0. {
        return None;
    }
    let at = |dist: f32| -> Point<Pixels> {
        let mut walked = 0.;
        for (i, len) in lens.iter().enumerate() {
            if walked + len >= dist || i == lens.len() - 1 {
                let f = ((dist - walked) / len).clamp(0., 1.);
                return points[i] + (points[i + 1] - points[i]) * f;
            }
            walked += len;
        }
        unreachable!()
    };
    let (s, e) = (start * total, end * total);
    let mut out = vec![at(s)];
    let mut walked = 0.;
    for (i, len) in lens.iter().enumerate() {
        walked += len;
        if walked > s && walked < e && i + 1 < points.len() - 1 {
            out.push(points[i + 1]);
        }
    }
    out.push(at(e));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimming_a_polyline_keeps_its_corner_only_when_it_is_inside() {
        let pts = [point(px(0.), px(0.)), point(px(10.), px(0.)), point(px(10.), px(10.))];
        assert_eq!(trim(&pts, 0., 1.).unwrap(), pts.to_vec());
        assert_eq!(trim(&pts, 0., 0.25).unwrap(), vec![pts[0], point(px(5.), px(0.))]);
        assert_eq!(trim(&pts, 0.75, 1.).unwrap(), vec![point(px(10.), px(5.)), pts[2]]);
    }

    #[test]
    fn the_checkmark_sits_inside_the_box() {
        // WinUI draws the mark inside a 20px box, offset 1px down by CheckGlyph.Margin
        let fit = 20. / LOTTIE_SIZE;
        for (x, y) in CHECK_PATH {
            let px_x = ((x * SHAPE_SCALE + 24. - 24.) * ROOT_SCALE + 24.) * fit;
            let px_y = ((y * SHAPE_SCALE + CHECK_OFFSET_Y - 24.) * ROOT_SCALE + 24.) * fit;
            assert!((4. ..16.).contains(&px_x) && (4. ..16.).contains(&px_y), "({px_x}, {px_y})");
        }
    }
}
