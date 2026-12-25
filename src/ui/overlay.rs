//! The frozen, dimmed screen on which the user picks an area.

use std::cell::Cell;
use std::rc::Rc;

use super::scaled;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Frame, Graphics, Text, Texture};
use crate::platform::desktop::Monitor;
use crate::platform::window::{Event, Key, Kind, Window, WindowRef, pump_until};
use crate::selection::{Input, Outcome, Selection};

const DIM: Color = Color::new(0x000000, 0.45);
const ACCENT: Color = Color::new(0x5B8FF5, 1.0);
const LABEL: Color = Color::new(0x111827, 0.9);
const WHITE: Color = Color::new(0xFFFFFF, 1.0);
const HINT: &str = "Kéo chọn vùng  ·  Bấm chọn cửa sổ  ·  Enter cả màn hình  ·  Space dời khung  ·  C lấy mã màu  ·  Esc hủy";

// Sizes at 100% scaling.
const FONT_SIZE: f32 = 12.0;
const LABEL_PADDING: i32 = 6;
const LABEL_RADIUS: f32 = 4.0;
const OUTLINE_WIDTH: f32 = 2.0;
const HINT_MARGIN: i32 = 60;
const LENS_RADIUS: i32 = 56;
const LENS_GAP: i32 = 20;
const LENS_ZOOM: i32 = 8;

/// Loads the graphics driver and fonts ahead of time, which otherwise makes the
/// first capture several times slower than the rest.
pub fn warm_up(graphics: &Graphics, window: WindowRef) -> Result<()> {
    Label::new(&graphics.canvas(window, 1, 1)?, HINT, 1.0).map(drop)
}

/// The screen at the moment the hotkey was pressed.
pub struct Snapshot {
    pub image: Image,
    /// Screen position of the image's top-left pixel; may be negative.
    pub origin: Point,
    pub monitors: Vec<Monitor>,
    pub windows: Vec<Rect>,
    pub cursor: Point,
}

struct View {
    canvas: Canvas,
    screen: Texture,
}

struct State {
    graphics: Rc<Graphics>,
    snapshot: Rc<Snapshot>,
    /// In image coordinates, like everything drawn here.
    monitors: Vec<Monitor>,
    selection: Selection,
    view: Option<View>,
    result: Rc<Cell<Option<Result<Outcome>>>>,
    finished: Rc<Cell<bool>>,
}

pub struct Overlay {
    _window: Window,
    result: Rc<Cell<Option<Result<Outcome>>>>,
    finished: Rc<Cell<bool>>,
}

impl Overlay {
    /// Shows the overlay and draws its first frame before returning.
    pub fn open(graphics: Rc<Graphics>, snapshot: Rc<Snapshot>) -> Result<Self> {
        let Point { x, y } = snapshot.origin;
        let monitors: Vec<Monitor> = snapshot
            .monitors
            .iter()
            .map(|m| Monitor {
                area: m.area.offset(-x, -y),
                work_area: m.work_area.offset(-x, -y),
                scale: m.scale,
            })
            .collect();
        let selection = Selection::new(
            monitors.iter().map(|m| m.area).collect(),
            snapshot.windows.iter().map(|w| w.offset(-x, -y)).collect(),
            Point {
                x: snapshot.cursor.x - x,
                y: snapshot.cursor.y - y,
            },
        );
        let area = snapshot.image.bounds().offset(x, y);
        let result = Rc::new(Cell::new(None));
        let finished = Rc::new(Cell::new(false));
        let mut state = State {
            graphics,
            snapshot,
            monitors,
            selection,
            view: None,
            result: result.clone(),
            finished: finished.clone(),
        };
        let window = Window::new(Kind::Overlay, area, move |window, event| {
            state.on(window, event);
        })?;
        window.handle().show_and_focus();
        window.handle().paint_now();
        Ok(Self {
            _window: window,
            result,
            finished,
        })
    }

    /// Waits for the user's choice.
    pub fn run(self) -> Result<Outcome> {
        pump_until(|| self.finished.get());
        self.result.take().unwrap_or(Ok(Outcome::Cancelled))
    }
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        let input = match event {
            Event::Paint => {
                match self.paint(window) {
                    Ok(Frame::Shown) => {}
                    Ok(Frame::DeviceLost) => {
                        self.view = None;
                        window.redraw();
                    }
                    // Never leave the user behind a frozen screen.
                    Err(e) => self.finish(Err(e)),
                }
                return;
            }
            Event::MouseMove(p) => Input::Move(p),
            Event::LeftDown(p) => Input::Press(p),
            Event::LeftUp(p) => Input::Release(p),
            Event::KeyDown(Key::Space) => Input::MoveFrame(true),
            Event::KeyUp(Key::Space) => Input::MoveFrame(false),
            Event::KeyDown(Key::Enter) => Input::WholeMonitor,
            Event::KeyDown(Key::Char('C')) => Input::PickColor,
            Event::KeyDown(Key::Escape) | Event::RightUp => Input::Cancel,
            _ => return,
        };
        match self.selection.on(input) {
            Some(outcome) => self.finish(Ok(outcome)),
            None => window.redraw(),
        }
    }

    fn finish(&self, result: Result<Outcome>) {
        self.result.set(Some(result));
        self.finished.set(true);
    }

    fn paint(&mut self, window: WindowRef) -> Result<Frame> {
        if self.view.is_none() {
            let image = &self.snapshot.image;
            let canvas = self.graphics.canvas(window, image.width, image.height)?;
            let screen = canvas.texture(image)?;
            self.view = Some(View { canvas, screen });
        }
        let Some(View { canvas, screen }) = &self.view else {
            return Ok(Frame::DeviceLost);
        };
        canvas.begin();
        let drawn = self.draw(canvas, screen);
        let frame = canvas.end();
        drawn.and(frame)
    }

    fn draw(&self, canvas: &Canvas, screen: &Texture) -> Result<()> {
        let bounds = self.snapshot.image.bounds();
        canvas.draw(screen, bounds);
        canvas.fill(bounds, DIM)?;

        let cursor = self.selection.cursor();
        let monitor = self
            .monitors
            .iter()
            .find(|m| m.area.contains(cursor))
            .or(self.monitors.first());
        let Some(&Monitor {
            area: visible,
            scale,
            ..
        }) = monitor
        else {
            return Ok(());
        };
        if let Some(area) = self.selection.area() {
            canvas.draw(screen, area);
            canvas.outline(area, OUTLINE_WIDTH * scale, ACCENT)?;
            draw_size(canvas, area, visible, scale)?;
        }
        draw_hint(canvas, visible, scale)?;
        self.draw_lens(canvas, screen, cursor, visible, scale)
    }

    fn draw_lens(
        &self,
        canvas: &Canvas,
        screen: &Texture,
        cursor: Point,
        visible: Rect,
        scale: f32,
    ) -> Result<()> {
        let radius = scaled(LENS_RADIUS, scale);
        let reach = radius + scaled(LENS_GAP, scale);
        let Point { x, y } = self.snapshot.origin;
        let color = self.snapshot.image.hex_color(cursor).unwrap_or_default();
        let info = format!("{}, {}  {color}", cursor.x + x, cursor.y + y);
        let label = Label::new(canvas, &info, scale)?;

        let center = lens_center(cursor, visible, reach, radius, label.height);
        canvas.draw_magnified(screen, cursor, center, radius, scaled(LENS_ZOOM, scale))?;
        let across = |dx: i32, dy: i32| {
            Rect::new(
                center.x - dx,
                center.y - dy,
                center.x + dx + 1,
                center.y + dy + 1,
            )
        };
        canvas.fill(across(radius, 0), ACCENT)?;
        canvas.fill(across(0, radius), ACCENT)?;
        canvas.outline_circle(center, radius, OUTLINE_WIDTH * scale, WHITE)?;
        label.draw(
            canvas,
            Point {
                x: center.x - label.width / 2,
                y: center.y + radius + scaled(LABEL_PADDING, scale),
            },
        )
    }
}

/// Below-right of the cursor, flipped to the other side near a monitor edge.
fn lens_center(cursor: Point, visible: Rect, reach: i32, radius: i32, below: i32) -> Point {
    let flip = |at: i32, room: i32, limit: i32| {
        if at + reach + room > limit {
            at - reach
        } else {
            at + reach
        }
    };
    // Leave room for the label, which is wider than the lens at most by half.
    Point {
        x: flip(cursor.x, radius * 3 / 2, visible.right),
        y: flip(cursor.y, radius + below * 2, visible.bottom),
    }
}

/// Text on a dark rounded box.
struct Label {
    text: Text,
    padding: i32,
    radius: f32,
    width: i32,
    height: i32,
}

impl Label {
    fn new(canvas: &Canvas, text: &str, scale: f32) -> Result<Self> {
        let text = canvas.text(text, FONT_SIZE * scale)?;
        let padding = scaled(LABEL_PADDING, scale);
        Ok(Self {
            width: text.width + padding * 2,
            height: text.height + padding,
            radius: LABEL_RADIUS * scale,
            padding,
            text,
        })
    }

    fn draw(&self, canvas: &Canvas, at: Point) -> Result<()> {
        let area = Rect::new(at.x, at.y, at.x + self.width, at.y + self.height);
        canvas.fill_rounded(area, self.radius, LABEL)?;
        let text_at = Point {
            x: at.x + self.padding,
            y: at.y + self.padding / 2,
        };
        canvas.draw_text(&self.text, text_at, WHITE)
    }
}

/// Above the area, or inside its top edge when there is no room above.
fn draw_size(canvas: &Canvas, area: Rect, visible: Rect, scale: f32) -> Result<()> {
    let text = format!("{} × {}", area.width(), area.height());
    let label = Label::new(canvas, &text, scale)?;
    let gap = scaled(LABEL_PADDING, scale);
    let above = area.top - label.height - gap;
    let y = if above < visible.top {
        area.top + gap
    } else {
        above
    };
    label.draw(canvas, Point { x: area.left, y })
}

fn draw_hint(canvas: &Canvas, visible: Rect, scale: f32) -> Result<()> {
    let label = Label::new(canvas, HINT, scale)?;
    let at = Point {
        x: (visible.left + visible.right - label.width) / 2,
        y: visible.bottom - scaled(HINT_MARGIN, scale) - label.height,
    };
    label.draw(canvas, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lens_flips_at_the_right_and_bottom_edges() {
        let visible = Rect::new(0, 0, 1000, 800);
        let center = |x, y| lens_center(Point { x, y }, visible, 80, 60, 20);
        assert_eq!(center(100, 100), Point { x: 180, y: 180 });
        assert_eq!(center(950, 100), Point { x: 870, y: 180 });
        assert_eq!(center(950, 780), Point { x: 870, y: 700 });
    }

    /// Flashes the overlay on the real screen, so it only runs on request:
    /// `cargo test --release -- --ignored --nocapture overlay_opens_fast`
    #[test]
    #[ignore]
    fn overlay_opens_fast() {
        const RUNS: usize = 20;
        const LIMIT_MS: u128 = 100;
        const MORE_CAPTURES: usize = 180;
        crate::platform::process::init().unwrap();
        let graphics = Rc::new(Graphics::new().unwrap());
        let hidden = Window::new(Kind::Hidden, Rect::default(), |_, _| {}).unwrap();
        warm_up(&graphics, hidden.handle()).unwrap();
        // The first overlay loads things that Windows keeps until the process ends.
        let first = Rc::new(crate::app::take_snapshot().unwrap());
        drop(Overlay::open(graphics.clone(), first).unwrap());
        let handles = crate::platform::process::open_handles();
        let mut times: Vec<u128> = (0..RUNS)
            .map(|_| {
                let start = std::time::Instant::now();
                let snapshot = Rc::new(crate::app::take_snapshot().unwrap());
                let _overlay = Overlay::open(graphics.clone(), snapshot).unwrap();
                start.elapsed().as_millis()
            })
            .collect();
        println!("times in ms: {times:?}");
        for _ in 0..MORE_CAPTURES {
            drop(crate::app::take_snapshot().unwrap());
        }
        let handles_after = crate::platform::process::open_handles();
        println!("handles: {handles} -> {handles_after}");
        assert!(handles_after <= handles);
        times.sort_unstable();
        assert!(times[RUNS / 2] < LIMIT_MS);
    }
}
