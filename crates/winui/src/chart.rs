//! WinUI's Chart (preview): line, area and bar series on category, linear and date-time axes.
//!
//! Its source isn't public: sizes and colours are measured from WinUI Gallery's Chart page,
//! and the automatic axis range follows the rule that page's samples show (Excel's).

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    App, BorderStyle, Bounds, Edges, ElementId, FontWeight, Hsla, IntoElement, PathBuilder, Pixels, Point, Refineable as _,
    RenderOnce, ShapedLine, SharedString, StyleRefinement, Styled, TextRun, TransformationMatrix, Window, canvas, fill, font,
    point, px, quad, rgb, size,
};
use crate::zoom::Pen;
use jiff::civil::Date;

use crate::ActiveWinUiTheme as _;
use crate::globalization::{Calendar, CalendarIdentifier, user_language};
use crate::tokens::keys;

// Fluent's data visualisation palette; the first two are what the page's unset brushes show
const PALETTE: [u32; 10] = [0x637cef, 0xe3008c, 0x2aa0a4, 0x9373c0, 0x13a10e, 0x3a96dd, 0xca5010, 0x57811b, 0xb146c2, 0xae8c00];

// measured in DIPs on WinUI Gallery's Chart page
const TICK_FONT: f32 = 10.;
const TICK_LINE: f32 = 14.;
const TITLE_FONT: f32 = 11.;
const TITLE_LINE: f32 = 15.;
const LEGEND_TITLE_FONT: f32 = 12.;
const LEGEND_TITLE_LINE: f32 = 16.;
const LEGEND_KEY: f32 = 30.;
const LEGEND_SWATCH: f32 = 12.;
const LEGEND_TOP: f32 = 6.;
const LEGEND_SPACING: f32 = 8.;
const LEGEND_BOTTOM: f32 = 21.;
const PLOT_INSET: f32 = 6.;
const Y_TITLE_WIDTH: f32 = 24.;
const Y_TITLE_BASELINE: f32 = 12.5;
const Y_LABEL_GAP: f32 = 8.;
const X_LABEL_TOP: f32 = 10.;
const X_LABEL_BAND: f32 = 23.;
const X_TITLE_BAND: f32 = 23.;
const X_TITLE_TOP: f32 = 31.;
const TICK_LENGTH: f32 = 6.;
const BAR_SHARE: f32 = 0.75;
const MARKER: f32 = 12.6;
const POINT_LABEL: f32 = 13.;
// how far markers on the plot's edge may reach out of it
const CLIP_BLEED: f32 = 8.;
const MAX_TICKS: usize = 1000;

/// Which grid lines an axis draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartGridLines {
    #[default]
    None,
    Major,
    /// Major lines with four fainter ones between each pair.
    Minor,
}

/// What a category axis sorts its categories by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CategorySortKey {
    #[default]
    Index,
    /// The first visible series' values.
    Value,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CategorySortOrder {
    #[default]
    Ascending,
    Descending,
}

/// The distance between a date-time axis' ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateTimeIntervalType {
    #[default]
    Auto,
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeDashStyle {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}

impl StrokeDashStyle {
    /// Dash and gap lengths in stroke widths (the Office presets).
    fn pattern(self) -> &'static [f32] {
        match self {
            Self::Solid => &[],
            Self::Dash => &[4., 3.],
            Self::Dot => &[1., 3.],
            Self::DashDot => &[4., 3., 1., 3.],
            Self::DashDotDot => &[4., 3., 1., 3., 1., 3.],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkerShape {
    #[default]
    Circle,
    Square,
    Diamond,
    Triangle,
    X,
    Plus,
    Asterisk,
    ShortDash,
    LongDash,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarOrientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Replaces one point's data label.
#[derive(Clone, Debug)]
pub struct DataLabelOverride {
    pub text: SharedString,
    pub color: Option<Hsla>,
}

impl DataLabelOverride {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), color: None }
    }

    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

/// Replaces one point's data marker.
#[derive(Clone, Copy, Debug)]
pub struct DataMarkerOverride {
    pub shape: MarkerShape,
    pub color: Option<Hsla>,
}

impl DataMarkerOverride {
    pub fn new(shape: MarkerShape) -> Self {
        Self { shape, color: None }
    }

    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AxisKind {
    Category,
    Linear,
    DateTime,
}

/// A chart axis. The x axis holds categories or dates, the y axis values, whichever way bars run.
#[derive(Clone)]
pub struct ChartAxis {
    kind: AxisKind,
    label: Option<SharedString>,
    visible: bool,
    tick_labels: bool,
    tick_marks: bool,
    grid: ChartGridLines,
    line_color: Option<Hsla>,
    tick_color: Option<Hsla>,
    label_color: Option<Hsla>,
    major_color: Option<Hsla>,
    minor_color: Option<Hsla>,
    minimum: Option<f64>,
    maximum: Option<f64>,
    spacing: Option<f64>,
    sort_key: CategorySortKey,
    sort_order: CategorySortOrder,
    date_minimum: Option<Date>,
    date_maximum: Option<Date>,
    interval: DateTimeIntervalType,
    format: SharedString,
}

macro_rules! setters {
    ($($(#[$doc:meta])* $name:ident: $field:ident = $type:ty => $value:expr;)*) => {
        $($(#[$doc])* pub fn $name(mut self, $field: $type) -> Self {
            self.$field = $value;
            self
        })*
    };
}

impl ChartAxis {
    fn new(kind: AxisKind) -> Self {
        Self {
            kind,
            label: None,
            visible: true,
            tick_labels: true,
            tick_marks: false,
            grid: ChartGridLines::None,
            line_color: None,
            tick_color: None,
            label_color: None,
            major_color: None,
            minor_color: None,
            minimum: None,
            maximum: None,
            spacing: None,
            sort_key: CategorySortKey::Index,
            sort_order: CategorySortOrder::Ascending,
            date_minimum: None,
            date_maximum: None,
            interval: DateTimeIntervalType::Auto,
            format: SharedString::default(),
        }
    }

    pub fn category() -> Self {
        Self::new(AxisKind::Category)
    }

    pub fn linear() -> Self {
        Self::new(AxisKind::Linear)
    }

    pub fn date_time() -> Self {
        Self::new(AxisKind::DateTime)
    }

    /// The axis title.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    setters! {
        visible: visible = bool => visible;
        show_tick_labels: tick_labels = bool => tick_labels;
        show_tick_marks: tick_marks = bool => tick_marks;
        grid_lines: grid = ChartGridLines => grid;
        axis_line_color: line_color = impl Into<Hsla> => Some(line_color.into());
        tick_color: tick_color = impl Into<Hsla> => Some(tick_color.into());
        tick_label_color: label_color = impl Into<Hsla> => Some(label_color.into());
        grid_line_major_color: major_color = impl Into<Hsla> => Some(major_color.into());
        grid_line_minor_color: minor_color = impl Into<Hsla> => Some(minor_color.into());
        /// Linear axes.
        minimum: minimum = f64 => Some(minimum);
        /// Linear axes.
        maximum: maximum = f64 => Some(maximum);
        /// The distance between a linear axis' ticks.
        spacing: spacing = f64 => Some(spacing).filter(|s| *s > 0.);
        /// Category axes.
        sort_key: sort_key = CategorySortKey => sort_key;
        /// Category axes.
        sort_order: sort_order = CategorySortOrder => sort_order;
        /// Date-time axes.
        date_minimum: date_minimum = Date => Some(date_minimum);
        /// Date-time axes.
        date_maximum: date_maximum = Date => Some(date_maximum);
        /// Date-time axes.
        interval_type: interval = DateTimeIntervalType => interval;
    }

    /// A date-time axis' `DateTimeFormatter` template: "month day", "shortdate".
    pub fn label_format(mut self, format: impl Into<SharedString>) -> Self {
        self.format = format.into();
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Line,
    Area,
    Bar,
}

/// One line, area or bar series. A `NaN` value is a missing point.
#[derive(Clone)]
pub struct ChartSeries {
    kind: Kind,
    title: SharedString,
    values: Rc<[f64]>,
    visible: bool,
    stroke: Option<Hsla>,
    fill: Option<Hsla>,
    thickness: Option<f32>,
    dash: StrokeDashStyle,
    markers: bool,
    shape: MarkerShape,
    marker_color: Option<Hsla>,
    data_labels: bool,
    label_color: Option<Hsla>,
    label_overrides: BTreeMap<usize, DataLabelOverride>,
    marker_overrides: BTreeMap<usize, DataMarkerOverride>,
    orientation: BarOrientation,
}

impl ChartSeries {
    fn new(kind: Kind, title: SharedString) -> Self {
        Self {
            kind,
            title,
            values: Rc::from([]),
            visible: true,
            stroke: None,
            fill: None,
            thickness: None,
            dash: StrokeDashStyle::Solid,
            markers: false,
            shape: MarkerShape::Circle,
            marker_color: None,
            data_labels: false,
            label_color: None,
            label_overrides: BTreeMap::new(),
            marker_overrides: BTreeMap::new(),
            orientation: BarOrientation::Horizontal,
        }
    }

    pub fn line(title: impl Into<SharedString>) -> Self {
        Self::new(Kind::Line, title.into())
    }

    pub fn area(title: impl Into<SharedString>) -> Self {
        Self::new(Kind::Area, title.into())
    }

    pub fn bar(title: impl Into<SharedString>) -> Self {
        Self::new(Kind::Bar, title.into())
    }

    /// The y values. An `Rc<[f64]>` kept by the caller is shared, not copied.
    pub fn values(mut self, values: impl Into<Rc<[f64]>>) -> Self {
        self.values = values.into();
        self
    }

    setters! {
        visible: visible = bool => visible;
        stroke: stroke = impl Into<Hsla> => Some(stroke.into());
        /// Area and bar series.
        fill: fill = impl Into<Hsla> => Some(fill.into());
        stroke_thickness: thickness = f32 => Some(thickness).filter(|t| *t >= 0.);
        stroke_dash_style: dash = StrokeDashStyle => dash;
        show_data_markers: markers = bool => markers;
        marker_shape: shape = MarkerShape => shape;
        data_marker_color: marker_color = impl Into<Hsla> => Some(marker_color.into());
        show_data_labels: data_labels = bool => data_labels;
        data_label_color: label_color = impl Into<Hsla> => Some(label_color.into());
        /// Bar series. Bars lie down only when every series is a horizontal bar.
        orientation: orientation = BarOrientation => orientation;
    }

    pub fn data_label_override(mut self, index: usize, label: DataLabelOverride) -> Self {
        self.label_overrides.insert(index, label);
        self
    }

    pub fn data_marker_override(mut self, index: usize, marker: DataMarkerOverride) -> Self {
        self.marker_overrides.insert(index, marker);
        self
    }
}

/// WinUI's `Chart`. Fills the width it's given; 320 tall unless styled otherwise.
#[derive(IntoElement)]
pub struct Chart {
    id: ElementId,
    x_axis: Option<ChartAxis>,
    y_axis: Option<ChartAxis>,
    categories: Rc<[SharedString]>,
    dates: Rc<[Date]>,
    series: Vec<ChartSeries>,
    legend: bool,
    legend_title: Option<SharedString>,
    style: StyleRefinement,
}

impl Chart {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            x_axis: None,
            y_axis: None,
            categories: Rc::from([]),
            dates: Rc::from([]),
            series: Vec::new(),
            legend: false,
            legend_title: None,
            style: StyleRefinement::default(),
        }
    }

    /// Named or numbered x values. Without any, points are numbered from 1.
    pub fn x_values<T: Into<SharedString>>(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.categories = values.into_iter().map(Into::into).collect();
        self
    }

    /// Date x values, in ascending order.
    pub fn x_dates(mut self, dates: impl Into<Rc<[Date]>>) -> Self {
        self.dates = dates.into();
        self
    }

    pub fn x_axis(mut self, axis: ChartAxis) -> Self {
        self.x_axis = Some(axis);
        self
    }

    pub fn y_axis(mut self, axis: ChartAxis) -> Self {
        self.y_axis = Some(axis);
        self
    }

    pub fn series(mut self, series: ChartSeries) -> Self {
        self.series.push(series);
        self
    }

    pub fn legend(mut self, shown: bool) -> Self {
        self.legend = shown;
        self
    }

    pub fn legend_title(mut self, title: impl Into<SharedString>) -> Self {
        self.legend_title = Some(title.into());
        self
    }
}

impl Styled for Chart {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Chart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let calendar = (!self.dates.is_empty()).then(|| {
            let id = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-chart".into());
            window.use_keyed_state(id, cx, |_, _| Rc::new(Calendar::new(CalendarIdentifier::Gregorian, user_language()))).read(cx).clone()
        });
        let format_date = |date: Date, format: &SharedString| {
            let format = if format.is_empty() { "shortdate" } else { format };
            calendar.as_ref().map(|c| c.format(format, date)).unwrap_or_default()
        };
        let mut scene = Scene::new(&self, Palette::new(cx), format_date);
        let mut root = canvas(
            |_, _, _| Pen::new(),
            move |bounds, pen, window, cx| {
                scene.pen = pen;
                scene.paint(bounds, window, cx)
            },
        ).w_full().h(px(320.));
        root.style().refine(&self.style);
        root
    }
}

/// The theme's colours, and its font.
#[derive(Clone)]
struct Palette {
    foreground: Hsla,
    axis: Hsla,
    implicit_axis: Hsla,
    grid: Hsla,
    minor_grid: Hsla,
    secondary: Hsla,
    family: SharedString,
}

impl Palette {
    fn new(cx: &App) -> Self {
        let t = cx.winui();
        let foreground = t.color(keys::TEXT_FILL_COLOR_PRIMARY);
        let faded = |share: f32| foreground.opacity(share);
        Self {
            foreground,
            axis: faded(0.5),
            implicit_axis: faded(0.14),
            grid: faded(0.25),
            minor_grid: faded(0.12),
            secondary: faded(0.43),
            family: t.font_family.clone(),
        }
    }
}

/// An axis with its colours settled.
struct AxisLook {
    title: Option<SharedString>,
    visible: bool,
    tick_labels: bool,
    tick_marks: bool,
    grid: ChartGridLines,
    line: Hsla,
    tick: Hsla,
    label: Hsla,
    major: Hsla,
    minor: Hsla,
}

impl AxisLook {
    fn new(axis: Option<&ChartAxis>, colors: &Palette) -> Self {
        let implicit = axis.is_none();
        let axis = axis.cloned().unwrap_or_else(|| ChartAxis::new(AxisKind::Linear));
        let line = axis.line_color.unwrap_or(if implicit { colors.implicit_axis } else { colors.axis });
        Self {
            title: axis.label,
            visible: axis.visible,
            tick_labels: axis.tick_labels,
            tick_marks: axis.tick_marks,
            grid: axis.grid,
            line,
            tick: axis.tick_color.unwrap_or(line),
            label: axis.label_color.unwrap_or(if implicit { colors.secondary } else { colors.foreground }),
            major: axis.major_color.unwrap_or(colors.grid),
            minor: axis.minor_color.unwrap_or(colors.minor_grid),
        }
    }

    fn title(&self) -> Option<SharedString> {
        self.title.clone().filter(|t| self.visible && !t.is_empty())
    }

    fn labels(&self) -> bool {
        self.visible && self.tick_labels
    }
}

/// Where the x values sit, as shares of the category axis.
struct Categories {
    /// By data index.
    at: Vec<f32>,
    /// Data indices in the order they're drawn.
    order: Vec<usize>,
    /// The width one category has.
    band: f32,
    ticks: Vec<(f32, SharedString)>,
}

impl Categories {
    fn new(chart: &Chart, count: usize, format_date: impl Fn(Date, &SharedString) -> SharedString) -> Self {
        let axis = chart.x_axis.clone().unwrap_or_else(ChartAxis::category);
        if axis.kind == AxisKind::DateTime && !chart.dates.is_empty() {
            return Self::dates(&axis, &chart.dates, format_date);
        }
        let values = chart.series.iter().find(|s| s.visible).map(|s| &s.values[..]).unwrap_or_default();
        let order = category_order(count, axis.sort_key, axis.sort_order, values);
        let banded = chart.series.iter().any(|s| s.kind == Kind::Bar);
        let mut at = vec![0.; count];
        let mut ticks = Vec::with_capacity(count);
        for (slot, &index) in order.iter().enumerate() {
            at[index] = slot_position(slot, count, banded);
            let name = chart.categories.get(index).cloned();
            let date = || chart.dates.get(index).map(|d| format_date(*d, &axis.format));
            ticks.push((at[index], name.or_else(date).unwrap_or_else(|| (index + 1).to_string().into())));
        }
        let gaps = if banded { count } else { count.saturating_sub(1) };
        Self { at, order, band: 1. / gaps.max(1) as f32, ticks }
    }

    fn dates(axis: &ChartAxis, dates: &[Date], format_date: impl Fn(Date, &SharedString) -> SharedString) -> Self {
        let first = axis.date_minimum.or_else(|| dates.iter().min().copied()).unwrap_or_default();
        let last = axis.date_maximum.or_else(|| dates.iter().max().copied()).unwrap_or_default().max(first);
        let step = DateStep::of(axis.interval, days(last) - days(first));
        let ticks = step.ticks(first, last);
        // each tick sits in the middle of its interval
        let low = days(first) - step.days() / 2.;
        let high = days(ticks.last().copied().unwrap_or(first).max(last)) + step.days() / 2.;
        let place = |d: Date| ((days(d) - low) / (high - low)) as f32;
        Self {
            at: dates.iter().map(|d| place(*d)).collect(),
            order: (0..dates.len()).collect(),
            band: (step.days() / (high - low)) as f32,
            ticks: ticks.into_iter().map(|d| (place(d), format_date(d, &axis.format))).collect(),
        }
    }
}

fn slot_position(slot: usize, count: usize, banded: bool) -> f32 {
    if banded {
        (slot as f32 + 0.5) / count as f32
    } else if count > 1 {
        slot as f32 / (count - 1) as f32
    } else {
        0.5
    }
}

fn category_order(count: usize, key: CategorySortKey, order: CategorySortOrder, values: &[f64]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..count).collect();
    if key == CategorySortKey::Value {
        let value = |i: usize| values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(f64::NEG_INFINITY);
        indices.sort_by(|a, b| value(*a).total_cmp(&value(*b)));
    }
    if order == CategorySortOrder::Descending {
        indices.reverse();
    }
    indices
}

fn days(date: Date) -> f64 {
    (date.duration_since(Date::constant(1970, 1, 1)).as_hours() / 24) as f64
}

/// The distance between date ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DateStep {
    Days(i64),
    Months(i64),
}

impl DateStep {
    fn of(interval: DateTimeIntervalType, span: f64) -> Self {
        match interval {
            DateTimeIntervalType::Day => Self::Days(1),
            DateTimeIntervalType::Week => Self::Days(7),
            DateTimeIntervalType::Month => Self::Months(1),
            DateTimeIntervalType::Year => Self::Months(12),
            // the finest that needs ten ticks at most
            DateTimeIntervalType::Auto => [1, 2, 7, 14]
                .map(Self::Days)
                .into_iter()
                .chain([1, 3, 6, 12, 24, 60, 120].map(Self::Months))
                .find(|step| span / step.days() < 10.)
                .unwrap_or(Self::Months(1200)),
        }
    }

    fn days(self) -> f64 {
        match self {
            Self::Days(n) => n as f64,
            Self::Months(n) => n as f64 * 30.4375,
        }
    }

    fn ticks(self, first: Date, last: Date) -> Vec<Date> {
        (0..MAX_TICKS as i64)
            .map_while(|i| {
                let span = match self {
                    Self::Days(n) => jiff::Span::new().try_days(n * i),
                    Self::Months(n) => jiff::Span::new().try_months(n * i),
                };
                first.checked_add(span.ok()?).ok().filter(|d| *d <= last)
            })
            .collect()
    }
}

/// A linear axis' range and tick distance.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    min: f64,
    max: f64,
    step: f64,
}

impl Scale {
    /// `data` is the lowest and highest value plotted. A range that isn't set starts at zero
    /// unless the values are all within a sixth of the highest, and gets 5% of headroom.
    fn new(data: Option<(f64, f64)>, minimum: Option<f64>, maximum: Option<f64>, spacing: Option<f64>, intervals: f64) -> Self {
        let (low, high) = data.unwrap_or((0., 1.));
        let close = (low > 0. && low > high * 5. / 6.) || (high < 0. && high < low * 5. / 6.);
        let narrow = minimum.is_none() && high > low && close;
        let half = (high - low) / 2.;
        let (from, to) = match narrow {
            true => (low - half, high + (high - low) * 0.05),
            false => {
                let (from, to) = (low.min(0.), high.max(0.));
                let headroom = (to - from) * 0.05;
                (if from < 0. { from - headroom } else { from }, if to > 0. { to + headroom } else { to })
            }
        };
        let from = minimum.filter(|m| m.is_finite()).unwrap_or(from);
        let mut to = maximum.filter(|m| m.is_finite()).unwrap_or(to);
        if to <= from {
            to = from + 1.;
        }
        let range = to - from;
        let step = spacing.filter(|s| range / s <= MAX_TICKS as f64).unwrap_or_else(|| nice_step(range / intervals));
        Self {
            min: if minimum.is_some() { from } else { (from / step + 1e-9).floor() * step },
            max: if maximum.is_some() { to } else { (to / step - 1e-9).ceil() * step },
            step,
        }
    }

    /// The values `step` apart from the minimum up.
    fn ticks(&self, step: f64) -> impl Iterator<Item = f64> {
        let count = (((self.max - self.min) / step + 1e-6).floor() as usize).min(MAX_TICKS * 5);
        let min = self.min;
        (0..=count).map(move |i| min + step * i as f64)
    }

    fn share(&self, value: f64) -> f32 {
        ((value - self.min) / (self.max - self.min)) as f32
    }
}

/// The next of 1, 2, 5 times a power of ten.
fn nice_step(raw: f64) -> f64 {
    let power = 10f64.powf(raw.log10().floor());
    let part = raw / power;
    let nice = [1., 2., 5.].into_iter().find(|n| part <= n + 1e-9).unwrap_or(10.);
    nice * power
}

/// `value` with as many decimals as `step` has.
fn tick_text(value: f64, step: f64) -> SharedString {
    let decimals = (0..10).find(|d| (step * 10f64.powi(*d) - (step * 10f64.powi(*d)).round()).abs() < 1e-6).unwrap_or(10) as usize;
    // adding zero turns -0 into 0
    format!("{:.decimals$}", value + 0.).into()
}

fn value_text(value: f64) -> SharedString {
    ((value * 1e6).round() / 1e6 + 0.).to_string().into()
}

/// Which side of its point a data label goes, to stay clear of the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// The label starts at the point.
    After,
    Centre,
    /// The label ends at the point.
    Before,
}

/// Whether a line's data label goes above its point, and to which side.
fn label_place(previous: Option<f64>, value: f64, next: Option<f64>, span: f64) -> (bool, Side) {
    let mean = match (previous, next) {
        (Some(p), Some(n)) => (p + n) / 2.,
        (Some(v), None) | (None, Some(v)) => v,
        (None, None) => value,
    };
    let side = match (previous, next) {
        (Some(p), Some(n)) => {
            // a steep or through-going segment would cross a centred label
            if (p < value) != (n < value) || (n - value).abs() > span * 0.1 { Side::After } else { Side::Centre }
        }
        (None, Some(_)) => Side::After,
        (Some(_), None) => Side::Before,
        (None, None) => Side::Centre,
    };
    (value >= mean, side)
}

/// Keeps the first, lowest, highest and last point of each run within one DIP column.
fn decimate(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut kept = Vec::new();
    for run in points.chunk_by(|a, b| a.0.floor() == b.0.floor()) {
        let by_y = |a: &usize, b: &usize| run[*a].1.total_cmp(&run[*b].1);
        let lowest = (0..run.len()).min_by(by_y).unwrap_or(0);
        let highest = (0..run.len()).max_by(by_y).unwrap_or(0);
        let mut picks = [0, lowest, highest, run.len() - 1];
        picks.sort_unstable();
        let mut previous = None;
        for pick in picks {
            if previous.replace(pick) != Some(pick) {
                kept.push(run[pick]);
            }
        }
    }
    kept
}

/// A series with its brushes settled.
struct Plotted {
    series: ChartSeries,
    stroke: Hsla,
    fill: Hsla,
    marker: Hsla,
}

/// Unset brushes take the palette's colours in turn, hidden series included.
fn paint_series(series: &[ChartSeries]) -> Vec<Plotted> {
    let mut used = 0;
    let mut take = |set: Option<Hsla>| {
        set.unwrap_or_else(|| {
            let color = rgb(PALETTE[used % PALETTE.len()]).into();
            used += 1;
            color
        })
    };
    series
        .iter()
        .map(|s| {
            let (fill, stroke) = match s.kind {
                Kind::Line => (None, take(s.stroke)),
                Kind::Area | Kind::Bar => {
                    let fill = take(s.fill);
                    (Some(fill), take(s.stroke))
                }
            };
            let marker = if s.markers { take(s.marker_color) } else { stroke };
            Plotted { series: s.clone(), stroke, fill: fill.unwrap_or(stroke), marker }
        })
        .collect()
}

/// Everything about a chart that doesn't depend on its size.
struct Scene {
    colors: Palette,
    categories: Categories,
    x: AxisLook,
    y: AxisLook,
    y_range: (Option<f64>, Option<f64>, Option<f64>),
    series: Vec<Plotted>,
    data: Option<(f64, f64)>,
    /// Bars lie along the width, so categories run up the height.
    transposed: bool,
    legend: bool,
    legend_title: Option<SharedString>,
    pen: Pen,
}

impl Scene {
    fn new(chart: &Chart, colors: Palette, format_date: impl Fn(Date, &SharedString) -> SharedString) -> Self {
        let count = chart.series.iter().map(|s| s.values.len()).chain([chart.categories.len(), chart.dates.len()]).max().unwrap_or(0);
        let visible = || chart.series.iter().filter(|s| s.visible);
        let mut data = visible().flat_map(|s| s.values.iter().copied()).filter(|v| v.is_finite()).fold(None, |range, v| {
            let (low, high) = range.unwrap_or((v, v));
            Some((f64::min(low, v), f64::max(high, v)))
        });
        // bars grow from zero
        if visible().any(|s| s.kind == Kind::Bar) {
            data = data.map(|(low, high)| (low.min(0.), high.max(0.)));
        }
        let y = chart.y_axis.as_ref();
        Self {
            categories: Categories::new(chart, count, format_date),
            x: AxisLook::new(chart.x_axis.as_ref(), &colors),
            y: AxisLook::new(y, &colors),
            y_range: (y.and_then(|a| a.minimum), y.and_then(|a| a.maximum), y.and_then(|a| a.spacing)),
            series: paint_series(&chart.series),
            data,
            transposed: !chart.series.is_empty()
                && chart.series.iter().all(|s| s.kind == Kind::Bar)
                && chart.series[0].orientation == BarOrientation::Horizontal,
            legend: chart.legend,
            legend_title: chart.legend_title.clone(),
            colors,
            pen: Pen::default(),
        }
    }

    fn shape(&self, text: SharedString, size: f32, color: Hsla, weight: FontWeight, window: &mut Window) -> Label {
        let mut face = font(self.colors.family.clone());
        face.weight = weight;
        let run = TextRun { len: text.len(), font: face, color, background_color: None, underline: None, strikethrough: None };
        Label { line: window.text_system().shape_line(text, px(size), &[run], None), color }
    }

    fn visible(&self) -> impl Iterator<Item = &Plotted> {
        self.series.iter().filter(|p| p.series.visible)
    }
}

struct Label {
    line: ShapedLine,
    color: Hsla,
}

/// The room an axis' ticks and title take, and its shaped labels.
struct Ruler {
    /// Shares of the axis, from the left or the bottom, with their labels.
    ticks: Vec<(f32, Option<Label>)>,
    minor: Vec<f32>,
    widest: f32,
}

/// The plot area in window coordinates.
#[derive(Clone, Copy)]
struct Plot {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    transposed: bool,
}

impl Plot {
    fn right(&self) -> f32 {
        self.left + self.width
    }

    fn bottom(&self) -> f32 {
        self.top + self.height
    }

    fn x(&self, share: f32) -> f32 {
        self.left + self.width * share
    }

    fn y(&self, share: f32) -> f32 {
        self.bottom() - self.height * share
    }

    /// The point at these shares of the category and value axes.
    fn at(&self, category: f32, value: f32) -> (f32, f32) {
        match self.transposed {
            true => (self.x(value), self.y(category)),
            false => (self.x(category), self.y(value)),
        }
    }
}

fn pt((x, y): (f32, f32)) -> Point<Pixels> {
    point(px(x), px(y))
}

fn rect(left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
}

fn line(pen: Pen, window: &mut Window, from: (f32, f32), to: (f32, f32), color: Hsla) {
    // every line here is level or upright: a quad is crisper and cheaper than a path
    let (left, right) = (from.0.min(to.0), from.0.max(to.0));
    let (top, bottom) = (from.1.min(to.1), from.1.max(to.1));
    let bounds = match right - left >= bottom - top {
        true => rect(left, top - 0.5, right - left, 1.),
        false => rect(left - 0.5, top, 1., bottom - top),
    };
    pen.quad(fill(bounds, color), window);
}

fn polyline(pen: Pen, window: &mut Window, runs: &[Vec<(f32, f32)>], width: f32, dash: StrokeDashStyle, color: Hsla) {
    if width <= 0. {
        return;
    }
    let mut path = PathBuilder::stroke(px(width * pen.scale()));
    if !dash.pattern().is_empty() {
        let lengths: Vec<Pixels> = dash.pattern().iter().map(|l| px(l * width * pen.scale())).collect();
        path = path.dash_array(&lengths);
    }
    for run in runs.iter().filter(|r| r.len() > 1) {
        path.move_to(pen.at(pt(run[0])));
        for &p in &run[1..] {
            path.line_to(pen.at(pt(p)));
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn polygon(pen: Pen, window: &mut Window, points: &[(f32, f32)], color: Hsla) {
    let Some((first, rest)) = points.split_first() else {
        return;
    };
    let mut path = PathBuilder::fill();
    path.move_to(pen.at(pt(*first)));
    for &p in rest {
        path.line_to(pen.at(pt(p)));
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn marker(pen: Pen, window: &mut Window, shape: MarkerShape, (x, y): (f32, f32), color: Hsla) {
    let r = MARKER / 2.;
    let around = |count: usize, radius: f32| -> Vec<(f32, f32)> {
        (0..count)
            .map(|i| {
                let angle = i as f32 / count as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                (x + radius * angle.cos(), y + radius * angle.sin())
            })
            .collect()
    };
    let bar = |w: f32, h: f32| rect(x - w / 2., y - h / 2., w, h);
    let strokes = |window: &mut Window, ends: &[(f32, f32)]| {
        let runs: Vec<_> = ends.iter().map(|&(dx, dy)| vec![(x - dx, y - dy), (x + dx, y + dy)]).collect();
        polyline(pen, window, &runs, 2.5, StrokeDashStyle::Solid, color);
    };
    let d = r * 0.75;
    match shape {
        MarkerShape::Circle => polygon(pen, window, &around(24, r), color),
        MarkerShape::Square => pen.quad(fill(bar(MARKER * 0.87, MARKER * 0.87), color), window),
        MarkerShape::Diamond => polygon(pen, window, &around(4, r * 1.14), color),
        MarkerShape::Triangle => polygon(pen, window, &around(3, r * 1.2), color),
        MarkerShape::X => strokes(window, &[(d, d), (d, -d)]),
        MarkerShape::Plus => strokes(window, &[(r, 0.), (0., r)]),
        MarkerShape::Asterisk => strokes(window, &[(d, d), (d, -d), (0., r)]),
        MarkerShape::ShortDash => pen.quad(fill(bar(r, 3.), color), window),
        MarkerShape::LongDash => pen.quad(fill(bar(MARKER, 3.), color), window),
    }
}

/// A box with a border centred on its edge.
fn framed(pen: Pen, window: &mut Window, bounds: Bounds<Pixels>, inside: Hsla, border: f32, edge: Hsla) {
    let outer = bounds.dilate(px(border / 2.));
    pen.quad(quad(outer, px(0.), inside, Edges::all(px(border)), edge, BorderStyle::Solid), window);
}

fn text(Label { line, color }: &Label, left: f32, top: f32, height: f32, pen: Pen, window: &mut Window, cx: &mut App) {
    pen.line(line, rect(left, top, line.width.as_f32(), height), *color, window, cx);
}

fn width_of(label: &Label) -> f32 {
    label.line.width.as_f32()
}

/// gpui can't turn text, so the y axis title is a one-line SVG reading upwards,
/// centred on `middle`.
#[allow(clippy::too_many_arguments)]
fn upright_title(title: &SharedString, length: f32, left: f32, middle: f32, color: Hsla, pen: Pen, window: &mut Window, cx: &mut App) {
    let (wide, long) = (Y_TITLE_WIDTH - Y_LABEL_GAP, (length + 4.).ceil());
    let escaped = title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="{long}"><text transform="translate({Y_TITLE_BASELINE},{}) rotate(-90)" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="{TITLE_FONT}">{escaped}</text></svg>"#,
        long / 2.
    );
    let bounds = rect(left, middle - long / 2., wide, long);
    let key: SharedString = format!("winui-chart-title:{title}").into();
    let device = window.scale_factor();
    let still = pen.at(Point::default()).map(|v| v.as_f32() * device);
    let zoom = TransformationMatrix { rotation_scale: [[pen.scale(), 0.], [0., pen.scale()]], translation: [still.x, still.y] };
    window.paint_svg(bounds, key, Some(svg.as_bytes()), zoom, color, cx).ok();
}

impl Scene {
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (left, top) = (bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());

        // short axes get fewer ticks
        let length = if self.transposed { width } else { height };
        let intervals = (length / 20.).floor().clamp(2., 10.) as f64;
        let scale = Scale::new(self.data, self.y_range.0, self.y_range.1, self.y_range.2, intervals);
        let values = self.value_ruler(&scale, window);
        let categories = self.category_ruler(window);
        let (across, up, x, y) = match self.transposed {
            true => (&values, &categories, &self.y, &self.x),
            false => (&categories, &values, &self.x, &self.y),
        };

        let legend_height = self.paint_legend(left, top, width, window, cx);
        // the web's SVG renderer has no fonts: the y title lies over its axis there
        let level_title = cfg!(target_family = "wasm") && y.title().is_some();
        let mut plot_top = legend_height.map_or(PLOT_INSET, |h| h + LEGEND_BOTTOM);
        plot_top += if level_title { TITLE_LINE + 4. } else { 0. };
        let titled = y.title().is_some() && !level_title;
        let mut plot_left = if titled { Y_TITLE_WIDTH } else { 2. };
        if y.labels() {
            plot_left += up.widest + Y_LABEL_GAP;
        } else if !titled {
            plot_left += 4.;
        }
        let mut below = if x.labels() { X_LABEL_BAND } else { PLOT_INSET };
        if x.title().is_some() {
            below += if x.labels() { X_TITLE_BAND } else { TITLE_LINE + 2. };
        }
        // room for half of a label centred on the right end
        let overhang = match across.ticks.last() {
            Some((share, Some(label))) if x.labels() && *share > 0.99 => width_of(label) / 2. + 3.,
            _ => 2.,
        };
        let plot = Plot {
            left: left + plot_left,
            top: top + plot_top,
            width: (width - plot_left - overhang).max(0.),
            height: (height - plot_top - below).max(0.),
            transposed: self.transposed,
        };

        self.paint_grid(&plot, x, across, true, window);
        self.paint_grid(&plot, y, up, false, window);
        let mask = self.pen.mask(rect(plot.left, plot.top, plot.width, plot.height).dilate(px(CLIP_BLEED)));
        window.with_content_mask(Some(mask), |window| self.paint_plot(&plot, &scale, window));
        self.paint_axis(&plot, x, across, true, window, cx);
        self.paint_axis(&plot, y, up, false, window, cx);
        self.paint_data_labels(&plot, &scale, bounds, window, cx);

        if let Some(title) = x.title() {
            let line = self.shape(title, TITLE_FONT, self.colors.secondary, FontWeight::NORMAL, window);
            let top = plot.bottom() + if x.labels() { X_TITLE_TOP } else { 8. };
            text(&line, plot.x(0.5) - width_of(&line) / 2., top, TITLE_LINE, self.pen, window, cx);
        }
        if let Some(title) = y.title() {
            let line = self.shape(title.clone(), TITLE_FONT, self.colors.secondary, FontWeight::NORMAL, window);
            if level_title {
                text(&line, left + 2., plot.top - TITLE_LINE - 10., TITLE_LINE, self.pen, window, cx);
            } else {
                upright_title(&title, width_of(&line), left, plot.y(0.5), self.colors.secondary, self.pen, window, cx);
            }
        }
    }

    fn value_ruler(&self, scale: &Scale, window: &mut Window) -> Ruler {
        let ticks: Vec<_> = scale
            .ticks(scale.step)
            .map(|v| {
                let line =
                    self.y.labels().then(|| self.shape(tick_text(v, scale.step), TICK_FONT, self.y.label, FontWeight::NORMAL, window));
                (scale.share(v), line)
            })
            .collect();
        let widest = ticks.iter().filter_map(|t| t.1.as_ref()).map(width_of).fold(0., f32::max);
        let minor = scale.ticks(scale.step / 5.).enumerate().filter(|(i, _)| i % 5 != 0).map(|(_, v)| scale.share(v)).collect();
        Ruler { ticks, minor, widest }
    }

    fn category_ruler(&self, window: &mut Window) -> Ruler {
        let ticks: Vec<_> = self
            .categories
            .ticks
            .iter()
            .map(|(share, name)| {
                let line = self.x.labels().then(|| self.shape(name.clone(), TICK_FONT, self.x.label, FontWeight::NORMAL, window));
                (*share, line)
            })
            .collect();
        let widest = ticks.iter().filter_map(|t| t.1.as_ref()).map(width_of).fold(0., f32::max);
        Ruler { ticks, minor: Vec::new(), widest }
    }

    fn paint_grid(&self, plot: &Plot, axis: &AxisLook, ruler: &Ruler, across: bool, window: &mut Window) {
        if axis.grid == ChartGridLines::None || !axis.visible {
            return;
        }
        let mut grid = |share: f32, color: Hsla| {
            if across {
                line(self.pen, window, (plot.x(share), plot.top), (plot.x(share), plot.bottom()), color);
            } else {
                line(self.pen, window, (plot.left, plot.y(share)), (plot.right(), plot.y(share)), color);
            }
        };
        if axis.grid == ChartGridLines::Minor {
            ruler.minor.iter().for_each(|share| grid(*share, axis.minor));
        }
        ruler.ticks.iter().for_each(|tick| grid(tick.0, axis.major));
    }

    /// The axis line, its tick marks and labels: left and bottom edges of the plot.
    fn paint_axis(&self, plot: &Plot, axis: &AxisLook, ruler: &Ruler, across: bool, window: &mut Window, cx: &mut App) {
        if !axis.visible {
            return;
        }
        if across {
            line(self.pen, window, (plot.left, plot.bottom()), (plot.right(), plot.bottom()), axis.line);
        } else {
            line(self.pen, window, (plot.left, plot.top), (plot.left, plot.bottom()), axis.line);
        }
        if axis.tick_marks {
            let half = TICK_LENGTH / 2.;
            for &(share, _) in &ruler.ticks {
                if across {
                    line(self.pen, window, (plot.x(share), plot.bottom() - half), (plot.x(share), plot.bottom() + half), axis.tick);
                } else {
                    line(self.pen, window, (plot.left - half, plot.y(share)), (plot.left + half, plot.y(share)), axis.tick);
                }
            }
        }
        // labels that would run into each other are thinned out
        let room = if across { ruler.widest + 4. } else { TICK_LINE };
        let length = if across { plot.width } else { plot.height };
        let apart = match ruler.ticks.as_slice() {
            [first, second, ..] => (second.0 - first.0).abs() * length,
            _ => length,
        };
        let stride = if apart > 0. { (room / apart).ceil().max(1.) as usize } else { 1 };
        for (share, label) in ruler.ticks.iter().step_by(stride) {
            let Some(label) = label else {
                continue;
            };
            let (left, top) = match across {
                true => (plot.x(*share) - width_of(label) / 2., plot.bottom() + X_LABEL_TOP),
                false => (plot.left - Y_LABEL_GAP - width_of(label), plot.y(*share) - TICK_LINE / 2.),
            };
            text(label, left, top, TICK_LINE, self.pen, window, cx);
        }
    }

    fn paint_plot(&self, plot: &Plot, scale: &Scale, window: &mut Window) {
        let base = scale.share(0f64.clamp(scale.min, scale.max));
        let bars = self.visible().filter(|p| p.series.kind == Kind::Bar).count();
        let mut bar = 0;
        for plotted in self.visible() {
            let series = &plotted.series;
            match series.kind {
                Kind::Bar => {
                    self.paint_bars(plot, scale, plotted, (bar, bars), window);
                    bar += 1;
                }
                Kind::Area => self.paint_area(plot, scale, plotted, base, window),
                Kind::Line => {
                    let runs = self.line_runs(plot, scale, &series.values);
                    polyline(self.pen, window, &runs, series.thickness.unwrap_or(1.), series.dash, plotted.stroke);
                }
            }
            if series.markers && series.kind != Kind::Bar {
                for &index in &self.categories.order {
                    let Some(value) = series.values.get(index).copied().filter(|v| v.is_finite()) else {
                        continue;
                    };
                    let at = plot.at(self.categories.at[index], scale.share(value));
                    let own = series.marker_overrides.get(&index);
                    let shape = own.map_or(series.shape, |o| o.shape);
                    marker(self.pen, window, shape, at, own.and_then(|o| o.color).unwrap_or(plotted.marker));
                }
            }
        }
    }

    /// The line's unbroken stretches: a missing value leaves a gap.
    fn line_runs(&self, plot: &Plot, scale: &Scale, values: &[f64]) -> Vec<Vec<(f32, f32)>> {
        let points: Vec<Option<(f32, f32)>> = self
            .categories
            .order
            .iter()
            .map(|&i| values.get(i).filter(|v| v.is_finite()).map(|v| plot.at(self.categories.at[i], scale.share(*v))))
            .collect();
        points.split(Option::is_none).map(|run| decimate(&run.iter().copied().flatten().collect::<Vec<_>>())).collect()
    }

    fn paint_area(&self, plot: &Plot, scale: &Scale, plotted: &Plotted, base: f32, window: &mut Window) {
        let series = &plotted.series;
        let order = &self.categories.order;
        let (Some(&first), Some(&last)) = (order.first(), order.last()) else {
            return;
        };
        let top: Vec<_> = order
            .iter()
            .map(|&i| {
                let value = series.values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.);
                plot.at(self.categories.at[i], scale.share(value))
            })
            .collect();
        let mut outline = decimate(&top);
        outline.push(plot.at(self.categories.at[last], base));
        outline.push(plot.at(self.categories.at[first], base));
        polygon(self.pen, window, &outline, plotted.fill);
        outline.push(outline[0]);
        polyline(self.pen, window, &[outline], series.thickness.unwrap_or(1.), series.dash, plotted.stroke);
    }

    /// `slot` of `slots` bar series share each category side by side.
    fn paint_bars(&self, plot: &Plot, scale: &Scale, plotted: &Plotted, (slot, slots): (usize, usize), window: &mut Window) {
        let base = scale.share(0f64.clamp(scale.min, scale.max));
        let share = self.categories.band * BAR_SHARE / slots as f32;
        let border = plotted.series.thickness.unwrap_or(1.);
        for (index, value) in plotted.series.values.iter().enumerate() {
            let Some(&middle) = self.categories.at.get(index).filter(|_| value.is_finite()) else {
                continue;
            };
            let start = middle - self.categories.band * BAR_SHARE / 2. + share * slot as f32;
            let end = scale.share(value.clamp(scale.min, scale.max));
            let (a, b) = (plot.at(start, base), plot.at(start + share, end));
            let bounds = rect(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
            framed(self.pen, window, bounds, plotted.fill, border, plotted.stroke);
        }
    }

    fn paint_data_labels(&self, plot: &Plot, scale: &Scale, clip: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (low, high) = (clip.origin.x.as_f32(), (clip.origin.x + clip.size.width).as_f32());
        let bars = self.visible().filter(|p| p.series.kind == Kind::Bar).count();
        let mut bar = 0;
        for plotted in self.visible() {
            let series = &plotted.series;
            let slot = bar;
            bar += usize::from(series.kind == Kind::Bar);
            if !series.data_labels {
                continue;
            }
            for (place, &index) in self.categories.order.iter().enumerate() {
                let Some(value) = series.values.get(index).copied().filter(|v| v.is_finite()) else {
                    continue;
                };
                let own = series.label_overrides.get(&index);
                let caption = own.map_or_else(|| value_text(value), |o| o.text.clone());
                let color = own.and_then(|o| o.color).or(series.label_color).unwrap_or(self.colors.foreground);
                let label = self.shape(caption, TICK_FONT, color, FontWeight::NORMAL, window);
                let wide = width_of(&label);
                let (left, top) = if series.kind == Kind::Bar {
                    let share = self.categories.band * BAR_SHARE / bars as f32;
                    let middle = self.categories.at[index] - self.categories.band * BAR_SHARE / 2. + share * (slot as f32 + 0.5);
                    let (x, y) = plot.at(middle, scale.share(value));
                    match (plot.transposed, value >= 0.) {
                        (false, true) => (x - wide / 2., y - POINT_LABEL),
                        (false, false) => (x - wide / 2., y),
                        (true, true) => (x + 3., y - POINT_LABEL / 2.),
                        (true, false) => (x - wide - 3., y - POINT_LABEL / 2.),
                    }
                } else {
                    let near = |i: Option<usize>| {
                        i.and_then(|i| self.categories.order.get(i)).and_then(|&i| series.values.get(i).copied()).filter(|v| v.is_finite())
                    };
                    let (above, side) = label_place(near(place.checked_sub(1)), value, near(Some(place + 1)), scale.max - scale.min);
                    let (x, y) = plot.at(self.categories.at[index], scale.share(value));
                    let left = match side {
                        Side::After => x,
                        Side::Centre => x - wide / 2.,
                        Side::Before => x - wide,
                    };
                    (left, if above { y - POINT_LABEL } else { y })
                };
                text(&label, left.min(high - wide).max(low), top, POINT_LABEL, self.pen, window, cx);
            }
        }
    }

    /// The title and the keys, centred over the chart. Returns how far down they reach.
    fn paint_legend(&self, left: f32, top: f32, width: f32, window: &mut Window, cx: &mut App) -> Option<f32> {
        if !self.legend {
            return None;
        }
        let mut y = LEGEND_TOP;
        if let Some(title) = self.legend_title.clone().filter(|t| !t.is_empty()) {
            let line = self.shape(title, LEGEND_TITLE_FONT, self.colors.foreground, FontWeight::NORMAL, window);
            text(&line, left + (width - width_of(&line)) / 2., top + y, LEGEND_TITLE_LINE, self.pen, window, cx);
            y += LEGEND_TITLE_LINE + LEGEND_SPACING;
        }
        let items: Vec<_> = self
            .visible()
            .map(|p| (p, self.shape(p.series.title.clone(), TITLE_FONT, self.colors.foreground, FontWeight::NORMAL, window)))
            .collect();
        let row = if items.iter().any(|(p, _)| p.series.kind != Kind::Line || p.series.markers) { 16. } else { 14. };
        let widths: Vec<f32> = items.iter().map(|(_, line)| LEGEND_KEY + 4. + width_of(line)).collect();
        let mut start = 0;
        while start < items.len() {
            // as many keys as fit, one at least
            let (mut end, mut used) = (start + 1, widths[start]);
            while end < items.len() && used + LEGEND_SPACING + widths[end] <= width {
                used += LEGEND_SPACING + widths[end];
                end += 1;
            }
            let mut x = left + (width - used) / 2.;
            for ((plotted, line), wide) in items[start..end].iter().zip(&widths[start..end]) {
                self.paint_key(plotted, x, top + y + row / 2., window);
                text(line, x + LEGEND_KEY + 4., top + y, row, self.pen, window, cx);
                x += wide + LEGEND_SPACING;
            }
            y += row;
            start = end;
        }
        Some(y)
    }

    /// A series' legend key: its line and marker, or a swatch of its fill and stroke.
    fn paint_key(&self, plotted: &Plotted, left: f32, middle: f32, window: &mut Window) {
        let series = &plotted.series;
        if series.kind == Kind::Line {
            let run = vec![(left, middle), (left + LEGEND_KEY, middle)];
            polyline(self.pen, window, &[run], series.thickness.unwrap_or(1.), series.dash, plotted.stroke);
            if series.markers {
                marker(self.pen, window, series.shape, (left + LEGEND_KEY / 2., middle), plotted.marker);
            }
        } else {
            let border = series.thickness.unwrap_or(1.);
            let swatch = rect(left, middle - LEGEND_SWATCH / 2., LEGEND_KEY, LEGEND_SWATCH).dilate(px(-border / 2.));
            framed(self.pen, window, swatch, plotted.fill, border, plotted.stroke);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(data: (f64, f64), minimum: Option<f64>) -> (f64, f64, f64) {
        let s = Scale::new(Some(data), minimum, None, None, 10.);
        (s.min, s.max, s.step)
    }

    // the y axes of WinUI Gallery's samples
    #[test]
    fn automatic_ranges_match_winui() {
        assert_eq!(scale((18., 52.), Some(0.)), (0., 60., 10.));
        assert_eq!(scale((38., 51.), Some(0.)), (0., 60., 10.));
        assert_eq!(scale((98., 172.), Some(0.)), (0., 200., 20.));
        assert_eq!(scale((72., 79.), None), (68., 80., 2.));
        assert_eq!(scale((168., 184.), Some(0.)), (0., 200., 20.));
    }

    #[test]
    fn set_ranges_are_kept() {
        let s = Scale::new(Some((12., 55.)), Some(0.), Some(60.), Some(10.), 10.);
        assert_eq!((s.min, s.max, s.ticks(s.step).count()), (0., 60., 7));
        assert_eq!(tick_text(0.5, 0.25), "0.50");
    }

    #[test]
    fn equal_and_negative_values_get_a_range() {
        assert_eq!(scale((5., 5.), None), (0., 6., 1.));
        assert_eq!(scale((0., 0.), None), (0., 1., 0.1));
        let (min, max, _) = scale((-30., 20.), None);
        assert!(min <= -30. && max >= 20.);
    }

    #[test]
    fn categories_sort_by_value() {
        let units = [42., 38., 51., 47.];
        assert_eq!(category_order(4, CategorySortKey::Value, CategorySortOrder::Ascending, &units), [1, 0, 3, 2]);
        assert_eq!(category_order(4, CategorySortKey::Index, CategorySortOrder::Descending, &units), [3, 2, 1, 0]);
    }

    #[test]
    fn weekly_ticks_cover_the_range() {
        let (first, last) = (Date::constant(2026, 7, 27), Date::constant(2026, 9, 7));
        let step = DateStep::of(DateTimeIntervalType::Auto, days(last) - days(first));
        assert_eq!(step, DateStep::Days(7));
        assert_eq!(step.ticks(first, last).len(), 7);
        assert_eq!(DateStep::Months(1).ticks(first, last), [first, Date::constant(2026, 8, 27)]);
    }

    #[test]
    fn labels_avoid_the_line_as_winui_does() {
        let visits = [120., 135., 128., 172., 150., 98., 110.];
        let places: Vec<_> = (0..visits.len())
            .map(|i| label_place(i.checked_sub(1).map(|p| visits[p]), visits[i], visits.get(i + 1).copied(), 200.))
            .collect();
        use Side::*;
        assert_eq!(places, [(false, After), (true, Centre), (false, After), (true, After), (true, After), (false, Centre), (true, Before)]);
    }

    #[test]
    fn long_runs_keep_their_extremes() {
        let points: Vec<_> = (0..10_000).map(|i| (i as f32 / 100., (i % 100) as f32)).collect();
        let kept = decimate(&points);
        assert!(kept.len() <= 400);
        assert_eq!((kept[0], kept[kept.len() - 1]), (points[0], points[points.len() - 1]));
        assert!(kept.contains(&(0.99, 99.)));
    }
}
