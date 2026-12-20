//! A small stand-in for the parts of iced's canvas the device drawings use.
//!
//! The drawings were written against iced's `Frame` and `Path`. This module
//! offers the same names, but a `Frame` only records what is drawn: each
//! fill, stroke and text becomes an [`Op`], and the window's QML canvas
//! replays the list. Keeping the names lets the drawing code stay as it was.
//!
//! It mirrors iced's API, so it keeps a few of iced's names the drawings do
//! not happen to use today.
#![allow(dead_code)]

use serde::Serialize;
use std::ops::{Add, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ORIGIN: Point = Point { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector {
    pub x: f32,
    pub y: f32,
}

impl Vector {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl Add<Vector> for Point {
    type Output = Point;
    fn add(self, v: Vector) -> Point {
        Point::new(self.x + v.x, self.y + v.y)
    }
}

impl Sub<Vector> for Point {
    type Output = Point;
    fn sub(self, v: Vector) -> Point {
        Point::new(self.x - v.x, self.y - v.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rectangle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rectangle {
    pub fn new(position: Point, size: Size) -> Self {
        Self {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        }
    }

    pub fn position(&self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }

    pub fn center(&self) -> Point {
        Point::new(self.center_x(), self.center_y())
    }

    /// Whether `point` is inside, edges included on the near side, as iced
    /// does it.
    pub fn contains(&self, point: Point) -> bool {
        self.x <= point.x
            && point.x < self.x + self.width
            && self.y <= point.y
            && point.y < self.y + self.height
    }

    pub fn intersection(&self, other: &Rectangle) -> Option<Rectangle> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        (left < right && top < bottom).then_some(Rectangle {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const BLACK: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    pub const WHITE: Color = Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    pub const TRANSPARENT: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    pub fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: 1.0,
        }
    }

    /// The red, green and blue bytes, without the alpha.
    pub fn rgb8(&self) -> [u8; 3] {
        [self.r, self.g, self.b].map(channel_byte)
    }

    /// The colour as `#aarrggbb`, the form a QML `color` property reads.
    pub fn argb_hex(&self) -> String {
        let [r, g, b] = self.rgb8();
        let a = channel_byte(self.a);
        format!("#{a:02x}{r:02x}{g:02x}{b:02x}")
    }

    /// The colour as CSS, which a QML canvas reads.
    pub fn css(&self) -> String {
        let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "rgba({},{},{},{:.3})",
            channel(self.r),
            channel(self.g),
            channel(self.b),
            self.a.clamp(0.0, 1.0)
        )
    }
}

fn channel_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Radians(pub f32);

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pixels(pub f32);

pub mod alignment {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub enum Horizontal {
        #[default]
        Left,
        Center,
        Right,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub enum Vertical {
        #[default]
        Top,
        Center,
        Bottom,
    }
}

pub mod border {
    /// A corner radius. The drawings only use one radius for all corners.
    #[derive(Debug, Clone, Copy, PartialEq, Default)]
    pub struct Radius(pub f32);

    impl From<f32> for Radius {
        fn from(radius: f32) -> Self {
            Radius(radius)
        }
    }
}

/// One step of a path, in the drawing's own coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Segment {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    segments: Vec<Segment>,
}

pub mod path {
    pub mod arc {
        use super::super::{Point, Radians, Vector};

        /// A part of an ellipse, clockwise from `start_angle` to
        /// `end_angle`.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Elliptical {
            pub center: Point,
            pub radii: Vector,
            pub rotation: Radians,
            pub start_angle: Radians,
            pub end_angle: Radians,
        }
    }
}

#[derive(Debug, Default)]
pub struct Builder {
    segments: Vec<Segment>,
}

impl Builder {
    pub fn move_to(&mut self, point: Point) {
        self.segments.push(Segment::Move(point));
    }

    pub fn line_to(&mut self, point: Point) {
        self.segments.push(Segment::Line(point));
    }

    pub fn quadratic_curve_to(&mut self, control: Point, to: Point) {
        self.segments.push(Segment::Quad(control, to));
    }

    pub fn bezier_curve_to(&mut self, control_a: Point, control_b: Point, to: Point) {
        self.segments.push(Segment::Cubic(control_a, control_b, to));
    }

    pub fn close(&mut self) {
        self.segments.push(Segment::Close);
    }

    /// An ellipse, or part of one, as cubic curves no more than a quarter
    /// turn each (the usual approximation, off by well under a pixel at the
    /// sizes drawn here).
    pub fn ellipse(&mut self, arc: path::arc::Elliptical) {
        let (start, end) = (arc.start_angle.0, arc.end_angle.0);
        let sweep = end - start;
        let pieces = (sweep.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0) as usize;
        let step = sweep / pieces as f32;
        let (sin, cos) = arc.rotation.0.sin_cos();
        let rotate = |x: f32, y: f32| Vector::new(x * cos - y * sin, x * sin + y * cos);
        let at =
            |angle: f32| arc.center + rotate(arc.radii.x * angle.cos(), arc.radii.y * angle.sin());
        // Derivative of the ellipse at an angle, scaled to a cubic handle.
        let handle = 4.0 / 3.0 * (step / 4.0).tan();
        let tangent = |angle: f32| {
            rotate(
                -arc.radii.x * angle.sin() * handle,
                arc.radii.y * angle.cos() * handle,
            )
        };
        self.move_to(at(start));
        for piece in 0..pieces {
            let a = start + step * piece as f32;
            let b = a + step;
            let (from, to) = (at(a), at(b));
            self.bezier_curve_to(from + tangent(a), to - tangent(b), to);
        }
        if (sweep.abs() - std::f32::consts::TAU).abs() < 1e-3 {
            self.close();
        }
    }
}

impl Path {
    pub fn new(build: impl FnOnce(&mut Builder)) -> Self {
        let mut builder = Builder::default();
        build(&mut builder);
        Self {
            segments: builder.segments,
        }
    }

    pub fn line(from: Point, to: Point) -> Self {
        Self::new(|b| {
            b.move_to(from);
            b.line_to(to);
        })
    }

    pub fn circle(center: Point, radius: f32) -> Self {
        Self::new(|b| {
            b.ellipse(path::arc::Elliptical {
                center,
                radii: Vector::new(radius, radius),
                rotation: Radians(0.0),
                start_angle: Radians(0.0),
                end_angle: Radians(std::f32::consts::TAU),
            })
        })
    }

    pub fn rounded_rectangle(top_left: Point, size: Size, radius: border::Radius) -> Self {
        let (x, y, w, h) = (top_left.x, top_left.y, size.width, size.height);
        let r = radius.0.min(w / 2.0).min(h / 2.0).max(0.0);
        // A quarter circle as one cubic: the handle is r times this.
        const K: f32 = 0.552_284_8;
        Self::new(|b| {
            b.move_to(Point::new(x + r, y));
            b.line_to(Point::new(x + w - r, y));
            b.bezier_curve_to(
                Point::new(x + w - r + r * K, y),
                Point::new(x + w, y + r - r * K),
                Point::new(x + w, y + r),
            );
            b.line_to(Point::new(x + w, y + h - r));
            b.bezier_curve_to(
                Point::new(x + w, y + h - r + r * K),
                Point::new(x + w - r + r * K, y + h),
                Point::new(x + w - r, y + h),
            );
            b.line_to(Point::new(x + r, y + h));
            b.bezier_curve_to(
                Point::new(x + r - r * K, y + h),
                Point::new(x, y + h - r + r * K),
                Point::new(x, y + h - r),
            );
            b.line_to(Point::new(x, y + r));
            b.bezier_curve_to(
                Point::new(x, y + r - r * K),
                Point::new(x + r - r * K, y),
                Point::new(x + r, y),
            );
            b.close();
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineCap {
    #[default]
    Butt,
    Square,
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f32,
    pub line_cap: LineCap,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            color: Color::BLACK,
            width: 1.0,
            line_cap: LineCap::Butt,
        }
    }
}

impl Stroke {
    pub fn with_color(self, color: Color) -> Self {
        Self { color, ..self }
    }

    pub fn with_width(self, width: f32) -> Self {
        Self { width, ..self }
    }

    pub fn with_line_cap(self, line_cap: LineCap) -> Self {
        Self { line_cap, ..self }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub content: String,
    pub position: Point,
    pub color: Color,
    pub size: Pixels,
    pub horizontal_alignment: alignment::Horizontal,
    pub vertical_alignment: alignment::Vertical,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            content: String::new(),
            position: Point::ORIGIN,
            color: Color::BLACK,
            size: Pixels(16.0),
            horizontal_alignment: alignment::Horizontal::Left,
            vertical_alignment: alignment::Vertical::Top,
        }
    }
}

/// One recorded drawing step, as the QML canvas reads it. A path is a flat
/// list: a command letter (`M`, `L`, `Q`, `C`, `Z`) followed by its numbers.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Op {
    Fill {
        d: Vec<PathItem>,
        c: String,
    },
    Stroke {
        d: Vec<PathItem>,
        c: String,
        w: f32,
        cap: &'static str,
    },
    Text {
        s: String,
        x: f32,
        y: f32,
        size: f32,
        c: String,
        h: &'static str,
        v: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum PathItem {
    Command(&'static str),
    Number(f32),
}

/// Where a drawing's own coordinates land on the canvas: first scaled by
/// `scale`, then moved by `(dx, dy)`.
#[derive(Debug, Clone, Copy)]
struct Transform {
    dx: f32,
    dy: f32,
    scale: f32,
}

impl Transform {
    fn apply(&self, p: Point) -> Point {
        Point::new(self.dx + p.x * self.scale, self.dy + p.y * self.scale)
    }
}

/// Records a drawing. `translate` and `scale` compose the way iced's do: a
/// later `scale` scales around the point the earlier `translate` moved to.
pub struct Frame {
    size: Size,
    transform: Transform,
    ops: Vec<Op>,
}

fn round(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

impl Frame {
    pub fn new(size: Size) -> Self {
        Self {
            size,
            transform: Transform {
                dx: 0.0,
                dy: 0.0,
                scale: 1.0,
            },
            ops: Vec::new(),
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn translate(&mut self, by: Vector) {
        self.transform.dx += by.x * self.transform.scale;
        self.transform.dy += by.y * self.transform.scale;
    }

    pub fn scale(&mut self, by: f32) {
        self.transform.scale *= by;
    }

    fn items(&self, path: &Path) -> Vec<PathItem> {
        let mut out = Vec::with_capacity(path.segments.len() * 3);
        let point = |out: &mut Vec<PathItem>, p: Point| {
            let p = self.transform.apply(p);
            out.push(PathItem::Number(round(p.x)));
            out.push(PathItem::Number(round(p.y)));
        };
        for segment in &path.segments {
            match *segment {
                Segment::Move(p) => {
                    out.push(PathItem::Command("M"));
                    point(&mut out, p);
                }
                Segment::Line(p) => {
                    out.push(PathItem::Command("L"));
                    point(&mut out, p);
                }
                Segment::Quad(c, p) => {
                    out.push(PathItem::Command("Q"));
                    point(&mut out, c);
                    point(&mut out, p);
                }
                Segment::Cubic(a, b, p) => {
                    out.push(PathItem::Command("C"));
                    point(&mut out, a);
                    point(&mut out, b);
                    point(&mut out, p);
                }
                Segment::Close => out.push(PathItem::Command("Z")),
            }
        }
        out
    }

    pub fn fill(&mut self, path: &Path, color: Color) {
        let d = self.items(path);
        self.ops.push(Op::Fill { d, c: color.css() });
    }

    pub fn stroke(&mut self, path: &Path, stroke: Stroke) {
        let d = self.items(path);
        self.ops.push(Op::Stroke {
            d,
            c: stroke.color.css(),
            w: round(stroke.width * self.transform.scale),
            cap: match stroke.line_cap {
                LineCap::Butt => "butt",
                LineCap::Square => "square",
                LineCap::Round => "round",
            },
        });
    }

    pub fn fill_text(&mut self, text: Text) {
        let at = self.transform.apply(text.position);
        self.ops.push(Op::Text {
            s: text.content,
            x: round(at.x),
            y: round(at.y),
            size: round(text.size.0 * self.transform.scale),
            c: text.color.css(),
            h: match text.horizontal_alignment {
                alignment::Horizontal::Left => "left",
                alignment::Horizontal::Center => "center",
                alignment::Horizontal::Right => "right",
            },
            v: match text.vertical_alignment {
                alignment::Vertical::Top => "top",
                alignment::Vertical::Center => "middle",
                alignment::Vertical::Bottom => "bottom",
            },
        });
    }

    pub fn into_ops(self) -> Vec<Op> {
        self.ops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_gives_its_bytes_and_qml_hex() {
        let color = Color {
            r: 0x3d as f32 / 255.0,
            g: 0xae as f32 / 255.0,
            b: 0xe9 as f32 / 255.0,
            a: 0.5,
        };
        assert_eq!(color.rgb8(), [0x3d, 0xae, 0xe9]);
        assert_eq!(color.argb_hex(), "#803daee9");
        assert_eq!(Color::WHITE.argb_hex(), "#ffffffff");
    }

    #[test]
    fn translate_then_scale_maps_as_iced_does() {
        let mut frame = Frame::new(Size::new(100.0, 100.0));
        frame.translate(Vector::new(10.0, 20.0));
        frame.scale(2.0);
        frame.fill(
            &Path::line(Point::new(1.0, 1.0), Point::new(2.0, 3.0)),
            Color::BLACK,
        );
        let Op::Fill { d, .. } = &frame.into_ops()[0] else {
            panic!("a fill");
        };
        assert_eq!(
            d,
            &vec![
                PathItem::Command("M"),
                PathItem::Number(12.0),
                PathItem::Number(22.0),
                PathItem::Command("L"),
                PathItem::Number(14.0),
                PathItem::Number(26.0),
            ]
        );
    }

    #[test]
    fn a_circle_passes_through_its_four_extremes() {
        let path = Path::circle(Point::new(10.0, 10.0), 5.0);
        let ends: Vec<Point> = path
            .segments
            .iter()
            .filter_map(|s| match s {
                Segment::Cubic(_, _, p) | Segment::Move(p) => Some(*p),
                _ => None,
            })
            .collect();
        for expected in [
            Point::new(15.0, 10.0),
            Point::new(10.0, 15.0),
            Point::new(5.0, 10.0),
            Point::new(10.0, 5.0),
        ] {
            assert!(
                ends.iter()
                    .any(|p| (p.x - expected.x).abs() < 1e-3 && (p.y - expected.y).abs() < 1e-3),
                "{expected:?} in {ends:?}"
            );
        }
    }

    #[test]
    fn rectangles_meet_and_contain_like_iceds() {
        let a = Rectangle::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0));
        let b = Rectangle::new(Point::new(5.0, 5.0), Size::new(10.0, 10.0));
        let c = Rectangle::new(Point::new(10.0, 0.0), Size::new(5.0, 5.0));
        assert_eq!(
            a.intersection(&b),
            Some(Rectangle::new(Point::new(5.0, 5.0), Size::new(5.0, 5.0)))
        );
        assert_eq!(a.intersection(&c), None, "touching edges do not overlap");
        assert!(a.contains(Point::new(0.0, 0.0)));
        assert!(!a.contains(Point::new(10.0, 5.0)));
    }

    #[test]
    fn colours_read_as_css() {
        assert_eq!(
            Color::from_rgb8(40, 140, 106).css(),
            "rgba(40,140,106,1.000)"
        );
    }
}
