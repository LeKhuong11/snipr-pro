//! An image that floats above all other windows.

use std::cell::Cell;
use std::rc::Rc;

use super::scaled;
use super::shared::Shared;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Frame, Graphics, Texture};
use crate::platform::desktop::{self, Monitor};
use crate::platform::window::{self, Event, Key, Kind, Window, WindowRef};

/// Size change for one notch of the mouse wheel.
const ZOOM_STEP: f32 = 1.1;
const MAX_ZOOM: f32 = 4.0;
/// The longer side never gets shorter than this many pixels.
const MIN_SIDE: i32 = 64;
const OPACITY_STEP: f32 = 0.1;
/// Any lower and a pin could get lost on the screen.
const MIN_OPACITY: f32 = 0.2;

// Sizes at 100% scaling.
const CLOSE_SIZE: i32 = 20;
const CLOSE_GAP: i32 = 6;
const CLOSE_CROSS: i32 = 4;

const EDGE: Color = Color::new(0x808080, 0.6);
const CLOSE_BACK: Color = Color::new(0x111827, 0.8);
const WHITE: Color = Color::new(0xFFFFFF, 1.0);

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
    let smallest = (MIN_SIDE as f32 / image.width().max(image.height()) as f32).min(1.0);
    (zoom * ZOOM_STEP.powf(notches)).clamp(smallest, MAX_ZOOM)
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
    (opacity + notches * OPACITY_STEP).clamp(MIN_OPACITY, 1.0)
}

struct State {
    graphics: Rc<Graphics>,
    shared: Rc<Shared>,
    closed: Rc<Cell<bool>>,
    image: Rc<Image>,
    view: Option<(Canvas, Texture)>,
    zoom: f32,
    opacity: f32,
    /// Where the mouse and the window were when a drag started.
    dragged: Option<(Point, Rect)>,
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
            Event::MouseMove(_) => {
                if !self.mouse_inside {
                    self.mouse_inside = true;
                    window.watch_mouse_leave();
                }
                if let Some((from, area)) = self.dragged
                    && let Ok(to) = window::cursor_position()
                {
                    window.set_area(area.offset(to.x - from.x, to.y - from.y));
                    return;
                }
            }
            Event::MouseLeave => self.mouse_inside = false,
            Event::LeftDown(p) if close_button(window).contains(p) => self.close(window),
            Event::LeftDown(_) => {
                // Without focus, Esc would go to another window.
                window.focus();
                let mouse = window::cursor_position().ok();
                self.dragged = mouse.map(|mouse| (mouse, window.area()));
            }
            Event::LeftUp(_) => self.dragged = None,
            Event::DoubleClick(_) | Event::KeyDown(Key::Escape) => self.close(window),
            Event::Wheel { dy, .. } if window::ctrl_is_down() => {
                self.opacity = faded(self.opacity, dy);
                window.set_opacity(self.opacity);
            }
            Event::Wheel { at, dy, .. } => {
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
        canvas.outline(area.expand(-1), 1.0, EDGE)?;
        if !self.mouse_inside {
            return Ok(());
        }
        let button = close_button(window);
        canvas.fill_ellipse(button, CLOSE_BACK)?;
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
        assert_eq!(zoomed(1.0, 99.0, IMAGE), MAX_ZOOM);
        assert_eq!(zoomed(1.0, -99.0, IMAGE) * 400.0, MIN_SIDE as f32);
        // Tiny images are never forced to grow.
        assert_eq!(zoomed(1.0, -9.0, Rect::new(0, 0, 20, 5)), 1.0);
        assert_eq!(faded(1.0, 5.0), 1.0);
        assert_eq!(faded(1.0, -50.0), MIN_OPACITY);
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
}
