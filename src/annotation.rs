//! Things drawn on top of an image, in image pixels. Pure data and geometry.

use crate::geometry::{Point, Rect};

/// Shapes smaller than this were a click, not a drag.
const MIN_SIZE: i32 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub shape: Shape,
    /// `0xRRGGBB`.
    pub color: u32,
    /// Stroke width; text and counters take their size from it too.
    pub width: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Arrow(Point, Point),
    Line(Point, Point),
    Pen(Vec<Point>),
    Rect(Rect),
    Ellipse(Rect),
    Highlight(Rect),
    Redact(Rect, Redaction),
    /// The area is measured by whoever lays out the text.
    Text(Rect, String),
    Counter(Point, u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Redaction {
    /// Random blocks; the seed is fixed so the pattern does not flicker.
    Mosaic(u64),
    Solid,
}

impl Annotation {
    pub fn font_size(&self) -> f32 {
        font_size(self.width)
    }

    pub fn counter_radius(&self) -> i32 {
        10 + self.width * 2
    }

    pub fn is_redaction(&self) -> bool {
        matches!(self.shape, Shape::Redact(..))
    }

    pub fn bounds(&self) -> Rect {
        match &self.shape {
            Shape::Arrow(a, b) | Shape::Line(a, b) => Rect::spanning(*a, *b),
            Shape::Pen(points) => bounds_of(points),
            Shape::Rect(r)
            | Shape::Ellipse(r)
            | Shape::Highlight(r)
            | Shape::Redact(r, _)
            | Shape::Text(r, _) => *r,
            Shape::Counter(center, _) => {
                Rect::spanning(*center, *center).expand(self.counter_radius())
            }
        }
    }

    /// Whether a click at `p` means this annotation. `reach` is how far off the
    /// click may be. Frames are hollow, so what is inside them stays clickable.
    pub fn is_hit(&self, p: Point, reach: i32) -> bool {
        let near = (self.width / 2 + reach) as f32;
        match &self.shape {
            Shape::Arrow(a, b) | Shape::Line(a, b) => distance_to_segment(p, *a, *b) <= near,
            Shape::Pen(points) => match points.as_slice() {
                [only] => distance_to_segment(p, *only, *only) <= near,
                many => many
                    .windows(2)
                    .any(|s| distance_to_segment(p, s[0], s[1]) <= near),
            },
            Shape::Rect(r) => {
                let by = self.width / 2 + reach;
                r.expand(by).contains(p) && !r.expand(-by).contains(p)
            }
            Shape::Ellipse(r) => {
                let by = self.width / 2 + reach;
                in_ellipse(r.expand(by), p) && !in_ellipse(r.expand(-by), p)
            }
            Shape::Highlight(r) | Shape::Redact(r, _) | Shape::Text(r, _) => {
                r.expand(reach).contains(p)
            }
            Shape::Counter(..) => in_ellipse(self.bounds().expand(reach), p),
        }
    }

    pub fn moved(&self, dx: i32, dy: i32) -> Self {
        let at = |p: &Point| Point {
            x: p.x + dx,
            y: p.y + dy,
        };
        let shape = match &self.shape {
            Shape::Arrow(a, b) => Shape::Arrow(at(a), at(b)),
            Shape::Line(a, b) => Shape::Line(at(a), at(b)),
            Shape::Pen(points) => Shape::Pen(points.iter().map(at).collect()),
            Shape::Rect(r) => Shape::Rect(r.offset(dx, dy)),
            Shape::Ellipse(r) => Shape::Ellipse(r.offset(dx, dy)),
            Shape::Highlight(r) => Shape::Highlight(r.offset(dx, dy)),
            Shape::Redact(r, how) => Shape::Redact(r.offset(dx, dy), *how),
            Shape::Text(r, text) => Shape::Text(r.offset(dx, dy), text.clone()),
            Shape::Counter(center, n) => Shape::Counter(at(center), *n),
        };
        Self {
            shape,
            ..self.clone()
        }
    }

    /// Points the user can drag to resize. Text and counters have none: their
    /// size follows the stroke width.
    pub fn handles(&self) -> Vec<Point> {
        match &self.shape {
            Shape::Arrow(a, b) | Shape::Line(a, b) => vec![*a, *b],
            Shape::Text(..) | Shape::Counter(..) => Vec::new(),
            _ => box_handles(self.bounds()).to_vec(),
        }
    }

    /// This annotation after dragging handle number `handle` to `to`.
    pub fn resized(&self, handle: usize, to: Point, constrain: bool) -> Self {
        let resize = |r: &Rect| resize_box(*r, handle, to, constrain);
        let end = |fixed: Point| {
            if constrain {
                snap_to_45_degrees(fixed, to)
            } else {
                to
            }
        };
        let ends = |a: &Point, b: &Point| {
            if handle == 0 {
                (end(*b), *b)
            } else {
                (*a, end(*a))
            }
        };
        let shape = match &self.shape {
            Shape::Arrow(a, b) => {
                let (a, b) = ends(a, b);
                Shape::Arrow(a, b)
            }
            Shape::Line(a, b) => {
                let (a, b) = ends(a, b);
                Shape::Line(a, b)
            }
            Shape::Pen(points) => {
                let from = bounds_of(points);
                let into = resize(&from);
                Shape::Pen(points.iter().map(|p| remap(*p, from, into)).collect())
            }
            Shape::Rect(r) => Shape::Rect(resize(r)),
            Shape::Ellipse(r) => Shape::Ellipse(resize(r)),
            Shape::Highlight(r) => Shape::Highlight(resize(r)),
            Shape::Redact(r, how) => Shape::Redact(resize(r), *how),
            fixed @ (Shape::Text(..) | Shape::Counter(..)) => fixed.clone(),
        };
        Self {
            shape,
            ..self.clone()
        }
    }

    /// False for what a click without a drag leaves behind.
    pub fn is_big_enough(&self) -> bool {
        let r = self.bounds();
        match self.shape {
            Shape::Pen(_) | Shape::Text(..) | Shape::Counter(..) => true,
            Shape::Arrow(..) | Shape::Line(..) => r.width().max(r.height()) >= MIN_SIZE,
            _ => is_dragged(r),
        }
    }
}

pub fn is_dragged(area: Rect) -> bool {
    area.width() >= MIN_SIZE && area.height() >= MIN_SIZE
}

pub fn font_size(width: i32) -> f32 {
    (10 + width * 4) as f32
}

/// The box dragged from `from` to `to`; a square when constrained.
pub fn drag_box(from: Point, to: Point, constrain: bool) -> Rect {
    if !constrain {
        return Rect::spanning(from, to);
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let side = dx.abs().max(dy.abs());
    let toward = |d: i32| if d < 0 { -side } else { side };
    Rect::spanning(
        from,
        Point {
            x: from.x + toward(dx),
            y: from.y + toward(dy),
        },
    )
}

/// The point nearest to `to` on a horizontal, vertical or diagonal line
/// through `from`.
pub fn snap_to_45_degrees(from: Point, to: Point) -> Point {
    let (dx, dy) = ((to.x - from.x) as f32, (to.y - from.y) as f32);
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    let along = dx * angle.cos() + dy * angle.sin();
    Point {
        x: from.x + (along * angle.cos()).round() as i32,
        y: from.y + (along * angle.sin()).round() as i32,
    }
}

/// Clockwise from the top-left corner.
fn box_handles(r: Rect) -> [Point; 8] {
    let Point { x, y } = r.center();
    [
        (r.left, r.top),
        (x, r.top),
        (r.right, r.top),
        (r.right, y),
        (r.right, r.bottom),
        (x, r.bottom),
        (r.left, r.bottom),
        (r.left, y),
    ]
    .map(|(x, y)| Point { x, y })
}

fn resize_box(r: Rect, handle: usize, to: Point, constrain: bool) -> Rect {
    let is_corner = handle.is_multiple_of(2);
    if constrain && is_corner {
        let mut fixed = box_handles(r)[(handle + 4) % 8];
        // Handles sit on the exclusive edge, but a dragged box includes both pixels.
        fixed.x -= i32::from(fixed.x == r.right);
        fixed.y -= i32::from(fixed.y == r.bottom);
        return drag_box(fixed, to, true);
    }
    let mut new = r;
    if matches!(handle, 0 | 6 | 7) {
        new.left = to.x;
    }
    if matches!(handle, 2..=4) {
        new.right = to.x;
    }
    if matches!(handle, 0..=2) {
        new.top = to.y;
    }
    if matches!(handle, 4..=6) {
        new.bottom = to.y;
    }
    // Dragging an edge past the opposite one flips the box.
    let (left, right) = (new.left.min(new.right), new.left.max(new.right));
    let (top, bottom) = (new.top.min(new.bottom), new.top.max(new.bottom));
    Rect::new(left, top, right.max(left + 1), bottom.max(top + 1))
}

fn remap(p: Point, from: Rect, into: Rect) -> Point {
    let map = |v: i32, start: i32, len: i32, new_start: i32, new_len: i32| {
        new_start + ((v - start) as f32 * new_len as f32 / len as f32).round() as i32
    };
    Point {
        x: map(p.x, from.left, from.width(), into.left, into.width()),
        y: map(p.y, from.top, from.height(), into.top, into.height()),
    }
}

fn bounds_of(points: &[Point]) -> Rect {
    let Some(first) = points.first() else {
        return Rect::default();
    };
    points
        .iter()
        .fold(Rect::spanning(*first, *first), |r, p| Rect {
            left: r.left.min(p.x),
            top: r.top.min(p.y),
            right: r.right.max(p.x + 1),
            bottom: r.bottom.max(p.y + 1),
        })
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (abx, aby) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let (apx, apy) = ((p.x - a.x) as f32, (p.y - a.y) as f32);
    let length_squared = abx * abx + aby * aby;
    let t = if length_squared == 0.0 {
        0.0
    } else {
        ((apx * abx + apy * aby) / length_squared).clamp(0.0, 1.0)
    };
    (apx - t * abx).hypot(apy - t * aby)
}

fn in_ellipse(r: Rect, p: Point) -> bool {
    if r.is_empty() {
        return false;
    }
    let (rx, ry) = (r.width() as f32 / 2.0, r.height() as f32 / 2.0);
    let dx = (p.x as f32 + 0.5 - r.left as f32 - rx) / rx;
    let dy = (p.y as f32 + 0.5 - r.top as f32 - ry) / ry;
    dx * dx + dy * dy <= 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    fn with(shape: Shape) -> Annotation {
        Annotation {
            shape,
            color: 0,
            width: 4,
        }
    }

    const BOX: Rect = Rect {
        left: 100,
        top: 100,
        right: 200,
        bottom: 160,
    };

    fn one_of_each() -> Vec<Annotation> {
        [
            Shape::Arrow(p(10, 10), p(90, 50)),
            Shape::Line(p(10, 10), p(90, 50)),
            Shape::Pen(vec![p(10, 10), p(50, 60), p(90, 20)]),
            Shape::Rect(BOX),
            Shape::Ellipse(BOX),
            Shape::Highlight(BOX),
            Shape::Redact(BOX, Redaction::Mosaic(7)),
            Shape::Text(BOX, "a".into()),
            Shape::Counter(p(50, 50), 1),
        ]
        .map(with)
        .to_vec()
    }

    #[test]
    fn clicks_hit_or_miss_every_shape() {
        let on = [
            p(50, 30),
            p(50, 30),
            p(30, 35),
            p(100, 130),
            p(100, 130),
            p(150, 130),
            p(150, 130),
            p(150, 130),
            p(50, 50),
        ];
        for (a, on) in one_of_each().iter().zip(on) {
            assert!(a.is_hit(on, 3), "{a:?}");
            assert!(!a.is_hit(p(400, 400), 3), "{a:?}");
        }
    }

    #[test]
    fn frames_are_hollow() {
        assert!(!with(Shape::Rect(BOX)).is_hit(p(150, 130), 3));
        assert!(!with(Shape::Ellipse(BOX)).is_hit(p(150, 130), 3));
        // A corner of the box is outside the ellipse.
        assert!(!with(Shape::Ellipse(BOX)).is_hit(p(101, 101), 3));
    }

    #[test]
    fn moving_shifts_the_bounds_and_nothing_else() {
        for a in one_of_each() {
            let moved = a.moved(-30, 12);
            assert_eq!(moved.bounds(), a.bounds().offset(-30, 12));
            assert_eq!(moved.moved(30, -12), a);
        }
    }

    #[test]
    fn dragging_a_handle_moves_only_its_edges() {
        let a = with(Shape::Rect(BOX));
        assert_eq!(
            a.resized(4, p(250, 200), false).bounds(),
            Rect::new(100, 100, 250, 200)
        );
        assert_eq!(
            a.resized(7, p(80, 999), false).bounds(),
            Rect::new(80, 100, 200, 160)
        );
        // Past the opposite edge.
        assert_eq!(
            a.resized(7, p(230, 0), false).bounds(),
            Rect::new(200, 100, 230, 160)
        );
        assert!(!a.resized(7, p(200, 0), false).bounds().is_empty());
    }

    #[test]
    fn shift_keeps_a_resized_box_square_around_the_opposite_corner() {
        let a = with(Shape::Rect(BOX));
        let r = a.resized(4, p(150, 180), true).bounds();
        assert_eq!((r.left, r.top, r.width()), (100, 100, r.height()));
        let r = a.resized(0, p(120, 90), true).bounds();
        assert_eq!((r.right, r.bottom, r.width()), (200, 160, r.height()));
    }

    #[test]
    fn line_ends_and_pen_strokes_resize() {
        let line = with(Shape::Line(p(0, 0), p(10, 10)));
        assert_eq!(
            line.resized(1, p(50, 3), true).shape,
            Shape::Line(p(0, 0), p(50, 0))
        );
        let pen = with(Shape::Pen(vec![p(0, 0), p(9, 9)]));
        let r = pen.resized(4, p(20, 20), false).bounds();
        assert_eq!((r.left, r.top), (0, 0));
        assert!(r.width() >= 18 && r.height() >= 18);
    }

    #[test]
    fn lines_snap_to_45_degrees() {
        assert_eq!(snap_to_45_degrees(p(0, 0), p(100, 8)), p(100, 0));
        assert_eq!(snap_to_45_degrees(p(0, 0), p(-5, 90)), p(0, 90));
        let d = snap_to_45_degrees(p(10, 10), p(60, 50));
        assert_eq!(d.x - 10, d.y - 10);
    }

    #[test]
    fn constrained_boxes_are_square_in_every_direction() {
        for to in [p(60, 20), p(-60, 20), p(60, -20), p(-60, -20)] {
            let r = drag_box(p(0, 0), to, true);
            assert_eq!((r.width(), r.height()), (61, 61));
            assert!(r.contains(p(0, 0)));
        }
    }

    #[test]
    fn a_click_is_not_a_shape() {
        assert!(!with(Shape::Arrow(p(5, 5), p(5, 5))).is_big_enough());
        assert!(!with(Shape::Rect(Rect::spanning(p(5, 5), p(5, 5)))).is_big_enough());
        assert!(with(Shape::Line(p(0, 0), p(40, 0))).is_big_enough());
        assert!(with(Shape::Pen(vec![p(5, 5)])).is_big_enough());
    }
}
