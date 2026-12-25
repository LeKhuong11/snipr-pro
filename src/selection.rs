//! What the user is picking on the frozen screen. Pure logic; all coordinates
//! are pixels of the captured image.

use crate::geometry::{Point, Rect};

/// Movement below this many pixels counts as a click, not a drag.
const DRAG_THRESHOLD: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Move(Point),
    Press(Point),
    Release(Point),
    /// Space held (`true`) or released.
    MoveFrame(bool),
    WholeMonitor,
    PickColor,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Area(Rect),
    Color(Point),
    Cancelled,
}

pub struct Selection {
    /// Used when no window is under the cursor.
    monitors: Vec<Rect>,
    /// Windows from front to back.
    windows: Vec<Rect>,
    cursor: Point,
    anchor: Option<Point>,
    dragging: bool,
    moving_frame: bool,
}

impl Selection {
    pub fn new(monitors: Vec<Rect>, windows: Vec<Rect>, cursor: Point) -> Self {
        Self {
            monitors,
            windows,
            cursor,
            anchor: None,
            dragging: false,
            moving_frame: false,
        }
    }

    pub fn cursor(&self) -> Point {
        self.cursor
    }

    pub fn monitor_under_cursor(&self) -> Option<Rect> {
        self.monitors
            .iter()
            .copied()
            .find(|m| m.contains(self.cursor))
    }

    /// The area that would be captured right now.
    pub fn area(&self) -> Option<Rect> {
        if let (true, Some(anchor)) = (self.dragging, self.anchor) {
            return Some(Rect::spanning(anchor, self.cursor));
        }
        self.windows
            .iter()
            .copied()
            .find(|w| w.contains(self.cursor))
            .or_else(|| self.monitor_under_cursor())
    }

    pub fn on(&mut self, input: Input) -> Option<Outcome> {
        match input {
            Input::Move(p) => self.move_to(p),
            Input::Press(p) => {
                self.move_to(p);
                self.anchor = Some(p);
            }
            Input::Release(p) => {
                self.move_to(p);
                // Ignore a release whose press happened before the overlay opened.
                self.anchor?;
                return self.area().map(Outcome::Area);
            }
            Input::MoveFrame(held) => self.moving_frame = held,
            Input::WholeMonitor => return self.monitor_under_cursor().map(Outcome::Area),
            Input::PickColor => return Some(Outcome::Color(self.cursor)),
            Input::Cancel => return Some(Outcome::Cancelled),
        }
        None
    }

    fn move_to(&mut self, p: Point) {
        if let Some(anchor) = &mut self.anchor {
            if self.moving_frame && self.dragging {
                anchor.x += p.x - self.cursor.x;
                anchor.y += p.y - self.cursor.y;
            }
            let distance = (p.x - anchor.x).abs().max((p.y - anchor.y).abs());
            self.dragging |= distance >= DRAG_THRESHOLD;
        }
        self.cursor = p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT_MONITOR: Rect = Rect {
        left: 0,
        top: 10,
        right: 1920,
        bottom: 1090,
    };
    const FRONT: Rect = Rect {
        left: 100,
        top: 100,
        right: 500,
        bottom: 400,
    };
    const BEHIND: Rect = Rect {
        left: 50,
        top: 50,
        right: 900,
        bottom: 800,
    };

    fn at(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    fn selection() -> Selection {
        let right = Rect::new(1920, 0, 3840, 1080);
        Selection::new(vec![LEFT_MONITOR, right], vec![FRONT, BEHIND], at(0, 20))
    }

    fn click(s: &mut Selection, p: Point) -> Option<Outcome> {
        s.on(Input::Press(p));
        s.on(Input::Release(p))
    }

    #[test]
    fn drag_selects_an_area() {
        let mut s = selection();
        s.on(Input::Press(at(300, 300)));
        s.on(Input::Move(at(200, 250)));
        let outcome = s.on(Input::Release(at(150, 200)));
        assert_eq!(outcome, Some(Outcome::Area(Rect::new(150, 200, 301, 301))));
    }

    #[test]
    fn click_selects_the_front_window_under_the_cursor() {
        let area = click(&mut selection(), at(200, 200));
        assert_eq!(area, Some(Outcome::Area(FRONT)));
        let area = click(&mut selection(), at(700, 700));
        assert_eq!(area, Some(Outcome::Area(BEHIND)));
    }

    #[test]
    fn small_jitter_is_still_a_click() {
        let mut s = selection();
        s.on(Input::Press(at(200, 200)));
        let outcome = s.on(Input::Release(at(202, 201)));
        assert_eq!(outcome, Some(Outcome::Area(FRONT)));
    }

    #[test]
    fn click_on_the_desktop_or_enter_selects_the_monitor() {
        let area = click(&mut selection(), at(1500, 1000));
        assert_eq!(area, Some(Outcome::Area(LEFT_MONITOR)));
        let mut s = selection();
        s.on(Input::Move(at(200, 200)));
        let area = s.on(Input::WholeMonitor);
        assert_eq!(area, Some(Outcome::Area(LEFT_MONITOR)));
    }

    #[test]
    fn space_moves_the_whole_frame() {
        let mut s = selection();
        s.on(Input::Press(at(100, 100)));
        s.on(Input::Move(at(200, 150)));
        s.on(Input::MoveFrame(true));
        s.on(Input::Move(at(230, 190)));
        assert_eq!(s.area(), Some(Rect::new(130, 140, 231, 191)));
        s.on(Input::MoveFrame(false));
        s.on(Input::Move(at(240, 200)));
        assert_eq!(s.area(), Some(Rect::new(130, 140, 241, 201)));
    }

    #[test]
    fn color_and_cancel() {
        let mut s = selection();
        s.on(Input::Move(at(7, 30)));
        assert_eq!(s.on(Input::PickColor), Some(Outcome::Color(at(7, 30))));
        assert_eq!(s.on(Input::Cancel), Some(Outcome::Cancelled));
    }

    #[test]
    fn release_without_press_is_ignored() {
        assert_eq!(selection().on(Input::Release(at(200, 200))), None);
    }
}
