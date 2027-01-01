//! The frozen, dimmed screen on which the user picks an area.

use std::cell::Cell;
use std::rc::Rc;

use super::icons::{self, Icon};
use super::scaled;
use crate::config::behavior::{SCROLL_MIN_HEIGHT_PERCENT, SCROLL_RECOMMENDED_HEIGHT_PERCENT};
use crate::config::colors::{
    DARK, EYEDROPPER_SHADOW, OVERLAY_ACCENT, OVERLAY_BORDER, OVERLAY_CHOSEN, OVERLAY_DIM,
    OVERLAY_HOVER, OVERLAY_LABEL, OVERLAY_MUTED, PICKED_COLOR_EDGE, WHITE,
};
use crate::config::layout::overlay::*;
use crate::config::layout::{color_card as card, overlay_bar as bar};
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Frame, Graphics, Text, Texture};
use crate::platform::desktop::Monitor;
use crate::platform::window::{self, Cursor, Event, Key, Kind, Window, WindowRef, pump_until};
use crate::selection::{Input, Mode, Outcome, Selection};

const HINT: &str =
    "Kéo chọn vùng  ·  Bấm chọn cửa sổ  ·  Enter cả màn hình  ·  Space dời khung  ·  Esc hủy";
const PICK_HINT: &str = "Bấm để sao chép mã màu  ·  C về chế độ chụp  ·  Esc hủy";
const TEXT_HINT: &str =
    "Kéo chọn vùng có chữ  ·  Bấm chọn cửa sổ  ·  Enter cả màn hình  ·  Esc hủy";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Mode(Mode),
    Close,
}

struct Toolbar {
    area: Rect,
    scale: f32,
    buttons: [(Tool, Rect); 5],
}

#[derive(PartialEq, Eq)]
struct MousePreview {
    region: Option<Rect>,
    monitor: Option<Rect>,
    hovered: Option<Tool>,
    color_cursor: Option<Point>,
}

impl MousePreview {
    fn new(selection: &Selection, toolbar: Option<&Toolbar>) -> Self {
        let cursor = selection.cursor();
        let over_toolbar = toolbar.is_some_and(|bar| bar.area.contains(cursor));
        Self {
            region: selection.area(),
            monitor: selection.monitor_under_cursor(),
            hovered: toolbar.and_then(|bar| bar.hit(cursor)),
            // Only the eyedropper is drawn at the exact pointer position.
            color_cursor: (selection.mode() == Mode::Color && !over_toolbar).then_some(cursor),
        }
    }
}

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

impl Snapshot {
    /// Turns a point of the image into one on the screen.
    pub fn on_screen(&self, p: Point) -> Point {
        Point {
            x: p.x + self.origin.x,
            y: p.y + self.origin.y,
        }
    }

    /// The monitor with this point of the screen, or any if there is none.
    pub fn monitor_at(&self, p: Point) -> Option<&Monitor> {
        let monitor = self.monitors.iter().find(|m| m.area.contains(p));
        monitor.or(self.monitors.first())
    }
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
    toolbar: Option<Toolbar>,
    pressed_tool: Option<Tool>,
    /// The letter that is held down; Windows keeps repeating it.
    held_key: Option<char>,
    scroll_rejected: bool,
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
        let toolbar = monitors
            .iter()
            .find(|monitor| monitor.area.contains(selection.cursor()))
            .or(monitors.first())
            .map(Toolbar::new);
        let result = Rc::new(Cell::new(None));
        let finished = Rc::new(Cell::new(false));
        let mut state = State {
            graphics,
            snapshot,
            monitors,
            selection,
            toolbar,
            pressed_tool: None,
            held_key: None,
            scroll_rejected: false,
            view: None,
            result: result.clone(),
            finished: finished.clone(),
        };
        let window = Window::new(Kind::Overlay, area, move |window, event| {
            state.on(window, event);
        })?;
        window.handle().show_and_focus();
        window::set_cursor(Cursor::Cross);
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
        window::set_cursor(Cursor::Arrow);
        self.result.take().unwrap_or(Ok(Outcome::Cancelled))
    }
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        let before_move = matches!(event, Event::MouseMove(_))
            .then(|| MousePreview::new(&self.selection, self.toolbar.as_ref()));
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
            Event::LeftDown(p) if self.over_toolbar(p) => {
                self.pressed_tool = self.tool_at(p);
                Input::Move(p)
            }
            Event::LeftDown(p) => Input::Press(p),
            Event::LeftUp(p) if self.pressed_tool.is_some() => {
                let pressed = self.pressed_tool.take();
                self.selection.on(Input::Move(p));
                match pressed.filter(|tool| Some(*tool) == self.tool_at(p)) {
                    Some(Tool::Mode(mode)) => Input::Mode(mode),
                    Some(Tool::Close) => Input::Cancel,
                    None => Input::Move(p),
                }
            }
            Event::LeftUp(p) if self.selection.mode() == Mode::Color && self.over_toolbar(p) => {
                self.selection.on(Input::Move(p));
                Input::Mode(Mode::Color)
            }
            Event::LeftUp(p) => Input::Release(p),
            Event::KeyDown(Key::Space) => Input::MoveFrame(true),
            Event::KeyUp(Key::Space) => Input::MoveFrame(false),
            Event::KeyDown(Key::Enter)
                if self.selection.mode() != Mode::Color
                    || !self.over_toolbar(self.selection.cursor()) =>
            {
                Input::WholeMonitor
            }
            Event::KeyDown(Key::Char(key))
                if self.held_key != Some(key) && !window::ctrl_is_down() =>
            {
                let Some(mode) = mode_of_key(key) else { return };
                self.held_key = Some(key);
                Input::Mode(if self.selection.mode() == mode {
                    Mode::Capture
                } else {
                    mode
                })
            }
            Event::KeyUp(Key::Char(_)) => {
                self.held_key = None;
                return;
            }
            Event::KeyDown(Key::Escape) | Event::RightUp | Event::Close => Input::Cancel,
            _ => return,
        };
        if matches!(event, Event::LeftDown(_)) || matches!(input, Input::Mode(_)) {
            self.scroll_rejected = false;
        }
        let outcome = self.selection.on(input).filter(|outcome| {
            if let Outcome::Scroll(area) = *outcome
                && self.scroll_height(area) == ScrollHeight::TooShort
            {
                self.scroll_rejected = true;
                return false;
            }
            true
        });
        match outcome {
            Some(outcome) => self.finish(Ok(outcome)),
            None => {
                let mode = self.selection.mode();
                window::set_cursor(if self.over_toolbar(self.selection.cursor()) {
                    Cursor::Arrow
                } else if mode == Mode::Color {
                    Cursor::Hidden
                } else {
                    Cursor::Cross
                });
                if before_move.is_none_or(|before| {
                    before != MousePreview::new(&self.selection, self.toolbar.as_ref())
                }) {
                    window.redraw();
                }
            }
        }
    }

    fn tool_at(&self, p: Point) -> Option<Tool> {
        self.toolbar.as_ref()?.hit(p)
    }

    fn scroll_height(&self, area: Rect) -> ScrollHeight {
        area.intersect(&self.snapshot.image.bounds())
            .map_or(ScrollHeight::TooShort, |area| {
                scroll_height(area, &self.monitors)
            })
    }

    fn over_toolbar(&self, p: Point) -> bool {
        self.toolbar
            .as_ref()
            .is_some_and(|bar| bar.area.contains(p))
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
        let cursor = self.selection.cursor();
        let mode = self.selection.mode();
        let picking = mode == Mode::Color;
        if !picking {
            canvas.fill(bounds, OVERLAY_DIM)?;
        }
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
        let area = self.selection.area();
        let scroll_height = (mode == Mode::Scroll)
            .then(|| area.map(|area| self.scroll_height(area)))
            .flatten();
        let warning = matches!(
            scroll_height,
            Some(ScrollHeight::TooShort | ScrollHeight::BelowRecommended)
        ) || (mode == Mode::Scroll && self.scroll_rejected);
        if let Some(area) = area {
            canvas.draw(screen, area);
            let edge = if warning {
                DARK.warning
            } else {
                OVERLAY_ACCENT
            };
            canvas.outline(area, OUTLINE_WIDTH * scale, edge)?;
            draw_size(canvas, area, visible, scale)?;
        }
        let scroll_hint;
        draw_hint(
            canvas,
            visible,
            scale,
            match mode {
                Mode::Capture => HINT,
                Mode::Color => PICK_HINT,
                Mode::Text => TEXT_HINT,
                Mode::Scroll => {
                    scroll_hint = match scroll_height {
                        Some(ScrollHeight::TooShort) => {
                            format!("Kéo vùng cao ít nhất {SCROLL_MIN_HEIGHT_PERCENT}% màn hình")
                        }
                        _ if self.scroll_rejected => {
                            format!(
                                "Vùng quá thấp. Kéo lại vùng cao ít nhất {SCROLL_MIN_HEIGHT_PERCENT}% màn hình"
                            )
                        }
                        Some(ScrollHeight::BelowRecommended) => {
                            format!(
                                "Có thể chụp. Nên chọn từ {SCROLL_RECOMMENDED_HEIGHT_PERCENT}% để cuộn nhanh hơn"
                            )
                        }
                        _ => format!(
                            "Kéo chọn vùng từ {SCROLL_MIN_HEIGHT_PERCENT}% chiều cao  ·  Enter cả màn hình  ·  Esc hủy"
                        ),
                    };
                    &scroll_hint
                }
            },
            if warning { DARK.warning } else { WHITE },
        )?;
        if picking && !self.over_toolbar(cursor) {
            self.draw_color(canvas, cursor, visible, scale)?;
        }
        if let Some(toolbar) = &self.toolbar {
            toolbar.draw(canvas, cursor, mode)?;
        }
        Ok(())
    }

    fn draw_color(&self, canvas: &Canvas, cursor: Point, visible: Rect, scale: f32) -> Result<()> {
        if !visible.contains(cursor) {
            return Ok(());
        }
        let Some([r, g, b]) = self.snapshot.image.rgb_at(cursor) else {
            return Ok(());
        };
        let px = |n| scaled(n, scale);
        let icon = Rect::new(
            cursor.x - px(card::ICON_BEYOND),
            cursor.y - px(card::ICON_REACH),
            cursor.x + px(card::ICON_REACH),
            cursor.y + px(card::ICON_BEYOND),
        );
        icons::draw(
            canvas,
            Icon::Eyedropper,
            icon.offset(1, 1),
            EYEDROPPER_SHADOW,
        )?;
        icons::draw(canvas, Icon::Eyedropper, icon, WHITE)?;
        let hex = canvas.text(&format!("#{r:02X}{g:02X}{b:02X}"), card::HEX_FONT * scale)?;
        let rgb = canvas.text(&format!("RGB {r}, {g}, {b}"), card::RGB_FONT * scale)?;
        let pad = px(card::PADDING);
        let side = px(card::SWATCH);
        let width = pad * 3 + side + hex.width.max(rgb.width);
        let height = pad * 2 + side.max(hex.height + rgb.height);
        let area = color_card(cursor, visible, width, height, px(card::DISTANCE));
        canvas.fill_rounded(area, card::RADIUS * scale, OVERLAY_LABEL)?;
        let swatch = Rect::new(
            area.left + pad,
            area.top + pad,
            area.left + pad + side,
            area.top + pad + side,
        );
        canvas.fill_rounded(
            swatch,
            card::SWATCH_RADIUS * scale,
            Color::new(u32::from_be_bytes([0, r, g, b]), 1.0),
        )?;
        canvas.stroke_rounded(swatch, card::SWATCH_RADIUS * scale, 1.0, PICKED_COLOR_EDGE)?;
        let x = swatch.right + pad;
        canvas.draw_text(
            &hex,
            Point {
                x,
                y: area.top + pad,
            },
            WHITE,
        )?;
        canvas.draw_text(
            &rgb,
            Point {
                x,
                y: area.top + pad + hex.height,
            },
            OVERLAY_MUTED,
        )
    }
}

/// Pressing the same letter again goes back to a normal capture.
fn mode_of_key(key: char) -> Option<Mode> {
    match key {
        'C' => Some(Mode::Color),
        'T' => Some(Mode::Text),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollHeight {
    TooShort,
    BelowRecommended,
    Recommended,
}

fn scroll_height(area: Rect, monitors: &[Monitor]) -> ScrollHeight {
    let Some(monitor) = monitors
        .iter()
        .find(|monitor| monitor.area.contains(area.center()))
        .or(monitors.first())
    else {
        return ScrollHeight::Recommended;
    };
    let selected = i64::from(area.height()) * 100;
    let display = i64::from(monitor.area.height());
    if selected < display * SCROLL_MIN_HEIGHT_PERCENT {
        ScrollHeight::TooShort
    } else if selected < display * SCROLL_RECOMMENDED_HEIGHT_PERCENT {
        ScrollHeight::BelowRecommended
    } else {
        ScrollHeight::Recommended
    }
}

impl Toolbar {
    fn new(monitor: &Monitor) -> Self {
        let scale = monitor.scale;
        let px = |n| scaled(n, scale);
        let tools = [
            (Tool::Mode(Mode::Capture), px(bar::CAPTURE_WIDTH)),
            (Tool::Mode(Mode::Scroll), px(bar::SCROLL_WIDTH)),
            (Tool::Mode(Mode::Text), px(bar::TEXT_WIDTH)),
            (Tool::Mode(Mode::Color), px(bar::COLOR_WIDTH)),
            (Tool::Close, px(bar::CLOSE_WIDTH)),
        ];
        let pad = px(bar::PADDING);
        let width =
            tools.iter().map(|(_, width)| width).sum::<i32>() + pad * (tools.len() as i32 + 1);
        let left = monitor.area.center().x - width / 2;
        let top = monitor.work_area.top + px(bar::TOP);
        let height = px(bar::BUTTON_HEIGHT);
        let area = Rect::new(left, top, left + width, top + height + pad * 2);
        let mut x = left + pad;
        let buttons = tools.map(|(tool, width)| {
            let button = Rect::new(x, top + pad, x + width, top + pad + height);
            x += width + pad;
            (tool, button)
        });
        Self {
            area,
            scale,
            buttons,
        }
    }

    fn hit(&self, p: Point) -> Option<Tool> {
        self.buttons
            .iter()
            .find_map(|&(tool, area)| area.contains(p).then_some(tool))
    }

    fn draw(&self, canvas: &Canvas, cursor: Point, mode: Mode) -> Result<()> {
        let scale = self.scale;
        let px = |n| scaled(n, scale);
        canvas.fill_rounded(self.area, bar::RADIUS * scale, OVERLAY_LABEL)?;
        canvas.stroke_rounded(self.area, bar::RADIUS * scale, 1.0, OVERLAY_BORDER)?;
        let radius = bar::BUTTON_RADIUS * scale;
        for (tool, area) in self.buttons {
            if tool == Tool::Mode(mode) {
                canvas.fill_rounded(area, radius, OVERLAY_CHOSEN)?;
                canvas.stroke_rounded(area, radius, bar::BUTTON_STROKE * scale, OVERLAY_ACCENT)?;
            } else if area.contains(cursor) {
                canvas.fill_rounded(area, radius, OVERLAY_HOVER)?;
            }
            let (icon, label) = match tool {
                Tool::Mode(Mode::Capture) => (Icon::Camera, Some("Chụp")),
                Tool::Mode(Mode::Color) => (Icon::Eyedropper, Some("Lấy màu")),
                Tool::Mode(Mode::Scroll) => (Icon::ScrollCapture, Some("Chụp cuộn")),
                Tool::Mode(Mode::Text) => (Icon::ReadText, Some("Lấy chữ")),
                Tool::Close => (Icon::Close, None),
            };
            let label = label
                .map(|label| canvas.text(label, bar::FONT_SIZE * scale))
                .transpose()?;
            let size = px(bar::ICON_SIZE);
            let gap = px(bar::ICON_GAP);
            let label_width = label.as_ref().map_or(0, |text| gap + text.width);
            let left = area.center().x - (size + label_width) / 2;
            let top = area.center().y - size / 2;
            icons::draw(
                canvas,
                icon,
                Rect::new(left, top, left + size, top + size),
                WHITE,
            )?;
            if let Some(text) = label {
                canvas.draw_text(
                    &text,
                    Point {
                        x: left + size + gap,
                        y: area.center().y - text.height / 2,
                    },
                    WHITE,
                )?;
            }
        }
        Ok(())
    }
}

fn color_card(cursor: Point, visible: Rect, width: i32, height: i32, gap: i32) -> Rect {
    let left = (cursor.x + gap).clamp(visible.left, (visible.right - width).max(visible.left));
    let below = cursor.y + gap;
    let top = if below + height <= visible.bottom {
        below
    } else {
        (cursor.y - gap - height).max(visible.top)
    };
    Rect::new(left, top, left + width, top + height)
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

    fn draw(&self, canvas: &Canvas, at: Point, color: Color) -> Result<()> {
        let area = Rect::new(at.x, at.y, at.x + self.width, at.y + self.height);
        canvas.fill_rounded(area, self.radius, OVERLAY_LABEL)?;
        let text_at = Point {
            x: at.x + self.padding,
            y: at.y + self.padding / 2,
        };
        canvas.draw_text(&self.text, text_at, color)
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
    label.draw(canvas, Point { x: area.left, y }, WHITE)
}

fn draw_hint(canvas: &Canvas, visible: Rect, scale: f32, hint: &str, color: Color) -> Result<()> {
    let label = Label::new(canvas, hint, scale)?;
    let at = Point {
        x: (visible.left + visible.right - label.width) / 2,
        y: visible.bottom - scaled(HINT_MARGIN, scale) - label.height,
    };
    label.draw(canvas, at, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_preview_changes_only_when_something_visible_moves() {
        let area = Rect::new(0, 0, 1000, 800);
        let toolbar = Toolbar::new(&Monitor {
            area,
            work_area: area,
            scale: 1.0,
        });
        let origin = Point { x: 100, y: 200 };
        let mut selection = Selection::new(vec![area], vec![], origin);
        let original = MousePreview::new(&selection, Some(&toolbar));
        for x in 101..=200 {
            selection.on(Input::Move(Point { x, y: 200 }));
            assert!(original == MousePreview::new(&selection, Some(&toolbar)));
        }
        selection.on(Input::Move(toolbar.buttons[0].1.center()));
        assert!(original != MousePreview::new(&selection, Some(&toolbar)));

        selection.on(Input::Mode(Mode::Color));
        selection.on(Input::Move(origin));
        let color = MousePreview::new(&selection, Some(&toolbar));
        selection.on(Input::Move(Point { x: 101, y: 200 }));
        assert!(color != MousePreview::new(&selection, Some(&toolbar)));
    }

    #[test]
    fn scroll_height_uses_the_selected_monitor_and_accepts_exact_thresholds() {
        let first = Rect::new(0, 0, 1920, 1080);
        let second = Rect::new(1920, 0, 3360, 1440);
        let monitors = [first, second].map(|area| Monitor {
            area,
            work_area: area,
            scale: 1.0,
        });
        let left = |height| scroll_height(Rect::new(0, 0, 100, height), &monitors);
        assert_eq!(left(539), ScrollHeight::TooShort);
        assert_eq!(left(540), ScrollHeight::BelowRecommended);
        assert_eq!(left(755), ScrollHeight::BelowRecommended);
        assert_eq!(left(756), ScrollHeight::Recommended);
        assert_eq!(
            scroll_height(Rect::new(2000, 0, 2100, 540), &monitors),
            ScrollHeight::TooShort
        );
    }

    #[test]
    fn color_preview_stays_inside_the_monitor() {
        let visible = Rect::new(0, 0, 1000, 800);
        let card = |x, y| color_card(Point { x, y }, visible, 120, 40, 16);
        assert_eq!(card(100, 100), Rect::new(116, 116, 236, 156));
        assert_eq!(card(990, 790), Rect::new(880, 734, 1000, 774));
    }

    #[test]
    fn toolbar_buttons_fit_the_opening_monitor() {
        let monitor = Monitor {
            area: Rect::new(1920, 0, 3840, 1080),
            work_area: Rect::new(1920, 32, 3840, 1080),
            scale: 1.5,
        };
        let toolbar = Toolbar::new(&monitor);
        let tools = toolbar.buttons.map(|(tool, _)| tool);
        let modes = [Mode::Capture, Mode::Scroll, Mode::Text, Mode::Color];
        assert!(tools[..4] == modes.map(Tool::Mode) && tools[4] == Tool::Close);
        assert_eq!(toolbar.area.center().x, monitor.area.center().x);
        assert!(toolbar.area.top >= monitor.work_area.top);
        for (tool, button) in toolbar.buttons {
            assert_eq!(toolbar.area.intersect(&button), Some(button));
            assert!(toolbar.hit(button.center()) == Some(tool));
        }
        let area = Rect::new(0, 0, 1366, 768);
        let small = Monitor {
            area,
            work_area: area,
            scale: 1.25,
        };
        let toolbar = Toolbar::new(&small).area;
        assert_eq!(toolbar.intersect(&area), Some(toolbar));
    }

    #[test]
    fn letters_choose_a_mode() {
        assert_eq!(mode_of_key('C'), Some(Mode::Color));
        assert_eq!(mode_of_key('T'), Some(Mode::Text));
        assert_eq!(mode_of_key('X'), None);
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
