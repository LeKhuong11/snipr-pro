//! Points and rectangles in physical pixels. Coordinates may be negative:
//! a monitor can sit left of or above the primary one.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// `right` and `bottom` are exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The rectangle covering both pixels, dragged in any direction.
    /// Both corner pixels are included so the last row and column are reachable.
    pub fn spanning(a: Point, b: Point) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            a.x.max(b.x) + 1,
            a.y.max(b.y) + 1,
        )
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn is_empty(&self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.left && p.x < self.right && p.y >= self.top && p.y < self.bottom
    }

    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let r = Self::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        );
        (!r.is_empty()).then_some(r)
    }

    pub fn offset(&self, dx: i32, dy: i32) -> Self {
        Self::new(
            self.left + dx,
            self.top + dy,
            self.right + dx,
            self.bottom + dy,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanning_is_the_same_in_every_drag_direction() {
        let expected = Rect::new(10, 20, 31, 41);
        let corners = [(10, 20, 30, 40), (30, 40, 10, 20), (30, 20, 10, 40)];
        for (ax, ay, bx, by) in corners {
            let r = Rect::spanning(Point { x: ax, y: ay }, Point { x: bx, y: by });
            assert_eq!(r, expected);
        }
    }

    #[test]
    fn negative_origin_is_handled() {
        let monitor = Rect::new(1920, -10, 3840, 1070);
        assert!(monitor.contains(Point { x: 1920, y: -10 }));
        assert!(!monitor.contains(Point { x: 3840, y: 0 }));
        assert_eq!(monitor.offset(0, 10), Rect::new(1920, 0, 3840, 1080));
    }

    #[test]
    fn intersect_clips_or_returns_none() {
        let a = Rect::new(0, 0, 100, 100);
        assert_eq!(
            a.intersect(&Rect::new(-8, 50, 40, 200)),
            Some(Rect::new(0, 50, 40, 100))
        );
        assert_eq!(a.intersect(&Rect::new(100, 0, 200, 100)), None);
    }
}
