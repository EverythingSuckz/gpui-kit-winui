use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::{AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled, Window, black, point, px, rgb};
use gpui_kit_winui::shapes::{Ellipse, Polygon, Rectangle};
use gpui_kit_winui::{Slider, ToggleSwitch};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    // height, width, thickness
    ellipse: [Entity<SliderState>; 3],
    // height, width, thickness, radius y, radius x
    rectangle: [Entity<SliderState>; 5],
    polygon: Entity<SliderState>,
    polygon_points: bool,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        // StepFrequency 0.5; each starts at its minimum, as WinUI coerces a slider's 0
        let mut slider = |min: f32, max: f32| {
            let state = cx.new(|_| SliderState::new().min(min).max(max).step(0.5).default_value(min));
            cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
            state
        };
        Self {
            ellipse: [slider(100., 150.), slider(100., 150.), slider(2., 10.)],
            rectangle: [slider(100., 150.), slider(100., 150.), slider(2., 10.), slider(0., 100.), slider(0., 100.)],
            polygon: slider(2., 10.),
            polygon_points: false,
        }
    }
}

/// A TextBlock on a Canvas.
fn at(left: f32, top: f32, text: &'static str) -> impl IntoElement {
    body(text).absolute().left(px(left)).top(px(top)).whitespace_nowrap()
}

impl Gallery {
    pub(crate) fn shape_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let s = &self.shape;
        let value = |slider: &Entity<SliderState>| slider.read(cx).value().end();
        let [height, width, thickness] = [0, 1, 2].map(|i| value(&s.ellipse[i]));
        let rectangle = [0, 1, 2, 3, 4].map(|i| value(&s.rectangle[i]));
        let polygon_width = value(&s.polygon);
        let points_shown = s.polygon_points;
        let (ellipse_sliders, rectangle_sliders, polygon_slider) = (s.ellipse.clone(), s.rectangle.clone(), s.polygon.clone());

        let panel = || div().w(px(220.)).flex().flex_col();
        let header = |id: &'static str, state: &Entity<SliderState>, label: &'static str| Slider::new(id, state).header(label).w(px(220.));
        let steel_blue = rgb(0x4682b4);

        let [h, w, t] = ellipse_sliders;
        let ellipse = self.example(
            "shape-ellipse",
            sample(
                include_str!("../../samples/ShapeEllipse.txt"),
                &[("Slider1", height.to_string()), ("Slider2", width.to_string()), ("Slider3", thickness.to_string())],
            ),
            Ellipse::new(px(width), px(height)).fill(steel_blue).stroke(black()).stroke_thickness(px(thickness)),
            None,
            Some(
                panel()
                    .child(header("slider1", &h, "Height"))
                    .child(header("slider2", &w, "Width"))
                    .child(header("slider3", &t, "Stroke Thickness"))
                    .into_any_element(),
            ),
            cx,
        );

        let [rec_height, rec_width, rec_thickness, radius_y, radius_x] = rectangle;
        let [h, w, t, ry, rx] = rectangle_sliders;
        let rectangle = self.example(
            "shape-rectangle",
            sample(
                include_str!("../../samples/ShapeRectangle.txt"),
                &[
                    ("Slider1", rec_height.to_string()),
                    ("Slider2", rec_width.to_string()),
                    ("Slider3", rec_thickness.to_string()),
                    ("Slider4", radius_y.to_string()),
                    ("Slider5", radius_x.to_string()),
                ],
            ),
            Rectangle::new(px(rec_width), px(rec_height))
                .radius_x(px(radius_x))
                .radius_y(px(radius_y))
                .fill(steel_blue)
                .stroke(black())
                .stroke_thickness(px(rec_thickness)),
            None,
            Some(
                panel()
                    .child(header("recSlider1", &h, "Height"))
                    .child(header("recSlider2", &w, "Width"))
                    .child(header("recSlider3", &t, "Stroke Thickness"))
                    .child(header("recSlider4", &ry, "Radius Y"))
                    .child(header("recSlider5", &rx, "Radius X"))
                    .into_any_element(),
            ),
            cx,
        );

        let points = [(10., 100.), (60., 40.), (200., 40.), (250., 100.)].map(|(x, y)| point(px(x), px(y)));
        let mut example = div().relative().flex_none().w(px(320.)).h(px(200.)).child(
            // a StackPanel on a Canvas measures with no width limit
            div()
                .flex()
                .flex_col()
                .items_start()
                .whitespace_nowrap()
                .child(body("A polygon is a connected series of lines that form a closed shape.").mb(px(15.)))
                .child(Polygon::new(points).fill(steel_blue).stroke(black()).stroke_thickness(px(polygon_width))),
        );
        if points_shown {
            example = example
                .child(at(0., 150., "Point #1: (10,100)"))
                .child(at(50., 40., "Point #2: (60,40)"))
                .child(at(200., 40., "Point #3: (200,40)"))
                .child(at(240., 150., "Point #4: (250,100)"));
        }
        let toggle = ToggleSwitch::new("ToggleSwitchPoly").header("Show points").checked(points_shown).on_click(move |on: &bool, _, cx| {
            let on = *on;
            this.update(cx, |g, cx| {
                g.shape.polygon_points = on;
                cx.notify();
            })
            .ok();
        });
        let polygon = self.example(
            "shape-polygon",
            sample(include_str!("../../samples/ShapePolygon.txt"), &[("Slider1", polygon_width.to_string())]),
            example,
            None,
            Some(panel().child(toggle).child(header("polySlider1", &polygon_slider, "Stroke Thickness")).into_any_element()),
            cx,
        );

        vec![ellipse, rectangle, polygon]
    }
}
