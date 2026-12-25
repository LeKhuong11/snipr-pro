//! Zoom and scroll position of an image in a window.

use crate::config::behavior::{EDITOR_MAX_ZOOM, EDITOR_MIN_ZOOM, EDITOR_ZOOM_STEP};
use crate::geometry::{Point, Rect};

/// window = image * zoom + offset
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
}

impl View {
    /// Shows all of `content` in the middle of `room`, never enlarged.
    pub fn fit(content: Rect, room: Rect) -> Self {
        let zoom = (room.width() as f32 / content.width() as f32)
            .min(room.height() as f32 / content.height() as f32)
            .clamp(EDITOR_MIN_ZOOM, 1.0);
        let mut view = Self {
            zoom,
            x: 0.0,
            y: 0.0,
        };
        view.keep_in(content, room);
        view
    }

    pub fn to_image(self, p: Point) -> Point {
        Point {
            x: ((p.x as f32 - self.x) / self.zoom).floor() as i32,
            y: ((p.y as f32 - self.y) / self.zoom).floor() as i32,
        }
    }

    pub fn to_window(self, p: Point) -> Point {
        Point {
            x: (p.x as f32 * self.zoom + self.x).round() as i32,
            y: (p.y as f32 * self.zoom + self.y).round() as i32,
        }
    }

    pub fn rect_to_window(self, r: Rect) -> Rect {
        let a = self.to_window(Point {
            x: r.left,
            y: r.top,
        });
        let b = self.to_window(Point {
            x: r.right,
            y: r.bottom,
        });
        Rect::new(a.x, a.y, b.x, b.y)
    }

    /// Zooms so that the image point below `at` stays below it.
    pub fn zoom_at(&mut self, at: Point, notches: f32) {
        let mut zoom =
            (self.zoom * EDITOR_ZOOM_STEP.powf(notches)).clamp(EDITOR_MIN_ZOOM, EDITOR_MAX_ZOOM);
        // Do not step over 100%, the only zoom that shows the exact pixels.
        if (self.zoom - 1.0) * (zoom - 1.0) < 0.0 {
            zoom = 1.0;
        }
        let grow = zoom / self.zoom;
        self.x = at.x as f32 - (at.x as f32 - self.x) * grow;
        self.y = at.y as f32 - (at.y as f32 - self.y) * grow;
        self.zoom = zoom;
    }

    pub fn scroll(&mut self, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
    }

    /// Centers content that fits in `room`, and stops scrolling at the edges of
    /// content that does not.
    pub fn keep_in(&mut self, content: Rect, room: Rect) {
        let place = |offset: f32, start: i32, end: i32, from: i32, to: i32| {
            let size = (end - start) as f32 * self.zoom;
            let spare = (to - from) as f32 - size;
            let origin = start as f32 * self.zoom;
            let first = offset + origin;
            let placed = if spare >= 0.0 {
                from as f32 + spare / 2.0
            } else {
                first.clamp(from as f32 + spare, from as f32)
            };
            // Whole pixels keep the image sharp at 100%.
            (placed - origin).round()
        };
        let x = place(self.x, content.left, content.right, room.left, room.right);
        let y = place(self.y, content.top, content.bottom, room.top, room.bottom);
        (self.x, self.y) = (x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Rect = Rect {
        left: 0,
        top: 50,
        right: 800,
        bottom: 650,
    };

    #[test]
    fn small_images_are_centered_at_full_size() {
        let view = View::fit(Rect::new(0, 0, 200, 100), ROOM);
        assert_eq!(view.zoom, 1.0);
        let shown = view.rect_to_window(Rect::new(0, 0, 200, 100));
        assert_eq!(shown, Rect::new(300, 300, 500, 400));
    }

    #[test]
    fn large_images_shrink_to_fit() {
        let image = Rect::new(0, 0, 1600, 600);
        let view = View::fit(image, ROOM);
        assert_eq!(view.zoom, 0.5);
        assert_eq!(
            view.rect_to_window(image).intersect(&ROOM).unwrap().width(),
            800
        );
    }

    #[test]
    fn a_crop_is_shown_where_the_whole_image_was() {
        let crop = Rect::new(500, 300, 700, 400);
        let shown = View::fit(crop, ROOM).rect_to_window(crop);
        assert_eq!(shown, Rect::new(300, 300, 500, 400));
    }

    #[test]
    fn points_convert_both_ways() {
        let view = View {
            zoom: 2.0,
            x: 30.0,
            y: -10.0,
        };
        for p in [Point { x: 0, y: 0 }, Point { x: 17, y: 99 }] {
            assert_eq!(view.to_image(view.to_window(p)), p);
        }
        assert_eq!(
            view.to_image(Point { x: 29, y: -11 }),
            Point { x: -1, y: -1 }
        );
    }

    #[test]
    fn zoom_keeps_the_point_under_the_mouse() {
        let mut view = View::fit(Rect::new(0, 0, 1600, 600), ROOM);
        let mouse = Point { x: 250, y: 400 };
        let before = view.to_image(mouse);
        view.zoom_at(mouse, 3.0);
        let after = view.to_image(mouse);
        assert!((before.x - after.x).abs() <= 1 && (before.y - after.y).abs() <= 1);
    }

    #[test]
    fn zoom_has_limits_and_stops_at_100_percent() {
        let mut view = View::fit(Rect::new(0, 0, 860, 600), ROOM);
        let at = Point { x: 0, y: 0 };
        view.zoom_at(at, 1.0);
        assert_eq!(view.zoom, 1.0);
        view.zoom_at(at, 99.0);
        assert_eq!(view.zoom, EDITOR_MAX_ZOOM);
        view.zoom_at(at, -99.0);
        assert_eq!(view.zoom, 1.0);
        view.zoom_at(at, -99.0);
        assert_eq!(view.zoom, EDITOR_MIN_ZOOM);
    }

    #[test]
    fn scrolling_stops_at_the_image_edge() {
        let image = Rect::new(0, 0, 2000, 2000);
        let mut view = View {
            zoom: 1.0,
            x: 0.0,
            y: 0.0,
        };
        view.scroll(500.0, -9999.0);
        view.keep_in(image, ROOM);
        assert_eq!((view.x, view.y), (0.0, 650.0 - 2000.0));
    }
}
