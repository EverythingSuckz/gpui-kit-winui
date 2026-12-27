//! WinUI's Chart.
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window,
    px, rgb, rgba,
};
use gpui_kit_winui::{
    BarOrientation, Button, CategorySortKey, CategorySortOrder, Chart, ChartAxis, ChartGridLines, ChartSeries, Checkbox, ComboBox,
    DataLabelOverride, DataMarkerOverride, Date, DateTimeIntervalType, MarkerShape, Slider, SliderEvent, SliderState, StrokeDashStyle,
    ToggleSwitch,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

const MONTHS: [&str; 6] = ["January", "February", "March", "April", "May", "June"];
const ORIENTATIONS: [(&str, BarOrientation); 2] = [("Vertical", BarOrientation::Vertical), ("Horizontal", BarOrientation::Horizontal)];
const SORT_KEYS: [(&str, &str, CategorySortKey); 2] =
    [("Data order", "Index", CategorySortKey::Index), ("Value", "Value", CategorySortKey::Value)];
const SORT_ORDERS: [(&str, CategorySortOrder); 2] =
    [("Ascending", CategorySortOrder::Ascending), ("Descending", CategorySortOrder::Descending)];
const GRID_LINES: [(&str, ChartGridLines); 3] =
    [("None", ChartGridLines::None), ("Major", ChartGridLines::Major), ("Minor", ChartGridLines::Minor)];
const DASH_STYLES: [(&str, StrokeDashStyle); 5] = [
    ("Solid", StrokeDashStyle::Solid),
    ("Dash", StrokeDashStyle::Dash),
    ("Dot", StrokeDashStyle::Dot),
    ("DashDot", StrokeDashStyle::DashDot),
    ("DashDotDot", StrokeDashStyle::DashDotDot),
];
const MARKER_SHAPES: [(&str, MarkerShape); 9] = [
    ("Circle", MarkerShape::Circle),
    ("Square", MarkerShape::Square),
    ("Diamond", MarkerShape::Diamond),
    ("Triangle", MarkerShape::Triangle),
    ("X", MarkerShape::X),
    ("Plus", MarkerShape::Plus),
    ("Asterisk", MarkerShape::Asterisk),
    ("ShortDash", MarkerShape::ShortDash),
    ("LongDash", MarkerShape::LongDash),
];
const INTERVALS: [(&str, DateTimeIntervalType); 4] = [
    ("Auto", DateTimeIntervalType::Auto),
    ("Day", DateTimeIntervalType::Day),
    ("Week", DateTimeIntervalType::Week),
    ("Month", DateTimeIntervalType::Month),
];
const FORMATS: [&str; 3] = ["month day", "month.abbreviated day", "shortdate"];
const INCOMING: [f64; 5] = [176., 169., 181., 165., 172.];

/// State the page's samples keep between frames.
pub(crate) struct State {
    legend: bool,
    orientation: usize,
    sort_key: usize,
    sort_order: usize,
    grid_lines: usize,
    axes: bool,
    tick_labels: bool,
    tick_marks: bool,
    forecast: bool,
    actual: bool,
    target: bool,
    dash: usize,
    thickness: Entity<SliderState>,
    shape: usize,
    markers: bool,
    labels: bool,
    interval: usize,
    format: usize,
    responses: Rc<[f64]>,
    incoming: usize,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let thickness = cx.new(|_| SliderState::new().min(1.).max(6.).step(1.).default_value(2.));
        cx.subscribe(&thickness, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
        Self {
            legend: true,
            orientation: 0,
            sort_key: 0,
            sort_order: 0,
            grid_lines: 1,
            axes: true,
            tick_labels: true,
            tick_marks: true,
            forecast: true,
            actual: true,
            target: true,
            dash: 0,
            thickness,
            shape: 0,
            markers: true,
            labels: true,
            interval: 2,
            format: 0,
            responses: Rc::from([184., 179., 173., 171., 168.]),
            incoming: 0,
        }
    }
}

fn boolean(on: bool) -> String {
    if on { "True" } else { "False" }.to_string()
}

fn set(this: &WeakEntity<Gallery>, cx: &mut App, change: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        change(&mut g.chart);
        cx.notify();
    })
    .ok();
}

fn combo<'a>(
    this: &WeakEntity<Gallery>,
    id: &'static str,
    header: &'static str,
    items: impl IntoIterator<Item = &'a str>,
    selected: usize,
    field: fn(&mut State) -> &mut usize,
) -> ComboBox {
    let this = this.clone();
    ComboBox::new(id).header(header).items(items.into_iter().map(SharedString::from)).selected_index(Some(selected)).on_change(
        move |index: &usize, _, cx| {
            let index = *index;
            set(&this, cx, |s| *field(s) = index);
        },
    )
}

fn switch(
    this: &WeakEntity<Gallery>,
    id: &'static str,
    header: &'static str,
    on: bool,
    field: fn(&mut State) -> &mut bool,
) -> ToggleSwitch {
    let this = this.clone();
    ToggleSwitch::new(id).header(header).on_content("Visible").off_content("Hidden").checked(on).on_click(move |on, _, cx| {
        let on = *on;
        set(&this, cx, |s| *field(s) = on);
    })
}

fn series_box(this: &WeakEntity<Gallery>, id: &'static str, label: &'static str, on: bool, field: fn(&mut State) -> &mut bool) -> Checkbox {
    let this = this.clone();
    Checkbox::new(id).label(label).checked(on).on_click(move |on, _, cx| {
        let on = *on;
        set(&this, cx, |s| *field(s) = on);
    })
}

fn options() -> gpui_kit_winui::zoom::Div {
    div().flex().flex_col().items_start().gap(px(12.))
}

/// A chart across the sample card.
fn chart(id: &'static str) -> Chart {
    Chart::new(id).w_full()
}

fn value_axis(label: &'static str) -> ChartAxis {
    ChartAxis::linear().label(label).grid_lines(ChartGridLines::Major)
}

impl Gallery {
    pub(crate) fn chart_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.chart_basic_line(cx),
            self.chart_bar(cx),
            self.chart_axis_options(cx),
            self.chart_styled_series(cx),
            self.chart_lines_and_markers(cx),
            self.chart_time_series(cx),
            self.chart_live_series(cx),
        ]
    }

    fn chart_basic_line(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let legend = self.chart.legend;
        let example = chart("chart-basic")
            .x_values(MONTHS)
            .x_axis(ChartAxis::category().label("Month"))
            .y_axis(value_axis("Profit").minimum(0.))
            .series(ChartSeries::line("2025").values([18., 26., 33., 39., 47., 52.]))
            .legend(legend)
            .legend_title("Profit");
        let toggle = switch(&this, "chart-legend", "Legend", legend, |s| &mut s.legend).into_any_element();
        let text = sample(include_str!("../../samples/ChartBasicLine.txt"), &[("ShowLegend", boolean(legend))]);
        self.example("chart-basic-line", text, example, None, Some(toggle), cx)
    }

    fn chart_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let s = &self.chart;
        let (orientation_name, orientation) = ORIENTATIONS[s.orientation];
        let (_, key_name, key) = SORT_KEYS[s.sort_key];
        let (order_name, order) = SORT_ORDERS[s.sort_order];
        let example = chart("chart-bar")
            .x_values(["North", "South", "East", "West"])
            .x_axis(ChartAxis::category().label("Region").sort_key(key).sort_order(order))
            .y_axis(value_axis("Units sold").minimum(0.))
            .series(ChartSeries::bar("Units sold").orientation(orientation).fill(rgb(0x0078d4)).values([42., 38., 51., 47.]));
        let panel = options()
            .child(combo(&this, "chart-orientation", "Orientation", ORIENTATIONS.map(|o| o.0), s.orientation, |s| &mut s.orientation))
            .child(combo(&this, "chart-sort-key", "Sort categories by", SORT_KEYS.map(|o| o.0), s.sort_key, |s| &mut s.sort_key))
            .child(combo(&this, "chart-sort-order", "Sort order", SORT_ORDERS.map(|o| o.0), s.sort_order, |s| &mut s.sort_order))
            .into_any_element();
        let subs =
            [("Orientation", orientation_name.to_string()), ("SortKey", key_name.to_string()), ("SortOrder", order_name.to_string())];
        let text = sample(include_str!("../../samples/ChartBar.txt"), &subs);
        self.example("chart-bar-sample", text, example, None, Some(panel), cx)
    }

    fn chart_axis_options(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let s = &self.chart;
        let (grid_name, grid) = GRID_LINES[s.grid_lines];
        let gray = rgb(0x767676);
        let style = |axis: ChartAxis| {
            axis.visible(s.axes).show_tick_labels(s.tick_labels).show_tick_marks(s.tick_marks).axis_line_color(gray).tick_color(gray)
        };
        let visitors = ChartAxis::linear()
            .label("Visitors (thousands)")
            .minimum(0.)
            .maximum(100.)
            .spacing(20.)
            .grid_lines(grid)
            .grid_line_major_color(rgba(0x80808066))
            .grid_line_minor_color(rgba(0x80808033));
        let example = chart("chart-axes")
            .x_values(["Q1", "Q2", "Q3", "Q4"])
            .x_axis(style(ChartAxis::category().label("Quarter")))
            .y_axis(style(visitors))
            .series(ChartSeries::line("Visitors").show_data_markers(true).values([35., 62., 48., 81.]));
        let panel = options()
            .child(combo(&this, "chart-grid-lines", "Grid lines", GRID_LINES.map(|o| o.0), s.grid_lines, |s| &mut s.grid_lines))
            .child(switch(&this, "chart-axes-visible", "Axes", s.axes, |s| &mut s.axes))
            .child(switch(&this, "chart-tick-labels", "Tick labels", s.tick_labels, |s| &mut s.tick_labels))
            .child(switch(&this, "chart-tick-marks", "Tick marks", s.tick_marks, |s| &mut s.tick_marks))
            .into_any_element();
        let subs = [
            ("GridLines", grid_name.to_string()),
            ("IsVisible", boolean(s.axes)),
            ("ShowTickLabels", boolean(s.tick_labels)),
            ("ShowTickMarks", boolean(s.tick_marks)),
        ];
        let text = sample(include_str!("../../samples/ChartAxisOptions.txt"), &subs);
        self.example("chart-axis-options", text, example, None, Some(panel), cx)
    }

    fn chart_styled_series(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let s = &self.chart;
        let forecast = ChartSeries::area("Forecast")
            .visible(s.forecast)
            .stroke(rgb(0x0078d4))
            .stroke_thickness(2.)
            .fill(rgba(0x0078d44d))
            .values([16., 25., 35., 40., 48., 55.]);
        let actual = ChartSeries::bar("Actual")
            .orientation(BarOrientation::Vertical)
            .visible(s.actual)
            .fill(rgb(0x008575))
            .show_data_labels(true)
            .values([12., 23., 37., 31., 46., 52.]);
        let target = ChartSeries::line("Target")
            .visible(s.target)
            .stroke(rgb(0xd13438))
            .stroke_thickness(2.)
            .stroke_dash_style(StrokeDashStyle::Dash)
            .show_data_markers(true)
            .marker_shape(MarkerShape::Diamond)
            .data_marker_color(rgb(0xd13438))
            .values([20., 25., 40., 40., 50., 50.]);
        let example = chart("chart-styled")
            .x_values(MONTHS)
            .x_axis(ChartAxis::category().label("Month"))
            .y_axis(value_axis("Revenue").minimum(0.).maximum(60.).spacing(10.))
            .series(forecast)
            .series(actual)
            .series(target)
            .legend(true)
            .legend_title("Monthly results")
            .h(px(360.));
        let panel = options()
            .gap(px(4.))
            .child(body("Visible series").line_height(px(20.)).font_weight(FontWeight::SEMIBOLD))
            .child(series_box(&this, "chart-forecast", "Forecast", s.forecast, |s| &mut s.forecast))
            .child(series_box(&this, "chart-actual", "Actual", s.actual, |s| &mut s.actual))
            .child(series_box(&this, "chart-target", "Target", s.target, |s| &mut s.target))
            .into_any_element();
        let subs = [("ForecastVisible", boolean(s.forecast)), ("ActualVisible", boolean(s.actual)), ("TargetVisible", boolean(s.target))];
        let text = sample(include_str!("../../samples/ChartStyledSeries.txt"), &subs);
        self.example("chart-styled-series", text, example, None, Some(panel), cx)
    }

    fn chart_lines_and_markers(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let s = &self.chart;
        let (dash_name, dash) = DASH_STYLES[s.dash];
        let (shape_name, shape) = MARKER_SHAPES[s.shape];
        let thickness = s.thickness.read(cx).value().end();
        let purple = rgb(0x8764b8);
        let visits = ChartSeries::line("Visits")
            .stroke(purple)
            .stroke_dash_style(dash)
            .stroke_thickness(thickness)
            .show_data_markers(s.markers)
            .marker_shape(shape)
            .data_marker_color(purple)
            .show_data_labels(s.labels)
            .data_label_override(3, DataLabelOverride::new("Peak"))
            .data_marker_override(3, DataMarkerOverride::new(MarkerShape::Diamond).color(purple))
            .values([120., 135., 128., 172., 150., 98., 110.]);
        let example = chart("chart-lines")
            .x_values(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
            .x_axis(ChartAxis::category().label("Day"))
            .y_axis(value_axis("Visits").minimum(0.))
            .series(visits);
        let panel = options()
            .child(combo(&this, "chart-dash", "Line dash style", DASH_STYLES.map(|o| o.0), s.dash, |s| &mut s.dash))
            .child(Slider::new("chart-thickness", &s.thickness).header("Line thickness").w(px(154.)))
            .child(combo(&this, "chart-marker-shape", "Marker shape", MARKER_SHAPES.map(|o| o.0), s.shape, |s| &mut s.shape))
            .child(switch(&this, "chart-markers", "Data markers", s.markers, |s| &mut s.markers))
            .child(switch(&this, "chart-labels", "Data labels", s.labels, |s| &mut s.labels))
            .into_any_element();
        let subs = [
            ("StrokeDashStyle", dash_name.to_string()),
            ("StrokeThickness", thickness.to_string()),
            ("MarkerShape", shape_name.to_string()),
            ("ShowDataMarkers", boolean(s.markers)),
            ("ShowDataLabels", boolean(s.labels)),
        ];
        let text = sample(include_str!("../../samples/ChartLinesAndMarkers.txt"), &subs);
        self.example("chart-lines-and-markers", text, example, None, Some(panel), cx)
    }

    fn chart_time_series(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let s = &self.chart;
        let (interval_name, interval) = INTERVALS[s.interval];
        let format = FORMATS[s.format];
        let dates = [(8, 3), (8, 10), (8, 17), (8, 24), (8, 31)].map(|(month, day)| Date::constant(2026, month, day));
        let axis = ChartAxis::date_time()
            .label("Date")
            .date_minimum(Date::constant(2026, 7, 27))
            .date_maximum(Date::constant(2026, 9, 7))
            .interval_type(interval)
            .label_format(format);
        let example = chart("chart-time")
            .x_dates(dates)
            .x_axis(axis)
            .y_axis(value_axis("Temperature (°F)"))
            .series(ChartSeries::area("Temperature").values([72., 76., 74., 79., 77.]));
        let panel = options()
            .child(combo(&this, "chart-interval", "Tick interval", INTERVALS.map(|o| o.0), s.interval, |s| &mut s.interval))
            .child(combo(&this, "chart-format", "Tick label format", FORMATS, s.format, |s| &mut s.format))
            .into_any_element();
        let subs = [("IntervalType", interval_name.to_string()), ("LabelFormat", format.to_string())];
        let text = sample(include_str!("../../samples/ChartTimeSeries.txt"), &subs);
        self.example("chart-time-series", text, example, None, Some(panel), cx)
    }

    fn chart_live_series(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let responses = self.chart.responses.clone();
        let latest = responses.last().copied().unwrap_or_default();
        let summary = format!("Latest: {latest:.0} ms ({} samples)", responses.len());
        let example = chart("chart-live")
            .y_axis(value_axis("Milliseconds").minimum(0.))
            .series(ChartSeries::line("Response time").show_data_markers(true).values(responses));
        let add = Button::new("chart-add-sample").label("Add sample").on_click(move |_, _, cx| {
            set(&this, cx, |s| {
                // the eight most recent values
                let kept = s.responses.len().saturating_sub(7);
                s.responses = s.responses[kept..].iter().copied().chain([INCOMING[s.incoming]]).collect();
                s.incoming = (s.incoming + 1) % INCOMING.len();
            });
        });
        let text = sample(include_str!("../../samples/ChartLiveSeries.txt"), &[]);
        let output = body(summary).into_any_element();
        self.example("chart-live-series", text, example, Some(output), Some(add.into_any_element()), cx)
    }
}
