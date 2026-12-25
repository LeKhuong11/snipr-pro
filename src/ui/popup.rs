//! The small card in the bottom-right corner after a capture.

use std::cell::Cell;
use std::rc::Rc;

use super::scaled;
use super::theme::{self, Theme};
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::d2d::{Canvas, Color, Frame, Graphics, Texture};
use crate::platform::desktop::Monitor;
use crate::platform::window::{self, Event, Kind, Window, WindowRef};
use crate::platform::{Result, dragdrop, png, process};
use crate::{export, temp_files};

const VISIBLE_MS: u32 = 6000;
const SHADOW: Color = Color::new(0x000000, 0.05);
const THUMBNAIL_BACK: Color = Color::new(0x808080, 0.15);

// Sizes at 100% scaling.
const CARD_WIDTH: i32 = 320;
const CARD_HEIGHT: i32 = 104;
const CARD_RADIUS: f32 = 4.0;
/// Room around the card for its shadow; also its distance from the screen edge.
const MARGIN: i32 = 12;
const PADDING: i32 = 10;
const THUMBNAIL_WIDTH: i32 = 128;
const BUTTON_WIDTH: i32 = 64;
const BUTTON_HEIGHT: i32 = 28;
const BUTTON_GAP: i32 = 6;
const BUTTON_RADIUS: f32 = 3.0;
const CLOSE_SIZE: i32 = 20;
const CLOSE_CROSS: i32 = 4;
/// Swiping at least this far to the right dismisses the card.
const DISMISS_DISTANCE: i32 = 80;

const SLIDE_FRAMES: i32 = 8;

const TITLE_FONT: f32 = 14.0;
const SMALL_FONT: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Save,
    Pin,
    Close,
    /// Anywhere else on the card: click to edit, swipe right to dismiss, drag any
    /// other way to take the image out.
    Card,
}

/// Where everything sits, in window pixels.
struct Layout {
    scale: f32,
    window: Rect,
    card: Rect,
    thumbnail: Rect,
    text_left: i32,
    save: Rect,
    pin: Rect,
    close: Rect,
}

/// What the user wants after the popup is gone.
#[derive(Clone, Copy)]
pub enum Next {
    Edit,
    Pin,
}

impl Layout {
    fn new(scale: f32) -> Self {
        let px = |size| scaled(size, scale);
        let card = Rect::new(
            px(MARGIN),
            px(MARGIN),
            px(MARGIN + CARD_WIDTH),
            px(MARGIN + CARD_HEIGHT),
        );
        let (left, top) = (card.left + px(PADDING), card.top + px(PADDING));
        let (right, bottom) = (card.right - px(PADDING), card.bottom - px(PADDING));
        let thumbnail = Rect::new(left, top, left + px(THUMBNAIL_WIDTH), bottom);
        let text_left = thumbnail.right + px(PADDING);
        let save = Rect::new(
            text_left,
            bottom - px(BUTTON_HEIGHT),
            text_left + px(BUTTON_WIDTH),
            bottom,
        );
        Self {
            scale,
            window: Rect::new(0, 0, card.right + px(MARGIN), card.bottom + px(MARGIN)),
            card,
            thumbnail,
            text_left,
            save,
            pin: save.offset(px(BUTTON_WIDTH + BUTTON_GAP), 0),
            close: Rect::new(right - px(CLOSE_SIZE), top, right, top + px(CLOSE_SIZE)),
        }
    }

    fn hit(&self, p: Point) -> Option<Target> {
        if self.save.contains(p) {
            Some(Target::Save)
        } else if self.pin.contains(p) {
            Some(Target::Pin)
        } else if self.close.contains(p) {
            Some(Target::Close)
        } else {
            self.card.contains(p).then_some(Target::Card)
        }
    }
}

struct State {
    graphics: Rc<Graphics>,
    /// The app's main window, told when this popup is done.
    owner: WindowRef,
    image: Rc<Image>,
    next: Rc<Cell<Option<Next>>>,
    title: &'static str,
    layout: Layout,
    theme: &'static Theme,
    view: Option<(Canvas, Texture)>,
    hovered: Option<Target>,
    pressed: Option<(Target, Point)>,
    mouse_inside: bool,
    /// Where the current swipe started.
    swipe_from: Option<i32>,
    /// How far the card is pushed to the right.
    slide: i32,
}

pub struct Popup {
    window: Window,
    next: Rc<Cell<Option<Next>>>,
    pub image: Rc<Image>,
    /// The middle of the captured area on the screen.
    pub center: Point,
    pub monitor: Monitor,
}

impl Popup {
    pub fn show(
        graphics: Rc<Graphics>,
        owner: WindowRef,
        image: Rc<Image>,
        copied: bool,
        center: Point,
        monitor: &Monitor,
    ) -> Result<Self> {
        let layout = Layout::new(monitor.scale);
        let area = layout.window.offset(
            monitor.work_area.right - layout.window.right,
            monitor.work_area.bottom - layout.window.bottom,
        );
        let next = Rc::new(Cell::new(None));
        let mut state = State {
            graphics,
            owner,
            image: image.clone(),
            next: next.clone(),
            title: if copied {
                "Đã copy"
            } else {
                "Chưa copy được"
            },
            layout,
            theme: theme::current(),
            view: None,
            hovered: None,
            pressed: None,
            mouse_inside: false,
            swipe_from: None,
            slide: 0,
        };
        let window = Window::new(Kind::Popup, area, move |window, event| {
            state.on(window, event);
        })?;
        window.handle().show_without_focus();
        window.handle().start_timer(VISIBLE_MS);
        Ok(Self {
            window,
            next,
            image,
            center,
            monitor: *monitor,
        })
    }

    pub fn next(&self) -> Option<Next> {
        self.next.get()
    }

    pub fn is(&self, window: WindowRef) -> bool {
        self.window.handle() == window
    }
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        match event {
            Event::Paint => match self.paint(window) {
                Ok(Frame::Shown) => {}
                Ok(Frame::DeviceLost) => {
                    self.view = None;
                    window.redraw();
                }
                Err(_) => self.close(window),
            },
            Event::MouseMove(p) => self.mouse_move(window, p),
            // The swipe decides what happens next when the button is released.
            Event::MouseLeave if self.swipe_from.is_some() => {}
            Event::MouseLeave => {
                self.mouse_inside = false;
                self.hovered = None;
                window.start_timer(VISIBLE_MS);
                window.redraw();
            }
            Event::LeftDown(p) => {
                self.swipe_from = None;
                self.pressed = self.layout.hit(p).map(|target| (target, p));
            }
            Event::LeftUp(_) if self.swipe_from.is_some() => self.end_swipe(window),
            Event::LeftUp(p) => {
                let pressed = self.pressed.take().map(|(target, _)| target);
                if pressed == self.layout.hit(p) {
                    match pressed {
                        Some(Target::Save) => self.save(window),
                        Some(Target::Close) => self.close(window),
                        Some(Target::Pin) => self.close_and(window, Next::Pin),
                        Some(Target::Card) => self.close_and(window, Next::Edit),
                        None => {}
                    }
                }
            }
            Event::Timer => self.close(window),
            _ => {}
        }
    }

    fn mouse_move(&mut self, window: WindowRef, p: Point) {
        if !self.mouse_inside {
            self.mouse_inside = true;
            window.watch_mouse_leave();
            window.stop_timer();
        }
        if let Some(start) = self.swipe_from {
            self.slide = (p.x - start).max(0);
            window.redraw();
            return;
        }
        let hovered = self.layout.hit(p);
        if hovered != self.hovered {
            self.hovered = hovered;
            window.redraw();
        }
        if let Some((Target::Card, start)) = self.pressed {
            let (dx, dy) = (p.x - start.x, p.y - start.y);
            if dx.abs().max(dy.abs()) > window::drag_threshold() {
                self.pressed = None;
                if is_swipe(dx, dy) {
                    self.swipe_from = Some(start.x);
                } else {
                    self.drag(window);
                }
            }
        }
    }

    fn end_swipe(&mut self, window: WindowRef) {
        self.swipe_from = None;
        if self.slide >= scaled(DISMISS_DISTANCE, self.layout.scale) {
            self.slide_to(window, self.layout.window.right);
            self.close(window);
        } else {
            self.slide_to(window, 0);
            self.wait_again(window);
        }
    }

    /// Paints directly, because paint messages are not delivered inside a handler.
    fn slide_to(&mut self, window: WindowRef, end: i32) {
        let start = self.slide;
        for frame in 1..=SLIDE_FRAMES {
            self.slide = start + (end - start) * frame / SLIDE_FRAMES;
            if !matches!(self.paint(window), Ok(Frame::Shown)) {
                self.view = None;
            }
            window::wait_for_screen_update();
        }
    }

    fn drag(&mut self, window: WindowRef) {
        let dropped = png::encode(&self.image)
            .and_then(|bytes| Ok(temp_files::write(&export::file_name(), &bytes)?))
            .and_then(|path| dragdrop::drag_file(window, &path));
        match dropped {
            Ok(true) => self.close(window),
            Ok(false) => self.wait_again(window),
            Err(e) => self.fail(window, "Không kéo được ảnh.", &e.message()),
        }
    }

    fn save(&mut self, window: WindowRef) {
        // The dialog can stay open for long; a card on top of it only gets in the way.
        window.stop_timer();
        window.hide();
        // The popup never has focus, and without it the dialog opens behind other apps.
        self.owner.focus();
        match export::save_as(None, &self.image) {
            Ok(true) => self.close(window),
            Ok(false) => {
                window.show_without_focus();
                self.wait_again(window);
            }
            Err(e) => {
                window.show_without_focus();
                self.fail(window, "Không lưu được ảnh.", &e.message());
            }
        }
    }

    fn fail(&mut self, window: WindowRef, what: &str, reason: &str) {
        process::show_error(None, &format!("{what}\n{reason}"));
        self.wait_again(window);
    }

    /// The mouse may be anywhere after a modal loop, so start counting again; the
    /// next mouse move over the card stops the timer.
    fn wait_again(&mut self, window: WindowRef) {
        self.mouse_inside = false;
        self.hovered = None;
        window.start_timer(VISIBLE_MS);
        window.redraw();
    }

    fn close_and(&mut self, window: WindowRef, next: Next) {
        self.next.set(Some(next));
        self.close(window);
    }

    fn close(&mut self, window: WindowRef) {
        window.stop_timer();
        window.hide();
        self.owner.post_popup_closed(window);
    }

    fn paint(&mut self, window: WindowRef) -> Result<Frame> {
        if self.view.is_none() {
            let size = self.layout.window;
            let canvas = self
                .graphics
                .transparent_canvas(window, size.width(), size.height())?;
            let texture = canvas.texture(&self.image)?;
            self.view = Some((canvas, texture));
        }
        let Some((canvas, texture)) = &self.view else {
            return Ok(Frame::DeviceLost);
        };
        canvas.begin();
        canvas.clear();
        canvas.place(1.0, self.slide as f32, 0.0);
        let drawn = self.draw(canvas, texture);
        let frame = canvas.end();
        drawn.and(frame)
    }

    fn draw(&self, canvas: &Canvas, texture: &Texture) -> Result<()> {
        let Layout { scale, card, .. } = self.layout;
        let px = |size| scaled(size, scale);
        // Stacked faint layers look like one soft shadow.
        for spread in 1..px(MARGIN) {
            let layer = card.expand(spread).offset(0, px(2));
            canvas.fill_rounded(
                layer,
                CARD_RADIUS * scale + spread as f32,
                fade(spread, px(MARGIN)),
            )?;
        }
        canvas.fill_rounded(card.expand(1), CARD_RADIUS * scale + 1.0, self.theme.border)?;
        canvas.fill_rounded(card, CARD_RADIUS * scale, self.theme.surface)?;

        canvas.fill(self.layout.thumbnail, THUMBNAIL_BACK)?;
        canvas.draw_scaled(texture, self.image.bounds().fit_into(self.layout.thumbnail));

        let (left, top) = (self.layout.text_left, self.layout.thumbnail.top);
        let title = canvas.text(self.title, TITLE_FONT * scale)?;
        canvas.draw_text(&title, Point { x: left, y: top }, self.theme.text)?;
        let size = format!("{} × {}", self.image.width, self.image.height);
        let size = canvas.text(&size, SMALL_FONT * scale)?;
        let below = Point {
            x: left,
            y: top + title.height,
        };
        canvas.draw_text(&size, below, self.theme.muted)?;

        self.draw_button(canvas, Target::Save, self.layout.save, "Lưu")?;
        self.draw_button(canvas, Target::Pin, self.layout.pin, "Ghim")?;
        self.draw_close(canvas)
    }

    fn draw_button(&self, canvas: &Canvas, target: Target, area: Rect, text: &str) -> Result<()> {
        let scale = self.layout.scale;
        let radius = BUTTON_RADIUS * scale;
        let back = if self.hovered == Some(target) {
            self.theme.hover
        } else {
            self.theme.surface
        };
        canvas.fill_rounded(area, radius, self.theme.border)?;
        canvas.fill_rounded(area.expand(-1), radius - 1.0, back)?;
        let text = canvas.text(text, SMALL_FONT * scale)?;
        let at = Point {
            x: (area.left + area.right - text.width) / 2,
            y: (area.top + area.bottom - text.height) / 2,
        };
        canvas.draw_text(&text, at, self.theme.text)
    }

    fn draw_close(&self, canvas: &Canvas) -> Result<()> {
        let (area, scale) = (self.layout.close, self.layout.scale);
        if self.hovered == Some(Target::Close) {
            canvas.fill_rounded(area, BUTTON_RADIUS * scale, self.theme.hover)?;
        }
        let Point { x, y } = area.center();
        let r = scaled(CLOSE_CROSS, scale);
        let at = |dx: i32, dy: i32| Point {
            x: x + dx,
            y: y + dy,
        };
        canvas.line(at(-r, -r), at(r, r), 1.5 * scale, self.theme.muted)?;
        canvas.line(at(-r, r), at(r, -r), 1.5 * scale, self.theme.muted)
    }
}

/// The card sits at the right screen edge, so pushing it there means "go away".
fn is_swipe(dx: i32, dy: i32) -> bool {
    dx > dy.abs()
}

/// Shadow layers get fainter towards the outside.
fn fade(spread: i32, reach: i32) -> Color {
    let strength = 1.0 - spread as f32 / reach as f32;
    Color::new(SHADOW.rgb, SHADOW.alpha * strength)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows a real popup with a test image for a few seconds:
    /// `cargo test -- --ignored popup_on_screen`
    #[test]
    #[ignore]
    fn popup_on_screen() {
        const SHOWN: std::time::Duration = std::time::Duration::from_secs(4);
        process::init().unwrap();
        let owner = Window::new(Kind::Hidden, Rect::default(), |_, _| {}).unwrap();
        let image = Image {
            width: 640,
            height: 300,
            pixels: (0..640 * 300)
                .flat_map(|i| [(i % 640 / 3) as u8, (i / 640) as u8, 200, 255])
                .collect(),
        };
        let monitor = crate::platform::desktop::monitors()[0];
        let graphics = Rc::new(Graphics::new().unwrap());
        let popup = Popup::show(
            graphics,
            owner.handle(),
            Rc::new(image),
            true,
            Point::default(),
            &monitor,
        )
        .unwrap();
        // The timer message ends the pump's wait once the time is over.
        owner.handle().start_timer(SHOWN.as_millis() as u32);
        let start = std::time::Instant::now();
        window::pump_until(|| start.elapsed() >= SHOWN);
        drop(popup);
    }

    #[test]
    fn only_a_mostly_rightward_move_is_a_swipe() {
        assert!(is_swipe(10, 3));
        assert!(!is_swipe(-10, 0));
        assert!(!is_swipe(5, -10));
        assert!(!is_swipe(5, 5));
    }

    #[test]
    fn everything_fits_and_responds_at_common_scales() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let l = Layout::new(scale);
            for part in [l.thumbnail, l.save, l.pin, l.close] {
                assert_eq!(part.intersect(&l.card), Some(part));
            }
            assert_eq!(l.save.intersect(&l.close), None);
            assert_eq!(l.save.intersect(&l.pin), None);
            assert_eq!(l.hit(l.pin.center()), Some(Target::Pin));
            assert_eq!(l.hit(l.save.center()), Some(Target::Save));
            assert_eq!(l.hit(l.close.center()), Some(Target::Close));
            assert_eq!(l.hit(l.thumbnail.center()), Some(Target::Card));
            assert_eq!(l.hit(Point { x: 0, y: 0 }), None);
        }
    }
}
