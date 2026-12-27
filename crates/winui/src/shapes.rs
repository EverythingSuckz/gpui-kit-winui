//! WinUI's shapes (`Microsoft.UI.Xaml.Shapes`): Line, Polyline, Polygon, Path, Ellipse and Rectangle.
//!
//! A module of its own, so the names don't clash with gpui's.
//!
//! As with WinUI's `Stretch="None"`, a [`Line`], [`Polyline`], [`Polygon`] or [`Path`] draws at its
//! own coordinates and measures from (0, 0) to the far edge of its geometry, stroke included. An
//! [`Ellipse`] or [`Rectangle`] draws its stroke inside its size.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::fmt;

use gpui_kit::{
    App, Bounds, FillOptions, Hsla, IntoElement, LineJoin, PathBuilder, PathStyle, Pixels, Point, Refineable as _, RenderOnce, Size,
    StrokeOptions, StyleRefinement, Styled, Window, canvas, point, px, size,
};

pub use gpui_kit::FillRule;

/// `Shape.StrokeMiterLimit`'s default.
const MITER_LIMIT: f32 = 10.;
/// Control point distance of a quarter ellipse drawn as one cubic (`ARC_AS_BEZIER`).
const ARC_AS_BEZIER: f32 = 0.552_284_8;

type P = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Segment {
    Move(P),
    Line(P),
    Quad(P, P),
    Cubic(P, P, P),
    Close,
}

/// What a [`Path`] or a `PathIcon` draws: parsed from WinUI's path mini-language, or built from
/// lines, ellipses and rectangles.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    segments: Vec<Segment>,
    fill_rule: FillRule,
}

impl Default for Geometry {
    fn default() -> Self {
        Self { segments: Vec::new(), fill_rule: FillRule::EvenOdd }
    }
}

/// Why [`Geometry::parse`] rejected its data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeometryParseError {
    /// Byte offset into the data.
    pub position: usize,
    expected: &'static str,
}

impl fmt::Display for GeometryParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "path data: expected {} at byte {}", self.expected, self.position)
    }
}

impl std::error::Error for GeometryParseError {}

fn pt(p: Point<Pixels>) -> P {
    (p.x.as_f32(), p.y.as_f32())
}

impl Geometry {
    /// WinUI's path mini-language: an optional `F0` (even-odd, the default) or `F1` (non-zero),
    /// then the commands M L H V C S Q T A Z, absolute or relative.
    pub fn parse(data: &str) -> Result<Self, GeometryParseError> {
        Parser { data: data.as_bytes(), at: 0 }.geometry()
    }

    /// `LineGeometry`.
    pub fn line(start: Point<Pixels>, end: Point<Pixels>) -> Self {
        Self { segments: vec![Segment::Move(pt(start)), Segment::Line(pt(end))], ..Self::default() }
    }

    /// `EllipseGeometry`.
    pub fn ellipse(center: Point<Pixels>, radius_x: Pixels, radius_y: Pixels) -> Self {
        Self { segments: ellipse(pt(center), radius_x.as_f32().abs(), radius_y.as_f32().abs()), ..Self::default() }
    }

    /// `RectangleGeometry`.
    pub fn rectangle(origin: Point<Pixels>, size: Size<Pixels>) -> Self {
        let (width, height) = (size.width.as_f32(), size.height.as_f32());
        Self { segments: rounded_rect(pt(origin), (width, height), 0., 0.), ..Self::default() }
    }

    /// `FillRule`.
    pub fn fill_rule(mut self, rule: FillRule) -> Self {
        self.fill_rule = rule;
        self
    }

    /// The size a [`Path`] with this geometry takes: from (0, 0) to the far edge of what is drawn,
    /// plus half of `stroke_thickness`.
    pub fn extent(&self, stroke_thickness: Pixels) -> Size<Pixels> {
        let Some((right, bottom)) = far_edges(&self.segments) else {
            return size(px(0.), px(0.));
        };
        let half = stroke_thickness.as_f32() / 2.;
        size(px((right + half).max(0.)), px((bottom + half).max(0.)))
    }
}

/// Several geometries filled as one (`GeometryGroup`); their own fill rules are ignored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeometryGroup(Geometry);

impl GeometryGroup {
    pub fn new() -> Self {
        Self::default()
    }

    /// `FillRule`, even-odd by default.
    pub fn fill_rule(mut self, rule: FillRule) -> Self {
        self.0.fill_rule = rule;
        self
    }

    pub fn child(mut self, geometry: Geometry) -> Self {
        self.0.segments.extend(geometry.segments);
        self
    }
}

impl From<GeometryGroup> for Geometry {
    fn from(group: GeometryGroup) -> Self {
        group.0
    }
}

fn ellipse((cx, cy): P, rx: f32, ry: f32) -> Vec<Segment> {
    let (kx, ky) = (rx * ARC_AS_BEZIER, ry * ARC_AS_BEZIER);
    vec![
        Segment::Move((cx + rx, cy)),
        Segment::Cubic((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)),
        Segment::Cubic((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)),
        Segment::Cubic((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)),
        Segment::Cubic((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)),
        Segment::Close,
    ]
}

// CreateRoundedRect (rectangle.cpp): elliptical corners, each radius clamped to half the side
fn rounded_rect((x, y): P, (width, height): (f32, f32), radius_x: f32, radius_y: f32) -> Vec<Segment> {
    let (right, bottom) = (x + width, y + height);
    let rx = radius_x.abs().min(width / 2.);
    let ry = radius_y.abs().min(height / 2.);
    if rx == 0. && ry == 0. {
        return vec![
            Segment::Move((x, y)),
            Segment::Line((right, y)),
            Segment::Line((right, bottom)),
            Segment::Line((x, bottom)),
            Segment::Close,
        ];
    }
    let (ex, ey) = ((1. - ARC_AS_BEZIER) * rx, (1. - ARC_AS_BEZIER) * ry);
    vec![
        Segment::Move((x, y + ry)),
        Segment::Cubic((x, y + ey), (x + ex, y), (x + rx, y)),
        Segment::Line((right - rx, y)),
        Segment::Cubic((right - ex, y), (right, y + ey), (right, y + ry)),
        Segment::Line((right, bottom - ry)),
        Segment::Cubic((right, bottom - ey), (right - ex, bottom), (right - rx, bottom)),
        Segment::Line((x + rx, bottom)),
        Segment::Cubic((x + ex, bottom), (x, bottom - ey), (x, bottom - ry)),
        Segment::Close,
    ]
}

/// An SVG elliptical arc as cubics of at most a quarter turn: `[control, control, end]`.
/// Radii too small to reach `to` are scaled up; a zero radius gives a straight line.
fn arc_to_cubics(from: P, rx: f32, ry: f32, rotation: f32, large: bool, sweep: bool, to: P) -> Vec<[P; 3]> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if from == to {
        return Vec::new();
    }
    if rx == 0. || ry == 0. {
        return vec![[from, to, to]];
    }
    let (sin, cos) = rotation.to_radians().sin_cos();
    // endpoint to centre parameterisation (SVG 1.1, F.6.5)
    let (dx, dy) = ((from.0 - to.0) / 2., (from.1 - to.1) / 2.);
    let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let scale = (x * x) / (rx * rx) + (y * y) / (ry * ry);
    if scale > 1. {
        rx *= scale.sqrt();
        ry *= scale.sqrt();
    }
    let below = rx * rx * y * y + ry * ry * x * x;
    let mut root = ((rx * rx * ry * ry - below) / below).max(0.).sqrt();
    if large == sweep {
        root = -root;
    }
    let (cx, cy) = (root * rx * y / ry, -root * ry * x / rx);
    let centre = (cos * cx - sin * cy + (from.0 + to.0) / 2., sin * cx + cos * cy + (from.1 + to.1) / 2.);
    let start = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut turn = ((-y - cy) / ry).atan2((-x - cx) / rx) - start;
    if !sweep && turn > 0. {
        turn -= TAU;
    } else if sweep && turn < 0. {
        turn += TAU;
    }
    let count = (turn.abs() / FRAC_PI_2 - 1e-4).ceil().max(1.);
    let step = turn / count;
    let k = 4. / 3. * (step / 4.).tan();
    let at = |angle: f32| {
        let (s, c) = angle.sin_cos();
        let p = (centre.0 + cos * rx * c - sin * ry * s, centre.1 + sin * rx * c + cos * ry * s);
        let d = (-cos * rx * s - sin * ry * c, -sin * rx * s + cos * ry * c);
        (p, d)
    };
    (0..count as usize)
        .map(|i| {
            let a = start + step * i as f32;
            let (p0, d0) = at(a);
            let (p1, d1) = at(a + step);
            let end = if i + 1 == count as usize { to } else { p1 };
            [(p0.0 + k * d0.0, p0.1 + k * d0.1), (p1.0 - k * d1.0, p1.1 - k * d1.1), end]
        })
        .collect()
}

/// The right-most and bottom-most points drawn; curves by their extrema, not their control points.
fn far_edges(segments: &[Segment]) -> Option<P> {
    let mut far: Option<P> = None;
    let mut add = |x: f32, y: f32| {
        let (right, bottom) = far.unwrap_or((x, y));
        far = Some((right.max(x), bottom.max(y)));
    };
    let (mut current, mut start) = ((0., 0.), (0., 0.));
    for &segment in segments {
        match segment {
            Segment::Move(p) => (current, start) = (p, p),
            Segment::Line(p) => {
                add(current.0, current.1);
                add(p.0, p.1);
                current = p;
            }
            Segment::Quad(c, p) => {
                add(current.0, current.1);
                add(quad_max(current.0, c.0, p.0), quad_max(current.1, c.1, p.1));
                current = p;
            }
            Segment::Cubic(a, b, p) => {
                add(current.0, current.1);
                add(cubic_max(current.0, a.0, b.0, p.0), cubic_max(current.1, a.1, b.1, p.1));
                current = p;
            }
            Segment::Close => current = start,
        }
    }
    far
}

fn quad_max(p0: f32, c: f32, p1: f32) -> f32 {
    let mut max = p0.max(p1);
    let denominator = p0 - 2. * c + p1;
    let t = (p0 - c) / denominator;
    if denominator != 0. && t > 0. && t < 1. {
        let u = 1. - t;
        max = max.max(u * u * p0 + 2. * u * t * c + t * t * p1);
    }
    max
}

fn cubic_max(p0: f32, c0: f32, c1: f32, p1: f32) -> f32 {
    let value = |t: f32| {
        let u = 1. - t;
        u * u * u * p0 + 3. * u * u * t * c0 + 3. * u * t * t * c1 + t * t * t * p1
    };
    // the derivative over 3: a t^2 + b t + c
    let a = -p0 + 3. * c0 - 3. * c1 + p1;
    let b = 2. * (p0 - 2. * c0 + c1);
    let c = c0 - p0;
    let roots = if a.abs() < 1e-6 {
        [if b != 0. { -c / b } else { -1. }, -1.]
    } else {
        let disc = b * b - 4. * a * c;
        if disc < 0. { [-1., -1.] } else { [(-b + disc.sqrt()) / (2. * a), (-b - disc.sqrt()) / (2. * a)] }
    };
    roots.into_iter().filter(|t| *t > 0. && *t < 1.).map(value).fold(p0.max(p1), f32::max)
}

struct Parser<'a> {
    data: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn error(&self, expected: &'static str) -> GeometryParseError {
        GeometryParseError { position: self.at, expected }
    }

    fn skip(&mut self) {
        while self.data.get(self.at).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
            self.at += 1;
        }
    }

    fn digits(&mut self) -> usize {
        let from = self.at;
        while self.data.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        self.at - from
    }

    fn eat(&mut self, any: &[u8]) -> bool {
        let found = self.data.get(self.at).is_some_and(|b| any.contains(b));
        self.at += found as usize;
        found
    }

    fn number(&mut self) -> Result<f32, GeometryParseError> {
        self.skip();
        let from = self.at;
        self.eat(b"+-");
        let mut digits = self.digits();
        if self.eat(b".") {
            digits += self.digits();
        }
        if digits == 0 {
            self.at = from;
            return Err(self.error("a number"));
        }
        let mantissa = self.at;
        if self.eat(b"eE") {
            self.eat(b"+-");
            if self.digits() == 0 {
                self.at = mantissa;
            }
        }
        std::str::from_utf8(&self.data[from..self.at]).ok().and_then(|s| s.parse().ok()).ok_or_else(|| self.error("a number"))
    }

    // flags may be packed against the next number: "0 0110,20"
    fn flag(&mut self) -> Result<bool, GeometryParseError> {
        self.skip();
        if self.eat(b"0") {
            Ok(false)
        } else if self.eat(b"1") {
            Ok(true)
        } else {
            Err(self.error("0 or 1"))
        }
    }

    fn pair(&mut self, origin: P) -> Result<P, GeometryParseError> {
        let x = self.number()?;
        let y = self.number()?;
        Ok((origin.0 + x, origin.1 + y))
    }

    fn geometry(mut self) -> Result<Geometry, GeometryParseError> {
        let mut out = Geometry::default();
        self.skip();
        if self.eat(b"Ff") {
            self.skip();
            out.fill_rule = if self.flag()? { FillRule::NonZero } else { FillRule::EvenOdd };
        }
        let (mut current, mut start) = ((0., 0.), (0., 0.));
        // the last control point of a preceding C/S, and of a preceding Q/T
        let (mut cubic, mut quad): (Option<P>, Option<P>) = (None, None);
        let mut command = None;
        let mut closed = false;
        loop {
            self.skip();
            let Some(&next) = self.data.get(self.at) else { break };
            if next.is_ascii_alphabetic() {
                if !b"MLHVCSQTAZ".contains(&next.to_ascii_uppercase()) {
                    return Err(self.error("a path command"));
                }
                self.at += 1;
                command = Some(next);
            }
            let Some(letter) = command else { return Err(self.error("M")) };
            let kind = letter.to_ascii_uppercase();
            if out.segments.is_empty() && kind != b'M' {
                return Err(self.error("M"));
            }
            // a figure drawn on after Z starts where the closed one did
            if closed && !matches!(kind, b'M' | b'Z') {
                out.segments.push(Segment::Move(start));
            }
            closed = false;
            let origin = if letter.is_ascii_lowercase() { current } else { (0., 0.) };
            let (mut next_cubic, mut next_quad) = (None, None);
            match kind {
                b'M' => {
                    current = self.pair(origin)?;
                    start = current;
                    out.segments.push(Segment::Move(current));
                    // further pairs are line-tos
                    command = Some(if letter == b'm' { b'l' } else { b'L' });
                }
                b'L' => {
                    current = self.pair(origin)?;
                    out.segments.push(Segment::Line(current));
                }
                b'H' => {
                    current.0 = origin.0 + self.number()?;
                    out.segments.push(Segment::Line(current));
                }
                b'V' => {
                    current.1 = origin.1 + self.number()?;
                    out.segments.push(Segment::Line(current));
                }
                b'C' | b'S' => {
                    let a = if kind == b'C' { self.pair(origin)? } else { reflect(cubic, current) };
                    let b = self.pair(origin)?;
                    current = self.pair(origin)?;
                    next_cubic = Some(b);
                    out.segments.push(Segment::Cubic(a, b, current));
                }
                b'Q' | b'T' => {
                    let c = if kind == b'Q' { self.pair(origin)? } else { reflect(quad, current) };
                    current = self.pair(origin)?;
                    next_quad = Some(c);
                    out.segments.push(Segment::Quad(c, current));
                }
                b'A' => {
                    let (rx, ry) = self.pair((0., 0.))?;
                    let rotation = self.number()?;
                    let large = self.flag()?;
                    let sweep = self.flag()?;
                    let to = self.pair(origin)?;
                    let cubics = arc_to_cubics(current, rx, ry, rotation, large, sweep, to);
                    out.segments.extend(cubics.into_iter().map(|[a, b, p]| Segment::Cubic(a, b, p)));
                    current = to;
                }
                _ => {
                    out.segments.push(Segment::Close);
                    current = start;
                    closed = true;
                    command = None;
                }
            }
            (cubic, quad) = (next_cubic, next_quad);
        }
        Ok(out)
    }
}

fn reflect(control: Option<P>, about: P) -> P {
    control.map_or(about, |c| (2. * about.0 - c.0, 2. * about.1 - c.1))
}

#[derive(Clone, Copy)]
pub(crate) enum Brush {
    Color(Hsla),
    /// The inherited text colour (an IconElement's Foreground).
    Foreground,
}

/// What every shape paints with.
#[derive(Clone, Copy)]
struct Paint {
    fill: Option<Brush>,
    stroke: Option<Hsla>,
    thickness: Pixels,
}

impl Default for Paint {
    fn default() -> Self {
        Self { fill: None, stroke: None, thickness: px(1.) }
    }
}

impl Paint {
    /// The stroke's width; none without a brush, as in `CShape::GetStrokeThickness`.
    fn width(&self) -> Pixels {
        if self.stroke.is_some() { self.thickness.abs() } else { px(0.) }
    }
}

fn trace(path: &mut PathBuilder, segments: &[Segment], origin: Point<Pixels>, scale: f32) {
    let at = |p: P| origin + point(px(p.0 * scale), px(p.1 * scale));
    for &segment in segments {
        match segment {
            Segment::Move(p) => path.move_to(at(p)),
            Segment::Line(p) => path.line_to(at(p)),
            Segment::Quad(c, p) => path.curve_to(at(p), at(c)),
            Segment::Cubic(a, b, p) => path.cubic_bezier_to(at(p), at(a), at(b)),
            Segment::Close => path.close(),
        }
    }
}

fn draw(geometry: Geometry, paint: Paint, measure: Size<Pixels>, style: StyleRefinement) -> impl IntoElement {
    let mut element = canvas(
        |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| crate::zoom::place(bounds),
        move |_, (bounds, scale), window, _| {
            if geometry.segments.is_empty() {
                return;
            }
            let fill = paint.fill.map(|brush| match brush {
                Brush::Color(color) => color,
                Brush::Foreground => window.text_style().color,
            });
            if let Some(color) = fill {
                let options = FillOptions { fill_rule: geometry.fill_rule };
                let mut path = PathBuilder::fill().with_style(PathStyle::Fill(options));
                trace(&mut path, &geometry.segments, bounds.origin, scale);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
            let width = paint.width() * scale;
            if let Some(color) = paint.stroke.filter(|_| width > px(0.)) {
                let options = StrokeOptions {
                    line_width: width.as_f32(),
                    line_join: LineJoin::MiterClip,
                    miter_limit: MITER_LIMIT,
                    ..Default::default()
                };
                let mut path = PathBuilder::stroke(width).with_style(PathStyle::Stroke(options));
                trace(&mut path, &geometry.segments, bounds.origin, scale);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .flex_none()
    .w(measure.width)
    .h(measure.height);
    element.style().refine(&style);
    element
}

macro_rules! shape {
    ($name:ident) => {
        impl $name {
            /// `Fill`.
            pub fn fill(mut self, color: impl Into<Hsla>) -> Self {
                self.paint.fill = Some(Brush::Color(color.into()));
                self
            }

            /// `Stroke`; a shape has none until this is set.
            pub fn stroke(mut self, color: impl Into<Hsla>) -> Self {
                self.paint.stroke = Some(color.into());
                self
            }

            /// `StrokeThickness`, 1 by default.
            pub fn stroke_thickness(mut self, thickness: impl Into<Pixels>) -> Self {
                self.paint.thickness = thickness.into();
                self
            }
        }

        impl Styled for $name {
            fn style(&mut self) -> &mut StyleRefinement {
                &mut self.style
            }
        }
    };
}

/// A `Path`: any [`Geometry`], at its own coordinates.
#[derive(IntoElement)]
pub struct Path {
    data: Geometry,
    paint: Paint,
    style: StyleRefinement,
}

shape!(Path);

impl Path {
    pub fn new(data: impl Into<Geometry>) -> Self {
        Self { data: data.into(), paint: Paint::default(), style: StyleRefinement::default() }
    }

    /// Fills with the inherited text colour.
    pub(crate) fn foreground_fill(mut self) -> Self {
        self.paint.fill = Some(Brush::Foreground);
        self
    }
}

impl RenderOnce for Path {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let measure = self.data.extent(self.paint.width());
        draw(self.data, self.paint, measure, self.style)
    }
}

/// A `Line` between two points.
#[derive(IntoElement)]
pub struct Line {
    from: Point<Pixels>,
    to: Point<Pixels>,
    paint: Paint,
    style: StyleRefinement,
}

shape!(Line);

impl Line {
    /// From (`x1`, `y1`) to (`x2`, `y2`).
    pub fn new(x1: impl Into<Pixels>, y1: impl Into<Pixels>, x2: impl Into<Pixels>, y2: impl Into<Pixels>) -> Self {
        let (from, to) = (point(x1.into(), y1.into()), point(x2.into(), y2.into()));
        Self { from, to, paint: Paint::default(), style: StyleRefinement::default() }
    }
}

impl RenderOnce for Line {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let data = Geometry::line(self.from, self.to);
        let measure = data.extent(self.paint.width());
        draw(data, self.paint, measure, self.style)
    }
}

fn points_geometry(points: &[Point<Pixels>], close: bool, fill_rule: FillRule) -> Geometry {
    let mut segments: Vec<Segment> =
        points.iter().enumerate().map(|(i, p)| if i == 0 { Segment::Move(pt(*p)) } else { Segment::Line(pt(*p)) }).collect();
    if close && !segments.is_empty() {
        segments.push(Segment::Close);
    }
    Geometry { segments, fill_rule }
}

macro_rules! poly {
    ($(#[$doc:meta])* $name:ident, $closed:literal) => {
        $(#[$doc])*
        #[derive(IntoElement)]
        pub struct $name {
            points: Vec<Point<Pixels>>,
            fill_rule: FillRule,
            paint: Paint,
            style: StyleRefinement,
        }

        shape!($name);

        impl $name {
            pub fn new(points: impl IntoIterator<Item = Point<Pixels>>) -> Self {
                Self {
                    points: points.into_iter().collect(),
                    fill_rule: FillRule::EvenOdd,
                    paint: Paint::default(),
                    style: StyleRefinement::default(),
                }
            }

            /// `FillRule`, even-odd by default.
            pub fn fill_rule(mut self, rule: FillRule) -> Self {
                self.fill_rule = rule;
                self
            }
        }

        impl RenderOnce for $name {
            fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
                let data = points_geometry(&self.points, $closed, self.fill_rule);
                let measure = data.extent(self.paint.width());
                draw(data, self.paint, measure, self.style)
            }
        }
    };
}

poly!(
    /// A `Polyline`: connected straight lines, left open. A fill closes it.
    Polyline,
    false
);
poly!(
    /// A `Polygon`: a closed [`Polyline`].
    Polygon,
    true
);

/// An `Ellipse` filling its width and height, stroke inside.
#[derive(IntoElement)]
pub struct Ellipse {
    size: Size<Pixels>,
    paint: Paint,
    style: StyleRefinement,
}

shape!(Ellipse);

impl Ellipse {
    pub fn new(width: impl Into<Pixels>, height: impl Into<Pixels>) -> Self {
        Self { size: size(width.into(), height.into()), paint: Paint::default(), style: StyleRefinement::default() }
    }
}

impl RenderOnce for Ellipse {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (width, height) = (self.size.width.as_f32(), self.size.height.as_f32());
        let stroke = self.paint.width().as_f32();
        let radius = ((width - stroke).max(0.) / 2., (height - stroke).max(0.) / 2.);
        let data = Geometry { segments: ellipse((width / 2., height / 2.), radius.0, radius.1), fill_rule: FillRule::EvenOdd };
        draw(data, self.paint, self.size, self.style)
    }
}

/// A `Rectangle` of a given size, stroke inside, with elliptical corners.
#[derive(IntoElement)]
pub struct Rectangle {
    size: Size<Pixels>,
    radius_x: Pixels,
    radius_y: Pixels,
    paint: Paint,
    style: StyleRefinement,
}

shape!(Rectangle);

impl Rectangle {
    pub fn new(width: impl Into<Pixels>, height: impl Into<Pixels>) -> Self {
        Self {
            size: size(width.into(), height.into()),
            radius_x: px(0.),
            radius_y: px(0.),
            paint: Paint::default(),
            style: StyleRefinement::default(),
        }
    }

    /// `RadiusX`, at most half the width inside the stroke.
    pub fn radius_x(mut self, radius: impl Into<Pixels>) -> Self {
        self.radius_x = radius.into();
        self
    }

    /// `RadiusY`, at most half the height inside the stroke.
    pub fn radius_y(mut self, radius: impl Into<Pixels>) -> Self {
        self.radius_y = radius.into();
        self
    }

    fn geometry(&self) -> Geometry {
        let (width, height) = (self.size.width.as_f32(), self.size.height.as_f32());
        let mut stroke = self.paint.width().as_f32();
        // a stroke as wide as the shape isn't inset (CShape::GetOutlineRect)
        if stroke >= width || stroke >= height {
            stroke = 0.;
        }
        let inner = ((width - stroke).max(0.), (height - stroke).max(0.));
        let segments = rounded_rect((stroke / 2., stroke / 2.), inner, self.radius_x.as_f32(), self.radius_y.as_f32());
        Geometry { segments, fill_rule: FillRule::EvenOdd }
    }
}

impl RenderOnce for Rectangle {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        draw(self.geometry(), self.paint, self.size, self.style)
    }
}

#[cfg(test)]
mod tests {
    use super::Segment::{Close, Cubic, Line as To, Move, Quad};
    use super::*;

    fn parse(data: &str) -> Vec<Segment> {
        Geometry::parse(data).unwrap().segments
    }

    fn near(a: P, b: P) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    #[test]
    fn parses_the_gallery_paths() {
        assert_eq!(
            parse("M 10,100 C 100,25 300,250 400,75 H 200"),
            [Move((10., 100.)), Cubic((100., 25.), (300., 250.), (400., 75.)), To((200., 75.))]
        );
        let icon = Geometry::parse("F1 M 16,12 20,2L 20,16 1,16").unwrap();
        assert_eq!(icon.fill_rule, FillRule::NonZero);
        assert_eq!(icon.segments, [Move((16., 12.)), To((20., 2.)), To((20., 16.)), To((1., 16.))]);
        assert_eq!(Geometry::parse("M0 0").unwrap().fill_rule, FillRule::EvenOdd);
    }

    #[test]
    fn parses_relative_commands_and_repeats() {
        assert_eq!(
            parse("m1,2 3,4 h5 -1v-.5.5z"),
            [Move((1., 2.)), To((4., 6.)), To((9., 6.)), To((8., 6.)), To((8., 5.5)), To((8., 6.)), Close,]
        );
        // after Z the next figure starts at the closed one's start
        assert_eq!(parse("M1 1 L2 2 Z l1 0"), [Move((1., 1.)), To((2., 2.)), Close, Move((1., 1.)), To((2., 1.))]);
        assert_eq!(parse("M0,0 C0,1 1,2 2,2 s2,1 2,2")[2], Cubic((3., 2.), (4., 3.), (4., 4.)));
        assert_eq!(parse("M0,0 Q1,1 2,0 T4,0")[2], Quad((3., -1.), (4., 0.)));
        assert_eq!(parse("M1e1-1E-0"), [Move((10., -1.))]);
        assert!(parse("  ").is_empty());
    }

    #[test]
    fn rejects_bad_data() {
        for data in ["L 1 2", "1 2", "M 1", "M 1 2 X 3 4", "F2 M0 0", "M0 0 A 1 1 0 2 0 3 3", "M0 0 Z 1 2"] {
            assert!(Geometry::parse(data).is_err(), "{data}");
        }
    }

    #[test]
    fn arcs_become_quarter_cubics() {
        // a half circle of radius 5: y grows downwards, so sweep goes over the top
        let half = arc_to_cubics((0., 0.), 5., 5., 0., false, true, (10., 0.));
        assert_eq!(half.len(), 2);
        assert!(near(half[0][2], (5., -5.)), "{half:?}");
        assert!(near(half[0][0], (0., -5. * ARC_AS_BEZIER)), "{half:?}");
        assert_eq!(half[1][2], (10., 0.));
        // radii too small are scaled up to reach
        assert!(near(arc_to_cubics((0., 0.), 1., 1., 0., false, true, (10., 0.))[0][2], (5., -5.)));
        // the large arc goes the long way round
        assert_eq!(arc_to_cubics((0., 0.), 5., 5., 0., true, true, (5., 5.)).len(), 3);
        assert_eq!(arc_to_cubics((0., 0.), 5., 5., 0., false, true, (5., 5.)).len(), 1);
        assert_eq!(arc_to_cubics((0., 0.), 0., 5., 0., false, true, (5., 5.)), [[(0., 0.), (5., 5.), (5., 5.)]]);
        assert_eq!(parse("M0 0a5 5 0 0110 0").len(), 3);
    }

    #[test]
    fn extents_run_from_the_origin_to_the_far_edge() {
        let line = points_geometry(&[point(px(10.), px(100.)), point(px(250.), px(100.))], false, FillRule::EvenOdd);
        assert_eq!(line.extent(px(2.)), size(px(251.), px(101.)));
        assert_eq!(Geometry::parse("F1 M 16,12 20,2L 20,16 1,16").unwrap().extent(px(0.)), size(px(20.), px(16.)));
        // the curve's extremum, not its control points: y = 30 * t * (1 - t)
        assert_eq!(Geometry::parse("M0 0 C0 10 10 10 10 0").unwrap().extent(px(0.)), size(px(10.), px(7.5)));
        assert_eq!(Geometry::parse("M0 0 Q5 10 10 0").unwrap().extent(px(0.)), size(px(10.), px(5.)));
        let group: Geometry = GeometryGroup::new()
            .child(Geometry::line(point(px(10.), px(10.)), point(px(50.), px(30.))))
            .child(Geometry::ellipse(point(px(40.), px(70.)), px(30.), px(30.)))
            .child(Geometry::rectangle(point(px(30.), px(55.)), size(px(100.), px(30.))))
            .into();
        assert_eq!(group.extent(px(4.)), size(px(132.), px(102.)));
        assert_eq!(Geometry::default().extent(px(4.)), size(px(0.), px(0.)));
    }

    #[test]
    fn rectangles_inset_their_stroke_and_clamp_their_radii() {
        let rectangle = Rectangle::new(px(100.), px(50.)).stroke(gpui_kit::black()).stroke_thickness(px(2.));
        assert_eq!(rectangle.geometry().segments[0], Move((1., 1.)));
        // half of the 98 x 48 inside the stroke
        let rounded = rectangle.radius_x(px(100.)).radius_y(px(100.)).geometry().segments;
        assert_eq!(rounded[0], Move((1., 25.)));
        assert!(matches!(rounded[1], Cubic(_, _, (50., 1.))));
        let thin = Rectangle::new(px(4.), px(4.)).stroke(gpui_kit::black()).stroke_thickness(px(5.));
        assert_eq!(thin.geometry().segments[0], Move((0., 0.)));
    }
}
