//! An image that floats above all other windows.

use std::cell::Cell;
use std::rc::Rc;

use super::scaled;
use super::shared::Shared;
use crate::config::behavior::{
    PIN_MAX_ZOOM, PIN_MIN_OPACITY, PIN_MIN_SIDE, PIN_OPACITY_STEP, PIN_ZOOM_STEP,
};
use crate::config::colors::{PIN_CLOSE_BACK, PIN_EDGE, WHITE};
use crate::config::layout::pin::*;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Frame, Graphics, MAX_SIDE, Texture};
use crate::platform::desktop::{self, Monitor};
use crate::platform::window::{self, Cursor, Event, Key, Kind, Window, WindowRef};

const CORNER_REACH: i32 = 12;

pub struct Pin {
    _window: Window,
    closed: Rc<Cell<bool>>,
}

impl Pin {
    pub fn open(
        graphics: Rc<Graphics>,
        shared: Rc<Shared>,
        image: Rc<Image>,
        center: Point,
    ) -> Result<Self> {
        let monitors = desktop::monitors();
        let monitor = monitors
            .iter()
            .find(|m| m.area.contains(center))
            .or(monitors.first());
        let area = first_area(image.bounds(), center, monitor);
        let closed = Rc::new(Cell::new(false));
        let mut state = State {
            graphics,
            shared,
            closed: closed.clone(),
            zoom: area.width() as f32 / image.width as f32,
            image,
            view: None,
            opacity: 1.0,
            dragged: None,
            mouse_inside: false,
        };
        let window = Window::new(Kind::Pin, area, move |window, event| {
            state.on(window, event);
        })?;
        window.handle().set_opacity(1.0);
        window.handle().show_without_focus();
        Ok(Self {
            _window: window,
            closed,
        })
    }

    pub fn is_closed(&self) -> bool {
        self.closed.get()
    }
}

/// Full size around `center` if there is room, moved to lie inside the monitor.
fn first_area(image: Rect, center: Point, monitor: Option<&Monitor>) -> Rect {
    let around = |size: Rect| {
        let left = center.x - size.width() / 2;
        let top = center.y - size.height() / 2;
        Rect::new(left, top, left + size.width(), top + size.height())
    };
    let Some(room) = monitor.map(|m| m.work_area) else {
        return around(image);
    };
    let area = around(image.fit_into(room));
    let inside = |start: i32, end: i32, from: i32, to: i32| (to - end).min(0).max(from - start);
    area.offset(
        inside(area.left, area.right, room.left, room.right),
        inside(area.top, area.bottom, room.top, room.bottom),
    )
}

fn zoomed(zoom: f32, notches: f32, image: Rect) -> f32 {
    clamp_zoom(zoom * PIN_ZOOM_STEP.powf(notches), image)
}

fn clamp_zoom(zoom: f32, image: Rect) -> f32 {
    let longest = image.width().max(image.height()) as f32;
    let smallest = (PIN_MIN_SIDE as f32 / longest).min(1.0);
    zoom.clamp(smallest, PIN_MAX_ZOOM.min(MAX_SIDE as f32 / longest))
}

/// `area` at a new zoom, so that the image point below `mouse` stays below it.
fn resized(area: Rect, image: Rect, zoom: f32, mouse: Point) -> Rect {
    let size = |side: i32| ((side as f32 * zoom).round() as i32).max(1);
    let (width, height) = (size(image.width()), size(image.height()));
    let before = |at: i32, start: i32, old: i32, new: i32| {
        ((at - start) as f32 * new as f32 / old as f32).round() as i32
    };
    let left = mouse.x - before(mouse.x, area.left, area.width(), width);
    let top = mouse.y - before(mouse.y, area.top, area.height(), height);
    Rect::new(left, top, left + width, top + height)
}

fn faded(opacity: f32, notches: f32) -> f32 {
    (opacity + notches * PIN_OPACITY_STEP).clamp(PIN_MIN_OPACITY, 1.0)
}

#[derive(Clone, Copy)]
struct Corner {
    left: bool,
    top: bool,
}

impl Corner {
    fn hit(area: Rect, p: Point, scale: f32) -> Option<Self> {
        if !area.contains(p) {
            return None;
        }
        let reach = scaled(CORNER_REACH, scale);
        let (left, top) = (p.x < area.center().x, p.y < area.center().y);
        let x = if left {
            p.x - area.left
        } else {
            area.right - p.x - 1
        };
        let y = if top {
            p.y - area.top
        } else {
            area.bottom - p.y - 1
        };
        (x < reach && y < reach).then_some(Self { left, top })
    }

    fn cursor(self) -> Cursor {
        if self.left == self.top {
            Cursor::ResizeNwSe
        } else {
            Cursor::ResizeNeSw
        }
    }

    fn opposite(self, area: Rect) -> Point {
        Point {
            x: if self.left { area.right } else { area.left },
            y: if self.top { area.bottom } else { area.top },
        }
    }

    fn resize(self, area: Rect, image: Rect, zoom: f32, delta: Point) -> (Rect, f32) {
        let width = image.width() as f32;
        let height = image.height() as f32;
        let dx = if self.left { -delta.x } else { delta.x } as f32;
        let dy = if self.top { -delta.y } else { delta.y } as f32;
        // Project the drag onto the diagonal so either mouse axis can resize.
        let zoom = clamp_zoom(
            zoom + (dx * width + dy * height) / (width * width + height * height),
            image,
        );
        (resized(area, image, zoom, self.opposite(area)), zoom)
    }
}

struct Drag {
    start: Point,
    area: Rect,
    corner: Option<Corner>,
    zoom: f32,
}

struct State {
    graphics: Rc<Graphics>,
    shared: Rc<Shared>,
    closed: Rc<Cell<bool>>,
    image: Rc<Image>,
    view: Option<(Canvas, Texture)>,
    zoom: f32,
    opacity: f32,
    dragged: Option<Drag>,
    mouse_inside: bool,
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        match event {
            Event::Paint => match self.paint(window) {
                Ok(Frame::Shown) => return,
                Ok(Frame::DeviceLost) => self.view = None,
                Err(_) => self.close(window),
            },
            Event::MouseMove(p) => {
                if !self.mouse_inside {
                    self.mouse_inside = true;
                    window.watch_mouse_leave();
                }
                if let Some(drag) = &self.dragged
                    && let Ok(to) = window::cursor_position()
                {
                    let delta = Point {
                        x: to.x - drag.start.x,
                        y: to.y - drag.start.y,
                    };
                    let area = if let Some(corner) = drag.corner {
                        let (area, zoom) =
                            corner.resize(drag.area, self.image.bounds(), drag.zoom, delta);
                        self.zoom = zoom;
                        area
                    } else {
                        drag.area.offset(delta.x, delta.y)
                    };
                    if area != window.area() {
                        window.set_area(area);
                        if drag.corner.is_some() {
                            window.redraw();
                        }
                    }
                    return;
                }
                self.show_cursor(window, p);
            }
            Event::MouseLeave => self.mouse_inside = false,
            Event::LeftDown(p) if close_button(window).contains(p) => self.close(window),
            Event::DoubleClick(p)
                if self.corner(window, p).is_none() || close_button(window).contains(p) =>
            {
                self.close(window)
            }
            Event::LeftDown(p) | Event::DoubleClick(p) => {
                // Without focus, Esc would go to another window.
                window.focus();
                self.show_cursor(window, p);
                let area = window.area();
                self.dragged = window::cursor_position().ok().map(|start| Drag {
                    start,
                    area,
                    corner: self.corner(window, p),
                    zoom: self.zoom,
                });
            }
            Event::LeftUp(p) => {
                self.dragged = None;
                self.show_cursor(window, p);
            }
            Event::Deactivated => self.dragged = None,
            Event::KeyDown(Key::Escape) => self.close(window),
            Event::Wheel { dy, .. } if window::ctrl_is_down() => {
                self.opacity = faded(self.opacity, dy);
                window.set_opacity(self.opacity);
            }
            Event::Wheel { at, dy, .. } if self.dragged.is_none() => {
                let (area, image) = (window.area(), self.image.bounds());
                self.zoom = zoomed(self.zoom, dy, image);
                let mouse = Point {
                    x: area.left + at.x,
                    y: area.top + at.y,
                };
                window.set_area(resized(area, image, self.zoom, mouse));
            }
            _ => return,
        }
        window.redraw();
    }

    fn corner(&self, window: WindowRef, p: Point) -> Option<Corner> {
        let (width, height) = window.inner_size();
        Corner::hit(Rect::new(0, 0, width, height), p, window.scale())
    }

    fn show_cursor(&self, window: WindowRef, p: Point) {
        let cursor = if close_button(window).contains(p) {
            Cursor::Arrow
        } else {
            self.corner(window, p).map_or(Cursor::Move, Corner::cursor)
        };
        window::set_cursor(cursor);
    }

    fn close(&mut self, window: WindowRef) {
        window.hide();
        self.closed.set(true);
        self.shared.notify();
    }

    fn paint(&mut self, window: WindowRef) -> Result<Frame> {
        let (width, height) = window.inner_size();
        if self.view.is_none() {
            let canvas = self.graphics.canvas(window, width, height)?;
            let texture = canvas.texture(&self.image)?;
            self.view = Some((canvas, texture));
        }
        let Some((canvas, texture)) = &self.view else {
            return Ok(Frame::DeviceLost);
        };
        canvas.resize(width, height)?;
        canvas.begin();
        let drawn = self.draw(canvas, texture, window);
        let frame = canvas.end();
        drawn.and(frame)
    }

    fn draw(&self, canvas: &Canvas, texture: &Texture, window: WindowRef) -> Result<()> {
        let (width, height) = window.inner_size();
        let area = Rect::new(0, 0, width, height);
        canvas.draw_scaled(texture, area);
        // Tells the pin apart from a window with the same background.
        canvas.outline(area.expand(-1), 1.0, PIN_EDGE)?;
        if !self.mouse_inside {
            return Ok(());
        }
        let button = close_button(window);
        canvas.fill_ellipse(button, PIN_CLOSE_BACK)?;
        let Point { x, y } = button.center();
        let scale = window.scale();
        let r = scaled(CLOSE_CROSS, scale);
        let at = |dx: i32, dy: i32| Point {
            x: x + dx,
            y: y + dy,
        };
        canvas.line(at(-r, -r), at(r, r), 1.5 * scale, WHITE)?;
        canvas.line(at(-r, r), at(r, -r), 1.5 * scale, WHITE)
    }
}

fn close_button(window: WindowRef) -> Rect {
    let scale = window.scale();
    let (size, gap) = (scaled(CLOSE_SIZE, scale), scaled(CLOSE_GAP, scale));
    let right = window.inner_size().0 - gap;
    Rect::new(right - size, gap, right, gap + size)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE: Rect = Rect {
        left: 0,
        top: 0,
        right: 400,
        bottom: 200,
    };

    #[test]
    fn a_new_pin_lies_inside_the_monitor() {
        let monitor = Monitor {
            area: Rect::new(1920, -10, 3840, 1070),
            work_area: Rect::new(1920, -10, 3840, 1030),
            scale: 1.0,
        };
        let open = |image, x, y| first_area(image, Point { x, y }, Some(&monitor));
        assert_eq!(open(IMAGE, 2500, 500), Rect::new(2300, 400, 2700, 600));
        assert_eq!(open(IMAGE, 1925, -10), Rect::new(1920, -10, 2320, 190));
        assert_eq!(open(IMAGE, 3839, 1069), Rect::new(3440, 830, 3840, 1030));
        let whole = open(Rect::new(0, 0, 3840, 1080), 2880, 500);
        assert_eq!(whole.intersect(&monitor.work_area), Some(whole));
    }

    #[test]
    fn size_and_opacity_have_limits() {
        assert_eq!(zoomed(1.0, 99.0, IMAGE), PIN_MAX_ZOOM);
        assert_eq!(zoomed(1.0, -99.0, IMAGE) * 400.0, PIN_MIN_SIDE as f32);
        // Tiny images are never forced to grow.
        assert_eq!(zoomed(1.0, -9.0, Rect::new(0, 0, 20, 5)), 1.0);
        let long = Rect::new(0, 0, 1280, 8192);
        assert_eq!(zoomed(1.0, 99.0, long), 2.0);
        assert_eq!(faded(1.0, 5.0), 1.0);
        assert_eq!(faded(1.0, -50.0), PIN_MIN_OPACITY);
    }

    #[test]
    fn resizing_keeps_the_point_under_the_mouse_and_the_shape() {
        let area = Rect::new(100, 100, 500, 300);
        let corner = Point { x: 500, y: 300 };
        assert_eq!(
            resized(area, IMAGE, 0.5, corner),
            Rect::new(300, 200, 500, 300)
        );
        let origin = Point { x: 100, y: 100 };
        assert_eq!(
            resized(area, IMAGE, 2.0, origin),
            Rect::new(100, 100, 900, 500)
        );
    }

    #[test]
    fn dragging_each_corner_holds_the_opposite_corner() {
        let area = Rect::new(100, 100, 500, 300);
        for left in [false, true] {
            for top in [false, true] {
                let corner = Corner { left, top };
                let delta = Point {
                    x: if left { -200 } else { 200 },
                    y: if top { -100 } else { 100 },
                };
                let (next, zoom) = corner.resize(area, IMAGE, 1.0, delta);
                assert_eq!((next.width(), next.height(), zoom), (600, 300, 1.5));
                assert_eq!(corner.opposite(next), corner.opposite(area));
            }
        }
    }

    #[test]
    fn only_corner_hit_zones_start_resizing() {
        let hit = |x, y| Corner::hit(IMAGE, Point { x, y }, 1.0);
        assert!(hit(0, 0).is_some_and(|corner| corner.left && corner.top));
        assert!(hit(399, 199).is_some_and(|corner| !corner.left && !corner.top));
        assert!(hit(200, 0).is_none());
        assert!(hit(0, 100).is_none());
    }
}
