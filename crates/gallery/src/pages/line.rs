use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled, Window, black, point, px, rgb, size,
};
use gpui_kit_winui::shapes::{Geometry, GeometryGroup, Line, Path, Polyline};
use gpui_kit_winui::{Slider, ToggleSwitch};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    // start x and y, end x and y, thickness
    line: [Entity<SliderState>; 5],
    polyline: Entity<SliderState>,
    path: Entity<SliderState>,
    radius: [Entity<SliderState>; 2],
    polyline_points: bool,
    path_points: bool,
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
            line: [slider(0., 100.), slider(0., 100.), slider(200., 300.), slider(0., 100.), slider(5., 10.)],
            polyline: slider(2., 10.),
            path: slider(2., 10.),
            radius: [slider(30., 40.), slider(30., 50.)],
            polyline_points: false,
            path_points: false,
        }
    }
}

/// A TextBlock on a Canvas.
fn at(left: f32, top: f32, text: &'static str) -> impl IntoElement {
    body(text).absolute().left(px(left)).top(px(top)).whitespace_nowrap()
}

impl Gallery {
    pub(crate) fn line_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let s = &self.line;
        let value = |slider: &Entity<SliderState>| slider.read(cx).value().end();
        let [x1, y1, x2, y2, line_width] = [0, 1, 2, 3, 4].map(|i| value(&s.line[i]));
        let (polyline_width, path_width) = (value(&s.polyline), value(&s.path));
        let [radius_x, radius_y] = [0, 1].map(|i| value(&s.radius[i]));
        let (polyline_points, path_points) = (s.polyline_points, s.path_points);
        let (line_sliders, polyline_slider, path_slider, radius_sliders) =
            (s.line.clone(), s.polyline.clone(), s.path.clone(), s.radius.clone());

        let panel = || div().w(px(220.)).flex().flex_col();
        let header = |id: &'static str, state: &Entity<SliderState>, label: &'static str| Slider::new(id, state).header(label).w(px(220.));
        let canvas = |width: f32, height: f32| div().relative().flex_none().w(px(width)).h(px(height));
        // a StackPanel on a Canvas measures with no width limit
        let stack = || div().flex().flex_col().items_start().whitespace_nowrap();
        let toggle = |id: &'static str, on: bool, set: fn(&mut State, bool)| {
            let this = this.clone();
            ToggleSwitch::new(id).header("Show points").checked(on).on_click(move |on: &bool, _, cx| {
                let on = *on;
                this.update(cx, |g, cx| {
                    set(&mut g.line, on);
                    cx.notify();
                })
                .ok();
            })
        };

        let [s1, s2, s3, s4, s5] = line_sliders;
        let line = self.example(
            "line-line",
            sample(
                include_str!("../../samples/Line.txt"),
                &[
                    ("Slider1", x1.to_string()),
                    ("Slider2", y1.to_string()),
                    ("Slider3", x2.to_string()),
                    ("Slider4", y2.to_string()),
                    ("Slider5", line_width.to_string()),
                ],
            ),
            canvas(100., 200.).child(
                Line::new(px(x1), px(y1), px(x2), px(y2))
                    .stroke(rgb(0x4682b4))
                    .stroke_thickness(px(line_width))
                    .absolute()
                    .left_0()
                    .top(px(50.)),
            ),
            None,
            Some(
                panel()
                    .child(header("lineSlider1", &s1, "Start point X"))
                    .child(header("lineSlider2", &s2, "Start point Y"))
                    .child(header("lineSlider3", &s3, "End point X"))
                    .child(header("lineSlider4", &s4, "End point Y"))
                    .child(header("lineSlider5", &s5, "Stroke Thickness"))
                    .into_any_element(),
            ),
            cx,
        );

        let points = [(10., 100.), (60., 40.), (200., 40.), (250., 100.)].map(|(x, y)| point(px(x), px(y)));
        let mut example = canvas(320., 170.).child(
            stack()
                .child(body("Draws a series of connected straight lines.").mb(px(10.)))
                .child(Polyline::new(points).stroke(black()).stroke_thickness(px(polyline_width))),
        );
        if polyline_points {
            example = example
                .child(at(0., 140., "Point #1: (10,100)"))
                .child(at(50., 40., "Point #2: (60,40)"))
                .child(at(200., 40., "Point #3: (200,40)"))
                .child(at(240., 140., "Point #4: (250,100)"));
        }
        let polyline = self.example(
            "line-polyline",
            sample(include_str!("../../samples/LinePolyline.txt"), &[("Slider1", polyline_width.to_string())]),
            example,
            None,
            Some(
                panel()
                    .child(toggle("ToggleSwitch2", polyline_points, |s, on| s.polyline_points = on))
                    .child(header("polyLineSlider1", &polyline_slider, "Stroke Thickness"))
                    .into_any_element(),
            ),
            cx,
        );

        let data = Geometry::parse("M 10,100 C 100,25 300,250 400,75 H 200").expect("the sample's path data");
        let mut example = canvas(320., 200.).child(
            stack()
                .child(body("Draws a series of connected lines and curves."))
                // DarkGoldenrod
                .child(Path::new(data).stroke(rgb(0xb8860b)).stroke_thickness(px(path_width))),
        );
        if path_points {
            example = example
                .child(at(0., 130., "Point #1: (10,100)"))
                .child(at(40., 75., "Point #2: (100,25)"))
                .child(at(280., 175., "Point #3: (300,250)"))
                .child(at(360., 60., "Point #4: (400,75)"))
                .child(at(170., 60., "Point #5: (200,75)"));
        }
        let path = self.example(
            "line-path",
            sample(include_str!("../../samples/LinePath.txt"), &[("Slider1", path_width.to_string())]),
            example,
            None,
            Some(
                panel()
                    .child(toggle("ToggleSwitch", path_points, |s, on| s.path_points = on))
                    .child(header("pathSlider1", &path_slider, "Stroke Thickness"))
                    .into_any_element(),
            ),
            cx,
        );

        let group = GeometryGroup::new()
            .child(Geometry::line(point(px(10.), px(10.)), point(px(50.), px(30.))))
            .child(Geometry::ellipse(point(px(40.), px(70.)), px(radius_x), px(radius_y)))
            .child(Geometry::rectangle(point(px(30.), px(55.)), size(px(100.), px(30.))));
        let [r1, r2] = radius_sliders;
        let geometry_group = self.example(
            "line-geometry-group",
            sample(
                include_str!("../../samples/LineGeometryGroup.txt"),
                &[("Slider1", radius_x.to_string()), ("Slider2", radius_y.to_string())],
            ),
            canvas(100., 170.).child(
                stack()
                    .child(body("Composite geometry objects can be created using a GeometryGroup.").mb(px(15.)))
                    .child(Path::new(group).fill(rgb(0xccccff)).stroke(black()).stroke_thickness(px(4.))),
            ),
            None,
            Some(
                panel()
                    .child(header("geogroupslider1", &r1, "RadiusX"))
                    .child(header("geogroupslider2", &r2, "RadiusY"))
                    .into_any_element(),
            ),
            cx,
        );

        vec![line, polyline, path, geometry_group]
    }
}
