//! The window of a card: hovering, clicking, and closing after a while.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use super::corner;
use super::layout::Layout;
use crate::config::behavior::PROGRESS_REDRAW_MS;
use crate::config::colors::Theme;
use crate::geometry::Rect;
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Frame, Graphics};
use crate::platform::desktop::Monitor;
use crate::platform::window::{Event, Kind, Window, WindowRef};

pub enum Timing {
    /// Stays until the user closes it.
    Stays,
    /// Closes by itself after this many milliseconds without the mouse on it.
    Closes(u32),
    /// Stays, and shows this percentage as it grows.
    Follows(Arc<AtomicU32>),
}

/// Gives the new layout after a click that does not close the card.
type Change<C> = Box<dyn FnMut(&C) -> Option<Result<Layout<C>>>>;

struct State<C> {
    graphics: Rc<Graphics>,
    /// The app's main window, told when this card is done.
    owner: WindowRef,
    choice: Rc<RefCell<Option<C>>>,
    change: Change<C>,
    layout: Layout<C>,
    theme: &'static Theme,
    timing: Timing,
    canvas: Option<Canvas>,
    /// The percentage on the screen.
    percent: u32,
    hovered: Option<Rect>,
    pressed: Option<Rect>,
    mouse_inside: bool,
}

pub struct CardWindow<C> {
    window: Window,
    choice: Rc<RefCell<Option<C>>>,
}

impl<C: Clone + 'static> CardWindow<C> {
    /// Creates the card without showing it. A click closes it, unless `change`
    /// answers with a new layout of the same size.
    pub fn new(
        graphics: Rc<Graphics>,
        owner: WindowRef,
        monitor: &Monitor,
        (layout, theme): (Layout<C>, &'static Theme),
        timing: Timing,
        change: impl FnMut(&C) -> Option<Result<Layout<C>>> + 'static,
    ) -> Result<Self> {
        let area = corner(layout.window, monitor);
        let choice = Rc::new(RefCell::new(None));
        let first_timer = match timing {
            Timing::Stays => None,
            Timing::Closes(after_ms) => Some(after_ms),
            Timing::Follows(_) => Some(PROGRESS_REDRAW_MS),
        };
        let mut state = State {
            graphics,
            owner,
            choice: choice.clone(),
            change: Box::new(change),
            layout,
            theme,
            timing,
            canvas: None,
            percent: 0,
            hovered: None,
            pressed: None,
            mouse_inside: false,
        };
        let window = Window::new(Kind::Popup, area, move |window, event| {
            state.on(window, event);
        })?;
        if let Some(delay_ms) = first_timer {
            window.handle().start_timer(delay_ms);
        }
        Ok(Self { window, choice })
    }

    pub fn handle(&self) -> WindowRef {
        self.window.handle()
    }

    /// What the user picked. `None` while the card is open.
    pub fn choice(&self) -> Option<C> {
        self.choice.borrow().clone()
    }
}

impl<C: Clone> State<C> {
    fn on(&mut self, window: WindowRef, event: Event) {
        match event {
            Event::Paint => match self.paint(window) {
                Ok(Frame::Shown) => {}
                Ok(Frame::DeviceLost) => {
                    self.canvas = None;
                    window.redraw();
                }
                Err(_) => self.dismiss(window),
            },
            Event::MouseMove(p) => {
                if !self.mouse_inside {
                    self.mouse_inside = true;
                    window.watch_mouse_leave();
                    if let Timing::Closes(_) = self.timing {
                        window.stop_timer();
                    }
                }
                self.hover(window, self.layout.hit(p).map(|(area, _)| *area));
            }
            Event::MouseLeave => {
                self.mouse_inside = false;
                if let Timing::Closes(after_ms) = self.timing {
                    window.start_timer(after_ms);
                }
                self.hover(window, None);
            }
            Event::LeftDown(p) => self.pressed = self.layout.hit(p).map(|(area, _)| *area),
            Event::LeftUp(p) => {
                let pressed = self.pressed.take();
                let released = self.layout.hit(p).cloned();
                if let Some((area, choice)) = released
                    && pressed == Some(area)
                {
                    self.click(window, choice);
                }
            }
            Event::Timer => self.time_passed(window),
            _ => {}
        }
    }

    fn click(&mut self, window: WindowRef, choice: C) {
        match (self.change)(&choice) {
            None => self.close(window, choice),
            Some(Ok(layout)) => {
                self.layout = layout;
                window.redraw();
            }
            Some(Err(_)) => self.dismiss(window),
        }
    }

    fn time_passed(&mut self, window: WindowRef) {
        let Timing::Follows(progress) = &self.timing else {
            return self.dismiss(window);
        };
        let percent = progress.load(Ordering::Relaxed);
        if percent != self.percent {
            self.percent = percent;
            window.redraw();
        }
        window.start_timer(PROGRESS_REDRAW_MS);
    }

    fn hover(&mut self, window: WindowRef, hovered: Option<Rect>) {
        if hovered != self.hovered {
            self.hovered = hovered;
            window.redraw();
        }
    }

    /// Closes as if the cross was clicked.
    fn dismiss(&mut self, window: WindowRef) {
        if let Some((_, choice)) = self.layout.actions.last().cloned() {
            self.close(window, choice);
        }
    }

    fn close(&mut self, window: WindowRef, choice: C) {
        self.choice.replace(Some(choice));
        window.stop_timer();
        window.hide();
        self.owner.post_popup_closed(window);
    }

    fn paint(&mut self, window: WindowRef) -> Result<Frame> {
        if self.canvas.is_none() {
            let size = self.layout.window;
            let canvas = self
                .graphics
                .transparent_canvas(window, size.width(), size.height())?;
            self.canvas = Some(canvas);
        }
        let Some(canvas) = &self.canvas else {
            return Ok(Frame::DeviceLost);
        };
        canvas.begin();
        canvas.clear();
        let drawn = self
            .layout
            .draw(canvas, self.percent, self.hovered, self.theme);
        let frame = canvas.end();
        drawn.and(frame)
    }
}
